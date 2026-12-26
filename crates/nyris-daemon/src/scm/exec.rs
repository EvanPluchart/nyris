//! Exécuteur des git de J5 : environnement, admission, délais, masquage. Valeurs et règles d'Orca (MIT,
//! commit `aa011193`, `src/main/git/command-runner/git-environment/git-process-env.ts`,
//! `src/shared/git/commands/git-credential-prompt-env.ts`), code écrit pour Nyris.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;

use nyris_protocol::v1;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};
use tokio::sync::OwnedMutexGuard;
use tokio::task::JoinHandle;

use super::admission::{Permit, Queue};
use crate::projects::err;
use crate::projects::git::{self, GIT_TIMEOUT, Mode, TRANSPORTS, Tally};
use crate::projects::redact::redact;

/// Délai de `status` (et du diff) : un gros dépôt dépasse `GIT_TIMEOUT`.
pub(crate) const STATUS_TIMEOUT: Duration = Duration::from_secs(60);

/// `ssh` sans question, qui abandonne un hôte muet.
pub(crate) const SSH_COMMAND: &str =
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

/// Un git de J5 : `git -c core.quotePath=false <args> [-- <operands>]` dans `cwd`, `config` en plus.
pub(crate) struct GitCmd {
    pub cwd: PathBuf,
    /// `(clé, valeur)`, passées par `GIT_CONFIG_KEY_<n>` et `GIT_CONFIG_VALUE_<n>` à la suite de celles
    /// héritées, jamais en `-c` : `-c k=v` coupe au premier `=`, et une clé peut en contenir (`filter.a=b.clean`).
    pub config: Vec<(String, String)>,
    pub args: Vec<OsString>,
    /// Chemins ou URL venus de l'utilisateur, après `--` : jamais lus comme options.
    pub operands: Vec<OsString>,
    /// Posé en dernier : passe avant `base_env`.
    pub env: Vec<(String, String)>,
    /// Entrée de `Read`, `Write` et `Long` ; `Net` a une entrée nulle.
    pub stdin: Option<Vec<u8>>,
    pub queue: Queue,
    pub kind: Kind,
    /// Transport `file` refusé (`Neutral::apply` d'un push non approuvé) : `git_trust_required`.
    pub no_local_push: bool,
    /// Clé de transport locale non approuvée (`Neutral::no_net`) : un `Net` est refusé avant de lancer git.
    pub no_net: bool,
    /// Fichiers créés par git privés (Unix : `umask 077`) : objets d'un instantané qui peut garder un `.env`.
    pub private: bool,
    /// Annulation de l'opération (`OpHandle::cancel_watch`) : vraie une fois le créneau obtenu, git n'est
    /// jamais lancé (`cancelled`). Un git réseau déjà lancé, lui, finit seul.
    pub abort: Option<tokio::sync::watch::Receiver<bool>>,
    /// `stream` d'un flux du graphe : un des créneaux `STREAMS`, hors des files d'admission.
    pub graph_slot: bool,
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
            no_local_push: false,
            no_net: false,
            private: false,
            abort: None,
            graph_slot: false,
        }
    }

    /// Attend un créneau d'admission, lance git et rend sa sortie s'il réussit ; stderr masqué (`redact`).
    /// `lock` (`git::write_lock`), tenu jusqu'à la fin de git, même abandonné. `on_line` : chaque ligne de
    /// stderr, masquée, d'un `Long` ou d'un `Net`. Échec : `v1::Error`, code de `git::failure_code`,
    /// message masqué.
    pub(crate) async fn run(
        self,
        lock: Option<OwnedMutexGuard<()>>,
        on_line: impl FnMut(&str),
    ) -> Result<Output, v1::Error> {
        self.run_keeping(&mut { lock }, on_line).await
    }

    /// `run`, mais `lock` rendu dans `*lock` quand git est sorti (réussi ou non) : un `Long` qui relit
    /// l'état sous le même verrou (valeurs d'après du journal). Lâché avant, il le garde jusqu'à la mort
    /// de git, comme `run`.
    pub(crate) async fn run_keeping(
        self,
        lock: &mut Option<OwnedMutexGuard<()>>,
        on_line: impl FnMut(&str),
    ) -> Result<Output, v1::Error> {
        Ok(self.launch(lock, on_line, usize::MAX, &mut |_| {}).await?.0)
    }

    /// `run` d'un `Read` dont stdout n'est gardé que jusqu'à `max` octets ; le reste est lu et compté
    /// (`Tally`, tout stdout) : un diff géant ne tient jamais en mémoire.
    pub(crate) async fn run_capped(self, max: usize) -> Result<(Output, Tally), v1::Error> {
        self.launch(&mut None, |_| {}, max, &mut |_| {}).await
    }

    /// `run` d'un `Read` dont stdout n'est jamais gardé : chaque morceau lu passe à `on_chunk`.
    pub(crate) async fn run_streamed(
        self,
        mut on_chunk: impl FnMut(&[u8]) + Send,
    ) -> Result<Output, v1::Error> {
        Ok(self.launch(&mut None, |_| {}, 0, &mut on_chunk).await?.0)
    }

    async fn launch(
        mut self,
        lock: &mut Option<OwnedMutexGuard<()>>,
        mut on_line: impl FnMut(&str),
        max: usize,
        on_chunk: &mut (dyn FnMut(&[u8]) + Send),
    ) -> Result<(Output, Tally), v1::Error> {
        let (kind, no_local, stdin) = (self.kind, self.no_local_push, self.stdin.take());
        let (cmd, slot) = self.prepare(false).await?;
        let Slot::Queue(permit) = slot else {
            unreachable!("prepare(false) admet par les files")
        };
        let masked = |line: &str| on_line(&redact(line, None));
        let mut tally = Tally::default();
        let out = match kind {
            // `lock` et le créneau tenus jusqu'à la fin.
            Kind::Read(limit) => {
                git::run_capped(cmd, limit, stdin, max, on_chunk)
                    .await
                    .map(|(out, t)| {
                        tally = t;
                        out
                    })
            }
            Kind::Write => git::run(cmd, GIT_TIMEOUT, stdin).await,
            Kind::Long => git::run_lines(cmd, lock, stdin, masked).await,
            Kind::Net => git::run_net(cmd, lock.take(), permit, masked).await,
        }?;
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !out.status.success() {
            if no_local && stderr.contains("transport 'file' not allowed") {
                let message =
                    "pushing to a local repository runs its hooks: approve this repository first";
                return Err(err("git_trust_required", message));
            }
            // « nothing to commit » sort sur stdout, stderr vide.
            let said = match stderr.trim().is_empty() {
                true => String::from_utf8_lossy(&out.stdout),
                false => stderr.clone(),
            };
            return Err(err(git::failure_code(&said), redact(&said, None)));
        }
        let stderr = redact(&stderr, None).into_bytes();
        Ok((Output { stderr, ..out }, tally))
    }

    /// Lecture dont la sortie est lue à mesure (`GitStream::next_record_capped`) : le graphe, `log -S`, toute
    /// sortie d'un dépôt à borner à la lecture. Toujours `Mode::Read` sans délai (`kind` ignoré), aucun
    /// transport, `GIT_NO_LAZY_FETCH` : jamais une récupération d'un clone partiel. Le créneau (file
    /// d'admission, ou `STREAMS` si `graph_slot`) est tenu toute la vie du flux ; lâché, git est tué (lecture
    /// locale, rien à nettoyer).
    pub(crate) async fn stream(mut self) -> Result<GitStream, v1::Error> {
        self.kind = Kind::Read(Duration::MAX);
        self.no_net = true;
        self.env
            .push(("GIT_NO_LAZY_FETCH".to_owned(), "1".to_owned()));
        let input = self.stdin.take();
        let own = self.graph_slot;
        let (mut cmd, permit) = self.prepare(own).await?;
        let mut child = cmd
            .stdin(match input {
                Some(_) => Stdio::piped(),
                None => Stdio::null(),
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(git::launch_error)?;
        // Écrite à part : une longue entrée ne bloque pas sur un tube plein. Git qui ne la lit pas jusqu'au
        // bout n'est pas une erreur ici : son code de sortie le dira.
        if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
            tokio::spawn(async move {
                let _ = stdin.write_all(&input).await;
                let _ = stdin.shutdown().await;
            });
        }
        let stdout = BufReader::new(child.stdout.take().expect("stdout en tube"));
        let mut stderr = child.stderr.take().expect("stderr en tube");
        // Gardé jusqu'à `STDERR_MAX`, le reste lu et jeté (un avertissement par référence cassée).
        let stderr = tokio::spawn(async move {
            let mut errs = Vec::new();
            let _ = (&mut stderr).take(STDERR_MAX).read_to_end(&mut errs).await;
            let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
            errs
        });
        Ok(GitStream {
            child: Some(child),
            stdout,
            stderr: Some(stderr),
            _permit: permit,
            done: false,
            code: None,
        })
    }

    /// Prélude commun de `run_keeping` et `stream` : refus précoces, environnement, admission ; git prêt à
    /// lancer et le créneau obtenu.
    async fn prepare(self, own_pool: bool) -> Result<(Command, Slot), v1::Error> {
        // Un `current_dir` absent ferait `NotFound` au lancement, pris à tort pour git absent.
        if !self.cwd.is_dir() {
            return Err(err(
                "not_found",
                format!("{} is not a directory", self.cwd.display()),
            ));
        }
        if self.no_net && self.kind == Kind::Net {
            let message = "this repository sets its own network transport: approve it first";
            return Err(err("git_trust_required", message));
        }
        let mode = match self.kind {
            Kind::Read(_) => Mode::Read,
            Kind::Write => Mode::Write,
            Kind::Long => Mode::Long,
            Kind::Net => Mode::Net,
        };
        let mut args: Vec<OsString> = vec!["-c".into(), "core.quotePath=false".into()];
        args.extend(self.args);
        let operands: Vec<&OsStr> = self.operands.iter().map(OsString::as_os_str).collect();
        // Sous test, `command` et `lookup` lisent l'environnement de ce fil (runtime à un fil).
        let background = self.queue == Queue::Background;
        let env = match self.kind {
            Kind::Net => net_env(&self.cwd, &self.env, background).await?,
            // Sans relevé : `BatchMode` posé cache aussi tout `core.sshCommand` (un clone partiel).
            _ => base_env(|var| lookup(&self.env, var), false, background),
        };
        let mut cmd = git::command(&self.cwd, &args, &operands, mode);
        #[cfg(unix)]
        if self.private {
            // SAFETY: `umask(2)` est sûr entre `fork` et `exec` (async-signal-safe), sans allocation.
            unsafe {
                cmd.pre_exec(|| {
                    libc::umask(0o077);
                    Ok(())
                });
            }
        }
        let config = config_env(&self.env, &self.config);
        cmd.envs(env);
        cmd.envs(self.env);
        // Après `env` de l'appelant : un `GIT_CONFIG_COUNT` posé là est compté, jamais écrasant.
        cmd.envs(config);
        // Tout genre : une lecture d'un clone partiel peut récupérer un objet manquant chez son distant.
        let no_local = self.no_local_push;
        // `no_net` : aucun transport, une récupération à la demande d'un clone partiel comprise (un git sans
        // `GIT_NO_LAZY_FETCH` passerait sinon par le mandataire du dépôt).
        let allowed = TRANSPORTS
            .split(':')
            .filter(|t| !self.no_net && (!no_local || *t != "file"));
        cmd.env("GIT_ALLOW_PROTOCOL", allowed.collect::<Vec<_>>().join(":"));
        let permit = match own_pool {
            true => Slot::Stream {
                _permit: stream_slot().await?,
            },
            false => Slot::Queue(
                super::admission()
                    .admit(self.queue, self.kind == Kind::Net)
                    .await?,
            ),
        };
        // Annulé pendant l'attente d'un créneau : rien n'est lancé.
        if self.abort.as_ref().is_some_and(|a| *a.borrow()) {
            return Err(err("cancelled", "cancelled"));
        }
        Ok((cmd, permit))
    }
}

