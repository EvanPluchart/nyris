//! Appels à git (tâche 2) : tout passe par `git()` (CLI, jamais libgit2 ni `gix`).
//!
//! Valeurs et règles d'Orca (MIT), code écrit pour Nyris : checkout principal d'un sous-module ou d'un
//! `--separate-git-dir` rendu à sa racine (`worktree-list-reader.ts:159-190`).

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use nyris_protocol::v1;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStderr, ChildStdout, Command};
use tokio::sync::OwnedMutexGuard;

use super::{err, path_key};
use crate::scm::admission::Permit;

/// Délai de tout appel git.
pub(crate) const GIT_TIMEOUT: Duration = Duration::from_secs(15);

/// Laissé à un git long abandonné sans `write_lock` pour retirer ses verrous et ses fichiers temporaires,
/// avant `SIGKILL`.
#[cfg(unix)]
const TERM_GRACE: Duration = Duration::from_secs(2);
/// Attente de la fin des sorties d'un git long déjà fini : un crochet laissé en arrière-plan les garde
/// ouvertes.
const PIPE_GRACE: Duration = Duration::from_secs(1);

/// `Read` n'écrit rien (`GIT_OPTIONAL_LOCKS=0`) ; `Write` prend d'abord `write_lock`. `Long` : écriture
/// sans délai ; sa sortie n'est là que pour un message (voir `PIPE_GRACE`). `Net` : réseau, sans délai et
/// jamais tué (`run_net`), seulement par `GitCmd` (`git` le refuse), sans `write_lock` : git verrouille
/// lui-même chaque référence, et un distant muet ne bloque pas le checkout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    Read,
    Write,
    Long,
    Net,
}

/// `git <args> [-- <operands>]` dans `cwd` ; stdout si git réussit. `operands` : chemins ou URL
/// venus de l'utilisateur, jamais lus comme options. Annuler = lâcher le futur (git est tué ; en
/// `Long`, avec ses crochets, et `write_lock` n'est rendu qu'à sa mort ; en `Net`, il finit seul).
pub(crate) async fn git(
    cwd: &Path,
    args: &[&str],
    operands: &[&OsStr],
    mode: Mode,
) -> Result<String, v1::Error> {
    git_with(cwd, args, operands, mode, &[]).await
}

/// Lecture de J3 : aucun transport, aucune récupération à la demande d'un clone partiel (elle lancerait
/// l'`uploadpack` local), sur toute version de git. Jamais dans `command` : une lecture de J5 approuvée
/// (`GitCmd`) peut récupérer les objets d'un clone partiel.
fn offline(cmd: &mut Command, mode: Mode) {
    if mode == Mode::Read {
        cmd.env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "");
    }
}

/// Arguments d'un `status` ou d'une commande de la famille diff : `--ignore-submodules=all` en plus pour un
/// emplacement non approuvé (`env` non vide). Un `ignore = none` de `.gitmodules` (suivi) ou de
/// `submodule.<n>.ignore` passe devant `diff.ignoreSubmodules=all`, pas devant l'option : sans elle, `status`
/// lancerait la configuration du sous-module, jamais relevée.
pub(crate) fn status_args<'a>(base: &[&'a str], env: &[(String, String)]) -> Vec<&'a str> {
    let mut args = base.to_vec();
    if !env.is_empty() {
        args.push("--ignore-submodules=all");
    }
    args
}

/// `git`, `env` en plus (`Neutral::env` d'un emplacement non approuvé).
pub(crate) async fn git_with(
    cwd: &Path,
    args: &[&str],
    operands: &[&OsStr],
    mode: Mode,
    env: &[(String, String)],
) -> Result<String, v1::Error> {
    let lock = match mode {
        Mode::Write | Mode::Long => Some(write_lock(cwd).await),
        Mode::Read | Mode::Net => None,
    };
    git_locked(lock, cwd, args, operands, mode, env).await
}

/// `git_with`, sous le `write_lock` de `cwd` déjà pris : l'attente du verrou s'annule alors à part.
pub(crate) async fn git_locked(
    lock: Option<OwnedMutexGuard<()>>,
    cwd: &Path,
    args: &[&str],
    operands: &[&OsStr],
    mode: Mode,
    env: &[(String, String)],
) -> Result<String, v1::Error> {
    let mut cmd = command(cwd, args, operands, mode);
    offline(&mut cmd, mode);
    cmd.envs(env.iter().cloned());
    exec(lock, cwd, cmd, mode, |_| {}).await
}

