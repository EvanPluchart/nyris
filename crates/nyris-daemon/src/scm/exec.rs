//! Exécuteur des git de J5 : environnement, admission, délais, masquage. Valeurs et règles d'Orca (MIT,
//! commit `aa011193`, `src/main/git/command-runner/git-environment/git-process-env.ts`,
//! `src/shared/git/commands/git-credential-prompt-env.ts`), code écrit pour Nyris.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use nyris_protocol::v1;
use tokio::sync::OwnedMutexGuard;

use super::admission::Queue;
use crate::projects::err;
use crate::projects::git::{self, GIT_TIMEOUT, Mode, TRANSPORTS};
use crate::projects::redact::redact;

/// Délai de `status` (et du diff) : un gros dépôt dépasse `GIT_TIMEOUT`.
pub(crate) const STATUS_TIMEOUT: Duration = Duration::from_secs(60);

/// `ssh` sans question, qui abandonne un hôte muet.
const SSH_COMMAND: &str =
    "ssh -o BatchMode=yes -o ConnectTimeout=30 -o ServerAliveInterval=15 -o ServerAliveCountMax=4";

/// Environnement ajouté à tout git de J5, d'après `lookup` (environnement du démon, et de test) : aucune
/// fenêtre d'identifiants, aucune question de `ssh`. `ssh_configured` : `core.sshCommand` est réglé, et
/// `GIT_SSH_COMMAND` (qui passe avant lui) n'est pas posé. `background` : un clone partiel ne télécharge
/// rien sans geste (`GIT_NO_LAZY_FETCH`, git 2.44 et plus).
pub(crate) fn base_env(
    lookup: impl Fn(&str) -> Option<String>,
    ssh_configured: bool,
    background: bool,
) -> Vec<(String, String)> {
    let mut env = vec![("GCM_INTERACTIVE".to_owned(), "never".to_owned())];
    // Un programme posé par l'appelant reste : il sait répondre sans fenêtre.
    for var in ["GIT_ASKPASS", "SSH_ASKPASS"] {
        if lookup(var).is_none() {
            env.push((var.to_owned(), String::new()));
        }
    }
    // ponytail: un git réseau n'est jamais tué (spec, décision maintenue pour les fetch) ; un distant muet
    // garde donc son créneau jusqu'à ce que git sorte seul : http sous 1 o/s pendant 60 s, ssh sans connexion
    // en 30 s ou sans réponse à 4 sondes de 15 s. Plafond : un distant qui envoie un octet par seconde, ou un
    // ssh choisi par l'utilisateur, le garde plus longtemps ; les suivants échouent après `ADMISSION_WAIT`.
    let set = |var: &str| lookup(var).is_some_and(|v| !v.is_empty());
    if !ssh_configured && !set("GIT_SSH") && !set("GIT_SSH_COMMAND") {
        env.push(("GIT_SSH_COMMAND".to_owned(), SSH_COMMAND.to_owned()));
    }
    for (var, value) in [
        ("GIT_HTTP_LOW_SPEED_LIMIT", "1"),
        ("GIT_HTTP_LOW_SPEED_TIME", "60"),
    ] {
        if lookup(var).is_none() {
            env.push((var.to_owned(), value.to_owned()));
        }
    }
    if background {
        env.push(("GIT_NO_LAZY_FETCH".to_owned(), "1".to_owned()));
    }
    env
}

/// Genre d'un git, qui dit son délai et sa fin : `Read(délai)` n'écrit rien (`GIT_TIMEOUT` de J3, ou
/// `STATUS_TIMEOUT`) ; `Write` écrit, `GIT_TIMEOUT` ; `Long` écrit sans délai, tué s'il est abandonné ;
/// `Net` va au réseau, jamais tué (`git::run_net`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Read(Duration),
    Write,
    Long,
    Net,
}

