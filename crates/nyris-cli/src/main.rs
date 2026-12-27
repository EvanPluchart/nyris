//! `nyris` : commandes en ligne du démon Nyris.

use std::error::Error;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

mod hook;

use clap::{Parser, Subcommand, ValueEnum};
use nyris_protocol::term::{logical_lines, modes::ALT_SCREEN};
use nyris_protocol::v1::{self, ClientKind};
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, Connection, TerminalUpdate, connect, ensure_daemon};
use nyris_runtime::layout::{self, Axis};
use nyris_runtime::tabs;
use serde_json::{Map, Value, json};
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
/// `project add` : au-dessus des 15 s que le démon accorde à git.
const ADD_TIMEOUT: Duration = Duration::from_secs(20);
/// `project import-orca` : copie et lecture de l'état d'Orca, puis relecture git des dépôts importés.
const IMPORT_TIMEOUT: Duration = Duration::from_secs(60);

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
    /// Gère les projets déclarés au démon
    Project {
        #[command(subcommand)]
        action: ProjectCommand,
    },
}

#[derive(Subcommand)]
enum ProjectCommand {
    /// Liste les projets et leurs espaces de travail
    List {
        /// Sortie lisible par une machine (JSON)
        #[arg(long)]
        json: bool,
    },
    /// Déclare le dépôt git CHEMIN (ou le dossier, avec `--folder`) et affiche son identifiant
    Add {
        #[arg(value_name = "CHEMIN")]
        path: PathBuf,
        /// Simple dossier, sans git
        #[arg(long)]
        folder: bool,
        /// Sortie lisible par une machine (JSON)
        #[arg(long)]
        json: bool,
    },
    /// Oublie le projet ; ses fichiers restent sur le disque, ses terminaux sont fermés
    Rm { id: String },
    /// Importe les projets, groupes et espaces d'Orca
    ImportOrca {
        /// Montre ce qui serait importé, sans rien écrire
        #[arg(long)]
        dry_run: bool,
        /// Dossier de données d'Orca (celui du système par défaut)
        #[arg(long, value_name = "DOSSIER")]
        from: Option<PathBuf>,
        /// Sortie lisible par une machine (JSON)
        #[arg(long)]
        json: bool,
    },
}

/// Sens d'une scission, `nyris term new --split`.
#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
enum Split {
    /// À droite du panneau actif
    Right,
    /// Sous le panneau actif
    Down,
}

#[derive(Subcommand)]
enum TermCommand {
    /// Ouvre un shell dans DOSSIER (dossier courant par défaut), en nouvel onglet, et affiche son
    /// identifiant
    New {
        #[arg(value_name = "DOSSIER")]
        dir: Option<PathBuf>,
        /// Hors disposition : visible par `nyris term list` seulement
        #[arg(long)]
        background: bool,
        /// Dans l'espace de travail ID (dossier de l'espace par défaut), ajouté à sa disposition
        #[arg(long, value_name = "ID", conflicts_with = "background")]
        workspace: Option<String>,
        /// Dans l'onglet actif, à côté du panneau actif, au lieu d'un nouvel onglet
        #[arg(long, value_enum, value_name = "SENS", conflicts_with = "background")]
        split: Option<Split>,
        /// Titre du nouvel onglet (sans effet face à un démon sans onglets)
        #[arg(
            long,
            value_name = "TITRE",
            conflicts_with_all = ["split", "background"]
        )]
        title: Option<String>,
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

fn main() -> ExitCode {
    // `nyris hook …` (cachée, J6a) : avant clap, qui sortirait avec 2 sur un argument inconnu ; rien sur
    // stdout ni stderr, même une panique ; toujours 0.
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == "hook") {
        std::panic::set_hook(Box::new(|_| {}));
        let args: Vec<_> = args.collect();
        let _ = std::panic::catch_unwind(move || hook::run(args));
        return ExitCode::SUCCESS;
    }
    let cli = Cli::parse();
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("nyris : {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run(cli)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nyris : {}", printable(&in_french(e.as_ref())));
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
        Command::Project { action } => project(&paths, action).await,
    }
}

/// Attente du démon après laquelle la CLI dit qu'il démarre : `ensure_daemon` l'attend jusqu'à 30 s
/// tant qu'il vit (machine lente).
const STARTING_NOTICE: Duration = Duration::from_secs(5);