/// Lance `cmd`, git préparé par `command` pour `cwd` et `mode` ; stdout si git réussit. `on_line` : chaque
/// ligne de stderr d'un git long (`Long`).
async fn exec(
    lock: Option<OwnedMutexGuard<()>>,
    cwd: &Path,
    cmd: Command,
    mode: Mode,
    on_line: impl FnMut(&str),
) -> Result<String, v1::Error> {
    // Un `current_dir` absent ferait `NotFound` au lancement, pris à tort pour git absent.
    if !cwd.is_dir() {
        return Err(err(
            "not_found",
            format!("{} is not a directory", cwd.display()),
        ));
    }
    let out = match mode {
        Mode::Long => run_lines(cmd, &mut { lock }, None, on_line).await?,
        // Tout git réseau passe par `GitCmd` (`Kind::Net`), seul à le neutraliser : `--upload-pack`, aides
        // d'identifiants et mandataire locaux, `no_net`.
        Mode::Net => {
            let message = "network git goes through GitCmd";
            return Err(err("invalid_argument", message));
        }
        // `lock` tenu jusqu'à la fin.
        Mode::Read | Mode::Write => run(cmd, GIT_TIMEOUT, None).await?,
    };
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(err(failure_code(&stderr), stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `git <args>` dans l'arbre de l'utilisateur `cwd`, jamais coupé : lâcher le futur, ou arrêter le démon,
/// laisse git finir seul. Donc sans `write_lock`, et sans sorties (plus personne ne les lirait).
pub(crate) async fn detached(
    cwd: &Path,
    args: &[&str],
    env: &[(String, String)],
) -> Result<(), v1::Error> {
    let mut cmd = command(cwd, args, &[], Mode::Write);
    cmd.envs(env.iter().cloned());
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    cmd.process_group(0);
    match cmd.status().await {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(err("git_failed", format!("git {args:?}: {status}"))),
        Err(e) => Err(err("git_failed", format!("cannot run git: {e}"))),
    }
}

/// Variables qui désignent un dépôt ailleurs que `cwd` (héritées d'un crochet git, par exemple) :
/// toujours retirées, sinon git lirait et écrirait dans un autre dépôt.
const LOCATION_VARS: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
    // Pas un lieu, mais héritées elles feraient échouer `check-ignore` (128) ou changeraient le sens d'un chemin.
    "GIT_LITERAL_PATHSPECS",
    "GIT_GLOB_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_ICASE_PATHSPECS",
];

/// `git <args> [-- <operands>]` dans `cwd`, environnement de J3 (sous test : celui de `set_env`).
pub(crate) fn command(
    cwd: &Path,
    args: &[impl AsRef<OsStr>],
    operands: &[&OsStr],
    mode: Mode,
) -> Command {
    let mut cmd = Command::new("git");
    // Ni l'identité d'un terminal Nyris ni aucune `NYRIS_*` du démon : un crochet git qui lancerait un
    // agent parlerait au nom de ce terminal (J6a).
    crate::agents::token::scrub_nyris_env_tokio(&mut cmd);
    // Messages anglais pour `failure_code`, sans toucher la locale des crochets : `LANGUAGE` passe
    // avant `LC_ALL` dès que la locale n'est pas `C` (et en `C`, git parle déjà anglais).
    cmd.current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LANGUAGE", "C")
        .env("LC_MESSAGES", "C");
    if mode == Mode::Read {
        cmd.env("GIT_OPTIONAL_LOCKS", "0");
    }
    // Tout mode : une récupération à la demande d'un clone partiel suivrait l'URL du dépôt (`ext::`). Un
    // appelant plus strict pose la sienne ensuite.
    cmd.env("GIT_ALLOW_PROTOCOL", TRANSPORTS);
    #[cfg(test)]
    {
        for var in super::test_git::IDENTITY_VARS {
            cmd.env_remove(var);
        }
        TEST_ENV.with(|e| cmd.envs(e.borrow().iter().cloned()));
    }
    // Après l'environnement de test : il ne peut pas les remettre.
    for var in LOCATION_VARS {
        cmd.env_remove(var);
    }
    cmd.args(args);
    if !operands.is_empty() {
        cmd.arg("--").args(operands);
    }
    cmd
}

/// `git <args>` en lecture dans `cwd`, `input` sur son entrée (`--stdin`) ; sa sortie brute, quel que soit
/// son code (`check-ignore` sort en 1 quand rien n'est ignoré). Au plus `GIT_TIMEOUT`.
pub(crate) async fn git_stdin(
    cwd: &Path,
    args: &[&str],
    input: Vec<u8>,
) -> Result<Output, v1::Error> {
    if !cwd.is_dir() {
        return Err(err(
            "not_found",
            format!("{} is not a directory", cwd.display()),
        ));
    }
    let mut cmd = command(cwd, args, &[], Mode::Read);
    offline(&mut cmd, Mode::Read);
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(launch_error)?;
    let mut stdin = child.stdin.take().expect("stdin en tube");
    let mut stdout = child.stdout.take().expect("stdout en tube");
    let mut stderr = child.stderr.take().expect("stderr en tube");
    let ran = tokio::time::timeout(GIT_TIMEOUT, async {
        // Écrite pendant la lecture des sorties : une longue liste ne bloque pas sur un tube plein.
        let feed = async move {
            stdin.write_all(&input).await?;
            stdin.shutdown().await
        };
        let (mut out, mut errs) = (Vec::new(), Vec::new());
        let ((), status, ..) = tokio::try_join!(
            feed,
            child.wait(),
            stdout.read_to_end(&mut out),
            stderr.read_to_end(&mut errs),
        )?;
        Ok::<_, std::io::Error>(Output {
            status,
            stdout: out,
            stderr: errs,
        })
    })
    .await;
    match ran {
        Ok(out) => out.map_err(|e| err("git_failed", format!("git output: {e}"))),
        Err(_) => Err(err(
            "git_timeout",
            format!("git timed out after {GIT_TIMEOUT:?}"),
        )),
    }
}

pub(crate) fn launch_error(e: std::io::Error) -> v1::Error {
    match e.kind() {
        std::io::ErrorKind::NotFound => err("git_missing", format!("git not found: {e}")),
        _ => err("git_failed", format!("cannot run git: {e}")),
    }
}

/// Lance `cmd`, sorties en tube.
fn spawn(mut cmd: Command, stdin: Stdio) -> Result<(Child, ChildStdout, ChildStderr), v1::Error> {
    let mut child = cmd
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(launch_error)?;
    let stdout = child.stdout.take().expect("stdout en tube");
    let stderr = child.stderr.take().expect("stderr en tube");
    Ok((child, stdout, stderr))
}

/// Lance `cmd`, `input` sur son entrée s'il y en a une, et attend sa sortie au plus `limit` ; au-delà, il
/// est tué et ramassé.
pub(crate) async fn run(
    cmd: Command,
    limit: Duration,
    input: Option<Vec<u8>>,
) -> Result<Output, v1::Error> {
    Ok(run_capped(cmd, limit, input, usize::MAX, &mut |_| {})
        .await?
        .0)
}

/// Octets et `\n` d'une sortie, comptés en entier.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Tally {
    pub bytes: u64,
    pub lines: u64,
}

/// `run`, mais stdout gardé jusqu'à `max` octets, le reste lu (git ne bloque jamais sur un tube plein) et
/// seulement compté (`Tally`, tout stdout). `on_chunk` voit chaque morceau de stdout lu (lecture en flux).
pub(crate) async fn run_capped(
    cmd: Command,
    limit: Duration,
    input: Option<Vec<u8>>,
    max: usize,
    on_chunk: &mut (dyn FnMut(&[u8]) + Send),
) -> Result<(Output, Tally), v1::Error> {
    let stdin = match input {
        Some(_) => Stdio::piped(),
        None => Stdio::null(),
    };
    let (mut child, mut stdout, mut stderr) = spawn(cmd, stdin)?;
    let stdin = child.stdin.take();
    let waited = tokio::time::timeout(limit, async {
        // Écrite pendant la lecture des sorties : une longue entrée ne bloque pas sur un tube plein. Git qui ne
        // la lit pas jusqu'au bout n'est pas une erreur ici : son code de sortie le dira.
        let feed = async move {
            if let (Some(mut stdin), Some(input)) = (stdin, input) {
                let _ = stdin.write_all(&input).await;
                let _ = stdin.shutdown().await;
            }
            Ok(())
        };
        let (mut out, mut errs) = (Vec::new(), Vec::new());
        let ((), status, tally, _) = tokio::try_join!(
            feed,
            child.wait(),
            read_capped(&mut stdout, &mut out, max, on_chunk),
            stderr.read_to_end(&mut errs),
        )?;
        let out = Output {
            status,
            stdout: out,
            stderr: errs,
        };
        Ok::<_, std::io::Error>((out, tally))
    })
    .await;
    match waited {
        Ok(out) => out.map_err(|e| err("git_failed", format!("git output: {e}"))),
        Err(_) => {
            let _ = child.kill().await;
            Err(err("git_timeout", format!("git timed out after {limit:?}")))
        }
    }
}

/// Lit `r` jusqu'au bout : `max` octets au plus gardés dans `out`, tout compté et passé à `on_chunk`.
async fn read_capped(
    r: &mut (impl AsyncRead + Unpin),
    out: &mut Vec<u8>,
    max: usize,
    on_chunk: &mut (dyn FnMut(&[u8]) + Send),
) -> std::io::Result<Tally> {
    let mut buf = vec![0; 64 << 10];
    let mut tally = Tally::default();
    loop {
        let n = r.read(&mut buf).await?;
        if n == 0 {
            return Ok(tally);
        }
        let chunk = &buf[..n];
        on_chunk(chunk);
        tally.bytes += n as u64;
        tally.lines += chunk.iter().filter(|&&b| b == b'\n').count() as u64;
        let room = max.saturating_sub(out.len()).min(n);
        out.extend_from_slice(&chunk[..room]);
    }
}

/// Git en mode long, dans son propre groupe de processus sous Unix (crochets et filtres compris), dans son
/// job sous Windows. Lâché avant sa fin : `SIGKILL` s'il tient `lock`. `worktree add`, prévenu, effacerait son
/// inscription puis son dossier ; coupé entre les deux, il laisserait un dossier plein que git ne connaît plus.
/// Tué net, il laisse un worktree inscrit, que `worktree remove` retire. Sans `lock` : `SIGTERM`, puis
/// `SIGKILL` après `TERM_GRACE`. Sous Windows, le job fermé tue git et tout ce qu'il a lancé
/// (`git-remote-https`, `index-pack`, `ssh`).
struct Running {
    child: Option<Child>,
    /// Rendu une fois git mort : qui nettoie après lui (`Mode::Write`) l'attend.
    lock: Option<OwnedMutexGuard<()>>,
    #[cfg(windows)]
    job: Option<std::os::windows::io::OwnedHandle>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            // Fini seul : ce qu'il laisse en arrière-plan vit, comme sous Unix.
            #[cfg(windows)]
            if let Some(job) = &self.job {
                job::limit(job, 0);
            }
            return;
        };
        #[cfg(windows)]
        drop(self.job.take());
        let lock = self.lock.take();
        #[cfg(unix)]
        let group = child.id().and_then(|pid| i32::try_from(pid).ok());
        #[cfg(unix)]
        let grace = match lock {
            Some(_) => {
                signal(group, libc::SIGKILL);
                Duration::ZERO
            }
            None => {
                signal(group, libc::SIGTERM);
                TERM_GRACE
            }
        };
        // Sans runtime (démon qui s'arrête) : `kill_on_drop`.
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        runtime.spawn(async move {
            #[cfg(unix)]
            {
                let deadline = tokio::time::Instant::now() + grace;
                while !group.is_none_or(exited) && tokio::time::Instant::now() < deadline {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                // Git, ou un crochet qui lui survit. Avant `wait` : git pas encore ramassé, le numéro de son
                // groupe n'a pas pu être réattribué.
                signal(group, libc::SIGKILL);
                let _ = child.wait().await;
            }
            #[cfg(not(unix))]
            let _ = child.kill().await;
            drop(lock);
        });
    }
}

#[cfg(unix)]
fn signal(group: Option<i32>, signal: i32) {
    if let Some(group) = group {
        // SAFETY: `kill(2)` n'a pas de précondition mémoire ; le groupe est celui créé pour cet enfant.
        unsafe { libc::kill(-group, signal) };
    }
}

/// Job Windows anonyme qui tue ses processus à la fermeture de sa dernière poignée, la nôtre.
#[cfg(windows)]
mod job {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
    use std::ptr;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    /// Job neuf `KILL_ON_JOB_CLOSE` où est mis `process` ; `None` s'il n'a pu l'être (git est alors tué
    /// seul, comme avant).
    pub(super) fn contain(process: RawHandle) -> Option<OwnedHandle> {
        // SAFETY: attributs et nom nuls : job anonyme, poignée non héritable.
        let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if job.is_null() {
            return None;
        }
        // SAFETY: poignée neuve, à nous seuls.
        let job = unsafe { OwnedHandle::from_raw_handle(job) };
        // SAFETY: `job` est ouvert, `process` est la poignée de l'enfant vivant que tient `Child`.
        let assigned = limit(&job, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)
            && unsafe {
                AssignProcessToJobObject(job.as_raw_handle() as HANDLE, process as HANDLE)
            } != 0;
        assigned.then_some(job)
    }