/// Octets de stderr gardés d'un flux.
const STDERR_MAX: u64 = 64 << 10;

/// Créneau d'un git : une file d'admission, ou celui d'un flux d'arrière-plan (`STREAMS`).
pub(crate) enum Slot {
    Queue(Permit),
    Stream {
        _permit: tokio::sync::OwnedSemaphorePermit,
    },
}

/// Flux d'arrière-plan (le graphe) en même temps : ils ont leurs créneaux, hors de la file `Background`,
/// pour qu'une lecture longue ne fasse jamais attendre les autres git d'arrière-plan.
const STREAMS: usize = 2;

/// Un créneau de flux, au plus `ADMISSION_WAIT` d'attente.
async fn stream_slot() -> Result<tokio::sync::OwnedSemaphorePermit, v1::Error> {
    use std::sync::{Arc, LazyLock};
    use tokio::sync::Semaphore;
    static POOL: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(STREAMS)));
    let wait = POOL.clone().acquire_owned();
    match tokio::time::timeout(super::admission::ADMISSION_WAIT, wait).await {
        Ok(Ok(permit)) => Ok(permit),
        _ => Err(err("git_timeout", "no free slot for a graph stream")),
    }
}

/// Sortie d'un git lue à mesure (`GitCmd::stream`). Lâché : git tué et ramassé, créneau rendu.
pub(crate) struct GitStream {
    child: Option<Child>,
    stdout: BufReader<ChildStdout>,
    stderr: Option<JoinHandle<Vec<u8>>>,
    _permit: Slot,
    done: bool,
    /// Code de sortie de git, une fois sorti (`code`).
    code: Option<i32>,
}

