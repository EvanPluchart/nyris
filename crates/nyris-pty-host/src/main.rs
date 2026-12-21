//! Hôte des terminaux de Nyris : processus détaché qui détient les PTY, publie
//! son propre socket (`pty-host-v1`, dans le dossier privé de `NYRIS_HOME`) et
//! survit au démon. Il garde les octets de chaque PTY jusqu'à l'accusé du
//! client et se retire seul après 60 s sans PTY ni client
//! (`NYRIS_PTY_HOST_IDLE_MS` pour un autre délai). Le démon le lance détaché
//! s'il est absent et ne l'arrête jamais. Journal : `logs_dir/pty-host.log.AAAA-MM-JJ`.

#[cfg(unix)]
mod process_inspect;
#[cfg(unix)]
mod process_tree;
mod retention;
mod server;
mod session;
#[cfg(unix)]
mod unix_pty;
#[cfg(any(windows, test))]
mod windows_conpty;

use std::io;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use nyris_runtime::Paths;
use tracing_appender::non_blocking::WorkerGuard;

const IDLE_EXIT: Duration = Duration::from_secs(60);

fn main() -> ExitCode {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("nyris-pty-host : {e}");
            return ExitCode::FAILURE;
        }
    };
    let idle = std::env::var("NYRIS_PTY_HOST_IDLE_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map_or(IDLE_EXIT, Duration::from_millis);
    let paths = match Paths::resolve() {
        Ok(paths) => paths,
        Err(e) => {
            eprintln!("nyris-pty-host : {e}");
            return ExitCode::FAILURE;
        }
    };
    // Vidé dans le fichier à la fin de `main`. Sans journal, l'hôte sert quand même : il détient les PTY.
    let _log_guard = log(&paths.logs_dir)
        .inspect_err(|e| {
            eprintln!(
                "nyris-pty-host : journal {} : {e}",
                paths.logs_dir.display()
            )
        })
        .ok();
    match runtime.block_on(server::run(paths, idle)) {
        Ok(()) => {
            tracing::info!("sortie : inactif");
            ExitCode::SUCCESS
        }
        Err(server::HostError::AlreadyRunning) => {
            println!("pty-host déjà lancé");
            ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!(error = %e, "arrêt sur erreur");
            eprintln!("nyris-pty-host : {e}");
            ExitCode::FAILURE
        }
    }
}

/// Journal du pty-host, comme celui du démon (`nyris-daemon/src/logging.rs`).
fn log(logs_dir: &Path) -> io::Result<WorkerGuard> {
    // `rolling::daily` panique s'il ne peut pas créer le dossier.
    std::fs::create_dir_all(logs_dir)?;
    let (writer, guard) =
        tracing_appender::non_blocking(tracing_appender::rolling::daily(logs_dir, "pty-host.log"));
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .init();
    Ok(guard)
}