    /// Pose les limites `flags` du job ; `0` le relâche (le fermer ne tue plus rien).
    pub(super) fn limit(job: &OwnedHandle, flags: u32) -> bool {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = flags;
        // SAFETY: `info` est la structure de cette classe, de la taille passée ; `job` est ouvert.
        unsafe {
            SetInformationJobObject(
                job.as_raw_handle() as HANDLE,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of_val(&info) as u32,
            ) != 0
        }
    }
}

/// L'enfant `pid` est mort ; il reste à ramasser (`WNOWAIT`).
#[cfg(unix)]
fn exited(pid: i32) -> bool {
    // SAFETY: `siginfo_t` est une structure C dont tous les octets nuls sont valides, et `waitid` n'écrit
    // qu'elle.
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        let flags = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
        libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, flags) != 0 || info.si_signo != 0
    }
}

/// `run` sans délai, `lock` tenu jusqu'à la mort de git (voir `Running`) ; `input` sur son entrée s'il y en
/// a une (le message d'un commit, `-F -`).
pub(crate) async fn run_lines(
    #[cfg_attr(not(unix), allow(unused_mut))] mut cmd: Command,
    lock: &mut Option<OwnedMutexGuard<()>>,
    input: Option<Vec<u8>>,
    on_line: impl FnMut(&str),
) -> Result<Output, v1::Error> {
    #[cfg(unix)]
    cmd.process_group(0);
    let piped = match input {
        Some(_) => Stdio::piped(),
        None => Stdio::null(),
    };
    let (mut child, mut stdout, mut stderr) = spawn(cmd, piped)?;
    let stdin = child.stdin.take();
    // Écrite pendant la lecture des sorties (un long message ne bloque pas sur un tube plein), puis fermée.
    let feed = async move {
        if let (Some(mut stdin), Some(input)) = (stdin, input) {
            let _ = stdin.write_all(&input).await;
            let _ = stdin.shutdown().await;
        }
    };
    // ponytail: mis dans le job juste après son lancement, pas suspendu : un enfant lancé par git dans ce
    // court instant y échapperait. Lancer suspendu (`CREATE_SUSPENDED` + `ResumeThread`) si ça se voit.
    #[cfg(windows)]
    let job = child.raw_handle().and_then(job::contain);
    let mut running = Running {
        child: Some(child),
        lock: lock.take(),
        #[cfg(windows)]
        job,
    };
    let (mut out, mut errs) = (Vec::new(), Vec::new());
    let (over, ended) = tokio::sync::oneshot::channel::<()>();
    let child = running.child.as_mut().expect("git lancé");
    let (status, ()) = tokio::join!(
        async {
            let status = child.wait().await;
            drop(over);
            status
        },
        async {
            tokio::select! {
                _ = async { tokio::join!(feed, stdout.read_to_end(&mut out), read_lines(&mut stderr, &mut errs, on_line)) } => {}
                () = async {
                    let _ = ended.await;
                    tokio::time::sleep(PIPE_GRACE).await;
                } => {}
            }
        }
    );
    let status = status.map_err(|e| err("git_failed", format!("git: {e}")))?;
    running.child = None;
    // Git sorti : le verrou revient à l'appelant (lâché, ce futur l'aurait gardé jusqu'à la mort de git).
    *lock = running.lock.take();
    Ok(Output {
        status,
        stdout: out,
        stderr: errs,
    })
}

/// Relecture du fichier de sortie d'un git réseau qui vit encore.
const NET_POLL: Duration = Duration::from_millis(100);
/// Taille du fichier de sortie d'un git réseau au-delà de laquelle il est vidé.
// ponytail: 8 Mio (la moitié d'une trame) ; plus long, le début du journal est perdu, seule sa fin sert à
// un message. Borner par un fichier tournant si une tâche a besoin de tout.
const NET_LOG_MAX: u64 = 8 * 1024 * 1024;
/// Marque ajoutée à la sortie d'un git réseau dont le fichier a été vidé.
const NET_TRUNCATED: &str = "nyris: network output truncated";

/// Dossier des sorties des git réseau, posé au démarrage du démon (`init_net_dir`).
static NET_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Pose `<données>/git/net` et efface les sorties qu'un démon précédent y a laissées : leur git a fini, ou
/// écrit dans un fichier qu'il garde ouvert (sous Windows, l'effacement échoue alors, et attend le suivant).
pub(crate) fn init_net_dir(data_dir: &Path) {
    let dir = data_dir.join("git").join("net");
    clear_net_logs(&dir);
    *NET_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir);
}

/// Sorties laissées dans `dir` par un démon précédent (`<pid>-<uuid>.log`) : effacées si leur git est mort ;
/// sinon vidées par une poignée d'écriture, jamais effacées (un git qui y écrit encore garde un fichier
/// visible ; effacé, il remplirait sans fin un fichier invisible).
// ponytail: un git encore vivant est borné une fois par démarrage, son fichier vide part au démarrage
// suivant ; sous Windows, toujours vidé (pas de sonde du PID).
fn clear_net_logs(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if log_owner_dead(&path) && std::fs::remove_file(&path).is_ok() {
            continue;
        }
        let emptied = std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_len(0));
        if let Err(e) = emptied {
            tracing::warn!(path = %path.display(), error = %e, "sortie git réseau d'avant non vidée");
        }
    }
}

/// Le git de la sortie `path` (`<pid>-<uuid>.log`) est mort : `kill(pid, 0)` rend `ESRCH`. Un PID réutilisé
/// depuis garde seulement le fichier vidé.
fn log_owner_dead(path: &Path) -> bool {
    let pid = path
        .file_name()
        .and_then(|n| n.to_str()?.split_once('-')?.0.parse::<i32>().ok());
    #[cfg(unix)]
    let dead = |pid: i32| {
        // SAFETY: `kill(2)` avec le signal 0 n'envoie rien et n'a pas de précondition mémoire.
        pid > 0
            && unsafe { libc::kill(pid, 0) } != 0
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    };
    #[cfg(not(unix))]
    let dead = |_: i32| false;
    pid.is_some_and(dead)
}

/// Dossier de crochets vide de Nyris (`<données>/git/nyris-no-hooks`, jamais créé : absent, git n'y trouve
/// aucun crochet, et aucun dépôt n'écrit dans les données du démon). `core.hooksPath` d'un git qui ne doit
/// lancer aucun crochet.
pub(crate) fn no_hooks_dir() -> PathBuf {
    net_dir().with_file_name("nyris-no-hooks")
}

/// Dossier des quarantaines d'objets de l'aperçu de fusion (`<données>/git/quarantine`).
pub(crate) fn quarantine_dir() -> PathBuf {
    net_dir().with_file_name("quarantine")
}

fn net_dir() -> PathBuf {
    let dir = NET_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // Hors du démon (tests) : le dossier temporaire.
    dir.unwrap_or_else(|| std::env::temp_dir().join("nyris-git-net"))
}