impl GitStream {
    /// Enregistrement suivant de stdout, jusqu'à `sep` (retiré) ou la fin. Fin : `None` si git a réussi,
    /// sinon une seule fois son échec (stderr masqué par `redact`), puis `None`.
    #[cfg(all(test, unix))]
    pub(crate) async fn next_record(&mut self, sep: u8) -> Option<Result<Vec<u8>, v1::Error>> {
        self.next_record_capped(sep, usize::MAX).await
    }

    /// `next_record`, mais au plus `keep` octets gardés : le reste de l'enregistrement est lu et jeté.
    pub(crate) async fn next_record_capped(
        &mut self,
        sep: u8,
        keep: usize,
    ) -> Option<Result<Vec<u8>, v1::Error>> {
        self.record(sep, keep, true).await
    }

    /// Dernier enregistrement voulu : au plus `keep` octets, et rien de plus n'est lu (git qui écrit encore
    /// est tué quand le flux est lâché). Le flux est fini ensuite.
    pub(crate) async fn last_record(
        &mut self,
        sep: u8,
        keep: usize,
    ) -> Option<Result<Vec<u8>, v1::Error>> {
        let r = self.record(sep, keep, false).await;
        self.done = true;
        r
    }

    async fn record(
        &mut self,
        sep: u8,
        keep: usize,
        drain: bool,
    ) -> Option<Result<Vec<u8>, v1::Error>> {
        if self.done {
            return None;
        }
        let (mut record, mut read) = (Vec::new(), false);
        loop {
            let buf = match self.stdout.fill_buf().await {
                Ok(buf) => buf,
                Err(e) => {
                    self.done = true;
                    return Some(Err(err("git_failed", format!("git output: {e}"))));
                }
            };
            if buf.is_empty() {
                if read {
                    return Some(Ok(record));
                }
                self.done = true;
                return self.finish().await.err().map(Err);
            }
            read = true;
            let (field, used, end) = match buf.iter().position(|&b| b == sep) {
                Some(at) => (&buf[..at], at + 1, true),
                None => (buf, buf.len(), false),
            };
            let room = keep.saturating_sub(record.len());
            record.extend_from_slice(&field[..field.len().min(room)]);
            self.stdout.consume(used);
            if end || (!drain && record.len() >= keep) {
                return Some(Ok(record));
            }
        }
    }

