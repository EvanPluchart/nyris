//! Hôte des terminaux de Nyris : processus détaché qui détient les PTY, publie
//! son propre socket (`pty-host-v1`, dans le dossier privé de `NYRIS_HOME`) et
//! survit au démon. Il garde les octets de chaque PTY jusqu'à l'accusé du
//! client et se retire seul après 60 s sans PTY ni client
//! (`NYRIS_PTY_HOST_IDLE_MS` pour un autre délai).
//!
//! `--stdio` : chemin J0, réponses aux `Ping` sur stdin/stdout jusqu'à l'EOF,
//! gardé tant que le démon lance le pty-host en enfant (J2a, tâche 5).

mod retention;
mod server;
mod session;
#[cfg(unix)]
mod unix_pty;
#[cfg(any(windows, test))]
mod windows_conpty;

use std::process::ExitCode;
use std::time::Duration;

use nyris_protocol::v1::{Pong, PtyHostFrame, pty_host_frame::Kind};
use nyris_protocol::{read_frame, write_frame};
use nyris_runtime::Paths;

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
    if std::env::args().any(|a| a == "--stdio") {
        runtime.block_on(stdio());
        return ExitCode::SUCCESS;
    }
    let idle = std::env::var("NYRIS_PTY_HOST_IDLE_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map_or(IDLE_EXIT, Duration::from_millis);
    let served = Paths::resolve()
        .map_err(server::HostError::from)
        .and_then(|paths| runtime.block_on(server::run(paths, idle)));
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(server::HostError::AlreadyRunning) => {
            println!("pty-host déjà lancé");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("nyris-pty-host : {e}");
            ExitCode::FAILURE
        }
    }
}

async fn stdio() {
    let mut stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    while let Ok(Some(frame)) = read_frame::<_, PtyHostFrame>(&mut stdin).await {
        if let Some(Kind::Ping(ping)) = frame.kind {
            let pong = PtyHostFrame {
                kind: Some(Kind::Pong(Pong { nonce: ping.nonce })),
            };
            if write_frame(&mut stdout, &pong).await.is_err() {
                break;
            }
        }
    }
}