/// Git réseau (fetch, pull, push), **jamais tué** : ni `SIGTERM`, ni `SIGKILL`, ni `TerminateProcess`, ni
/// job `KILL_ON_JOB_CLOSE`. Coupé au milieu d'un push, il laisserait un distant à moitié écrit. Groupe de
/// processus à part sous Unix (le `Ctrl+C` d'un terminal ne l'atteint pas), entrée nulle, stdout et stderr
/// dans un même fichier `<données>/git/net/<pid>-<uuid>.log` (0600), relu toutes les `NET_POLL` pour `on_line` :
/// aucun tube, donc ni `SIGPIPE` quand plus personne ne lit, ni quand le démon s'arrête. Rendu : stdout vide,
/// les deux sorties mêlées dans `stderr` (`KEEP_STDERR` derniers octets).
///
/// Lâché avant sa fin : une tâche détachée (hors de `Operations.launches`) attend sa vraie fin, puis rend
/// `lock` et `permit` et efface le fichier. Démon arrêté avant : git finit seul, le fichier part au démarrage
/// suivant.
pub(crate) async fn run_net(
    #[cfg_attr(not(unix), allow(unused_mut))] mut cmd: Command,
    lock: Option<OwnedMutexGuard<()>>,
    permit: Permit,
    mut on_line: impl FnMut(&str),
) -> Result<Output, v1::Error> {
    let dir = net_dir();
    let path = dir.join(format!("{}.log", uuid::Uuid::now_v7()));
    let io = |e: std::io::Error| err("git_failed", format!("git output file: {e}"));
    std::fs::create_dir_all(&dir).map_err(io)?;
    let opened = open_log(&path).and_then(|(out, log)| {
        // Une seule description de fichier pour les deux sorties : une même position, rien d'écrasé.
        Ok((out.try_clone()?, out, log, std::fs::File::open(&path)?))
    });
    let (stdout, out, log, mut reader) = match opened {
        Ok(opened) => opened,
        Err(e) => {
            let _ = std::fs::remove_file(&path);
            return Err(io(e));
        }
    };
    cmd.stdin(Stdio::null())
        .stdout(stdout)
        .stderr(out)
        .kill_on_drop(false);
    #[cfg(unix)]
    cmd.process_group(0);
    let spawned = cmd.spawn();
    // Les poignées du fichier que garde `cmd` : seul git écrit.
    drop(cmd);
    let child = match spawned {
        Ok(child) => child,
        Err(e) => {
            let _ = std::fs::remove_file(&path);
            return Err(launch_error(e));
        }
    };
    // `<pid>-<uuid>.log` : le démarrage suivant efface la sortie d'un git mort (`clear_net_logs`). Les poignées
    // ouvertes suivent le fichier renommé.
    let path = match child.id() {
        Some(pid) => {
            let named = path.with_file_name(format!(
                "{pid}-{}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ));
            if std::fs::rename(&path, &named).is_ok() {
                named
            } else {
                path
            }
        }
        None => path,
    };
    let mut net = Net {
        child: Some(child),
        lock,
        permit: Some(permit),
        log: Some(log),
        path,
    };
    let (mut all, mut start, mut truncated) = (Vec::new(), 0, false);
    let status = loop {
        let child = net.child.as_mut().expect("git lancé");
        let ended = tokio::select! {
            status = child.wait() => Some(status),
            () = tokio::time::sleep(NET_POLL) => None,
        };
        // Lu après la fin : rien d'écrit par git n'est perdu.
        drain(&mut reader, &mut all, &mut start, &mut on_line);
        if net.log.as_ref().is_some_and(bound_log) {
            truncated = true;
            let _ = std::io::Seek::rewind(&mut reader);
        }
        if let Some(status) = ended {
            break status;
        }
    };
    net.child = None;
    last_line(&all, start, &mut on_line);
    if truncated {
        all.extend_from_slice(format!("\n{NET_TRUNCATED}\n").as_bytes());
        on_line(NET_TRUNCATED);
    }
    let status = status.map_err(|e| err("git_failed", format!("git: {e}")))?;
    Ok(Output {
        status,
        stdout: Vec::new(),
        stderr: all,
    })
}

/// Ce que git a ajouté à `reader`, donné à `on_line` ligne à ligne (voir `split_lines`).
fn drain(
    reader: &mut std::fs::File,
    all: &mut Vec<u8>,
    start: &mut usize,
    on_line: &mut impl FnMut(&str),
) {
    use std::io::Read;
    // Par morceaux, chacun coupé en lignes puis rogné : la mémoire reste bornée quoi que git écrive.
    loop {
        let read = (&mut *reader).take(64 * 1024).read_to_end(all);
        split_lines(all, start, on_line);
        if !matches!(read, Ok(n) if n > 0) {
            break;
        }
    }
}

/// Crée `path` (0600) : la poignée de git, en ajout, et celle qui le vide (`bound_log`).
fn open_log(path: &Path) -> std::io::Result<(std::fs::File, std::fs::File)> {
    let mut options = std::fs::OpenOptions::new();
    // En ajout : vidé par `bound_log`, le fichier repart de zéro au lieu d'un trou.
    options.append(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let out = options.open(path)?;
    // À part, sans ajout : une poignée en ajout ne peut pas raccourcir le fichier sous Windows.
    let log = std::fs::OpenOptions::new().write(true).open(path)?;
    Ok((out, log))
}

/// Vide `log` s'il dépasse `NET_LOG_MAX` ; git, en ajout (`O_APPEND`), y écrit alors depuis le début. Vrai
/// s'il l'a été.
fn bound_log(log: &std::fs::File) -> bool {
    if !log.metadata().is_ok_and(|m| m.len() > NET_LOG_MAX) {
        return false;
    }
    match log.set_len(0) {
        Ok(()) => {
            tracing::warn!("sortie d'un git réseau au-delà de {NET_LOG_MAX} octets : vidée");
            true
        }
        Err(e) => {
            tracing::error!(error = %e, "sortie d'un git réseau trop grosse, impossible à vider");
            false
        }
    }
}

/// Git réseau en cours (`run_net`) ; lâché avant sa fin, il n'est jamais tué.
struct Net {
    child: Option<Child>,
    lock: Option<OwnedMutexGuard<()>>,
    permit: Option<Permit>,
    /// Le fichier de sortie, pour `bound_log`.
    log: Option<std::fs::File>,
    path: PathBuf,
}

impl Drop for Net {
    fn drop(&mut self) {
        let path = std::mem::take(&mut self.path);
        let Some(mut child) = self.child.take() else {
            let _ = std::fs::remove_file(&path);
            return;
        };
        let (lock, permit, log) = (self.lock.take(), self.permit.take(), self.log.take());
        // Sans runtime (démon qui s'arrête) : `kill_on_drop(false)`, git continue seul.
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        // `Child::wait`, jamais `spawn_blocking` : l'arrêt du runtime attendrait la fin de git.
        runtime.spawn(async move {
            // Personne ne lit plus : seul le fichier est borné.
            loop {
                tokio::select! {
                    _ = child.wait() => break,
                    () = tokio::time::sleep(NET_POLL) => {}
                }
                if let Some(log) = &log {
                    bound_log(log);
                }
            }
            drop(lock);
            drop(permit);
            let _ = std::fs::remove_file(&path);
        });
    }
}

/// Code d'erreur d'un échec de git, d'après son stderr.
pub(crate) fn failure_code(stderr: &str) -> &'static str {
    if stderr.contains("dubious ownership") {
        "dubious_ownership"
    } else if stderr.contains("not a git repository") {
        "not_a_git_repository"
    } else if stderr.contains("transport '") && stderr.contains("' not allowed") {
        // `GIT_ALLOW_PROTOCOL` : « fatal: transport 'ext' not allowed ».
        "protocol_blocked"
    } else {
        "git_failed"
    }
}

/// Transports permis à `git_progress` (`GIT_ALLOW_PROTOCOL`) ; la forme `hôte:chemin` est `ssh`, un chemin
/// local `file`. `ext::` et les autres assistants lancent une commande.
pub(crate) const TRANSPORTS: &str = "https:http:ssh:git:file";

/// `git` en `Mode::Long`, réservé à une URL donnée par l'utilisateur : `TRANSPORTS` seulement, quoi que
/// permette ou réécrive (`insteadOf`) la configuration de git. `on_line` reçoit chaque ligne de stderr,
/// coupée sur `\r` ou `\n` (`--progress`) ; un échec rend tout stderr, tel quel.
pub(crate) async fn git_progress(
    cwd: &Path,
    args: &[&str],
    operands: &[&OsStr],
    on_line: impl FnMut(&str),
) -> Result<String, v1::Error> {
    // Le verrou, rendu à la mort de git, dit à qui nettoie après un clonage annulé qu'il peut le faire.
    let lock = Some(write_lock(cwd).await);
    let mut cmd = command(cwd, args, operands, Mode::Long);
    // La défense contre `insteadOf` → `ext::` : à garder.
    cmd.env("GIT_ALLOW_PROTOCOL", TRANSPORTS);
    exec(lock, cwd, cmd, Mode::Long, on_line).await
}

/// Fin de stderr gardée pour le message d'échec : un distant bavard ne remplit pas la mémoire du démon.
const KEEP_STDERR: usize = 64 * 1024;

/// Lit `from` jusqu'à sa fin, en donnant chaque ligne non vide à `on_line` ; `all` en garde les
/// `KEEP_STDERR` derniers octets.
pub(crate) async fn read_lines(
    from: &mut (impl AsyncRead + Unpin),
    all: &mut Vec<u8>,
    mut on_line: impl FnMut(&str),
) {
    let mut start = 0;
    loop {
        all.reserve(4096);
        let more = matches!(from.read_buf(all).await, Ok(n) if n > 0);
        split_lines(all, &mut start, &mut on_line);
        if !more {
            break;
        }
    }
    last_line(all, start, &mut on_line);
}

/// Donne à `on_line` chaque ligne finie de `all` depuis `start` (coupée sur `\r` ou `\n`, vides sautées),
/// puis n'en garde que les `KEEP_STDERR` derniers octets.
fn split_lines(all: &mut Vec<u8>, start: &mut usize, on_line: &mut impl FnMut(&str)) {
    while let Some(len) = all[*start..]
        .iter()
        .position(|b| matches!(b, b'\r' | b'\n'))
    {
        if len > 0 {
            on_line(&String::from_utf8_lossy(&all[*start..*start + len]));
        }
        *start += len + 1;
    }
    if all.len() > KEEP_STDERR {
        let cut = all.len() - KEEP_STDERR;
        all.drain(..cut);
        *start = start.saturating_sub(cut);
    }
}

/// La dernière ligne, sans fin de ligne.
fn last_line(all: &[u8], start: usize, on_line: &mut impl FnMut(&str)) {
    if start < all.len() {
        on_line(&String::from_utf8_lossy(&all[start..]));
    }
}

/// Verrou d'écriture du checkout `path`, un par `path_key`.
fn lock_of(path: &Path) -> Arc<tokio::sync::Mutex<()>> {
    // ponytail: la table ne se vide jamais, une entrée par checkout écrit ; élaguer si ça compte.
    static LOCKS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(Mutex::default);
    let key = path_key(path);
    let mut locks = LOCKS.lock().unwrap_or_else(|e| e.into_inner());
    locks.entry(key).or_default().clone()
}

/// Sérialise les écritures git d'un même checkout. Non réentrant : `git(.., Mode::Write)` le prend
/// lui-même ; qui le tient n'appelle git sur le même chemin qu'en `Mode::Read` ou par `git_locked`, sinon
/// blocage.
pub(crate) async fn write_lock(checkout: &Path) -> OwnedMutexGuard<()> {
    lock_of(checkout).lock_owned().await
}

/// Verrou des références partagées par tous les worktrees d'un dépôt (branches, tags, `refs/stash`) : le
/// `write_lock` de son dossier git commun, résolu par git (jamais `<dépôt>/.git` deviné : `path_key` le
/// comparerait mal). Toujours pris en dernier : worktree, puis dépôt, puis dossier commun. Pris par tout
/// écrivain d'une référence partagée, sauf le commit sur la branche extraite ici : une branche extraite ne
/// l'est nulle part ailleurs, et le `.lock` de git arbitre avec un renommage annulé d'un autre worktree.
pub(crate) async fn common_lock(
    path: &Path,
    env: &[(String, String)],
) -> Result<OwnedMutexGuard<()>, v1::Error> {
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let dir = line(git_with(path, &args, &[], Mode::Read, env).await?)?;
    Ok(write_lock(&dir).await)
}

/// `git_with` en `Mode::Write` d'une écriture de branche : `write_lock(repo)`, puis `common_lock`.
pub(crate) async fn git_shared(
    repo: &Path,
    args: &[&str],
    operands: &[&OsStr],
    env: &[(String, String)],
) -> Result<String, v1::Error> {
    let lock = write_lock(repo).await;
    let _common = common_lock(repo, env).await?;
    git_locked(Some(lock), repo, args, operands, Mode::Write, env).await
}

/// Fiche de `git worktree list --porcelain -z`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct WorktreeEntry {
    pub path: PathBuf,
    pub head: String,
    /// `refs/heads/…`.
    pub branch: Option<String>,
    pub bare: bool,
    pub detached: bool,
    pub locked: bool,
    pub prunable: bool,
}

/// Attributs séparés par NUL, fiches par un NUL vide ; attribut inconnu ignoré. La première fiche
/// est le checkout principal.
pub(crate) fn parse_worktree_list(z: &[u8]) -> Vec<WorktreeEntry> {
    let mut list = Vec::new();
    let mut cur: Option<WorktreeEntry> = None;
    for field in z.split(|&b| b == 0) {
        let field = String::from_utf8_lossy(field);
        let (key, value) = field.split_once(' ').unwrap_or((&field, ""));
        if key.is_empty() || key == "worktree" {
            list.extend(cur.take());
        }
        if key == "worktree" {
            cur = Some(WorktreeEntry {
                path: value.into(),
                ..Default::default()
            });
        }
        let Some(e) = cur.as_mut() else { continue };
        match key {
            "HEAD" => e.head = value.into(),
            "branch" => e.branch = Some(value.into()),
            "bare" => e.bare = true,
            "detached" => e.detached = true,
            "locked" => e.locked = true,
            "prunable" => e.prunable = true,
            _ => {}
        }
    }
    list.extend(cur);
    list
}

/// Worktrees du dépôt de `checkout`, principal d'abord. Sous-module ou `--separate-git-dir` : git
/// liste le principal à son dossier git, rendu ici à sa racine (Orca `normalizeMainWorktreePath`,
/// `worktree-list-reader.ts:159-190`), seulement relu depuis le principal lui-même (un worktree lié
/// prendrait sa propre racine pour celle du principal).
pub(crate) async fn worktrees(checkout: &Path) -> Result<Vec<WorktreeEntry>, v1::Error> {
    let out = git(
        checkout,
        &["worktree", "list", "--porcelain", "-z"],
        &[],
        Mode::Read,
    )
    .await?;
    let mut list = parse_worktree_list(out.as_bytes());
    let Some(main) = list.first_mut().filter(|m| !m.bare) else {
        return Ok(list);
    };
    if path_key(&main.path) == path_key(checkout) {
        return Ok(list);
    }
    let args = [
        "rev-parse",
        "--path-format=absolute",
        "--git-dir",
        "--git-common-dir",
        "--show-toplevel",
    ];
    // Échec (dépôt nu…) : la liste telle quelle.
    let Ok(out) = git(checkout, &args, &[], Mode::Read).await else {
        return Ok(list);
    };
    let lines: Vec<&str> = out.lines().collect();
    if let [git_dir, common, top] = lines[..] {
        let common = path_key(Path::new(common));
        if path_key(&main.path) == common && path_key(Path::new(git_dir)) == common {
            main.path = top.into();
        }
    }
    Ok(list)
}

/// Racine du worktree qui contient `path`.
pub(crate) async fn toplevel(path: &Path) -> Result<PathBuf, v1::Error> {
    line(git(path, &["rev-parse", "--show-toplevel"], &[], Mode::Read).await?)
}

/// Dossier git commun (`.git` du checkout principal), absolu.
pub(crate) async fn common_dir(path: &Path) -> Result<PathBuf, v1::Error> {
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    line(git(path, &args, &[], Mode::Read).await?)
}

/// Chemin d'une sortie d'une ligne : seul le saut de ligne final est retiré (un chemin peut finir
/// par une espace).
pub(crate) fn line(out: String) -> Result<PathBuf, v1::Error> {
    let path = out.strip_suffix('\n').unwrap_or(&out);
    Ok(path.strip_suffix('\r').unwrap_or(path).into())
}

#[cfg(test)]
thread_local! {
    static TEST_ENV: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Environnement ajouté par `git()` sur ce fil (tests `#[tokio::test]` sur un seul fil).
#[cfg(test)]
pub(crate) fn set_env(vars: Vec<(String, String)>) {
    TEST_ENV.with(|e| *e.borrow_mut() = vars);
}

/// Valeur de `key` posée par `set_env` sur ce fil.
#[cfg(test)]
pub(crate) fn test_env(key: &str) -> Option<String> {
    TEST_ENV.with(|e| {
        e.borrow()
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;
    use crate::projects::path_key;
    use crate::projects::test_git::{IDENTITY_VARS, isolated_env, repo, sh_git};
    use crate::scm::admission::Queue;

    /// Lignes coupées sur `\r` et `\n` ; seule la fin reste en mémoire.
    #[tokio::test]
    async fn stderr_lines_and_bounded_tail() {
        let text = format!("a\rb\n\nc{}fin", "x\n".repeat(KEEP_STDERR));
        let (mut lines, mut all) = (Vec::new(), Vec::new());
        read_lines(&mut text.as_bytes(), &mut all, |l| lines.push(l.to_owned())).await;
        assert_eq!(lines[..3], ["a", "b", "cx"]);
        assert_eq!(lines.len(), KEEP_STDERR + 3);
        assert_eq!(lines.last().unwrap(), "fin");
        assert!(all.len() <= KEEP_STDERR && all.ends_with(b"x\nfin"));
    }

    fn entry(path: &str) -> WorktreeEntry {
        WorktreeEntry {
            path: path.into(),
            ..Default::default()
        }
    }

    #[test]
    fn porcelain_main_and_linked() {
        let z = b"worktree /r/main\0HEAD 1111\0branch refs/heads/main\0\0\
                  worktree /r/wt\0HEAD 2222\0branch refs/heads/feat\0\0";
        let got = parse_worktree_list(z);
        assert_eq!(
            got,
            vec![
                WorktreeEntry {
                    head: "1111".into(),
                    branch: Some("refs/heads/main".into()),
                    ..entry("/r/main")
                },
                WorktreeEntry {
                    head: "2222".into(),
                    branch: Some("refs/heads/feat".into()),
                    ..entry("/r/wt")
                },
            ]
        );
        assert_eq!(got[0].path, Path::new("/r/main"));
    }

    #[test]
    fn porcelain_detached_locked_prunable() {
        let z = b"worktree /r/main\0HEAD 1111\0branch refs/heads/main\0\0\
                  worktree /r/a\0HEAD 2222\0detached\0locked raison\0\0\
                  worktree /r/b\0HEAD 3333\0branch refs/heads/b\0locked\0\
                  prunable gitdir file points to non-existent location\0\0";
        let got = parse_worktree_list(z);
        assert_eq!(got.len(), 3);
        let a = &got[1];
        assert_eq!(a.path, Path::new("/r/a"));
        assert_eq!(a.head, "2222");
        assert_eq!(a.branch, None);
        assert!(a.detached && a.locked && !a.prunable && !a.bare);
        let b = &got[2];
        assert_eq!(b.branch.as_deref(), Some("refs/heads/b"));
        assert!(b.locked && b.prunable && !b.detached);
    }

    #[test]
    fn porcelain_bare() {
        let z = b"worktree /r/bare.git\0bare\0\0worktree /r/wt\0HEAD 2222\0detached\0\0";
        let got = parse_worktree_list(z);
        assert_eq!(
            got,
            vec![
                WorktreeEntry {
                    bare: true,
                    ..entry("/r/bare.git")
                },
                WorktreeEntry {
                    head: "2222".into(),
                    detached: true,
                    ..entry("/r/wt")
                },
            ]
        );
        assert!(got[0].bare && got[0].head.is_empty());
    }

    #[test]
    fn porcelain_ignores_unknown_attributes() {
        let z = b"worktree /r/main\0HEAD 1111\0futur x y\0branch refs/heads/main\0nouveau\0\0";
        assert_eq!(
            parse_worktree_list(z),
            vec![WorktreeEntry {
                head: "1111".into(),
                branch: Some("refs/heads/main".into()),
                ..entry("/r/main")
            }]
        );
    }

    #[test]
    fn porcelain_path_with_newline() {
        let z = b"worktree /r/a\nb c\0HEAD 1111\0detached\0\0";
        let got = parse_worktree_list(z);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, Path::new("/r/a\nb c"));
        assert!(got[0].detached);
    }

    #[test]
    fn failure_code_maps_git_messages() {
        assert_eq!(
            failure_code(
                "fatal: detected dubious ownership in repository at '/r'\nTo add an exception…"
            ),
            "dubious_ownership"
        );
        assert_eq!(
            failure_code("fatal: not a git repository (or any of the parent directories): .git"),
            "not_a_git_repository"
        );
        assert_eq!(failure_code("fatal: invalid reference: nope"), "git_failed");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn slow_command_times_out_and_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(r#"echo $$ > "$0"; exec sleep 30"#)
            .arg(&pid_file);
        let start = std::time::Instant::now();
        let e = run(cmd, Duration::from_millis(50), None).await.unwrap_err();
        assert_eq!(e.code, "git_timeout");
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
        let pid: i32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: `kill(pid, 0)` ne fait que tester l'existence du processus que ce test a lancé.
        let alive = unsafe { libc::kill(pid, 0) } == 0;
        assert!(!alive, "sleep {pid} toujours vivant");
    }

    /// Sous `dir` : script `git` qui lance un enfant, note leurs deux PID dans `pids` et attend.
    #[cfg(unix)]
    fn slow_git(dir: &Path, prelude: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let pids = dir.join("pids");
        let text = format!(
            "#!/bin/sh\n{prelude}\nsleep 30 &\necho \"$$ $!\" > '{0}.tmp'\nmv '{0}.tmp' '{0}'\nwait\nwait\n",
            pids.display()
        );
        let git = dir.join("git");
        std::fs::write(&git, text).unwrap();
        std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
        pids
    }

    /// `done` vrai avant 5 s.
    #[cfg(unix)]
    async fn until(what: &str, done: impl Fn() -> bool) {
        let start = std::time::Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(5), "{what}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Futur `Long` abandonné : git et l'enfant qu'il a lancé meurent tout de suite (`SIGKILL`, sans
    /// `TERM` qui le ferait nettoyer), puis seulement le verrou est rendu.
    #[cfg(unix)]
    #[tokio::test]
    async fn long_mode_dropped_kills_git() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let pids = slow_git(&bin, "trap 'touch propre; exit' TERM");
        let path = format!("{}:/usr/bin:/bin", bin.display());
        set_env(vec![("PATH".into(), path)]);
        {
            let fetch = git(dir.path(), &["fetch"], &[], Mode::Long);
            let started = until("git lancé", || pids.exists());
            tokio::select! {
                r = fetch => panic!("{r:?}"),
                () = started => {}
            }
        }
        assert!(
            lock_of(dir.path()).try_lock().is_err(),
            "verrou rendu trop tôt"
        );
        let pids = read_pids(&pids);
        tokio::time::timeout(Duration::from_secs(5), write_lock(dir.path()))
            .await
            .expect("verrou jamais rendu");
        // Verrou rendu : git est mort.
        assert!(!alive(pids[0]), "git vivant");
        until("enfant vivant", || !alive(pids[1])).await;
        assert!(!dir.path().join("propre").exists());
    }

    /// PID notés par un faux programme (`"$$ $!"`).
    #[cfg(unix)]
    fn read_pids(file: &Path) -> Vec<i32> {
        std::fs::read_to_string(file)
            .unwrap()
            .split_whitespace()
            .map(|p| p.parse().unwrap())
            .collect()
    }

    #[cfg(unix)]
    fn alive(pid: i32) -> bool {
        // SAFETY: `kill(pid, 0)` ne fait que tester l'existence d'un processus lancé par ce test.
        unsafe { libc::kill(pid, 0) == 0 }
    }

    /// Fin d'un processus lancé par ce test (`SIGKILL` : aucun `trap` ne l'attrape).
    #[cfg(unix)]
    fn kill(pid: i32) {
        // SAFETY: `kill(2)` sur un processus lancé par ce test.
        unsafe { libc::kill(pid, libc::SIGKILL) };
    }

    /// `Net` abandonné par `GitCmd::run` : aucun signal, ni à git ni à son enfant, qu'il sache nettoyer ou non.
    #[cfg(unix)]
    #[tokio::test]
    async fn net_is_never_signalled() {
        // `config` : le relevé de `core.sshCommand`, qui précède le fetch.
        let config = "[ \"$1\" = config ] && exit 1";
        for trap in ["trap 'touch propre; exit' TERM", "trap '' TERM"] {
            let prelude = &format!("{config}\n{trap}");
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            std::fs::create_dir(&bin).unwrap();
            let pids = slow_git(&bin, prelude);
            let path = format!("{}:/usr/bin:/bin", bin.display());
            set_env(vec![("PATH".into(), path)]);
            {
                let cmd = crate::scm::exec::GitCmd::new(
                    dir.path(),
                    Queue::Interactive,
                    crate::scm::exec::Kind::Net,
                    &["fetch"],
                );
                let fetch = cmd.run(None, |_| {});
                let started = until("git lancé", || pids.exists());
                tokio::select! {
                    r = fetch => panic!("{r:?}"),
                    () = started => {}
                }
            }
            let pids = read_pids(&pids);
            // Plus que `TERM_GRACE` de J3.
            tokio::time::sleep(Duration::from_millis(2500)).await;
            assert!(alive(pids[0]) && alive(pids[1]), "{prelude}");
            assert!(!dir.path().join("propre").exists(), "{prelude}");
            pids.iter().copied().for_each(kill);
            until("git ramassé", || !alive(pids[0])).await;
        }
    }

    /// Sous `dir` : faux `ssh` pour `GIT_SSH_COMMAND`. Il note `"$$ $!"` dans `dir/pids` (lui et un
    /// `sleep 60`), écrit `dir/témoin` s'il reçoit `TERM`, `INT` ou `HUP`, puis joue `body`.
    #[cfg(unix)]
    fn fake_ssh(dir: &Path, body: &str) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let (pids, witness) = (dir.join("pids"), dir.join("témoin"));
        let text = format!(
            "#!/bin/sh\ntrap 'echo signal > \"{1}\"' TERM INT HUP\nsleep 60 &\n\
             echo \"$$ $!\" > '{0}.tmp'\nmv '{0}.tmp' '{0}'\n{body}\n",
            pids.display(),
            witness.display(),
        );
        let ssh = dir.join("ssh");
        std::fs::write(&ssh, text).unwrap();
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
        (ssh, pids)
    }

    /// `git ls-remote ssh://faux/x` par `run_net`, le faux `ssh` de `fake_ssh(dir, body)` ; lâché dès que
    /// `ssh` a noté ses PID, rendus avec l'admission locale.
    #[cfg(unix)]
    async fn abandoned_ls_remote(
        dir: &Path,
        body: &str,
        lock: Option<OwnedMutexGuard<()>>,
    ) -> (Vec<i32>, crate::scm::admission::Admission) {
        let (ssh, pids) = fake_ssh(dir, body);
        let mut env = isolated_env(dir);
        env.push(("GIT_SSH_COMMAND".into(), ssh.to_string_lossy().into_owned()));
        set_env(env);
        let admission = crate::scm::admission::Admission::default();
        let permit = admission.acquire(Queue::Background, true).await;
        let cmd = command(dir, &["ls-remote", "ssh://faux/x"], &[], Mode::Net);
        let start = std::time::Instant::now();
        {
            let net = run_net(cmd, lock, permit, |_| {});
            tokio::select! {
                r = net => panic!("{r:?}"),
                () = until("ssh lancé", || pids.exists()) => {}
            }
        }
        assert!(start.elapsed() < Duration::from_secs(5), "retour immédiat");
        (read_pids(&pids), admission)
    }

    /// Abandonné, git réseau vit : `ssh` ne reçoit aucun signal, le créneau réseau reste pris jusqu'à la
    /// vraie fin, puis il est rendu.
    #[cfg(unix)]
    #[tokio::test]
    async fn abandoned_net_is_never_signalled() {
        let dir = tempfile::tempdir().unwrap();
        let (pids, admission) = abandoned_ls_remote(dir.path(), "wait", None).await;
        assert_eq!(admission.net_free(), 2, "créneau réseau gardé");
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert!(alive(pids[0]), "ssh vivant");
        assert_eq!(admission.net_free(), 2);
        assert!(!dir.path().join("témoin").exists(), "ssh signalé");
        pids.iter().copied().for_each(kill);
        until("créneau rendu", || admission.net_free() == 3).await;
        assert!(!dir.path().join("témoin").exists());
    }

    /// Abandonné, git réseau garde `write_lock` jusqu'à sa vraie fin.
    #[cfg(unix)]
    #[tokio::test]
    async fn net_holds_lock_until_exit() {
        let dir = tempfile::tempdir().unwrap();
        let lock = write_lock(dir.path()).await;
        let (pids, admission) = abandoned_ls_remote(dir.path(), "wait", Some(lock)).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(lock_of(dir.path()).try_lock().is_err(), "verrou rendu");
        pids.iter().copied().for_each(kill);
        tokio::time::timeout(Duration::from_secs(5), write_lock(dir.path()))
            .await
            .expect("verrou jamais rendu");
        until("créneau rendu", || admission.net_free() == 3).await;
    }

    /// Aucun tube vers le démon : après l'abandon, `ssh` écrit 1 Mio sur stderr et sort en 0, sans
    /// `SIGPIPE` ni attente.
    #[cfg(unix)]
    #[tokio::test]
    async fn net_output_goes_to_file() {
        let dir = tempfile::tempdir().unwrap();
        let body = "until [ -e suite ]; do sleep 0.05; done\n\
                    head -c 1048576 /dev/zero | tr '\\0' x >&2\ntouch fini\nexit 0";
        let (pids, admission) = abandoned_ls_remote(dir.path(), body, None).await;
        std::fs::write(dir.path().join("suite"), "").unwrap();
        until("ssh fini", || dir.path().join("fini").exists()).await;
        kill(pids[1]);
        until("créneau rendu", || admission.net_free() == 3).await;
        assert!(!dir.path().join("témoin").exists());
    }

    /// `git()` en `Net` (`fetch_base`) : environnement réglé, pour que git sorte de lui-même d'un distant muet.
    #[cfg(unix)]
    #[tokio::test]
    async fn net_fetch_gets_controlled_env() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let seen = dir.path().join("env.txt");
        let text = format!(
            "#!/bin/sh\n[ \"$1\" = config ] && exit 1\nenv > '{}'\n",
            seen.display()
        );
        std::fs::write(bin.join("git"), text).unwrap();
        std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:/usr/bin:/bin", bin.display());
        set_env(vec![("PATH".into(), path)]);
        let cmd = crate::scm::exec::GitCmd::new(
            dir.path(),
            Queue::Interactive,
            crate::scm::exec::Kind::Net,
            &["fetch"],
        );
        cmd.run(None, |_| {}).await.unwrap();
        let env = std::fs::read_to_string(&seen).unwrap();
        for var in [
            "GCM_INTERACTIVE=never",
            "GIT_HTTP_LOW_SPEED_LIMIT=1",
            "GIT_SSH_COMMAND=ssh -o BatchMode=yes -o ConnectTimeout=30",
        ] {
            assert!(env.contains(var), "{var} absent");
        }
    }

    /// Au démarrage, une sortie restée d'un démon précédent dont le git vit encore est vidée, jamais effacée :
    /// il garde un fichier visible, borné une fois de plus. Celle d'un git mort est effacée.
    #[test]
    fn leftover_logs_truncated_not_unlinked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("{}-reste.log", std::process::id()));
        let (mut git, _) = open_log(&path).unwrap();
        let big = vec![b'x'; usize::try_from(NET_LOG_MAX).unwrap() + 1];
        std::io::Write::write_all(&mut git, &big).unwrap();
        clear_net_logs(dir.path());
        assert_eq!(std::fs::metadata(&path).expect("effacé").len(), 0);
        std::io::Write::write_all(&mut git, b"suite").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"suite", "même fichier");
        #[cfg(unix)]
        {
            let mut dead = std::process::Command::new("true").spawn().unwrap();
            let pid = dead.id();
            dead.wait().unwrap();
            let gone = dir.path().join(format!("{pid}-fini.log"));
            std::fs::write(&gone, "").unwrap();
            clear_net_logs(dir.path());
            assert!(!gone.exists(), "sortie d'un git mort gardée");
            assert!(path.exists());
        }
    }

    /// Une sortie énorme ne passe jamais en entier par la mémoire du démon.
    #[test]
    fn net_reads_in_bounded_chunks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log");
        std::fs::write(&path, "x\n".repeat(2 * 1024 * 1024)).unwrap();
        let mut reader = std::fs::File::open(&path).unwrap();
        let (mut all, mut start, mut lines) = (Vec::new(), 0, 0);
        drain(&mut reader, &mut all, &mut start, &mut |_| lines += 1);
        assert_eq!(lines, 2 * 1024 * 1024);
        assert!(all.capacity() < 1024 * 1024, "{}", all.capacity());
    }

    /// Un `core.sshCommand` local (dépôt non approuvé) ne tourne jamais pour un git réseau.
    #[tokio::test]
    async fn local_ssh_command_never_runs() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let marker = dir.path().join("lance");
        let command = format!("touch '{}'; false", marker.display());
        sh_git(&repo, &["config", "core.sshCommand", &command]);
        let mut cmd = crate::scm::exec::GitCmd::new(
            &repo,
            Queue::Interactive,
            crate::scm::exec::Kind::Net,
            &["ls-remote", "ssh://faux.invalid/x"],
        );
        cmd.env.clear();
        let _ = cmd.run(None, |_| {}).await;
        assert!(!marker.exists(), "core.sshCommand local lancé");
    }

    /// Les poignées de `open_log` : le fichier se vide par `bound_log` (sous Windows aussi, où une poignée
    /// en ajout ne peut pas le raccourcir), et git y écrit ensuite depuis le début.
    #[test]
    fn net_log_handles_truncate() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.log");
        let (mut out, log) = open_log(&path).unwrap();
        let big = vec![b'x'; usize::try_from(NET_LOG_MAX).unwrap() + 1];
        std::io::Write::write_all(&mut out, &big).unwrap();
        assert!(bound_log(&log), "vidé");
        std::io::Write::write_all(&mut out, b"ok").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"ok");
        // Poignée qui ne peut pas raccourcir : refus dit, rien de marqué.
        std::io::Write::write_all(&mut out, &big).unwrap();
        let read_only = std::fs::File::open(&path).unwrap();
        assert!(!bound_log(&read_only));
    }

    /// Plus de `NET_LOG_MAX` écrits : le fichier est vidé en route, et la sortie le dit.
    #[cfg(unix)]
    #[tokio::test]
    async fn net_log_is_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let size = 2 * NET_LOG_MAX + 1;
        let body = format!("head -c {size} /dev/zero | tr '\\0' x >&2\nsleep 0.5\nkill $!\nexit 0");
        let (ssh, _) = fake_ssh(dir.path(), &body);
        let mut env = isolated_env(dir.path());
        env.push(("GIT_SSH_COMMAND".into(), ssh.to_string_lossy().into_owned()));
        set_env(env);
        let admission = crate::scm::admission::Admission::default();
        let permit = admission.acquire(Queue::Background, true).await;
        let cmd = command(dir.path(), &["ls-remote", "ssh://faux/x"], &[], Mode::Net);
        let out = run_net(cmd, None, permit, |_| {}).await.unwrap();
        let text = String::from_utf8_lossy(&out.stderr);
        assert!(
            text.contains(NET_TRUNCATED),
            "{}",
            &text[text.len().saturating_sub(200)..]
        );
    }

    /// Futur abandonné : git continue, l'arbre de l'utilisateur n'est jamais laissé à moitié avancé.
    #[cfg(unix)]
    #[tokio::test]
    async fn detached_survives_a_drop() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let wait = "touch lance; until [ -e suite ]; do sleep 0.05; done; touch fini; exit";
        slow_git(&bin, wait);
        let path = format!("{}:/usr/bin:/bin", bin.display());
        set_env(vec![("PATH".into(), path)]);
        let file = |name: &str| dir.path().join(name);
        tokio::select! {
            r = detached(dir.path(), &["merge"], &[]) => panic!("{r:?}"),
            () = until("git lancé", || file("lance").exists()) => {}
        }
        std::fs::write(file("suite"), "").unwrap();
        until("git coupé", || file("fini").exists()).await;
    }

    /// Un crochet resté en arrière-plan garde les sorties ouvertes : git a fini, on ne l'attend pas.
    #[cfg(unix)]
    #[tokio::test]
    async fn long_mode_does_not_wait_for_background_children() {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg("sleep 20 & echo fait; exit 3");
        let start = std::time::Instant::now();
        let out = run_lines(cmd, &mut None, None, |_| {}).await.unwrap();
        assert!(start.elapsed() < Duration::from_secs(10));
        assert_eq!(
            (out.status.code(), out.stdout),
            (Some(3), b"fait\n".to_vec())
        );
    }

    #[test]
    fn command_env_and_separator() {
        let env = |cmd: &Command, key: &str| {
            cmd.as_std()
                .get_envs()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.map(OsStr::to_owned))
        };
        let operand = OsString::from("-x évil");
        let read = command(
            Path::new("."),
            &["worktree", "add"],
            &[&operand],
            Mode::Read,
        );
        assert_eq!(env(&read, "GIT_TERMINAL_PROMPT"), Some(Some("0".into())));
        assert_eq!(env(&read, "GIT_OPTIONAL_LOCKS"), Some(Some("0".into())));
        assert_eq!(env(&read, "LANGUAGE"), Some(Some("C".into())));
        assert_eq!(env(&read, "LC_MESSAGES"), Some(Some("C".into())));
        assert_eq!(env(&read, "LC_ALL"), None);
        for var in LOCATION_VARS {
            assert_eq!(env(&read, var), Some(None), "{var} retiré");
        }
        for var in IDENTITY_VARS {
            assert_eq!(env(&read, var), Some(None), "{var} retiré");
        }
        let args: Vec<_> = read.as_std().get_args().collect();
        assert_eq!(
            args,
            [
                OsStr::new("worktree"),
                OsStr::new("add"),
                OsStr::new("--"),
                &operand
            ]
        );
        // Tout mode : la liste de protocoles ; une lecture de J3 (`offline`), aucun transport.
        assert_eq!(
            env(&read, "GIT_ALLOW_PROTOCOL"),
            Some(Some(TRANSPORTS.into()))
        );
        let mut offline_read = command(Path::new("."), &["status"], &[], Mode::Read);
        offline(&mut offline_read, Mode::Read);
        assert_eq!(
            env(&offline_read, "GIT_ALLOW_PROTOCOL"),
            Some(Some("".into()))
        );
        assert_eq!(
            env(&offline_read, "GIT_NO_LAZY_FETCH"),
            Some(Some("1".into()))
        );
        let write = command(Path::new("."), &["status"], &[], Mode::Write);
        let mut online = command(Path::new("."), &["status"], &[], Mode::Long);
        offline(&mut online, Mode::Long);
        assert_eq!(
            env(&online, "GIT_ALLOW_PROTOCOL"),
            Some(Some(TRANSPORTS.into()))
        );
        assert_eq!(
            env(&write, "GIT_ALLOW_PROTOCOL"),
            Some(Some(TRANSPORTS.into()))
        );
        assert_eq!(env(&write, "GIT_TERMINAL_PROMPT"), Some(Some("0".into())));
        assert_eq!(env(&write, "GIT_OPTIONAL_LOCKS"), None);
        assert_eq!(
            write.as_std().get_args().collect::<Vec<_>>(),
            [OsStr::new("status")]
        );
    }

    #[tokio::test]
    async fn write_lock_serializes_same_checkout() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        std::fs::create_dir(&a).unwrap();
        let other = dir.path().join("b");
        std::fs::create_dir(&other).unwrap();
        let first = write_lock(&a).await;
        // Même dossier, écrit autrement.
        let same = lock_of(&a.join("..").join("a").join(""));
        assert!(same.try_lock().is_err());
        assert!(lock_of(&other).try_lock().is_ok());
        drop(first);
        assert!(same.try_lock().is_ok());
    }

    #[tokio::test]
    async fn worktrees_lists_real_repo() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        // `Write` et opérande après `--`.
        git(
            &repo,
            &["worktree", "add", "-q", "-b", "feat"],
            &[OsStr::new("../wt")],
            Mode::Write,
        )
        .await
        .unwrap();
        let list = worktrees(&repo).await.unwrap();
        assert_eq!(list.len(), 2, "{list:?}");
        assert_eq!(path_key(&list[0].path), path_key(&repo));
        assert_eq!(list[0].branch.as_deref(), Some("refs/heads/main"));
        assert_eq!(path_key(&list[1].path), path_key(&dir.path().join("wt")));
        assert_eq!(list[1].branch.as_deref(), Some("refs/heads/feat"));
        let common = common_dir(&dir.path().join("wt")).await.unwrap();
        assert_eq!(path_key(&common), path_key(&repo.join(".git")));
    }

    /// `--separate-git-dir` et sous-module : git liste le principal au dossier git ; `worktrees` le
    /// rend à sa racine (Orca `normalizeMainWorktreePath`). Un dépôt nu garde le sien.
    #[tokio::test]
    async fn main_worktree_is_toplevel_for_separate_git_dir_and_submodule() {
        let dir = tempfile::tempdir().unwrap();
        let source = repo(dir.path());
        set_env(isolated_env(dir.path()));
        sh_git(
            dir.path(),
            &[
                "init",
                "-q",
                "-b",
                "main",
                "--separate-git-dir",
                "sep.git",
                "work",
            ],
        );
        let work = dir.path().join("work");
        sh_git(
            &work,
            &["commit", "-q", "--allow-empty", "--no-verify", "-m", "i"],
        );
        let list = worktrees(&work).await.unwrap();
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(path_key(&list[0].path), path_key(&work));

        let outer = dir.path().join("outer");
        std::fs::create_dir(&outer).unwrap();
        sh_git(&outer, &["init", "-q", "-b", "main"]);
        let src = source.to_string_lossy().into_owned();
        sh_git(
            &outer,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                &src,
                "sub",
            ],
        );
        let sub = outer.join("sub");
        let list = worktrees(&sub).await.unwrap();
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(path_key(&list[0].path), path_key(&sub));

        sh_git(dir.path(), &["init", "-q", "--bare", "nu.git"]);
        let bare = dir.path().join("nu.git");
        let list = worktrees(&bare).await.unwrap();
        assert!(
            list[0].bare && path_key(&list[0].path) == path_key(&bare),
            "{list:?}"
        );
    }

    #[tokio::test]
    async fn inherited_git_dir_is_ignored() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let (repo_a, repo_b) = (repo(a.path()), repo(b.path()));
        let mut env = isolated_env(a.path());
        env.push((
            "GIT_DIR".into(),
            repo_b.join(".git").to_string_lossy().into_owned(),
        ));
        set_env(env);
        let common = common_dir(&repo_a).await.unwrap();
        assert_eq!(path_key(&common), path_key(&repo_a.join(".git")));
        assert_eq!(
            path_key(&toplevel(&repo_a).await.unwrap()),
            path_key(&repo_a)
        );
    }

    #[tokio::test]
    async fn toplevel_from_subdir_and_not_a_repo() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let sub = repo.join("src").join("deep");
        std::fs::create_dir_all(&sub).unwrap();
        let top = toplevel(&sub).await.unwrap();
        assert_eq!(path_key(&top), path_key(&repo));
        let plain = dir.path().join("plain");
        std::fs::create_dir(&plain).unwrap();
        assert_eq!(
            toplevel(&plain).await.unwrap_err().code,
            "not_a_git_repository"
        );
        let missing = dir.path().join("absent");
        assert_eq!(toplevel(&missing).await.unwrap_err().code, "not_found");
    }
}