    /// Git sorti : son échec, stderr masqué.
    async fn finish(&mut self) -> Result<(), v1::Error> {
        let child = self.child.as_mut().expect("git lancé");
        let status = child
            .wait()
            .await
            .map_err(|e| err("git_failed", format!("git: {e}")))?;
        self.child = None;
        self.code = status.code();
        let stderr = match self.stderr.take() {
            Some(task) => task.await.unwrap_or_default(),
            None => Vec::new(),
        };
        if status.success() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&stderr);
        Err(err(git::failure_code(&said), redact(&said, None)))
    }

    /// Code de sortie de git, une fois le flux lu jusqu'au bout (`merge-tree` : 1 = conflits).
    pub(crate) fn code(&self) -> Option<i32> {
        self.code
    }

    #[cfg(all(test, unix))]
    pub(crate) fn pid(&self) -> Option<u32> {
        self.child.as_ref().and_then(Child::id)
    }
}

impl Drop for GitStream {
    fn drop(&mut self) {
        // `kill_on_drop` tue ; ramassé ici quand un runtime tourne (sinon par celui de tokio, plus tard).
        if let Some(mut child) = self.child.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn(async move {
                let _ = child.kill().await;
            });
        }
    }
}

/// `GIT_CONFIG_COUNT`, `GIT_CONFIG_KEY_<n>`, `GIT_CONFIG_VALUE_<n>` de `config`, numérotées après celles
/// héritées (`lookup`) ; rien si `config` est vide. Un compte hérité illisible est remplacé.
pub(crate) fn config_env(
    extra: &[(String, String)],
    config: &[(String, String)],
) -> Vec<(String, String)> {
    if config.is_empty() {
        return Vec::new();
    }
    let inherited = lookup(extra, "GIT_CONFIG_COUNT").and_then(|n| n.trim().parse::<usize>().ok());
    let first = inherited.unwrap_or(0);
    let mut env = Vec::with_capacity(config.len() * 2 + 1);
    for (i, (key, value)) in config.iter().enumerate() {
        env.push((format!("GIT_CONFIG_KEY_{}", first + i), key.clone()));
        env.push((format!("GIT_CONFIG_VALUE_{}", first + i), value.clone()));
    }
    env.push((
        "GIT_CONFIG_COUNT".to_owned(),
        (first + config.len()).to_string(),
    ));
    env
}

