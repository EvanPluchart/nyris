use std::process::ExitCode;

use nyris_daemon::{DaemonError, block_on_bounded, logging, pty_host, run};
use nyris_runtime::Paths;

fn main() -> ExitCode {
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
    // Runtime arrêté sous un délai : une tâche bloquante figée ne retient pas la sortie ; le journal est
    // vidé ensuite, à la fin de `main`.
    let ran = match block_on_bounded(run(paths, pty_host::default_binary())) {
        Ok(ran) => ran,
        Err(e) => {
            eprintln!("nyris-daemon : runtime : {e}");
            return ExitCode::FAILURE;
        }
    };
    match ran {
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
