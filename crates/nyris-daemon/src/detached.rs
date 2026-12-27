//! Processus **jamais tué** (git réseau, `gh`, `glab`) : ni `SIGTERM`, ni `SIGKILL`, ni `TerminateProcess`,
//! ni job `KILL_ON_JOB_CLOSE`. Coupé au milieu d'un push ou d'une écriture d'API, il laisserait un distant à
//! moitié écrit. Groupe de processus à part sous Unix (le `Ctrl+C` d'un terminal ne l'atteint pas), sorties
//! dans des fichiers 0600 (aucun tube, donc ni `SIGPIPE` quand plus personne ne lit, ni quand le démon
//! s'arrête), relus toutes les `POLL`.
//!
//! Échéance atteinte ou futur lâché avant la fin : une tâche détachée attend la vraie fin en gardant `hold`
//! (verrou, créneau), puis efface les fichiers. Démon arrêté avant : le processus finit seul, ses fichiers
//! partent au démarrage suivant (`clear_net_logs`, d'après le PID en tête de leur nom).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};

use crate::projects::git::{NET_LOG_MAX, NET_TRUNCATED, bound_to, drain, last_line, open_log};

/// Relecture des fichiers de sortie d'un processus qui vit encore.
pub(crate) const POLL: Duration = Duration::from_millis(100);

/// Où vont les sorties.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Capture {
    /// Git : stdout et stderr mêlés dans un fichier vidé au-delà de `NET_LOG_MAX` ; rendus dans `stderr`
    /// (`KEEP_STDERR` derniers octets), `stdout` vide.
    Merged,
    /// `gh` / `glab` : stdout dans son propre fichier, rendu en entier jusqu'à `stdout_max` octets ; au-delà,
    /// `TooLarge` (jamais un JSON tronqué) et le fichier est vidé en route (le disque reste borné). stderr
    /// comme `Merged`.
    Split { stdout_max: u64 },
    /// Journal (`gh` / `glab`) : stdout dans son propre fichier, `disk_max` octets au plus ; au-delà, le
    /// téléchargement est abandonné aussitôt (`TooLarge`, le processus finit seul, jamais signalé). Rendu :
    /// les `keep + 1` derniers octets au plus, lus par `seek` (un de plus que `keep` : le début manque).
    Tail { disk_max: u64, keep: u64 },
}

#[derive(Debug)]
pub(crate) enum RunError {
    /// Échéance atteinte : le processus vit encore, `hold` est gardé jusqu'à sa fin.
    Abandoned,
    /// Lancement impossible (programme absent…).
    Launch(std::io::Error),
    /// Fichier de sortie ou attente en échec.
    Io(std::io::Error),
    /// stdout au-delà de `Capture::Split::stdout_max`.
    TooLarge,
}

/// Fichier de sortie : son chemin, la poignée qui le vide et sa borne.
struct Sink {
    path: PathBuf,
    bound: std::fs::File,
    max: u64,
}