/// Environnement de tout git réseau (`GitCmd` en `Net`) : `base_env`, transports limités à `TRANSPORTS` (le
/// `protocol.<x>.allow` d'une configuration n'y change rien), et `GIT_SSH_COMMAND` toujours posé
/// (`ssh_command`). Relevé impossible : refus, jamais une valeur par défaut. Le reste (aides d'identifiants,
/// crochets, `uploadpack`/`receivepack`, `gitProxy` locaux) : `Neutral::apply`.
pub(crate) async fn net_env(
    cwd: &Path,
    extra: &[(String, String)],
    background: bool,
) -> Result<Vec<(String, String)>, v1::Error> {
    let scoped = ssh_scopes(cwd).await?;
    let ssh = ssh_command(&scoped, |var| lookup(extra, var));
    // `ssh_command` a décidé de `GIT_SSH_COMMAND` : `base_env` n'y touche plus.
    let mut env = base_env(|var| lookup(extra, var), true, background);
    env.extend(ssh.map(|value| ("GIT_SSH_COMMAND".to_owned(), value)));
    env.push(("GIT_ALLOW_PROTOCOL".to_owned(), TRANSPORTS.to_owned()));
    Ok(env)
}

/// Valeurs de `core.sshCommand` pour `cwd`, avec leur portée, dans l'ordre de git (la dernière l'emporte).
/// Code 1 sans sortie : aucune. Tout autre échec, ou une sortie mal formée : refus.
async fn ssh_scopes(cwd: &Path) -> Result<Vec<(String, String)>, v1::Error> {
    let args = [
        "config",
        "-z",
        "--show-scope",
        "--get-all",
        "core.sshCommand",
    ];
    // `git::run` et non `git::git` : `git::git` en `Net` appelle `net_env`.
    let cmd = git::command(cwd, &args, &[], Mode::Read);
    let refused = |why: String| err("git_failed", format!("cannot read core.sshCommand: {why}"));
    let out = git::run(cmd, GIT_TIMEOUT, None)
        .await
        .map_err(|e| refused(e.message))?;
    match out.status.code() {
        Some(0) => parse_scopes(&out.stdout).ok_or_else(|| refused("unreadable output".into())),
        Some(1) if out.stdout.is_empty() => Ok(Vec::new()),
        _ => Err(refused(redact(&String::from_utf8_lossy(&out.stderr), None))),
    }
}