/// `ensure_daemon`, avec « Démarrage du démon… » sur stderr passé `STARTING_NOTICE`.
async fn daemon(paths: &Paths) -> Result<Connection, ClientError> {
    let ensure = ensure_daemon(paths, ClientKind::Cli);
    noted_after(STARTING_NOTICE, ensure, || eprintln!("Démarrage du démon…")).await
}

/// `work`, et `note` une fois s'il dure plus de `after`.
async fn noted_after<T>(after: Duration, work: impl Future<Output = T>, note: impl FnOnce()) -> T {
    let mut work = std::pin::pin!(work);
    match timeout(after, &mut work).await {
        Ok(done) => done,
        Err(_) => {
            note();
            work.await
        }
    }
}

async fn status(paths: &Paths, json: bool) -> Result<(), Box<dyn Error>> {
    let conn = daemon(paths).await?;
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
    let live = terminals_live(&status, conn.supports(nyris_protocol::CAP_LAYOUT_TABS));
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
                "resident_bytes": status.resident_bytes,
                "terminals_live": live,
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
        // Mo = octets / 1 048 576 arrondis, comme la barre d'état ; 0 : inconnue, ligne omise.
        if status.resident_bytes > 0 {
            let mo = (status.resident_bytes + (1 << 19)) >> 20;
            println!("Mémoire du démon : {mo} Mo");
        }
        println!("Terminaux vivants : {}", live_text(live));
    }
    Ok(())
}

/// Terminaux vivants, connus d'un démon `layout.tabs.v1` (`Status` 8 livré avec lui) ; d'un plus
/// ancien, inconnus (`None`, `null` en JSON) : son 0 ne compte rien.
fn terminals_live(status: &v1::Status, known: bool) -> Option<u32> {
    known.then_some(status.terminals_live)
}

