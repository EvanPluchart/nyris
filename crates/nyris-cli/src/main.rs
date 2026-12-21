//! `nyris` : commandes en ligne du démon Nyris.

use std::error::Error;
use std::future::Future;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};
use nyris_protocol::term::{logical_lines, modes::ALT_SCREEN};
use nyris_protocol::v1::{self, ClientKind};
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, TerminalUpdate, connect, ensure_daemon};
use nyris_runtime::layout;
use serde_json::{Value, json};
use tokio::time::timeout;

/// Délai accordé à une requête du démon (R22) ; la connexion est abandonnée
/// s'il expire. `Shutdown` attend en plus la fermeture de la connexion (5 s).
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(10);
/// Attente de l'attachement du pty-host par un démon tout juste lancé.
const PTY_HOST_WAIT: Duration = Duration::from_secs(2);
/// Création d'un terminal : le démon attend jusqu'à 5 s un pty-host absent, puis le lancement.
const CREATE_TIMEOUT: Duration = Duration::from_secs(10);
/// Instantané d'un terminal : un terminal en restauration ne répond qu'une fois restauré.
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Frappe refusée `busy` (file pleine, shell en relance : jusqu'à 5 s au démarrage du démon) :
/// réessayée pendant ce temps au plus.
const BUSY_WAIT: Duration = Duration::from_secs(5);
/// Écritures de la disposition par `term new`, une autre écriture venue entre la lecture et chacune.
const LAYOUT_TRIES: usize = 3;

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
    /// Pilote les terminaux du démon (agents, scripts)
    Term {
        #[command(subcommand)]
        action: TermCommand,
    },
}

#[derive(Subcommand)]
enum TermCommand {
    /// Ouvre un shell dans DOSSIER (dossier courant par défaut) et affiche son identifiant
    New {
        #[arg(value_name = "DOSSIER")]
        dir: Option<PathBuf>,
        /// Hors disposition : visible par `nyris term list` seulement
        #[arg(long)]
        background: bool,
        /// Sortie lisible par une machine (JSON)
        #[arg(long)]
        json: bool,
    },
    /// Liste les terminaux
    List {
        /// Sortie lisible par une machine (JSON)
        #[arg(long)]
        json: bool,
    },
    /// Envoie TEXTE au terminal, tel quel
    Send {
        id: String,
        #[arg(value_name = "TEXTE", allow_hyphen_values = true)]
        text: String,
        /// Ajoute la touche Entrée (`\r`)
        #[arg(long)]
        enter: bool,
    },
    /// Affiche le texte visible du terminal, en lignes logiques : une ligne repliée par l'écran est
    /// recollée, le nombre de lignes n'est donc pas celui des rangées de l'écran
    Read {
        id: String,
        /// Seulement les N dernières lignes (lignes vides du bas retirées, celles du milieu gardées)
        #[arg(long, value_name = "N")]
        lines: Option<usize>,
        /// L'historique d'abord, puis l'écran. Sans elle, la première ligne affichée peut n'être que
        /// la fin d'une ligne repliée commencée dans l'historique
        #[arg(long)]
        scrollback: bool,
    },
    /// Arrête le terminal (SIGHUP), puis l'oublie une fois sorti ; déjà sorti, il est oublié aussitôt
    Kill { id: String },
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
            eprintln!("nyris : {}", printable(&e.to_string()));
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
        Command::Term { action } => term(&paths, action).await,
    }
}