/// `scope\0valeur\0`… de `git config -z --show-scope` ; `None` si la sortie n'a pas cette forme exacte. Une
/// valeur peut contenir `\n` ou une tabulation : seul NUL sépare.
pub(crate) fn parse_scopes(z: &[u8]) -> Option<Vec<(String, String)>> {
    let body = z.strip_suffix(b"\0")?;
    let fields: Vec<&[u8]> = body.split(|&b| b == 0).collect();
    if !fields.len().is_multiple_of(2) {
        return None;
    }
    fields
        .chunks(2)
        .map(|pair| {
            let scope = std::str::from_utf8(pair[0]).ok()?;
            matches!(
                scope,
                "system" | "global" | "local" | "worktree" | "command"
            )
            .then_some(())?;
            Some((
                scope.to_owned(),
                String::from_utf8_lossy(pair[1]).into_owned(),
            ))
        })
        .collect()
}

/// `GIT_SSH_COMMAND` à poser, toujours (`None` : déjà dans l'environnement, qui passe avant toute
/// configuration). Git lit `GIT_SSH_COMMAND`, puis `core.sshCommand` (local et sous-modules compris), puis
/// `GIT_SSH` : sans lui, une valeur locale jamais relevée (celle d'un sous-module) l'emporterait. Dans l'ordre :
/// la dernière valeur système, globale ou de ligne de commande, puis `GIT_SSH` cité (un `GIT_SSH_VARIANT`
/// hérité reste posé, et git déduit sinon la variante du nom du programme, comme pour `GIT_SSH`), puis
/// `SSH_COMMAND`.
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
    let ssh = || set("GIT_SSH").map(|program| format!("'{}'", program.replace('\'', "'\\''")));
    Some(
        trusted
            .or_else(ssh)
            .unwrap_or_else(|| SSH_COMMAND.to_owned()),
    )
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
    use crate::projects::test_git::{isolated_env, repo, sh_git};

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
    fn scopes_parse_strictly() {
        let ok = parse_scopes(b"global\0op ssh\0local\0x\nglobal\tevil\0").unwrap();
        assert_eq!(ok[1], ("local".into(), "x\nglobal\tevil".into()));
        assert_eq!(ok.len(), 2);
        assert_eq!(parse_scopes(b"").map(|v| v.len()), None, "sans NUL final");
        for bad in [
            &b"global\0x"[..],
            b"global\0",
            b"autre\0x\0",
            b"global\tx\n\0",
        ] {
            assert!(parse_scopes(bad).is_none(), "{bad:?}");
        }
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
        // Toujours posée : un sous-module n'a jamais le dernier mot.
        assert_eq!(
            ssh_command(&pairs(&[("global", "op ssh")]), none).as_deref(),
            Some("op ssh")
        );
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
        assert_eq!(ssh_command(&[], plink).as_deref(), Some("'/bin/plink'"));
        // `GIT_SSH_COMMAND` de l'environnement passe avant toute configuration.
        let env = |v: &str| (v == "GIT_SSH_COMMAND").then(|| "ssh -i k".to_owned());
        assert_eq!(ssh_command(&pairs(&[("local", "evil")]), env), None);
    }

    /// `GitCmd` en `Net` : `ls-remote` sur un hôte qui n'existe pas, dans `cwd`.
    async fn ls_remote(cwd: &Path) -> Result<Output, v1::Error> {
        let args = ["ls-remote", "ssh://faux.invalid/x"];
        GitCmd::new(cwd, Queue::Interactive, Kind::Net, &args)
            .run(None, |_| {})
            .await
    }

    /// Une valeur locale qui imite une ligne de portée globale (`\nglobal\t…`) n'est jamais prise pour elle.
    #[tokio::test]
    async fn forged_scope_never_runs() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let marker = dir.path().join("lance");
        let forged = format!("x\nglobal\ttouch '{}'; false", marker.display());
        sh_git(&repo, &["config", "core.sshCommand", &forged]);
        let _ = ls_remote(&repo).await;
        assert!(!marker.exists(), "portée forgée prise pour globale");
    }

    /// Sous-module à `core.sshCommand` local, le parent n'en a pas : rien de local ne tourne, que
    /// l'utilisateur ait une valeur globale ou `GIT_SSH`.
    #[tokio::test]
    async fn submodule_local_ssh_never_runs() {
        for global in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let source = repo(dir.path());
            let mut env = isolated_env(dir.path());
            if global {
                let config = dir.path().join("gitconfig");
                let mut text = std::fs::read_to_string(&config).unwrap();
                text.push_str("[core]\n\tsshCommand = false\n");
                std::fs::write(&config, text).unwrap();
            } else {
                env.push(("GIT_SSH".into(), "/usr/bin/false".into()));
            }
            set_env(env);
            let outer = dir.path().join("outer");
            std::fs::create_dir(&outer).unwrap();
            sh_git(&outer, &["init", "-q", "-b", "main"]);
            let src = source.to_string_lossy().into_owned();
            let add = ["-c", "protocol.file.allow=always", "submodule", "add", "-q"];
            sh_git(&outer, &[&add[..], &[src.as_str(), "sub"]].concat());
            sh_git(&outer, &["remote", "add", "origin", &src]);
            sh_git(&outer, &["config", "fetch.recurseSubmodules", "yes"]);
            let sub = outer.join("sub");
            let marker = dir.path().join("lance");
            let command = format!("touch '{}'; false", marker.display());
            sh_git(&sub, &["config", "core.sshCommand", &command]);
            sh_git(
                &sub,
                &["config", "remote.origin.url", "ssh://faux.invalid/x"],
            );
            let fetch = GitCmd::new(&outer, Queue::Interactive, Kind::Net, &["fetch", "origin"]);
            let _ = fetch.run(None, |_| {}).await;
            assert!(
                !marker.exists(),
                "sshCommand du sous-module lancé (global : {global})"
            );
        }
    }

    /// Relevé de `core.sshCommand` impossible (configuration illisible) : l'opération est refusée.
    #[tokio::test]
    async fn ssh_probe_failure_refuses() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let config = repo.join(".git").join("config");
        let mut text = std::fs::read_to_string(&config).unwrap();
        text.push_str("[core\n");
        std::fs::write(&config, text).unwrap();
        let e = ls_remote(&repo).await.unwrap_err();
        assert!(e.message.contains("core.sshCommand"), "{}", e.message);
    }

    /// Tout genre de git (une récupération paresseuse d'un clone partiel) : `ext::` refusé, même permis
    /// par la configuration locale.
    #[tokio::test]
    async fn every_kind_limits_protocols() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let marker = dir.path().join("lance");
        sh_git(&repo, &["config", "protocol.ext.allow", "always"]);
        let url = format!("ext::touch {}", marker.display());
        sh_git(&repo, &["remote", "add", "loin", &url]);
        for kind in [Kind::Read(GIT_TIMEOUT), Kind::Write, Kind::Long, Kind::Net] {
            let cmd = GitCmd::new(&repo, Queue::Interactive, kind, &["ls-remote", "loin"]);
            let e = cmd.run(None, |_| {}).await.unwrap_err();
            assert_eq!(e.code, "protocol_blocked", "{kind:?} : {}", e.message);
            assert!(!marker.exists(), "{kind:?} : ext:: lancé");
        }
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

    /// `stream` : le premier enregistrement arrive pendant que git vit encore ; lâché, git est tué et
    /// ramassé ; lu jusqu'au bout, chaque commit vient une fois, puis `None`.
    #[cfg(unix)]
    #[tokio::test]
    async fn stream_yields_before_exit() {
        use crate::projects::test_git::{fast_import, linear_commits};
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        fast_import(&repo, &linear_commits("long", 3000, None, 0));
        let log = || {
            let args = ["log", "-z", "--format=%H", "refs/heads/long"];
            GitCmd::new(&repo, Queue::Background, Kind::Read(GIT_TIMEOUT), &args)
        };
        let mut s = log().stream().await.unwrap();
        let first = s.next_record(0).await.unwrap().unwrap();
        assert_eq!(first.len(), 40, "{first:?}");
        let pid = s.pid().expect("git vivant après le premier enregistrement") as i32;
        // SAFETY: `kill(2)` sans signal ne fait que tester l'existence du processus.
        let alive = || unsafe { libc::kill(pid, 0) } == 0;
        assert!(alive());
        drop(s);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while alive() {
            assert!(
                std::time::Instant::now() < deadline,
                "git vit après le flux lâché"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let mut s = log().stream().await.unwrap();
        let mut n = 0;
        while let Some(r) = s.next_record(0).await {
            assert_eq!(r.unwrap().len(), 40);
            n += 1;
        }
        assert_eq!(n, 3000);
        assert!(s.next_record(0).await.is_none());
        // Échec de git : une erreur masquée, une seule fois.
        let bad = ["log", "-z", "refs/heads/absente"];
        let cmd = GitCmd::new(&repo, Queue::Background, Kind::Read(GIT_TIMEOUT), &bad);
        let mut s = cmd.stream().await.unwrap();
        let e = s.next_record(0).await.unwrap().unwrap_err();
        assert_eq!(e.code, "git_failed", "{}", e.message);
        assert!(s.next_record(0).await.is_none());
    }

    /// `next_record_capped` : un champ de 1 Mio n'en garde que `keep` octets, le reste est lu et jeté ;
    /// l'enregistrement suivant reste à sa place.
    #[cfg(unix)]
    #[tokio::test]
    async fn capped_record_discards_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let message = dir.path().join("message");
        std::fs::write(&message, "s".repeat(1 << 20)).unwrap();
        let file = message.to_str().unwrap();
        sh_git(&repo, &["commit", "-q", "--allow-empty", "-F", file]);
        let args = ["log", "-1", "-z", "--format=%s%x00%H"];
        let cmd = GitCmd::new(&repo, Queue::Background, Kind::Read(GIT_TIMEOUT), &args);
        let mut s = cmd.stream().await.unwrap();
        let subject = s.next_record_capped(0, 10).await.unwrap().unwrap();
        assert_eq!(subject, b"ssssssssss");
        let sha = s.next_record_capped(0, 100).await.unwrap().unwrap();
        assert_eq!(sha.len(), 40, "{:?}", String::from_utf8_lossy(&sha));
        assert!(s.next_record_capped(0, 100).await.is_none());
    }

    /// Deux flux du graphe vivants (file `Background`) : une autre lecture d'arrière-plan passe tout de
    /// suite, les flux ont leurs propres créneaux.
    #[cfg(unix)]
    #[tokio::test]
    async fn streams_leave_background_slots() {
        use crate::projects::test_git::{fast_import, linear_commits};
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        fast_import(&repo, &linear_commits("long", 3000, None, 0));
        let log = || {
            let args = ["log", "-z", "--format=%H", "refs/heads/long"];
            let mut cmd = GitCmd::new(&repo, Queue::Background, Kind::Read(GIT_TIMEOUT), &args);
            cmd.graph_slot = true;
            cmd
        };
        let mut a = log().stream().await.unwrap();
        let mut b = log().stream().await.unwrap();
        assert!(a.next_record(0).await.is_some() && b.next_record(0).await.is_some());
        let admitted = tokio::time::timeout(
            Duration::from_secs(5),
            super::super::admission().admit(Queue::Background, false),
        )
        .await;
        assert!(
            admitted.is_ok(),
            "lecture d'arrière-plan bloquée par les flux"
        );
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