fn live_text(live: Option<u32>) -> String {
    live.map_or_else(|| "inconnu".into(), |n| n.to_string())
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
    let conn = daemon(paths).await?;
    match action {
        TermCommand::New {
            dir,
            background,
            workspace,
            split,
            title,
            json,
        } => {
            if workspace.is_some() && !conn.supports(nyris_protocol::CAP_LAYOUT_WORKSPACE) {
                return Err(
                    "ce démon ne gère pas les espaces de travail (layout.workspace.v1) : \
                            l'arrêter (nyris daemon stop) pour lancer la version installée"
                        .into(),
                );
            }
            // Dans un espace, sans DOSSIER : `cwd` vide, le démon prend le dossier de l'espace.
            let dir = match dir {
                Some(dir) => Some(dir),
                None if workspace.is_some() => None,
                None => Some(std::env::current_dir()?),
            };
            let cwd = match dir {
                Some(dir) => existing_dir(dir)?,
                None => String::new(),
            };
            // Disposition principale (sans nom, comme avant), ou celle de l'espace.
            let name = workspace
                .as_deref()
                .map_or_else(String::new, layout::workspace_layout);
            let tabs = conn.supports(nyris_protocol::CAP_LAYOUT_TABS);
            // Lue et essayée avant la création : une disposition illisible, trop récente ou v2 face à
            // un démon sans onglets n'est jamais écrasée (ni un espace inconnu doté d'un terminal
            // orphelin).
            let layout = if background {
                None
            } else {
                let layout = within(REQUEST_TIMEOUT, conn.layout_get_in(&name)).await?;
                next_doc(&layout.tree_json, "probe", split, title.as_deref(), tabs)?;
                Some(layout)
            };
            let create = v1::TerminalCreate {
                cwd,
                background,
                workspace_id: workspace.unwrap_or_default(),
                tab_title: title.clone().unwrap_or_default(),
                ..Default::default()
            };
            let id = within(CREATE_TIMEOUT, conn.terminal_create(create)).await?;
            if let Some(layout) = layout {
                let (conn, name) = (&conn, name.as_str());
                let get = || within(REQUEST_TIMEOUT, conn.layout_get_in(name));
                let set = |tree: String, version| async move {
                    within(
                        REQUEST_TIMEOUT,
                        conn.layout_set_in(name, &tree, Some(version)),
                    )
                    .await
                };
                if let Err(e) =
                    add_to_layout(&id, split, title.as_deref(), tabs, layout, get, set).await
                {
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
                            "workspace_id": t.workspace_id,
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

/// `dir` rendu absolu (le démon et le pty-host ne partagent pas le dossier courant de la CLI) ; il
/// doit exister.
fn existing_dir(dir: PathBuf) -> Result<String, Box<dyn Error>> {
    let dir = std::path::absolute(dir)?;
    if !dir.is_dir() {
        return Err(format!("dossier introuvable : {}", dir.display()).into());
    }
    Ok(dir
        .to_str()
        .ok_or("chemin du dossier non UTF-8")?
        .to_owned())
}

async fn project(paths: &Paths, action: ProjectCommand) -> Result<(), Box<dyn Error>> {
    let conn = daemon(paths).await?;
    match action {
        ProjectCommand::List { json } => {
            let snapshot = within(REQUEST_TIMEOUT, conn.project_list()).await?;
            if json {
                println!("{}", snapshot_json(&snapshot));
            } else {
                for line in snapshot_lines(&snapshot) {
                    println!("{line}");
                }
            }
        }
        ProjectCommand::Add { path, folder, json } => {
            let path = existing_dir(path)?;
            let created = within(ADD_TIMEOUT, conn.project_add(&path, folder)).await?;
            if json {
                let out =
                    json!({ "project_id": created.id, "already_known": created.already_known });
                println!("{out}");
            } else if created.already_known {
                println!("{} (déjà déclaré)", printable(&created.id));
            } else {
                println!("{}", printable(&created.id));
            }
        }
        ProjectCommand::Rm { id } => {
            // Ses terminaux sont fermés avant la réponse.
            within(CREATE_TIMEOUT, conn.project_remove(&id)).await?;
        }
        ProjectCommand::ImportOrca {
            dry_run,
            from,
            json,
        } => {
            let user_data = match from {
                Some(from) => std::path::absolute(from)?
                    .to_str()
                    .ok_or("chemin du dossier non UTF-8")?
                    .to_owned(),
                None => String::new(),
            };
            let import = v1::ImportOrca {
                dry_run,
                user_data,
                ..Default::default()
            };
            let report = within(IMPORT_TIMEOUT, conn.import_orca(import)).await?;
            if json {
                println!("{}", report_json(&report));
            } else {
                for line in report_lines(&report) {
                    println!("{line}");
                }
            }
        }
    }
    Ok(())
}

/// Chemin du projet : son emplacement sur cette machine (le premier à défaut).
fn project_path(p: &v1::Project) -> &str {
    p.checkouts
        .iter()
        .find(|c| c.host_id == "local")
        .or(p.checkouts.first())
        .map_or("", |c| c.path.as_str())
}

fn workspace_json(w: &v1::Workspace) -> Value {
    json!({
        "id": w.id,
        "path": w.path,
        "kind": w.kind,
        "branch": w.branch,
        "live_terminals": w.live_terminals,
        "unread": w.unread,
        "gone": w.gone_at.is_some(),
    })
}

/// `project list --json`. Les espaces de groupe (sans projet) sont rangés sous leur groupe.
fn snapshot_json(s: &v1::ProjectSnapshot) -> Value {
    let workspaces = |owner: &dyn Fn(&v1::Workspace) -> bool| -> Vec<Value> {
        s.workspaces
            .iter()
            .filter(|w| owner(w))
            .map(workspace_json)
            .collect()
    };
    let groups: Vec<Value> = s
        .groups
        .iter()
        .map(|g| {
            json!({
                "id": g.id,
                "name": g.name,
                "parent_group_id": g.parent_group_id,
                "workspaces": workspaces(&|w| w.project_id.is_empty() && w.group_id == g.id),
            })
        })
        .collect();
    let projects: Vec<Value> = s
        .projects
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "name": p.name,
                "kind": p.kind,
                "path": project_path(p),
                "group_id": p.group_id,
                "workspaces": workspaces(&|w| w.project_id == p.id),
            })
        })
        .collect();
    json!({
        "groups": groups,
        "projects": projects,
        "active_workspace_id": s.active_workspace_id,
    })
}

/// `project list` : une ligne par projet (`nom  kind  chemin  id`), puis une par espace
/// (`  ●|○|✕ nom  branche  id` : terminal vivant, en veille, disparu).
fn snapshot_lines(s: &v1::ProjectSnapshot) -> Vec<String> {
    let mut lines = Vec::new();
    for p in &s.projects {
        lines.push(printable(&format!(
            "{}  {}  {}  {}",
            p.name,
            p.kind,
            project_path(p),
            p.id
        )));
        for w in s.workspaces.iter().filter(|w| w.project_id == p.id) {
            let mark = match (w.gone_at, w.live_terminals) {
                (Some(_), _) => '✕',
                (None, 0) => '○',
                (None, _) => '●',
            };
            let name = if w.display_name.is_empty() {
                Path::new(&w.path)
                    .file_name()
                    .map_or(w.path.clone(), |n| n.to_string_lossy().into_owned())
            } else {
                w.display_name.clone()
            };
            lines.push(printable(&format!(
                "  {mark} {name}  {}  {}",
                w.branch, w.id
            )));
        }
    }
    lines
}

fn bucket_name(b: v1::OrcaImportBucket) -> &'static str {
    match b {
        v1::OrcaImportBucket::New => "new",
        v1::OrcaImportBucket::Known => "known",
        v1::OrcaImportBucket::Missing => "missing",
        v1::OrcaImportBucket::Error => "error",
        v1::OrcaImportBucket::Unspecified => "",
    }
}

