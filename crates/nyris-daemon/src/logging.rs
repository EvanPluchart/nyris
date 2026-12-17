//! Journal du démon : `logs_dir/daemon.log.AAAA-MM-JJ`, un fichier par jour.

use std::io;
use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;

/// Installe l'abonné global. Le garde rendu vide le tampon à sa destruction :
/// à garder vivant jusqu'à la fin de `main`.
pub fn init(logs_dir: &Path) -> io::Result<WorkerGuard> {
    // `rolling::daily` panique s'il ne peut pas créer le dossier.
    std::fs::create_dir_all(logs_dir)?;
    let (writer, guard) =
        tracing_appender::non_blocking(tracing_appender::rolling::daily(logs_dir, "daemon.log"));
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .init();
    Ok(guard)
}