/// Lance `cmd` (dossier courant et environnement posés par l'appelant), `stdin` écrit puis fermé, sorties
/// sous `dir` ; `on_line` reçoit chaque ligne de la sortie relue (stderr seul en `Split`).
pub(crate) async fn run_detached<H: Send + 'static>(
    #[cfg_attr(not(unix), allow(unused_mut))] mut cmd: Command,
    dir: &Path,
    capture: Capture,
    stdin: Option<Vec<u8>>,
    deadline: Option<Duration>,
    hold: H,
    mut on_line: impl FnMut(&str),
) -> Result<Output, RunError> {
    let deadline = deadline.map(|d| tokio::time::Instant::now() + d);
    let mut running = Running {
        child: None,
        hold: Some(hold),
        sinks: Vec::new(),
    };
    std::fs::create_dir_all(dir).map_err(RunError::Io)?;
    let id = uuid::Uuid::now_v7();
    // `sinks[0]` : le fichier relu pour `on_line` ; `sinks[1]` (`Split`) : stdout.
    let mut sink = |name: String, max: u64| -> std::io::Result<std::fs::File> {
        let path = dir.join(name);
        let (out, bound) = open_log(&path)?;
        running.sinks.push(Sink { path, bound, max });
        Ok(out)
    };
    let (stdout, stderr) = match capture {
        Capture::Merged => {
            let out = sink(format!("{id}.log"), NET_LOG_MAX).map_err(RunError::Io)?;
            // Une seule description de fichier pour les deux sorties : une même position, rien d'écrasé.
            (out.try_clone().map_err(RunError::Io)?, out)
        }
        Capture::Split {
            stdout_max: max, ..
        }
        | Capture::Tail { disk_max: max, .. } => {
            let err = sink(format!("{id}.err"), NET_LOG_MAX).map_err(RunError::Io)?;
            let out = sink(format!("{id}.out"), max).map_err(RunError::Io)?;
            (out, err)
        }
    };
    let mut reader = std::fs::File::open(&running.sinks[0].path).map_err(RunError::Io)?;
    cmd.stdin(if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(stdout)
    .stderr(stderr)
    .kill_on_drop(false);
    #[cfg(unix)]
    cmd.process_group(0);
    let spawned = cmd.spawn();
    // Les poignées des fichiers que garde `cmd` : seul le processus écrit.
    drop(cmd);
    let mut child = spawned.map_err(RunError::Launch)?;
    // Tâche à part : un processus qui ne lit pas son entrée ne bloque pas la relecture.
    if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
        tokio::spawn(async move {
            let _ = pipe.write_all(&bytes).await;
        });
    }
    // `<pid>-<uuid>.*` : le démarrage suivant efface la sortie d'un processus mort (`clear_net_logs`). Les
    // poignées ouvertes suivent le fichier renommé.
    if let Some(pid) = child.id() {
        for sink in &mut running.sinks {
            let name = sink.path.file_name().unwrap_or_default().to_string_lossy();
            let named = sink.path.with_file_name(format!("{pid}-{name}"));
            if std::fs::rename(&sink.path, &named).is_ok() {
                sink.path = named;
            }
        }
    }
    running.child = Some(child);
    let (mut all, mut start, mut truncated, mut too_large) = (Vec::new(), 0, false, false);
    let status = loop {
        let child = running.child.as_mut().expect("processus lancé");
        let ended = tokio::select! {
            status = child.wait() => Some(status),
            () = tokio::time::sleep(POLL) => None,
            // Lâché ici : `Running` attend la vraie fin en gardant `hold`.
            () = tokio::time::sleep_until(deadline.unwrap_or_else(tokio::time::Instant::now)),
                if deadline.is_some() => return Err(RunError::Abandoned),
        };
        // Lu après la fin : rien d'écrit n'est perdu.
        drain(&mut reader, &mut all, &mut start, &mut on_line);
        let read = &running.sinks[0];
        if bound_to(&read.bound, read.max) {
            truncated = true;
            let _ = std::io::Seek::rewind(&mut reader);
        }
        if let Some(out) = running.sinks.get(1)
            && bound_to(&out.bound, out.max)
        {
            too_large = true;
            // Journal trop gros : lâché ici, `Running` attend la vraie fin.
            if matches!(capture, Capture::Tail { .. }) {
                return Err(RunError::TooLarge);
            }
        }
        if let Some(status) = ended {
            break status;
        }
    };
    running.child = None;
    last_line(&all, start, &mut on_line);
    if truncated {
        all.extend_from_slice(format!("\n{NET_TRUNCATED}\n").as_bytes());
        on_line(NET_TRUNCATED);
    }
    let status = status.map_err(RunError::Io)?;
    let stdout = match running.sinks.get(1) {
        None => Vec::new(),
        Some(_) if too_large => return Err(RunError::TooLarge),
        Some(out) if let Capture::Tail { keep, .. } = capture => {
            let mut tail = Vec::new();
            let mut file = std::fs::File::open(&out.path).map_err(RunError::Io)?;
            let len = file.metadata().map_err(RunError::Io)?.len();
            std::io::Seek::seek(
                &mut file,
                std::io::SeekFrom::Start(len.saturating_sub(keep + 1)),
            )
            .map_err(RunError::Io)?;
            file.take(keep + 1)
                .read_to_end(&mut tail)
                .map_err(RunError::Io)?;
            tail
        }
        Some(out) => {
            let mut stdout = Vec::new();
            std::fs::File::open(&out.path)
                .and_then(|f| f.take(out.max + 1).read_to_end(&mut stdout))
                .map_err(RunError::Io)?;
            if stdout.len() as u64 > out.max {
                return Err(RunError::TooLarge);
            }
            stdout
        }
    };
    Ok(Output {
        status,
        stdout,
        stderr: all,
    })
}