fn report_json(r: &v1::OrcaImportReport) -> Value {
    let items: Vec<Value> = r
        .items
        .iter()
        .map(|i| {
            json!({
                "orca_id": i.orca_id,
                "kind": i.kind,
                "name": i.name,
                "path": i.path,
                "bucket": bucket_name(i.bucket()),
                "error": i.error,
            })
        })
        .collect();
    json!({
        "dry_run": r.dry_run,
        "profile_id": r.profile_id,
        "items": items,
        "warnings": r.warnings,
    })
}

/// `project import-orca` : comptes par seau, puis les absents et les erreurs nommés, puis les
/// avertissements.
fn report_lines(r: &v1::OrcaImportReport) -> Vec<String> {
    use v1::OrcaImportBucket::{Error as Failed, Known, Missing, New};
    let in_bucket = |b| r.items.iter().filter(move |i| i.bucket() == b);
    let mut lines = vec![format!("Profil Orca : {}", r.profile_id)];
    let new = if r.dry_run {
        "À importer"
    } else {
        "Importés"
    };
    for (label, b) in [
        (new, New),
        ("Déjà connus", Known),
        ("Absents du disque", Missing),
        ("En erreur", Failed),
    ] {
        lines.push(format!("{label} : {}", in_bucket(b).count()));
    }
    for i in in_bucket(Missing) {
        lines.push(format!("absent : {} ({})  {}", i.name, i.kind, i.path));
    }
    for i in in_bucket(Failed) {
        lines.push(format!("erreur : {} ({}) : {}", i.name, i.kind, i.error));
    }
    for w in &r.warnings {
        lines.push(format!("avertissement : {w}"));
    }
    if r.dry_run {
        lines.push("Simulation : rien n'a été écrit.".into());
    }
    lines.iter().map(|l| printable(l)).collect()
}

