//! `nyris` : commandes en ligne du démon Nyris.

use std::error::Error;
use std::future::Future;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};
use nyris_protocol::v1::ClientKind;
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, connect, ensure_daemon};
use tokio::time::timeout;

/// Délai accordé à une requête du démon (R22) ; la connexion est abandonnée
/// s'il expire. `Shutdown` attend en plus la fermeture de la connexion (5 s).
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Parser)]
#[command(
    name = "nyris",
    version,
    about = "Interface en ligne de commande de Nyris"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Affiche l'état du démon, qu'il démarre au besoin
    Status {
        /// Sortie lisible par une machine (JSON)
        #[arg(long)]
        json: bool,
    },
    /// Gère le démon
    Daemon {
        #[command(subcommand)]
        action: DaemonCommand,
    },
}

#[derive(Subcommand)]
enum DaemonCommand {
    /// Arrête le démon, sans le démarrer s'il ne tourne pas
    Stop,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run(Cli::parse()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nyris : {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<(), Box<dyn Error>> {
    let paths = Paths::resolve()?;
    match cli.command {
        Command::Status { json } => status(&paths, json).await,
        Command::Daemon {
            action: DaemonCommand::Stop,
        } => stop(&paths).await,
    }
}

async fn status(paths: &Paths, json: bool) -> Result<(), Box<dyn Error>> {
    let mut conn = ensure_daemon(paths, ClientKind::Cli).await?;
    let status = within(REQUEST_TIMEOUT, conn.status()).await?;
    let client_version = env!("CARGO_PKG_VERSION");
    if json {
        println!(
            "{}",
            serde_json::json!({
                "client_version": client_version,
                "daemon_version": status.daemon_version,
                "protocol_version": status.protocol_version,
                "pid": status.pid,
                "host_id": status.host_id,
                "pty_host_alive": status.pty_host_alive,
            })
        );
    } else {
        println!(
            "nyris {client_version} · démon {} · protocole {}",
            status.daemon_version, status.protocol_version
        );
        println!("pid : {}", status.pid);
        println!("host id : {}", status.host_id);
        let terminals = if status.pty_host_alive {
            "prêt"
        } else {
            "indisponible"
        };
        println!("terminaux : {terminals}");
    }
    Ok(())
}

async fn stop(paths: &Paths) -> Result<(), Box<dyn Error>> {
    match connect(paths, ClientKind::Cli).await {
        Ok(conn) => {
            within(SHUTDOWN_TIMEOUT, conn.shutdown()).await?;
            println!("démon arrêté");
        }
        Err(ClientError::NotRunning) => println!("démon déjà arrêté"),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

/// Attend `request` au plus `limit` ; au-delà, elle est abandonnée avec sa connexion.
async fn within<T>(
    limit: Duration,
    request: impl Future<Output = Result<T, ClientError>>,
) -> Result<T, Box<dyn Error>> {
    match timeout(limit, request).await {
        Ok(result) => Ok(result?),
        Err(_) => Err(format!("le démon ne répond pas après {} s", limit.as_secs()).into()),
    }
}