async fn status(paths: &Paths, json: bool) -> Result<(), Box<dyn Error>> {
    let conn = ensure_daemon(paths, ClientKind::Cli).await?;
    // Abonné avant `status()` : aucun changement d'état du pty-host n'échappe.
    let mut events = conn.events();
    let mut status = within(REQUEST_TIMEOUT, conn.status()).await?;
    if !status.pty_host_alive {
        // Le démon s'attache au pty-host en arrière-plan et l'annonce.
        let attached = timeout(PTY_HOST_WAIT, async {
            loop {
                match events.recv().await {
                    Ok(v1::Event {
                        kind: Some(v1::event::Kind::PtyHostState(state)),
                    }) if state.alive => return true,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return false,
                    _ => {}
                }
            }
        });
        status.pty_host_alive = attached.await.unwrap_or(false);
    }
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

async fn term(paths: &Paths, action: TermCommand) -> Result<(), Box<dyn Error>> {
    let conn = ensure_daemon(paths, ClientKind::Cli).await?;
    match action {
        TermCommand::New {
            dir,
            background,
            json,
        } => {
            // Chemin absolu : le démon et le pty-host ne partagent pas le dossier courant de la CLI.
            let dir = std::path::absolute(match dir {
                Some(dir) => dir,
                None => std::env::current_dir()?,
            })?;
            if !dir.is_dir() {
                return Err(format!("dossier introuvable : {}", dir.display()).into());
            }
            let cwd = dir
                .to_str()
                .ok_or("chemin du dossier non UTF-8")?
                .to_owned();
            // Lue avant la création : une disposition illisible n'est jamais écrasée.
            let layout = if background {
                None
            } else {
                let layout = within(REQUEST_TIMEOUT, conn.layout_get()).await?;
                layout::parse(&layout.tree_json)?;
                Some(layout)
            };
            let create = v1::TerminalCreate {
                cwd,
                background,
                ..Default::default()
            };
            let id = within(CREATE_TIMEOUT, conn.terminal_create(create)).await?;
            if let Some(layout) = layout {
                let conn = &conn;
                let get = || within(REQUEST_TIMEOUT, conn.layout_get());
                let set = |tree: String, version| async move {
                    within(REQUEST_TIMEOUT, conn.layout_set(&tree, Some(version))).await
                };
                if let Err(e) = add_to_layout(&id, layout, get, set).await {
                    // Le terminal existe : son identifiant permet de le retrouver (ou de le tuer).
                    let id = printable(&id);
                    return Err(
                        format!("terminal {id} créé, disposition non mise à jour : {e}").into(),
                    );
                }
            }
            if json {
                println!("{}", json!({ "terminal_id": id }));
            } else {
                println!("{}", printable(&id));
            }
        }
        TermCommand::List { json } => {
            let items = within(REQUEST_TIMEOUT, conn.terminal_list()).await?;
            if json {
                let items: Vec<Value> = items
                    .iter()
                    .map(|t| {
                        json!({
                            "terminal_id": t.terminal_id,
                            "cwd": t.cwd,
                            "title": t.title,
                            "pid": t.pid,
                            "exited": t.exited,
                            "exit_code": t.exit_code,
                            "background": t.background,
                            "shell_ready": t.shell_ready,
                        })
                    })
                    .collect();
                println!("{}", Value::from(items));
                return Ok(());
            }
            for t in &items {
                println!("{}", list_line(t));
            }
        }
        TermCommand::Send { id, text, enter } => {
            let mut data = text.into_bytes();
            if enter {
                // Ce qu'envoie la touche Entrée d'un terminal.
                data.push(b'\r');
            }
            let send = retry_busy(BUSY_WAIT, || conn.terminal_input(&id, &data));
            within(REQUEST_TIMEOUT + BUSY_WAIT, send).await?;
        }
        TermCommand::Read {
            id,
            lines,
            scrollback,
        } => {
            // Attaché en 0×0 : ni vue ni pilote. Le flux lâché envoie `TerminalDetach`.
            let snapshot = within(READ_TIMEOUT, async {
                let mut stream = conn.terminal_attach(&id, 0, 0).await?;
                match stream.next().await {
                    Some(TerminalUpdate::Snapshot(s)) => Ok(s),
                    _ => Err(ClientError::Protocol(format!(
                        "terminal {id} : flux fermé avant l'instantané"
                    ))),
                }
            })
            .await?;
            let mut text = screen_text(&snapshot, scrollback);
            if let Some(n) = lines {
                text.drain(..text.len().saturating_sub(n));
            }
            for line in text {
                println!("{line}");
            }
        }
        TermCommand::Kill { id } => within(REQUEST_TIMEOUT, conn.terminal_kill(&id)).await?,
    }
    Ok(())
}

/// Ligne de `term list` : identifiant, état, dossier, séparés par des tabulations.
fn list_line(t: &v1::TerminalInfo) -> String {
    let state = match (t.exited, t.exit_code) {
        (false, _) => "vivant".to_owned(),
        (true, Some(code)) => format!("sorti ({code})"),
        (true, None) => "sorti".to_owned(),
    };
    let background = if t.background { ", arrière-plan" } else { "" };
    format!(
        "{}\t{state}{background}\t{}",
        printable(&t.terminal_id),
        printable(&t.cwd)
    )
}

/// `text` aux caractères de contrôle échappés (`\u{1b}`, `\n`, `\t`…) : une chaîne venue d'un terminal
/// (dossier par OSC 7 ou inspection, texte de l'écran) ne pilote pas le terminal de l'utilisateur et
/// ne forge pas de ligne dans une sortie qu'un agent analyse.
// ponytail: `\` tel quel (chemins Windows lisibles) ; un nom contenant `\u{1b}` se lit comme un ESC échappé.
fn printable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// Lignes logiques de l'écran actif (historique d'abord si `scrollback`) : rangées repliées recollées,
/// blancs de fin coupés, lignes vides du bas retirées.
fn screen_text(s: &v1::TerminalSnapshot, scrollback: bool) -> Vec<String> {
    let grid = if s.modes & ALT_SCREEN != 0 {
        &s.alt
    } else {
        &s.primary
    };
    let empty = v1::TerminalGrid::default();
    let grid = grid.as_ref().unwrap_or(&empty);
    // Historique : du plus récent au plus ancien dans l'instantané.
    let history = grid.scrollback.iter().rev().filter(|_| scrollback);
    let rows: Vec<v1::Row> = history.chain(&grid.rows).cloned().collect();
    let mut lines: Vec<String> = logical_lines(&rows, s.cols as usize)
        .iter()
        .map(|l| printable(l))
        .collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// `request` réessayée tant que le démon répond `busy` (attente doublée de 10 à 200 ms), `limit` au
/// plus ; ensuite, la dernière réponse.
async fn retry_busy<F: Future<Output = Result<(), ClientError>>>(
    limit: Duration,
    mut request: impl FnMut() -> F,
) -> Result<(), ClientError> {
    let deadline = tokio::time::Instant::now() + limit;
    let mut wait = Duration::from_millis(10);
    loop {
        match request().await {
            Err(ClientError::Daemon(e))
                if e.code == "busy" && tokio::time::Instant::now() + wait < deadline =>
            {
                tokio::time::sleep(wait).await;
                wait = (wait * 2).min(Duration::from_millis(200));
            }
            r => return r,
        }
    }
}

/// `id` ajouté à la disposition `layout` et écrit à sa version ; refusé (`conflict` : un autre client
/// l'a changée entre-temps), relue et réessayé, `LAYOUT_TRIES` fois en tout.
async fn add_to_layout<G, S>(
    id: &str,
    mut layout: v1::Layout,
    mut get: impl FnMut() -> G,
    mut set: impl FnMut(String, u64) -> S,
) -> Result<(), Box<dyn Error>>
where
    G: Future<Output = Result<v1::Layout, Box<dyn Error>>>,
    S: Future<Output = Result<u64, Box<dyn Error>>>,
{
    let mut tries = 1;
    loop {
        let tree = layout::to_json(&layout::add_pane(layout::parse(&layout.tree_json)?, id));
        match set(tree, layout.version).await {
            Err(e) if tries < LAYOUT_TRIES && is_conflict(e.as_ref()) => {
                tries += 1;
                layout = get().await?;
            }
            r => return r.map(drop),
        }
    }
}

fn is_conflict(e: &(dyn Error + 'static)) -> bool {
    matches!(e.downcast_ref(), Some(ClientError::Daemon(e)) if e.code == "conflict")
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

#[cfg(test)]
mod tests {
    use super::*;

    fn busy() -> ClientError {
        ClientError::Daemon(v1::Error {
            code: "busy".into(),
            ..Default::default()
        })
    }

    #[tokio::test]
    async fn busy_is_retried_then_reported() {
        let mut calls = 0;
        let r = retry_busy(Duration::from_secs(5), || {
            calls += 1;
            let r = if calls < 3 { Err(busy()) } else { Ok(()) };
            async move { r }
        })
        .await;
        assert!(r.is_ok());
        assert_eq!(calls, 3);
        let r = retry_busy(Duration::from_millis(50), || async { Err(busy()) }).await;
        assert!(matches!(r, Err(ClientError::Daemon(e)) if e.code == "busy"));
    }

    fn conflict() -> Box<dyn Error> {
        ClientError::Daemon(v1::Error {
            code: "conflict".into(),
            ..Default::default()
        })
        .into()
    }

    fn stored(tree: serde_json::Value, version: u64) -> v1::Layout {
        v1::Layout {
            tree_json: tree.to_string(),
            version,
            ..Default::default()
        }
    }

    /// Une autre écriture (`x` ajouté par l'app) entre la lecture et l'écriture : refusée, relue,
    /// réécrite à la nouvelle version ; les deux panneaux finissent dans l'arbre. Toujours refusée :
    /// 3 essais, puis l'erreur.
    #[tokio::test]
    async fn term_new_retries_on_conflict() {
        let first = stored(json!({"terminal": "a", "active": true}), 1);
        let moved = stored(
            json!({"split": "h", "children": [{"terminal": "a"}, {"terminal": "x", "active": true}]}),
            2,
        );
        let mut sets = Vec::new();
        let get = || {
            let moved = moved.clone();
            async move { Ok(moved) }
        };
        let set = |tree: String, version| {
            sets.push((tree, version));
            let r = if version == 1 { Err(conflict()) } else { Ok(3) };
            async move { r }
        };
        add_to_layout("n", first.clone(), get, set).await.unwrap();
        assert_eq!(sets.len(), 2);
        assert_eq!(sets[1].1, 2);
        let tree = layout::parse(&sets[1].0).unwrap().unwrap();
        assert_eq!(tree.panes(), ["a", "x", "n"]);
        assert_eq!(tree.active(), Some("n"));

        let mut calls = 0;
        let get = || {
            let first = first.clone();
            async move { Ok(first) }
        };
        let set = |_, _| {
            calls += 1;
            async { Err::<u64, _>(conflict()) }
        };
        let err = add_to_layout("n", first.clone(), get, set)
            .await
            .unwrap_err();
        assert!(is_conflict(err.as_ref()), "{err}");
        assert_eq!(calls, LAYOUT_TRIES);
    }

    #[test]
    fn list_line_escapes_controls() {
        let t = v1::TerminalInfo {
            terminal_id: "id".into(),
            cwd: "/tmp/\x1b]0;x\x07\n\tfake".into(),
            ..Default::default()
        };
        let line = list_line(&t);
        assert_eq!(line, "id\tvivant\t/tmp/\\u{1b}]0;x\\u{7}\\n\\tfake");
        assert_eq!(printable(r"C:\Users\x"), r"C:\Users\x");
        assert!(
            !line.chars().any(|c| c.is_control() && c != '\t'),
            "{line:?}"
        );
        assert_eq!(line.matches('\t').count(), 2);
    }

    fn run(text: &str, widths: &[u8]) -> v1::StyleRun {
        v1::StyleRun {
            text: text.into(),
            widths: widths.to_vec(),
            ..Default::default()
        }
    }

    fn row(text: &str, wrapped: bool) -> v1::Row {
        v1::Row {
            runs: vec![run(text, &[])],
            wrapped,
            ..Default::default()
        }
    }

    /// Rangées repliées recollées (historique compris, à travers la limite de l'écran), espaces au
    /// point de repli gardés, blancs de fin et lignes vides du bas retirés, C1 échappé.
    #[test]
    fn screen_text_joins_wrapped_rows() {
        let snapshot = v1::TerminalSnapshot {
            cols: 9,
            primary: Some(v1::TerminalGrid {
                // Du plus récent au plus ancien.
                scrollback: vec![row("host$ ech", true), row("ancienne", false)],
                rows: vec![
                    row("o sans-entree  ", false),
                    row("", false),
                    // Espace de fin omise (cellule vide) : rendue par la largeur de l'écran.
                    row("un mot", true),
                    row("coupé----", true),
                    row("a\u{9b}31m  ", false),
                    row("", false),
                    row("", false),
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            screen_text(&snapshot, false),
            ["o sans-entree", "", "un mot   coupé----a\\u{9b}31m"]
        );
        assert_eq!(
            screen_text(&snapshot, true),
            [
                "ancienne",
                "host$ echo sans-entree",
                "",
                "un mot   coupé----a\\u{9b}31m"
            ]
        );
    }
}
