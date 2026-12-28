//! Machine gardée éveillée pendant que des agents travaillent (J6c, spec §5.8) : le démon lance
//! `/usr/bin/caffeinate -i -s -w <pid du démon>` dès qu'un agent est `working` et le tue 60 s après le
//! dernier ; une sortie non demandée est un échec, nouvel essai après 30 s, doublé jusqu'à 16 fois.
//!
//! Valeurs et règles reprises d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`) :
//! `src/main/power/macos-system-sleep-assertion.ts` (arguments de `caffeinate`, délai de 30 s, facteur 16,
//! un enfant ne compte pour rétabli qu'après avoir vécu le délai de base). Voir `THIRD_PARTY_NOTICES.md`.
//!
//! Le module lance n'importe quel programme (tests : faux programme `sh`) ; seul le démon sous macOS le
//! démarre avec `caffeinate`.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::{Child, Command};
use tokio::sync::watch;
use tokio::time::Instant;

/// Programme de macOS qui tient une assertion d'éveil.
pub(crate) const CAFFEINATE: &str = "/usr/bin/caffeinate";
/// Relâché ce délai après le dernier agent `working`.
pub(crate) const RELEASE_AFTER: Duration = Duration::from_secs(60);
/// Premier délai avant un nouvel essai (`MACOS_SYSTEM_SLEEP_ASSERTION_RETRY_MS`).
pub(crate) const RETRY_BASE: Duration = Duration::from_secs(30);
/// Plus grand multiple du délai de base (`MAX_RETRY_BACKOFF_FACTOR`).
pub(crate) const RETRY_MAX_FACTOR: u32 = 16;

/// Délai de vie après lequel le programme lancé est dit « tenu » (au plus le délai de base).
const HELD_GRACE: Duration = Duration::from_secs(1);

/// Arguments de `caffeinate` : système et disque éveillés tant que `pid` vit.
pub(crate) fn caffeinate_args(pid: u32) -> [String; 4] {
    ["-i".into(), "-s".into(), "-w".into(), pid.to_string()]
}

/// Délai avant l'essai qui suit `failures` échecs consécutifs (au moins 1) : base × min(2^(n−1), 16).
pub(crate) fn retry_delay(base: Duration, failures: u32) -> Duration {
    let factor = 2u32
        .saturating_pow(failures.saturating_sub(1))
        .min(RETRY_MAX_FACTOR);
    base * factor
}

/// Délais (abaissés par les tests).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timing {
    pub release_after: Duration,
    pub retry_base: Duration,
}

/// Lance la tâche d'éveil : `program` (arguments de [`caffeinate_args`] pour le pid du démon) tourne tant
/// que `enabled` et qu'un agent travaille, plus `release_after` ; rend « tenu » (`held`). La tâche
/// s'arrête, l'enfant tué, quand `working` ou `enabled` est lâché.
pub(crate) fn start(
    program: PathBuf,
    timing: Timing,
    working: watch::Receiver<bool>,
    enabled: watch::Receiver<bool>,
) -> (watch::Receiver<bool>, tokio::task::JoinHandle<()>) {
    let (held, held_rx) = watch::channel(false);
    let task = tokio::spawn(run(program, timing, working, enabled, held));
    (held_rx, task)
}

/// Ce qui a réveillé la boucle.
enum Wake {
    Changed,
    Exited(Option<std::process::ExitStatus>),
    Release,
    Held,
}

/// Enfant en cours et son heure de lancement.
struct Running {
    child: Child,
    started: Instant,
}