/// Un git de J5 : `git -c core.quotePath=false [-c <config>]… <args> [-- <operands>]` dans `cwd`.
pub(crate) struct GitCmd {
    pub cwd: PathBuf,
    /// `k=v`, chacun passé en `-c` avant la sous-commande.
    pub config: Vec<String>,
    pub args: Vec<OsString>,
    /// Chemins ou URL venus de l'utilisateur, après `--` : jamais lus comme options.
    pub operands: Vec<OsString>,
    /// Posé en dernier : passe avant `base_env`.
    pub env: Vec<(String, String)>,
    /// Entrée de `Read` et `Write` ; `Long` et `Net` ont une entrée nulle.
    pub stdin: Option<Vec<u8>>,
    pub queue: Queue,
    pub kind: Kind,
}

impl GitCmd {
    pub(crate) fn new(cwd: impl Into<PathBuf>, queue: Queue, kind: Kind, args: &[&str]) -> Self {
        GitCmd {
            cwd: cwd.into(),
            config: Vec::new(),
            args: args.iter().map(OsString::from).collect(),
            operands: Vec::new(),
            env: Vec::new(),
            stdin: None,
            queue,
            kind,
        }
    }

    /// Attend un créneau d'admission, lance git et rend sa sortie s'il réussit ; stderr masqué (`redact`).
    /// `lock` (`git::write_lock`), tenu jusqu'à la fin de git, même abandonné. `on_line` : chaque ligne de
    /// stderr, masquée, d'un `Long` ou d'un `Net`. Échec : `v1::Error`, code de `git::failure_code`,
    /// message masqué.
    pub(crate) async fn run(
        self,
        lock: Option<OwnedMutexGuard<()>>,
        mut on_line: impl FnMut(&str),
    ) -> Result<Output, v1::Error> {
        // Un `current_dir` absent ferait `NotFound` au lancement, pris à tort pour git absent.
        if !self.cwd.is_dir() {
            return Err(err(
                "not_found",
                format!("{} is not a directory", self.cwd.display()),
            ));
        }
        let mode = match self.kind {
            Kind::Read(_) => Mode::Read,
            Kind::Write => Mode::Write,
            Kind::Long => Mode::Long,
            Kind::Net => Mode::Net,
        };
        let mut args: Vec<OsString> = vec!["-c".into(), "core.quotePath=false".into()];
        for pair in &self.config {
            args.extend(["-c".into(), pair.into()]);
        }
        args.extend(self.args);
        let operands: Vec<&OsStr> = self.operands.iter().map(OsString::as_os_str).collect();
        // Sous test, `command` et `lookup` lisent l'environnement de ce fil (runtime à un fil).
        let background = self.queue == Queue::Background;
        let env = match self.kind {
            Kind::Net => net_env(&self.cwd, &self.env, background).await,
            // Sans relevé : `BatchMode` posé cache aussi tout `core.sshCommand` (un clone partiel).
            _ => base_env(|var| lookup(&self.env, var), false, background),
        };
        let mut cmd = git::command(&self.cwd, &args, &operands, mode);
        cmd.envs(env);
        cmd.envs(self.env);
        let permit = super::admission()
            .admit(self.queue, self.kind == Kind::Net)
            .await?;
        let masked = |line: &str| on_line(&redact(line, None));
        let out = match self.kind {
            // `lock` et le créneau tenus jusqu'à la fin.
            Kind::Read(limit) => git::run(cmd, limit, self.stdin).await,
            Kind::Write => git::run(cmd, GIT_TIMEOUT, self.stdin).await,
            Kind::Long => git::run_lines(cmd, lock, masked).await,
            Kind::Net => git::run_net(cmd, lock, permit, masked).await,
        }?;
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !out.status.success() {
            return Err(err(git::failure_code(&stderr), redact(&stderr, None)));
        }
        let stderr = redact(&stderr, None).into_bytes();
        Ok(Output { stderr, ..out })
    }
}