/// Erreur du démon traduite (codes stables, messages anglais des projets) : le texte français, le
/// détail du démon et le code. Codes inconnus : telle quelle.
fn in_french(e: &(dyn Error + 'static)) -> String {
    let Some(ClientError::Daemon(d)) = e.downcast_ref() else {
        return e.to_string();
    };
    let text = match d.code.as_str() {
        "invalid_argument" => "argument refusé",
        "already_known" => "déjà déclaré",
        "target_not_empty" => "le dossier cible n'est pas vide",
        "unknown_project" => "projet inconnu",
        "unknown_workspace" => "espace de travail inconnu",
        "unknown_group" => "groupe inconnu",
        "invalid_name" => "nom invalide",
        "not_gone" => "l'espace existe encore sur le disque",
        "not_a_git_repository" => "pas un dépôt git (--folder pour un simple dossier)",
        "git_missing" => "git introuvable",
        "git_timeout" => "git ne répond pas",
        "git_failed" => "échec de git",
        "git_identity_missing" => "identité git manquante (user.name, user.email)",
        "orca_busy" => "Orca est en train d'écrire son état : réessayer",
        "orca_unreadable" => "état d'Orca illisible",
        "orca_not_found" => "aucun dossier de données d'Orca (--from pour l'indiquer)",
        "db" => "base du démon indisponible (arrêt en cours ?)",
        _ => return e.to_string(),
    };
    format!("{text} : {} ({})", d.message, d.code)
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

/// `id` ajouté à la disposition `layout` (voir `next_doc`) et écrit à sa version ; refusé (`conflict` :
/// un autre client l'a changée entre-temps), relue et réessayé, `LAYOUT_TRIES` fois en tout.
async fn add_to_layout<G, S>(
    id: &str,
    split: Option<Split>,
    title: Option<&str>,
    tabs: bool,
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
        let doc = next_doc(&layout.tree_json, id, split, title, tabs)?;
        match set(doc, layout.version).await {
            Err(e) if tries < LAYOUT_TRIES && is_conflict(e.as_ref()) => {
                tries += 1;
                layout = get().await?;
            }
            r => return r.map(drop),
        }
    }
}

/// Document à écrire une fois le terminal `id` ajouté au document enregistré `stored`.
///
/// Démon à onglets (`tabs`) : sans `split`, un onglet actif en fin de barre, titré `title` ; avec,
/// le panneau à droite ou sous le panneau actif de l'onglet actif (sans onglet actif : un onglet). Tout
/// le reste du document (onglets, épingles, clés d'une version future) est réécrit tel quel.
///
/// Sans onglets : arbre nu comme en J2, scindé à droite (`split` : `down` pour dessous), jamais de
/// document v2 ; un v2 déjà là est refusé. Illisible ou plus récent : refusé dans les deux cas.
///
/// Dans les deux cas, un terminal déjà placé (autre client, essai relancé après `conflict`) est
/// seulement activé, jamais ajouté une seconde fois.
fn next_doc(
    stored: &str,
    id: &str,
    split: Option<Split>,
    title: Option<&str>,
    tabs: bool,
) -> Result<String, String> {
    if !tabs {
        if layout::doc_version(stored) >= 2 {
            return Err("démon trop ancien : onglets et fenêtres indisponibles. \
                        Redémarrer le démon : nyris daemon stop"
                .into());
        }
        let tree = layout::parse(stored).map_err(|e| e.to_string())?;
        return Ok(layout::to_json(&split_pane(tree, id, split)));
    }
    let mut doc = tabs::parse_doc(stored)
        .map_err(|e| match e {
            layout::LayoutError::TooNew(v) => {
                format!("disposition d'une version plus récente (v{v}) : mettre à jour nyris")
            }
            e => e.to_string(),
        })?
        .unwrap_or_default();
    // Onglet actif, à défaut le premier (`active` absent ou périmé).
    let current = doc.active_tab().or(doc.tabs.first()).map(|t| t.id.clone());
    match (split, current) {
        (Some(split), Some(current)) if doc.tab_of(id).is_none() => {
            if let Some(tab) = doc.tab_mut(&current) {
                tab.tree = split_pane(Some(tab.tree.clone()), id, Some(split));
                // Le panneau neuf, actif, n'est jamais caché derrière un zoom.
                tab.zoomed = None;
            }
            doc.activate(&current);
        }
        _ => doc = tabs::add_tab(Some(doc), id, title, None),
    }
    Ok(tabs::to_json_doc(&doc))
}

/// `tree` avec `id`, actif, à droite (par défaut) ou sous le panneau actif ; sans panneau actif, à
/// droite ou sous toute la racine. `id` déjà dans l'arbre : seulement rendu actif.
fn split_pane(tree: Option<layout::Node>, id: &str, split: Option<Split>) -> layout::Node {
    let Some(mut root) = tree else {
        return layout::add_pane(None, id);
    };
    if root.set_active(id) {
        return root;
    }
    // Feuille active de toute sorte : une vue active n'en laisse pas deux.
    match (split, root.active_leaf().map(str::to_owned)) {
        (Some(Split::Down), Some(active)) => {
            root.insert(&active, id, Axis::V);
            root
        }
        (Some(Split::Down), None) => layout::Node::Split {
            axis: Axis::V,
            children: vec![
                root,
                layout::Node::Pane {
                    terminal: id.into(),
                    active: true,
                    extra: Map::new(),
                },
            ],
            sizes: None,
            extra: Map::new(),
        },
        _ => layout::add_pane(Some(root), id),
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

    #[test]
    fn live_count_unknown_on_old_daemon() {
        let status = v1::Status::default();
        let old = terminals_live(&status, false);
        assert_eq!(live_text(old), "inconnu");
        assert!(serde_json::json!(old).is_null());
        let none = terminals_live(&status, true);
        assert_eq!(live_text(none), "0", "démon récent sans terminal");
        assert_eq!(serde_json::json!(none), 0);
    }

    fn busy() -> ClientError {
        ClientError::Daemon(v1::Error {
            code: "busy".into(),
            ..Default::default()
        })
    }

    /// Une attente plus longue que le délai est notée une fois, sans être coupée ; une courte, jamais.
    #[tokio::test]
    async fn slow_wait_is_noted_once() {
        let slow = async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            7
        };
        let mut notes = 0;
        assert_eq!(
            noted_after(Duration::from_millis(20), slow, || notes += 1).await,
            7
        );
        assert_eq!(notes, 1);
        let mut notes = 0;
        assert_eq!(
            noted_after(Duration::from_secs(5), async { 8 }, || notes += 1).await,
            8
        );
        assert_eq!(notes, 0);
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
    /// 3 essais, puis l'erreur. Démon sans onglets : arbre nu, comme en J2.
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
        add_to_layout("n", None, None, false, first.clone(), get, set)
            .await
            .unwrap();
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
        let err = add_to_layout("n", None, None, false, first.clone(), get, set)
            .await
            .unwrap_err();
        assert!(is_conflict(err.as_ref()), "{err}");
        assert_eq!(calls, LAYOUT_TRIES);
    }

    /// Avec onglets : l'onglet `x` d'une autre écriture survit à la relecture, `n` s'y ajoute.
    #[tokio::test]
    async fn term_new_retry_keeps_other_tabs() {
        let first = stored(tabbed(&[("A", "a")], "A"), 1);
        let moved = stored(tabbed(&[("A", "a"), ("t-x", "x")], "t-x"), 2);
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
        add_to_layout("n", None, None, true, first, get, set)
            .await
            .unwrap();
        let doc = doc_of(&sets[1].0);
        assert_eq!(tab_ids(&doc), ["A", "t-x", "t-n"]);
        assert_eq!(doc.active.as_deref(), Some("t-n"));
    }

    /// Document v2 : les onglets `tabs` (identifiant, terminal), l'actif `active`.
    fn tabbed(tabs: &[(&str, &str)], active: &str) -> Value {
        let tabs: Vec<_> = tabs
            .iter()
            .map(|(id, t)| json!({"id": id, "tree": {"terminal": t, "active": true}}))
            .collect();
        json!({"v": 2, "tabs": tabs, "active": active})
    }

    fn doc_of(json: &str) -> tabs::Doc {
        tabs::parse_doc(json).unwrap().unwrap()
    }

    fn tab_ids(doc: &tabs::Doc) -> Vec<&str> {
        doc.tabs.iter().map(|t| t.id.as_str()).collect()
    }

    fn tree_json(doc: &tabs::Doc, tab: &str) -> Value {
        serde_json::from_str(&layout::to_json(&doc.tab(tab).unwrap().tree)).unwrap()
    }

    #[test]
    fn new_opens_tab_with_cap() {
        // Arbre nu d'un démon J3 : un seul onglet, puis le nouveau, actif.
        let stored = json!({"terminal": "a", "active": true}).to_string();
        let out = next_doc(&stored, "b", None, None, true).unwrap();
        assert_eq!(layout::doc_version(&out), 2);
        let doc = doc_of(&out);
        assert_eq!(tab_ids(&doc), ["t-a", "t-b"]);
        assert_eq!(doc.active.as_deref(), Some("t-b"));
        assert_eq!(doc.tabs[1].label, None);
        // Disposition encore vide : premier onglet.
        let doc = doc_of(&next_doc("", "a", None, None, true).unwrap());
        assert_eq!(tab_ids(&doc), ["t-a"]);
        // `--title` : titre de création de l'onglet.
        let doc = doc_of(&next_doc(&stored, "b", None, Some("Dev"), true).unwrap());
        assert_eq!(doc.tabs[1].label.as_deref(), Some("Dev"));
    }

    #[test]
    fn split_right_stays_in_active_tab() {
        let stored = tabbed(&[("A", "a"), ("B", "b")], "B").to_string();
        let out = next_doc(&stored, "c", Some(Split::Right), None, true).unwrap();
        let doc = doc_of(&out);
        assert_eq!(tab_ids(&doc), ["A", "B"]);
        assert_eq!(doc.active.as_deref(), Some("B"));
        assert_eq!(doc.tab("B").unwrap().tree.panes(), ["b", "c"]);
        assert_eq!(doc.tab("B").unwrap().tree.active(), Some("c"));
        assert_eq!(doc.tab("A"), doc_of(&stored).tab("A"));
        // `--split down` : sous le panneau actif, axe vertical.
        let out = next_doc(&stored, "c", Some(Split::Down), None, true).unwrap();
        let doc = doc_of(&out);
        assert_eq!(
            tree_json(&doc, "B"),
            json!({"split": "v", "children": [{"terminal": "b"}, {"terminal": "c", "active": true}]})
        );
        // Pas de document ni d'onglet actif : un premier onglet.
        let doc = doc_of(&next_doc("", "a", Some(Split::Down), None, true).unwrap());
        assert_eq!(tab_ids(&doc), ["t-a"]);
        // Onglet agrandi : le zoom tombe, `c` se voit.
        let mut zoomed = doc_of(&next_doc(&stored, "d", Some(Split::Right), None, true).unwrap());
        zoomed.tab_mut("B").unwrap().zoomed = Some("b".into());
        let out = next_doc(
            &tabs::to_json_doc(&zoomed),
            "c",
            Some(Split::Right),
            None,
            true,
        );
        assert_eq!(doc_of(&out.unwrap()).tab("B").unwrap().zoomed, None);
    }

    /// Un essai relancé après `conflict`, l'app ayant adopté `c` entre-temps : pas de second panneau.
    #[test]
    fn retry_does_not_duplicate_pane() {
        let stored = tabbed(&[("A", "a"), ("t-c", "c")], "A").to_string();
        for split in [None, Some(Split::Right), Some(Split::Down)] {
            let doc = doc_of(&next_doc(&stored, "c", split, None, true).unwrap());
            assert_eq!(tab_ids(&doc), ["A", "t-c"]);
            assert_eq!(doc.tab("A").unwrap().tree.panes(), ["a"]);
            assert_eq!(doc.tab("t-c").unwrap().tree.panes(), ["c"]);
            assert_eq!(doc.active.as_deref(), Some("t-c"));
        }
    }

    /// Même essai relancé sans onglets : arbre nu où `c` est déjà (adopté par une app J3) ; il devient
    /// actif, il n'est pas ajouté une seconde fois.
    #[test]
    fn retry_does_not_duplicate_pane_without_tabs() {
        let stored = json!({"split": "h", "children": [
            {"terminal": "a", "active": true}, {"terminal": "c"},
        ]})
        .to_string();
        for split in [None, Some(Split::Right), Some(Split::Down)] {
            let out = next_doc(&stored, "c", split, None, false).unwrap();
            assert_eq!(layout::doc_version(&out), 1);
            assert_eq!(
                serde_json::from_str::<Value>(&out).unwrap(),
                json!({"split": "h", "children": [
                    {"terminal": "a"}, {"terminal": "c", "active": true},
                ]})
            );
        }
    }

    /// Aucun panneau actif (document d'un autre client) : `down` enveloppe toute la racine, comme
    /// `right`.
    #[test]
    fn split_without_active_pane_wraps_the_root() {
        let root = json!({"split": "h", "children": [{"terminal": "a"}, {"terminal": "b"}]});
        for (split, axis) in [(Split::Right, "h"), (Split::Down, "v")] {
            let out = next_doc(&root.to_string(), "c", Some(split), None, false).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&out).unwrap(),
                json!({"split": axis, "children": [root, {"terminal": "c", "active": true}]})
            );
        }
    }

    /// `--title` n'a de sens que pour l'onglet créé ; `--split` n'en crée pas, `--background` non plus.
    #[test]
    fn title_conflicts_with_split_and_background() {
        for other in [
            ["--split", "right"],
            ["--split", "down"],
            ["--background", ""],
        ] {
            let mut args = vec!["nyris", "term", "new", "--title", "Dev", other[0]];
            args.extend(Some(other[1]).filter(|v| !v.is_empty()));
            let err = Cli::try_parse_from(args).err().expect("refusé");
            assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
        }
        assert!(Cli::try_parse_from(["nyris", "term", "new", "--title", "Dev"]).is_ok());
        let both = ["nyris", "term", "new", "--split", "down", "--background"];
        assert!(Cli::try_parse_from(both).is_err());
    }

    /// Ni onglet, ni épinglage, ni clé d'une version future ne se perd à la réécriture.
    #[test]
    fn next_doc_keeps_everything_else() {
        let stored = json!({
            "v": 2, "future": {"k": 1}, "active": "A", "mru": ["B", "A"],
            "tabs": [
                {"id": "A", "tree": {"terminal": "a", "active": true}, "pinned": true,
                 "title": "Ma", "color": "chartreuse", "window": "w1", "extra": [1]},
                {"id": "B", "tree": {"terminal": "b", "active": true}, "unread": true},
            ],
        })
        .to_string();
        for split in [None, Some(Split::Right)] {
            let out: Value =
                serde_json::from_str(&next_doc(&stored, "c", split, None, true).unwrap()).unwrap();
            assert_eq!(out["future"], json!({"k": 1}));
            let tabs = out["tabs"].as_array().unwrap();
            assert_eq!(tabs[0]["pinned"], json!(true));
            assert_eq!(tabs[0]["title"], json!("Ma"));
            assert_eq!(tabs[0]["color"], json!("chartreuse"));
            assert_eq!(tabs[0]["window"], json!("w1"));
            assert_eq!(tabs[0]["extra"], json!([1]));
            assert_eq!(tabs[1]["unread"], json!(true));
        }
    }

    #[test]
    fn old_daemon_falls_back_to_split() {
        let stored = json!({"terminal": "a", "active": true}).to_string();
        let out = next_doc(&stored, "b", None, Some("Dev"), false).unwrap();
        assert_eq!(layout::doc_version(&out), 1);
        let tree = layout::parse(&out).unwrap().unwrap();
        assert_eq!(tree.panes(), ["a", "b"]);
        assert_eq!(tree.active(), Some("b"));
        // Comme `--split right`.
        let right = next_doc(&stored, "b", Some(Split::Right), None, false).unwrap();
        assert_eq!(right, out);
        // `--split down` : axe vertical, toujours un arbre nu.
        let down = next_doc(&stored, "b", Some(Split::Down), None, false).unwrap();
        assert_eq!(layout::doc_version(&down), 1);
        assert_eq!(
            serde_json::from_str::<Value>(&down).unwrap(),
            json!({"split": "v", "children": [{"terminal": "a"}, {"terminal": "b", "active": true}]})
        );
        // Disposition vide : le terminal en devient la racine.
        let empty = next_doc("", "a", None, None, false).unwrap();
        assert_eq!(layout::parse(&empty).unwrap().unwrap().panes(), ["a"]);
    }

    #[test]
    fn old_daemon_refuses_v2() {
        for stored in [
            tabbed(&[("A", "a")], "A").to_string(),
            json!({"v": 3, "tabs": []}).to_string(),
        ] {
            let err = next_doc(&stored, "b", None, None, false).unwrap_err();
            assert_eq!(
                err,
                "démon trop ancien : onglets et fenêtres indisponibles. \
                 Redémarrer le démon : nyris daemon stop"
            );
        }
    }

    /// Illisible ou plus récent : refusé, avec ou sans onglets, avant toute création.
    #[test]
    fn next_doc_refuses_unreadable_and_too_new() {
        for tabs in [true, false] {
            let err = next_doc("{pas du json", "b", None, None, tabs).unwrap_err();
            assert!(err.contains("illisible"), "{err}");
        }
        let err = next_doc(r#"{"v": 3, "tabs": []}"#, "b", None, None, true).unwrap_err();
        assert!(err.contains("plus récente (v3)"), "{err}");
        assert!(err.contains("mettre à jour"), "{err}");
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

    /// Projet puis ses espaces : `●` vivant, `○` en veille, `✕` disparu ; nom de l'espace, ou son
    /// dossier ; caractères de contrôle échappés ; un espace de groupe n'a pas de ligne.
    #[test]
    fn snapshot_lines_mark_workspaces() {
        let ws = |id: &str, name: &str, live, gone_at| v1::Workspace {
            id: id.into(),
            project_id: "p".into(),
            path: format!("/src/{id}"),
            display_name: name.into(),
            branch: "main".into(),
            live_terminals: live,
            gone_at,
            ..Default::default()
        };
        let snapshot = v1::ProjectSnapshot {
            projects: vec![v1::Project {
                id: "p".into(),
                name: "nyris\x1b".into(),
                kind: "git".into(),
                checkouts: vec![v1::Checkout {
                    host_id: "local".into(),
                    path: "/src/w1".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            workspaces: vec![
                ws("w1", "", 2, None),
                ws("w2", "essai", 0, None),
                ws("w3", "", 0, Some(1)),
                v1::Workspace {
                    id: "g1".into(),
                    group_id: "g".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(
            snapshot_lines(&snapshot),
            [
                "nyris\\u{1b}  git  /src/w1  p",
                "  ● w1  main  w1",
                "  ○ essai  main  w2",
                "  ✕ w3  main  w3",
            ]
        );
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
