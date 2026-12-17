use std::process::ExitCode;

use nyris_daemon::{DaemonError, logging, pty_host, run};
use nyris_runtime::Paths;

#[tokio::main]
async fn main() -> ExitCode {
    let paths = match Paths::resolve() {
        Ok(paths) => paths,
        Err(e) => {
            eprintln!("nyris-daemon : {e}");
            return ExitCode::FAILURE;
        }
    };
    // Vidé dans le fichier à la fin de `main`.
    let _log_guard = match logging::init(&paths.logs_dir) {
        Ok(guard) => guard,
        Err(e) => {
            eprintln!("nyris-daemon : journal {} : {e}", paths.logs_dir.display());
            return ExitCode::FAILURE;
        }
    };
    match run(paths, pty_host::default_binary()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(DaemonError::AlreadyRunning) => {
            println!("daemon déjà lancé");
            ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!(error = %e, "arrêt sur erreur");
            eprintln!("nyris-daemon : {e}");
            ExitCode::FAILURE
        }
    }
}
