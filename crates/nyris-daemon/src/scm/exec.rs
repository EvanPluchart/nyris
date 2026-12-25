//! Exécuteur des git de J5 : environnement, admission, délais, masquage. Valeurs et règles d'Orca (MIT,
//! commit `aa011193`, `src/main/git/command-runner/git-environment/git-process-env.ts`,
//! `src/shared/git/commands/git-credential-prompt-env.ts`), code écrit pour Nyris.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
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
    let set = |var: &str| lookup(var).is_some_and(|v| !v.is_empty());
    if !ssh_configured && !set("GIT_SSH") && !set("GIT_SSH_COMMAND") {
        env.push((
            "GIT_SSH_COMMAND".to_owned(),
            "ssh -o BatchMode=yes".to_owned(),
        ));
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
        // Avant tout `await` : sous test, `command` et `lookup` lisent l'environnement de ce fil.
        let mut cmd = git::command(&self.cwd, &args, &operands, mode);
        // ponytail: `core.sshCommand` n'est pas encore relevé (le relevé de la configuration le dira) :
        // `false` pose `BatchMode` par-dessus une valeur globale.
        let background = self.queue == Queue::Background;
        cmd.envs(base_env(|var| lookup(&self.env, var), false, background));
        cmd.envs(self.env);
        if self.kind == Kind::Net {
            cmd.env("GIT_ALLOW_PROTOCOL", TRANSPORTS);
        }
        let permit = super::admission()
            .acquire(self.queue, self.kind == Kind::Net)
            .await;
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

/// Valeur de `var` pour `base_env` : celle de `extra` (posée par l'appelant), puis sous test celle de
/// `git::set_env`, puis celle du démon.
fn lookup(extra: &[(String, String)], var: &str) -> Option<String> {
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
        assert_eq!(bare["GIT_SSH_COMMAND"], "ssh -o BatchMode=yes");
        assert!(!bare.contains_key("GIT_NO_LAZY_FETCH"));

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
