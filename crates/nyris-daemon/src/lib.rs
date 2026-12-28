//! Démon Nyris.

mod agents;
pub mod db;
mod detached;
pub use nyris_runtime::endpoint;
mod forge;
pub mod logging;
mod memory;
mod private;
mod projects;
pub mod pty_host;
mod scm;
mod server;
mod terminals;
mod upkeep;

pub use server::{DaemonError, run};

/// Délai laissé aux tâches `spawn_blocking` encore en cours une fois `run` rendu : un appel système figé
/// (montage gelé, `/proc` en état D) ne retient jamais la sortie du processus. `run` tient déjà ~3 s de
/// délais ; avec celui-ci, l'arrêt reste sous le budget de 5 s.
const BLOCKING_GRACE: std::time::Duration = std::time::Duration::from_secs(1);

/// `fut` sur un runtime multi-fil, puis le runtime arrêté sans attendre plus de `BLOCKING_GRACE` ses
/// tâches bloquantes (`#[tokio::main]` les attendrait sans limite).
pub fn block_on_bounded<F: std::future::Future>(fut: F) -> std::io::Result<F::Output> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let out = rt.block_on(fut);
    rt.shutdown_timeout(BLOCKING_GRACE);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    /// Une tâche bloquante qui ne rend pas (10 s) : `block_on_bounded` rend quand même sous 3 s.
    #[test]
    fn stuck_blocking_task_does_not_hold_exit() {
        let (_keep, rx) = std::sync::mpsc::channel::<()>();
        let at = Instant::now();
        super::block_on_bounded(async move {
            tokio::task::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(10)));
        })
        .unwrap();
        assert!(at.elapsed() < Duration::from_secs(3), "{:?}", at.elapsed());
    }
}