/// Environnement de tout git réseau (`GitCmd` en `Net`, `git::git` en `Mode::Net`) : `base_env`, transports
/// limités à `TRANSPORTS` (le `protocol.<x>.allow` d'une configuration n'y change rien), et `ssh` choisi hors
/// de la configuration locale (`ssh_command`). Le relevé de la configuration (tâche 3) ajoutera ici ses
/// neutralisations.
pub(crate) async fn net_env(
    cwd: &Path,
    extra: &[(String, String)],
    background: bool,
) -> Vec<(String, String)> {
    let scoped = ssh_scopes(cwd).await;
    let ssh = ssh_command(&scoped, |var| lookup(extra, var));
    // `ssh_command` a décidé de `GIT_SSH_COMMAND` : `base_env` n'y touche plus.
    let mut env = base_env(|var| lookup(extra, var), true, background);
    env.extend(ssh.map(|value| ("GIT_SSH_COMMAND".to_owned(), value)));
    env.push(("GIT_ALLOW_PROTOCOL".to_owned(), TRANSPORTS.to_owned()));
    env
}

/// Valeurs de `core.sshCommand` pour `cwd`, avec leur portée (`system`, `global`, `local`, `worktree`,
/// `command`), dans l'ordre de git : la dernière l'emporte.
async fn ssh_scopes(cwd: &Path) -> Vec<(String, String)> {
    let args = ["config", "--show-scope", "--get-all", "core.sshCommand"];
    // `git::run` et non `git::git` : `git::git` en `Net` appelle `net_env`.
    let cmd = git::command(cwd, &args, &[], Mode::Read);
    let Ok(out) = git::run(cmd, GIT_TIMEOUT, None).await else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(scope, value)| (scope.to_owned(), value.to_owned()))
        .collect()
}

/// `GIT_SSH_COMMAND` à poser (`None` : rien), pour qu'un `core.sshCommand` de portée `local` ou `worktree`
/// (un dépôt non approuvé) ne soit jamais lancé ; git lit `GIT_SSH_COMMAND`, puis `core.sshCommand`, puis
/// `GIT_SSH`. Valeur locale présente : la valeur système ou globale, sinon `GIT_SSH`, sinon `SSH_COMMAND`.
/// Sans elle : la configuration de l'utilisateur, sinon `SSH_COMMAND`.
pub(crate) fn ssh_command(
    scoped: &[(String, String)],
    lookup: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let set = |var: &str| lookup(var).filter(|v| !v.is_empty());
    if set("GIT_SSH_COMMAND").is_some() {
        return None;
    }
    let trusted = scoped
        .iter()
        .rfind(|(scope, _)| matches!(scope.as_str(), "system" | "global" | "command"))
        .map(|(_, value)| value.clone());
    let local = scoped
        .iter()
        .any(|(scope, _)| !matches!(scope.as_str(), "system" | "global" | "command"));
    let ssh = set("GIT_SSH").map(|program| format!("'{}'", program.replace('\'', "'\\''")));
    match (local, trusted, ssh) {
        (true, Some(trusted), _) => Some(trusted),
        (true, None, Some(ssh)) => Some(ssh),
        (true, None, None) | (false, None, None) => Some(SSH_COMMAND.to_owned()),
        (false, ..) => None,
    }
}