async fn run(
    program: PathBuf,
    timing: Timing,
    mut working: watch::Receiver<bool>,
    mut enabled: watch::Receiver<bool>,
    held: watch::Sender<bool>,
) {
    let mut running: Option<Running> = None;
    let mut failures = 0u32;
    let mut retry_at: Option<Instant> = None;
    let mut release_at: Option<Instant> = None;
    // « Tenu » n'est dit qu'après un court délai de vie : un programme qui sort aussitôt ne fait pas
    // clignoter l'élément « Éveillé » (Orca : « a spawn proves nothing »).
    let grace = timing.retry_base.min(HELD_GRACE);
    let mut held_at: Option<Instant> = None;
    loop {
        let on = *enabled.borrow_and_update();
        let busy = *working.borrow_and_update();
        let now = Instant::now();
        if !on {
            // Coupé : tout s'arrête aussitôt, rien n'est retenu.
            stop(&mut running, &held).await;
            (failures, retry_at, release_at, held_at) = (0, None, None, None);
        } else if busy {
            release_at = None;
            if running.is_none() && retry_at.is_none_or(|at| now >= at) {
                retry_at = None;
                match spawn(&program) {
                    Ok(child) => {
                        running = Some(Running {
                            child,
                            started: now,
                        });
                        held_at = Some(now + grace);
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "éveil : lancement impossible");
                        failures += 1;
                        retry_at = Some(now + retry_delay(timing.retry_base, failures));
                    }
                }
            }
        } else if running.is_some() && release_at.is_none() {
            release_at = Some(now + timing.release_after);
        } else if running.is_none() {
            // Plus d'agent qui travaille : un échec passé ne retarde plus le prochain lancement (Orca
            // remet tout à zéro à l'arrêt).
            (failures, retry_at, release_at) = (0, None, None);
        }

        let waiting_retry = running.is_none() && on && busy;
        let exited = async {
            match running.as_mut() {
                Some(r) => r.child.wait().await.ok(),
                None => std::future::pending().await,
            }
        };
        let release = async {
            match release_at {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        let retry = async {
            match (retry_at, waiting_retry) {
                (Some(at), true) => tokio::time::sleep_until(at).await,
                _ => std::future::pending().await,
            }
        };
        let confirm = async {
            match held_at {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        let woke = tokio::select! {
            changed = working.changed() => if changed.is_err() { break } else { Wake::Changed },
            changed = enabled.changed() => if changed.is_err() { break } else { Wake::Changed },
            status = exited => Wake::Exited(status),
            () = release => Wake::Release,
            () = retry => Wake::Changed,
            () = confirm => Wake::Held,
        };
        match woke {
            Wake::Changed => {}
            Wake::Held => {
                held_at = None;
                if running.is_some() {
                    held.send_if_modified(|h| !std::mem::replace(h, true));
                }
            }
            Wake::Exited(status) => {
                // Sortie non demandée : un échec ; l'enfant n'est rétabli que s'il a vécu le délai de
                // base (Orca : « a spawn proves nothing »).
                let lived = running.take().map(|r| r.started.elapsed());
                held_at = None;
                tracing::warn!(?status, "éveil : le programme est sorti");
                held.send_if_modified(|h| std::mem::replace(h, false));
                if lived.is_some_and(|l| l >= timing.retry_base) {
                    failures = 0;
                }
                failures += 1;
                retry_at = Some(Instant::now() + retry_delay(timing.retry_base, failures));
            }
            Wake::Release => {
                stop(&mut running, &held).await;
                (failures, release_at, held_at) = (0, None, None);
            }
        }
    }
    stop(&mut running, &held).await;
}

fn spawn(program: &std::path::Path) -> std::io::Result<Child> {
    let mut cmd = Command::new(program);
    cmd.args(caffeinate_args(std::process::id()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    super::token::scrub_nyris_env_tokio(&mut cmd);
    cmd.spawn()
}

/// Tue l'enfant (demandé : pas un échec) et le dit relâché.
async fn stop(running: &mut Option<Running>, held: &watch::Sender<bool>) {
    if let Some(mut r) = running.take() {
        let _ = r.child.kill().await;
    }
    held.send_if_modified(|h| std::mem::replace(h, false));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delay_doubles_to_16x() {
        let base = Duration::from_secs(30);
        let got: Vec<u64> = (1..=6).map(|n| retry_delay(base, n).as_secs()).collect();
        assert_eq!(got, [30, 60, 120, 240, 480, 480]);
        assert_eq!(retry_delay(base, 40).as_secs(), 480, "sans débordement");
    }

    #[test]
    fn caffeinate_watches_daemon_pid() {
        assert_eq!(caffeinate_args(4242), ["-i", "-s", "-w", "4242"]);
    }
}

/// Faux programme `sh` et délais courts (attentes d'un état réel, avec échéance).
#[cfg(all(test, unix))]
mod process_tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use super::*;

    const WAIT: Duration = Duration::from_secs(10);
    const FAST: Timing = Timing {
        release_after: Duration::from_millis(200),
        retry_base: Duration::from_millis(100),
    };

    /// Script `sh` : chaque lancement ajoute une ligne `"$@"` à `calls`, puis `body`.
    fn program(dir: &Path, body: &str) -> (PathBuf, PathBuf) {
        let calls = dir.join("calls");
        let prog = dir.join("caffeinate");
        std::fs::write(
            &prog,
            format!("#!/bin/sh\necho \"$@\" >> '{}'\n{body}\n", calls.display()),
        )
        .unwrap();
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
        (prog, calls)
    }

    fn calls(file: &Path) -> Vec<String> {
        std::fs::read_to_string(file)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    async fn until(what: &str, mut ok: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + WAIT;
        while !ok() {
            assert!(std::time::Instant::now() < deadline, "{what} : jamais");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn held_is(held: &mut watch::Receiver<bool>, want: bool) {
        tokio::time::timeout(WAIT, held.wait_for(|h| *h == want))
            .await
            .unwrap_or_else(|_| panic!("held jamais {want}"))
            .unwrap();
    }

    #[tokio::test]
    async fn holds_while_working_then_releases() {
        let dir = tempfile::tempdir().unwrap();
        let (prog, file) = program(dir.path(), "exec sleep 600");
        let (working, working_rx) = watch::channel(false);
        let (_enabled, enabled_rx) = watch::channel(true);
        let (mut held, _task) = start(prog, FAST, working_rx, enabled_rx);
        working.send_replace(true);
        held_is(&mut held, true).await;
        until("lancé", || !calls(&file).is_empty()).await;
        assert_eq!(calls(&file), [format!("-i -s -w {}", std::process::id())]);
        let released = std::time::Instant::now();
        working.send_replace(false);
        // Encore tenu le délai de relâchement, puis relâché.
        held_is(&mut held, false).await;
        assert!(released.elapsed() >= FAST.release_after);
        assert_eq!(calls(&file).len(), 1);
    }

    #[tokio::test]
    async fn failure_retries_with_backoff() {
        let dir = tempfile::tempdir().unwrap();
        // Chaque lancement note son heure (ms) : les écarts se mesurent au lancement, pas au sondage.
        let stamps_file = dir.path().join("stamps");
        let (prog, file) = program(
            dir.path(),
            &format!(
                "perl -MTime::HiRes=time -e 'printf \"%d\\n\", time * 1000' >> '{}'; exit 1",
                stamps_file.display()
            ),
        );
        let (working, working_rx) = watch::channel(false);
        let (_enabled, enabled_rx) = watch::channel(true);
        let (held, _task) = start(prog, FAST, working_rx, enabled_rx);
        working.send_replace(true);
        let stamps = || -> Vec<u64> {
            std::fs::read_to_string(&stamps_file)
                .unwrap_or_default()
                .lines()
                .filter_map(|l| l.trim().parse().ok())
                .collect()
        };
        until("trois essais", || stamps().len() >= 3).await;
        let s = stamps();
        assert!(s[1] - s[0] >= 90, "{s:?}");
        assert!(s[2] - s[1] >= 190, "{s:?}");
        assert!(calls(&file).len() >= 3);
        assert!(!*held.borrow(), "jamais tenu : chaque essai sort aussitôt");
    }

    #[tokio::test]
    async fn disabled_never_spawns() {
        let dir = tempfile::tempdir().unwrap();
        let (prog, file) = program(dir.path(), "exec sleep 600");
        let (working, working_rx) = watch::channel(false);
        let (enabled, enabled_rx) = watch::channel(false);
        let (held, task) = start(prog, FAST, working_rx, enabled_rx);
        working.send_replace(true);
        // Témoin : réactivé puis coupé, la tâche lance une fois ; coupée d'abord, jamais.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(calls(&file).is_empty());
        enabled.send_replace(true);
        until("lancé une fois réactivé", || !calls(&file).is_empty()).await;
        drop(working);
        drop(enabled);
        tokio::time::timeout(WAIT, task).await.unwrap().unwrap();
        assert_eq!(calls(&file).len(), 1);
        assert!(!*held.borrow());
    }

    #[tokio::test]
    async fn disable_kills_now() {
        let dir = tempfile::tempdir().unwrap();
        let (prog, file) = program(
            dir.path(),
            "echo $$ > \"$(dirname \"$0\")/pid\"; exec sleep 600",
        );
        let (working, working_rx) = watch::channel(true);
        let (enabled, enabled_rx) = watch::channel(true);
        let timing = Timing {
            release_after: Duration::from_secs(600),
            ..FAST
        };
        let (mut held, _task) = start(prog, timing, working_rx, enabled_rx);
        held_is(&mut held, true).await;
        let pid_file = dir.path().join("pid");
        until("pid", || pid_file.exists()).await;
        enabled.send_replace(false);
        held_is(&mut held, false).await;
        let pid = std::fs::read_to_string(&pid_file).unwrap();
        // `kill -0` échoue une fois l'enfant tué et récolté.
        until("enfant tué", || {
            !std::process::Command::new("kill")
                .args(["-0", pid.trim()])
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .success()
        })
        .await;
        drop(working);
        assert_eq!(calls(&file).len(), 1);
    }
}
