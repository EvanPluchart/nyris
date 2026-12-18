//! `nyris` : commandes en ligne du démon Nyris.

use std::error::Error;
use std::future::Future;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};
use nyris_protocol::v1::{self, ClientKind};
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, TerminalUpdate, connect, ensure_daemon};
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
/// `TermMode::ALT_SCREEN` d'alacritty.
const ALT_SCREEN: u32 = 1 << 12;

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
            // ponytail: lecture, puis écriture sans verrou : une disposition écrite par l'app entre les
            // deux est perdue ; une requête de modification atomique au démon si cela arrive.
            let layout = if background {
                None
            } else {
                Some(parse_layout(
                    &within(REQUEST_TIMEOUT, conn.layout_get()).await?,
                )?)
            };
            let create = v1::TerminalCreate {
                cwd,
                background,
                ..Default::default()
            };
            let id = within(CREATE_TIMEOUT, conn.terminal_create(create)).await?;
            if let Some(tree) = layout {
                let tree = add_pane(tree, &id).to_string();
                if let Err(e) = within(REQUEST_TIMEOUT, conn.layout_set(&tree)).await {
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
            within(REQUEST_TIMEOUT, conn.terminal_input(&id, &data)).await?;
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

/// Disposition enregistrée ; `None` si vide. Illisible ou de forme inconnue : erreur, pour ne jamais
/// l'écraser.
fn parse_layout(tree: &str) -> Result<Option<Value>, String> {
    if tree.trim().is_empty() {
        return Ok(None);
    }
    let unreadable = |why: String| format!("disposition illisible, laissée telle quelle : {why}");
    let tree: Value = serde_json::from_str(tree).map_err(|e| unreadable(e.to_string()))?;
    match active_panes(&tree) {
        Some(0 | 1) => Ok(Some(tree)),
        Some(_) => Err(unreadable("plusieurs panneaux actifs".into())),
        None => Err(unreadable("forme inattendue".into())),
    }
}

/// Nombre de panneaux actifs sous `node` ; `None` s'il n'a pas la forme d'un arbre de disposition :
/// panneau `{"terminal": "<id>", "active"?: bool}`, ou scission `{"split": "h"|"v", "children":
/// [nœuds…]}` d'au moins un enfant (une scission vide ne montre rien : l'app n'en écrit pas). Les
/// autres clés sont permises (réglages futurs de l'app, comme les proportions).
fn active_panes(node: &Value) -> Option<usize> {
    let node = node.as_object()?;
    if let Some(terminal) = node.get("terminal") {
        terminal.as_str().filter(|_| !node.contains_key("split"))?;
        return match node.get("active") {
            None => Some(0),
            Some(active) => active.as_bool().map(usize::from),
        };
    }
    let split = node.get("split")?.as_str()?;
    let children = node.get("children")?.as_array()?;
    if !matches!(split, "h" | "v") || children.is_empty() || node.contains_key("active") {
        return None;
    }
    children.iter().map(active_panes).sum()
}

/// `tree` (arbre de l'app : `{"split":"h|v","children":[…]}` ou `{"terminal":"<id>"}`, `h` = côte à
/// côte, panneau actif marqué `"active": true`) avec le terminal `id` à droite du panneau actif ; il
/// devient le panneau actif. Sans arbre, il en devient la racine.
fn add_pane(tree: Option<Value>, id: &str) -> Value {
    let pane = json!({ "terminal": id, "active": true });
    let Some(mut root) = tree else {
        return pane;
    };
    if !insert_right(&mut root, &pane) {
        // Aucun panneau actif : à droite de tout.
        root = json!({ "split": "h", "children": [root, pane] });
    }
    root
}

/// Place `pane` à droite du panneau actif de `node`, qui cesse de l'être ; faux sans panneau actif.
fn insert_right(node: &mut Value, pane: &Value) -> bool {
    if take_active(node) {
        *node = json!({ "split": "h", "children": [node.take(), pane] });
        return true;
    }
    let side_by_side = node["split"] == "h";
    let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
        return false;
    };
    for i in 0..children.len() {
        // Déjà dans une rangée : un frère de plus plutôt qu'une rangée imbriquée.
        if side_by_side && take_active(&mut children[i]) {
            children.insert(i + 1, pane.clone());
            return true;
        }
        if insert_right(&mut children[i], pane) {
            return true;
        }
    }
    false
}

/// Retire la marque `active` de `node` ; vrai s'il était actif.
fn take_active(node: &mut Value) -> bool {
    node.as_object_mut().and_then(|o| o.remove("active")) == Some(Value::Bool(true))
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
    let mut lines = Vec::new();
    let mut line = String::new();
    for row in history.chain(&grid.rows) {
        line.push_str(&row_text(row));
        if row.wrapped {
            // Rangée repliée : pleine jusqu'au bout. Ses cellules vides de fin, omises dans
            // l'instantané, sont des espaces de la ligne (repli sur une espace).
            let cells: usize = row
                .runs
                .iter()
                .map(|r| match r.widths.len() {
                    0 => r.text.chars().count(),
                    n => n,
                })
                .sum();
            let missing = (s.cols as usize).saturating_sub(cells);
            line.extend(std::iter::repeat_n(' ', missing));
        } else {
            lines.push(printable(line.trim_end()));
            line.clear();
        }
    }
    if !line.is_empty() {
        lines.push(printable(line.trim_end()));
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// Texte brut d'une rangée, sans les cellules d'espacement des caractères larges.
fn row_text(row: &v1::Row) -> String {
    let mut text = String::new();
    for run in &row.runs {
        if run.widths.is_empty() {
            text.push_str(&run.text);
            continue;
        }
        // Un octet par cellule : bits 0–1 la largeur (2, 3 : espacement), bits 2–7 le nombre de
        // caractères de largeur nulle qui suivent le sien.
        let mut chars = run.text.chars();
        for &w in &run.widths {
            let cell = chars.by_ref().take(1 + usize::from(w >> 2));
            if w & 3 < 2 {
                text.extend(cell);
            } else {
                cell.for_each(drop);
            }
        }
    }
    text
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

    #[test]
    fn add_pane_splits_right_of_active() {
        assert_eq!(
            add_pane(None, "a"),
            json!({ "terminal": "a", "active": true })
        );
        // Panneau actif dans une colonne : il est scindé en rangée.
        let tree = json!({ "split": "v", "children": [
            { "terminal": "a" },
            { "terminal": "b", "active": true },
        ]});
        assert_eq!(
            add_pane(Some(tree), "c"),
            json!({ "split": "v", "children": [
                { "terminal": "a" },
                { "split": "h", "children": [
                    { "terminal": "b" },
                    { "terminal": "c", "active": true },
                ]},
            ]})
        );
        // Aucun panneau actif : à droite de tout.
        assert_eq!(
            add_pane(Some(json!({ "terminal": "a" })), "b"),
            json!({ "split": "h", "children": [
                { "terminal": "a" },
                { "terminal": "b", "active": true },
            ]})
        );
        assert_eq!(parse_layout("").unwrap(), None);
    }

    #[test]
    fn parse_layout_rejects_unknown_shapes() {
        let two_active = r#"{"split":"h","children":[{"terminal":"a","active":true},
            {"terminal":"b","active":true}]}"#;
        for tree in [
            "{",
            "null",
            "{}",
            "[]",
            r#"{"type":"row"}"#,
            two_active,
            r#"{"split":"h","children":[]}"#,
            r#"{"split":"x","children":[{"terminal":"a"}]}"#,
            r#"{"terminal":1}"#,
            r#"{"terminal":"a","active":"oui"}"#,
            r#"{"split":"h","active":true,"children":[{"terminal":"a"}]}"#,
        ] {
            let err = parse_layout(tree).expect_err(tree);
            assert!(err.starts_with("disposition illisible"), "{err}");
        }
        let tree = r#"{"split":"v","ratio":0.5,"children":[{"terminal":"a"},
            {"split":"h","children":[{"terminal":"b","active":true}]}]}"#;
        assert!(parse_layout(tree).unwrap().is_some());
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
        }
    }

    #[test]
    fn row_text_drops_wide_spacers() {
        let row = v1::Row {
            runs: vec![
                run("日 本  e\u{301}", &[1, 2, 1, 2, 0, 4]),
                run("ok   ", &[]),
            ],
            wrapped: false,
        };
        assert_eq!(row_text(&row), "日本 e\u{301}ok   ");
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