/// Valeur de `var` pour `base_env` : celle de `extra` (posée par l'appelant), puis sous test celle de
/// `git::set_env`, puis celle du démon.
pub(crate) fn lookup(extra: &[(String, String)], var: &str) -> Option<String> {
    if let Some((_, value)) = extra.iter().rev().find(|(k, _)| k == var) {
        return Some(value.clone());
    }
    #[cfg(test)]
    if let Some(value) = git::test_env(var) {
        return Some(value);
    }
    std::env::var(var).ok()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo};

    #[test]
    fn env_from_orca() {
        let of = |vars: &[(&str, &str)], ssh_configured, background| {
            let vars: HashMap<String, String> = vars
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            let env = base_env(|k| vars.get(k).cloned(), ssh_configured, background);
            env.into_iter().collect::<HashMap<_, _>>()
        };
        let bare = of(&[], false, false);
        assert_eq!(bare["GCM_INTERACTIVE"], "never");
        assert_eq!(bare["GIT_ASKPASS"], "");
        assert_eq!(bare["SSH_ASKPASS"], "");
        // Un distant muet ne garde pas son créneau réseau pour toujours.
        assert_eq!(
            bare["GIT_SSH_COMMAND"],
            "ssh -o BatchMode=yes -o ConnectTimeout=30 -o ServerAliveInterval=15 -o ServerAliveCountMax=4"
        );
        assert_eq!(bare["GIT_HTTP_LOW_SPEED_LIMIT"], "1");
        assert_eq!(bare["GIT_HTTP_LOW_SPEED_TIME"], "60");
        assert!(!bare.contains_key("GIT_NO_LAZY_FETCH"));
        let own = of(&[("GIT_HTTP_LOW_SPEED_TIME", "600")], false, false);
        assert!(
            !own.contains_key("GIT_HTTP_LOW_SPEED_TIME"),
            "choix de l'utilisateur gardé"
        );

        // Posés par l'utilisateur : gardés.
        let inherited = of(
            &[("GIT_SSH_COMMAND", "ssh -i k"), ("GIT_ASKPASS", "/bin/ask")],
            false,
            false,
        );
        assert!(!inherited.contains_key("GIT_SSH_COMMAND"));
        assert!(!inherited.contains_key("GIT_ASKPASS"));
        assert_eq!(inherited["SSH_ASKPASS"], "");
        assert!(!of(&[("GIT_SSH", "/bin/plink")], false, false).contains_key("GIT_SSH_COMMAND"));
        // Vide : comme absent (Orca).
        assert!(of(&[("GIT_SSH_COMMAND", "")], false, false).contains_key("GIT_SSH_COMMAND"));

        assert!(!of(&[], true, false).contains_key("GIT_SSH_COMMAND"));
        assert_eq!(of(&[], false, true)["GIT_NO_LAZY_FETCH"], "1");
    }

    #[test]
    fn ssh_command_ignores_local_scope() {
        let pairs = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        };
        let none = |_: &str| None;
        let ours = Some(SSH_COMMAND.to_owned());
        assert_eq!(ssh_command(&[], none), ours);
        assert_eq!(ssh_command(&pairs(&[("global", "op ssh")]), none), None);
        // Locale : jamais elle.
        assert_eq!(ssh_command(&pairs(&[("local", "evil")]), none), ours);
        let both = pairs(&[("global", "op ssh"), ("local", "evil")]);
        assert_eq!(ssh_command(&both, none).as_deref(), Some("op ssh"));
        let worktree = pairs(&[("worktree", "evil")]);
        let plink = |v: &str| (v == "GIT_SSH").then(|| "/bin/plink".to_owned());
        assert_eq!(
            ssh_command(&worktree, plink).as_deref(),
            Some("'/bin/plink'")
        );
        assert_eq!(ssh_command(&[], plink), None);
        // `GIT_SSH_COMMAND` de l'environnement passe avant toute configuration.
        let env = |v: &str| (v == "GIT_SSH_COMMAND").then(|| "ssh -i k".to_owned());
        assert_eq!(ssh_command(&pairs(&[("local", "evil")]), env), None);
    }

    /// Git qui répète un jeton sur stderr : ni `on_line`, ni l'erreur ne le portent.
    #[tokio::test]
    async fn stderr_lines_are_redacted() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let token = format!("ghp_{}", "Z9y8".repeat(9));
        for kind in [Kind::Long, Kind::Read(GIT_TIMEOUT)] {
            let mut cmd = GitCmd::new(&repo, Queue::Interactive, kind, &["cat-file", "-t"]);
            cmd.args.push(token.clone().into());
            let mut lines = Vec::new();
            let e = cmd
                .run(None, |l| lines.push(l.to_owned()))
                .await
                .unwrap_err();
            assert_eq!(e.code, "git_failed");
            assert!(e.message.contains("***"), "{}", e.message);
            assert!(!e.message.contains(&token), "{}", e.message);
            if kind == Kind::Long {
                assert!(!lines.is_empty());
            }
            assert!(lines.iter().all(|l| !l.contains(&token)), "{lines:?}");
        }
    }

    /// L'identité de `set_env`, jamais celle de la machine.
    #[tokio::test]
    async fn gitcmd_uses_test_env() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let cmd = GitCmd::new(
            &repo,
            Queue::Interactive,
            Kind::Read(GIT_TIMEOUT),
            &["config", "user.name"],
        );
        let out = cmd.run(None, |_| {}).await.unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "Nyris Test\n");
    }
}