/// Processus en cours ; lâché avant sa fin, il n'est jamais tué.
struct Running<H: Send + 'static> {
    child: Option<Child>,
    hold: Option<H>,
    sinks: Vec<Sink>,
}

impl<H: Send + 'static> Drop for Running<H> {
    fn drop(&mut self) {
        let sinks = std::mem::take(&mut self.sinks);
        let Some(mut child) = self.child.take() else {
            for sink in &sinks {
                let _ = std::fs::remove_file(&sink.path);
            }
            return;
        };
        let hold = self.hold.take();
        // Sans runtime (démon qui s'arrête) : `kill_on_drop(false)`, le processus continue seul.
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        // `Child::wait`, jamais `spawn_blocking` : l'arrêt du runtime attendrait la fin du processus.
        runtime.spawn(async move {
            // Personne ne lit plus : seuls les fichiers sont bornés.
            loop {
                tokio::select! {
                    _ = child.wait() => break,
                    () = tokio::time::sleep(POLL) => {}
                }
                for sink in &sinks {
                    bound_to(&sink.bound, sink.max);
                }
            }
            drop(hold);
            for sink in &sinks {
                let _ = std::fs::remove_file(&sink.path);
            }
        });
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    fn sh(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(script);
        cmd
    }

    /// `done` vrai avant 10 s (temps réel).
    async fn until(what: &str, done: impl Fn() -> bool) {
        let start = std::time::Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(10), "{what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Échéance atteinte : `Abandoned` tout de suite, le processus vit, `hold` est gardé ; il finit seul
    /// (témoin de fin normale, aucun témoin de signal), puis `hold` est rendu et les fichiers effacés.
    #[tokio::test]
    async fn abandon_returns_and_holds() {
        let tmp = tempfile::tempdir().unwrap();
        let file = |name: &str| tmp.path().join(name);
        let out = file("out");
        let script = format!(
            "cd '{}'; trap 'touch signal' TERM INT HUP; touch lance; \
             until [ -e suite ]; do sleep 0.05; done; touch fini",
            tmp.path().display()
        );
        let hold = Arc::new(());
        let start = std::time::Instant::now();
        let r = run_detached(
            sh(&script),
            &out,
            Capture::Split { stdout_max: 1024 },
            None,
            Some(Duration::from_millis(300)),
            hold.clone(),
            |_| {},
        )
        .await;
        assert!(matches!(r, Err(RunError::Abandoned)), "{r:?}");
        assert!(start.elapsed() < Duration::from_secs(5));
        until("lancé", || file("lance").exists()).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(Arc::strong_count(&hold), 2, "hold rendu avant la fin");
        assert!(!file("fini").exists());
        std::fs::write(file("suite"), "").unwrap();
        until("hold rendu", || Arc::strong_count(&hold) == 1).await;
        assert!(file("fini").exists(), "fin normale");
        assert!(!file("signal").exists(), "signalé");
        until("fichiers effacés", || {
            std::fs::read_dir(&out).unwrap().next().is_none()
        })
        .await;
    }

    /// Trois lignes écrites → trois appels d'`on_line`, dans l'ordre.
    #[tokio::test]
    async fn lines_reach_on_line() {
        let tmp = tempfile::tempdir().unwrap();
        let lines = Mutex::new(Vec::new());
        let out = run_detached(
            sh("echo un; echo deux >&2; printf trois"),
            tmp.path(),
            Capture::Merged,
            None,
            None,
            (),
            |l| lines.lock().unwrap().push(l.to_owned()),
        )
        .await
        .unwrap();
        assert!(out.status.success());
        assert_eq!(*lines.lock().unwrap(), ["un", "deux", "trois"]);
        assert!(out.stdout.is_empty());
        assert_eq!(out.stderr, b"un\ndeux\ntrois");
    }

    /// `Split` : 200 Kio de stdout rendus en entier, à part de stderr ; `stdin` écrit puis fermé.
    #[tokio::test]
    async fn split_stdout_kept_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let out = run_detached(
            sh("cat >/dev/null; head -c 204800 /dev/zero | tr '\\0' x; echo erreur >&2"),
            tmp.path(),
            Capture::Split {
                stdout_max: 8 * 1024 * 1024,
            },
            Some(b"corps".repeat(100_000)),
            None,
            (),
            |_| {},
        )
        .await
        .unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout.len(), 204_800);
        assert!(out.stdout.iter().all(|&b| b == b'x'));
        assert_eq!(out.stderr, b"erreur\n");
        assert!(std::fs::read_dir(tmp.path()).unwrap().next().is_none());
    }

    /// `Tail` : seuls les `keep + 1` derniers octets sont relus ; au-delà de `disk_max`, `TooLarge` aussitôt
    /// (sans attendre la fin), le processus finit seul et ses fichiers partent ensuite.
    #[tokio::test]
    async fn tail_keeps_the_end_and_abandons_past_disk_max() {
        let tmp = tempfile::tempdir().unwrap();
        let tail = Capture::Tail {
            disk_max: 100_000,
            keep: 10,
        };
        let run = |script: &str| run_detached(sh(script), tmp.path(), tail, None, None, (), |_| {});
        let out = run("head -c 50000 /dev/zero | tr '\\0' x; printf fin-du-log")
            .await
            .unwrap();
        assert_eq!(out.stdout, b"xfin-du-log");
        assert_eq!(run("printf court").await.unwrap().stdout, b"court");
        // Le processus attend le fichier `go`, posé seulement après la réponse : `TooLarge` arrive donc
        // sans attendre la fin (sans quoi l'attente bornée échoue), quelle que soit la charge.
        let gate = tempfile::tempdir().unwrap();
        let go = gate.path().join("go");
        // Le dossier de la porte parti (test en échec avant de la poser) : le processus finit aussi.
        let script = format!(
            "head -c 200000 /dev/zero; while [ ! -e '{}' ] && [ -d '{}' ]; do sleep 0.05; done",
            go.display(),
            gate.path().display()
        );
        let r = tokio::time::timeout(Duration::from_secs(60), run(&script))
            .await
            .expect("attendu la fin du processus");
        assert!(matches!(r, Err(RunError::TooLarge)), "{r:?}");
        std::fs::write(&go, b"").unwrap();
        until("fichiers effacés", || {
            std::fs::read_dir(tmp.path()).unwrap().next().is_none()
        })
        .await;
    }

    /// stdout au-delà de la borne : `TooLarge`, jamais une sortie tronquée ; fichiers effacés.
    #[tokio::test]
    async fn stdout_over_cap_is_too_large() {
        let tmp = tempfile::tempdir().unwrap();
        let r = run_detached(
            sh("head -c 5000 /dev/zero | tr '\\0' x"),
            tmp.path(),
            Capture::Split { stdout_max: 1000 },
            None,
            None,
            (),
            |_| {},
        )
        .await;
        assert!(matches!(r, Err(RunError::TooLarge)), "{r:?}");
        assert!(std::fs::read_dir(tmp.path()).unwrap().next().is_none());
    }

    /// Programme absent : `Launch`, rien laissé sous `dir`.
    #[tokio::test]
    async fn launch_error_is_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let r = run_detached(
            Command::new(tmp.path().join("absent")),
            tmp.path(),
            Capture::Split { stdout_max: 10 },
            None,
            None,
            (),
            |_| {},
        )
        .await;
        assert!(
            matches!(&r, Err(RunError::Launch(e)) if e.kind() == std::io::ErrorKind::NotFound),
            "{r:?}"
        );
        assert!(std::fs::read_dir(tmp.path()).unwrap().next().is_none());
    }
}
