//! Hébergeurs (J5d) : GitHub et GitLab par leurs CLI `gh` et `glab`, jamais un client HTTP.
//!
//! `Project.forge` est détecté au démarrage du démon, pour chaque projet ajouté et quand les références d'un
//! emplacement changent (`GitChanged{refs}`), en arrière-plan **sans rien lancer** : ni sonde `auth status`
//! (elle teste chaque compte sur le réseau), ni `ssh -G` (il évalue `Match exec`). Seule une requête
//! (`ForgeStatus`) sonde les listes et résout un alias SSH, et seulement pour un emplacement approuvé
//! (relevé frais) ; sans projet, elle ne lit que les listes (argv constant, aucun texte du dépôt).

pub(crate) mod budget;
pub(crate) mod cadence;
pub(crate) mod checks;
pub(crate) mod create;
pub(crate) mod detect;
pub(crate) mod exec;
mod github;
mod gitlab;
pub(crate) mod items;
pub(crate) mod poll;
pub(crate) mod review;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use nyris_protocol::v1;
use serde_json::Value;
use tokio::sync::broadcast;

use budget::Bucket;
use detect::{cli_of, is_ssh, parse_remote, pick_remote, public_provider};
use exec::{Cli, ForgeCall, Intent, forge, locate, repo_ok};

use crate::projects::config::checkout_kind;
use crate::projects::discovery::db_err;
use crate::projects::{Projects, git};
use crate::scm::admission::Queue;
use crate::terminals::Terminals;

/// PR ouvertes rendues par `ForgeStatus` au plus.
const OPEN_REVIEWS_MAX: usize = 100;

/// Une détection à la fois par projet : une détection de fond qui aurait lu les listes avant la sonde d'une
/// requête n'écrase jamais son résultat ; une requête lente ne retient pas les autres projets.
// ponytail: la table garde une entrée par projet vu, jamais élaguée (quelques centaines au plus).
fn detecting(project_id: &str) -> Arc<tokio::sync::Mutex<()>> {
    static DETECTING: std::sync::LazyLock<
        std::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    > = std::sync::LazyLock::new(Default::default);
    let mut map = DETECTING.lock().unwrap_or_else(|e| e.into_inner());
    map.entry(project_id.to_owned()).or_default().clone()
}

fn provider_name(cli: Cli) -> &'static str {
    match cli {
        Cli::Gh => "github",
        Cli::Glab => "gitlab",
    }
}

/// Hébergeur du projet `project_id`, détecté puis retenu (`Project.forge`, republié s'il change).
/// `request` : une requête (`ForgeStatus`) ; sinon l'arrière-plan, qui ne lance que git. Projet inconnu :
/// `unknown_project`.
pub(crate) async fn detect_project(
    projects: &Projects,
    terminals: &Terminals,
    project_id: &str,
    request: bool,
) -> Result<Option<v1::ForgeRef>, v1::Error> {
    let one = detecting(project_id);
    let _one = one.lock().await;
    let (checkout, folder) = checkout_kind(&projects.db(), project_id)?;
    if folder {
        projects.set_forge(project_id, None);
        return Ok(None);
    }
    let root = PathBuf::from(&checkout.path);
    // git en échec (dossier absent…) : le dernier hébergeur connu reste.
    let Ok(remotes) = git::remote_urls(&root).await else {
        return Ok(projects.forge_of(project_id));
    };
    let chosen = chosen_remote(&checkout.hook_settings_json);
    let found = match pick_remote(&remotes, chosen.as_deref()) {
        Some((name, url)) => {
            // Relevé frais ; refusé (configuration que Nyris ne sait pas neutraliser…) : non approuvé.
            let approved = request
                && crate::scm::read_location(
                    projects,
                    root,
                    checkout.id.clone(),
                    Queue::Interactive,
                )
                .await
                .is_ok_and(|r| r.approved);
            resolve(&name, &url, approved, terminals).await
        }
        None => None,
    };
    projects.set_forge(project_id, found.clone());
    Ok(found)
}

/// Distant choisi par le réglage `forge.remote` du projet (réglages locaux de son emplacement).
pub(crate) fn chosen_remote(settings_json: &str) -> Option<String> {
    let v: Value = serde_json::from_str(settings_json).ok()?;
    Some(v.get("forge")?.get("remote")?.as_str()?.to_owned())
}

/// `ForgeRef` de l'URL `url` du distant `name`. `allowed` (requête, emplacement approuvé) : sondes et
/// `ssh -G` permis ; sinon seuls servent les règles publiques et les listes et alias déjà connus.
async fn resolve(
    name: &str,
    url: &str,
    allowed: bool,
    terminals: &Terminals,
) -> Option<v1::ForgeRef> {
    let (mut host, repo) = parse_remote(url)?;
    if is_ssh(url) && public_provider(&host).is_none() {
        host = alias_host(&host, allowed, terminals).await.unwrap_or(host);
    }
    let probes = forge().hosts().probes(&host, allowed, Instant::now());
    for cli in probes {
        probe(cli, terminals).await;
    }
    let provider = forge().hosts().classify(&host, Instant::now())?;
    let cli = cli_of(provider);
    if !repo_ok(cli, &repo) {
        return None;
    }
    // Nom du distant, écrit par le dépôt : montré seulement s'il est court et en ASCII visible.
    let remote = if name.len() <= 255 && name.bytes().all(|b| b.is_ascii_graphic()) {
        name.to_owned()
    } else {
        String::new()
    };
    Some(v1::ForgeRef {
        provider: provider.into(),
        state: state(cli, &host, terminals).await,
        budget: forge().budget(&host, |b| b.level()).into(),
        host,
        repo,
        remote,
    })
}

/// Nom d'hôte de l'alias SSH `alias` : le dernier résolu (60 s ; sans `allowed`, quel que soit son âge),
/// sinon `ssh -G` si `allowed`.
async fn alias_host(alias: &str, allowed: bool, terminals: &Terminals) -> Option<String> {
    let known = forge()
        .hosts()
        .alias(alias, !allowed, Instant::now())
        .map(str::to_owned);
    if known.is_some() || !allowed {
        return known;
    }
    let ssh = exec::locate_named("ssh", terminals).await?;
    let cwd = forge().cwd().ok()?;
    let host = detect::ssh_hostname(&ssh, alias, &cwd).await?;
    forge()
        .hosts()
        .resolved(alias, host.clone(), Instant::now());
    Some(host)
}

/// Appel sans hôte (`auth status`, `--version`).
fn hostless(cli: Cli, bin: PathBuf, args: &[&str]) -> ForgeCall {
    ForgeCall {
        cli,
        bin,
        host: String::new(),
        repo: None,
        args: args.iter().map(Into::into).collect(),
        stdin: None,
        gesture: true,
        bucket: Bucket::Core,
        intent: Intent::Read,
        include: false,
        log: false,
    }
}

/// `gh auth status --no-refresh --json hosts` ou `glab auth status --all -F json` : jamais de
/// rafraîchissement de jeton ; l'état vient du JSON, jamais du code de sortie ; échec : recul. CLI absent :
/// rien (son état dit `cli_missing`).
async fn probe(cli: Cli, terminals: &Terminals) {
    let Some(bin) = locate(cli, terminals).await else {
        return;
    };
    let args: &[&str] = match cli {
        Cli::Gh => &["auth", "status", "--no-refresh", "--json", "hosts"],
        Cli::Glab => &["auth", "status", "--all", "-F", "json"],
    };
    let out = exec::run(hostless(cli, bin, args)).await;
    let accounts = out.ok().and_then(|o| match cli {
        Cli::Gh => detect::parse_gh_hosts(&o.body),
        Cli::Glab => detect::parse_glab_hosts(&o.body),
    });
    forge().hosts().probed(cli, accounts, Instant::now());
}

/// Version de `cli` (`--version`, gardée 10 min) ; vide si illisible.
async fn version(cli: Cli, bin: &Path) -> String {
    if let Some(v) = forge().hosts().version(cli, Instant::now()) {
        return v.to_owned();
    }
    let out = exec::run(hostless(cli, bin.to_path_buf(), &["--version"])).await;
    let v = out
        .ok()
        .and_then(|o| detect::parse_version(&o.body))
        .unwrap_or_default();
    forge().hosts().set_version(cli, v.clone(), Instant::now());
    v
}

/// État de `host` pour `cli` : `cli_missing`, `rate_limited` (disjoncteur ouvert), sinon celui de son compte
/// (`ok`, `unauthenticated`, `offline`), `unauthenticated` sans compte ; vide avant toute sonde.
/// La cadence pose aussi `git_trust_required` sur `Project.forge` (emplacement à approuver qui ne l'est
/// pas : aucune PR lue) ; texte de `sidebar::error_text`.
async fn state(cli: Cli, host: &str, terminals: &Terminals) -> String {
    if locate(cli, terminals).await.is_none() {
        return "cli_missing".into();
    }
    if !host.is_empty() && forge().budget(host, |b| b.breaker_open(forge().now())) {
        return "rate_limited".into();
    }
    // Recul hors ligne (cadence, ou tout appel) : jusqu'au premier succès.
    if !host.is_empty() && forge().budget(host, |b| b.is_offline()) {
        return "offline".into();
    }
    match forge().hosts().account(cli, host) {
        None => String::new(),
        Some(None) => "unauthenticated".into(),
        Some(Some(a)) => a.state.into(),
    }
}

/// Ligne `ForgeHost` de `host` pour `cli` ; `host` vide : le CLI sans hôte connu.
async fn host_row(cli: Cli, host: &str, terminals: &Terminals) -> v1::ForgeHost {
    let bin = locate(cli, terminals).await;
    let mut row = v1::ForgeHost {
        provider: provider_name(cli).into(),
        host: host.into(),
        cli_present: bin.is_some(),
        state: state(cli, host, terminals).await,
        ..Default::default()
    };
    if let Some(bin) = &bin {
        row.cli_version = version(cli, bin).await;
    }
    if !host.is_empty() {
        if let Some(Some(a)) = forge().hosts().account(cli, host) {
            row.account = a.login.clone();
        }
        forge().budget(host, |b| b.fill(&mut row, forge().now()));
    }
    row
}

/// `ForgeStatus` : sans projet, les hôtes connus de `gh` et `glab` (listes relues au plus toutes les 5 min) ;
/// avec, l'hôte du projet (détection de requête) et ses PR ouvertes du cache.
pub(crate) async fn status(
    projects: &Projects,
    terminals: &Terminals,
    req: v1::ForgeStatus,
) -> Result<v1::ForgeState, v1::Error> {
    if req.project_id.is_empty() {
        let mut hosts = Vec::new();
        for cli in [Cli::Gh, Cli::Glab] {
            if forge().hosts().stale(cli, Instant::now()) {
                probe(cli, terminals).await;
            }
            let mut known: Vec<String> = forge()
                .hosts()
                .accounts(cli)
                .iter()
                .map(|a| a.host.clone())
                .collect();
            let mut seen = HashSet::new();
            known.retain(|h| seen.insert(h.clone()));
            if known.is_empty() {
                known.push(String::new());
            }
            for host in known {
                hosts.push(host_row(cli, &host, terminals).await);
            }
        }
        return Ok(v1::ForgeState {
            hosts,
            open_reviews: Vec::new(),
        });
    }
    if req.cached {
        // Cache seul, hors d'un geste : l'hébergeur déjà retenu, rien de lancé. Emplacement à approuver
        // (jamais relu) : aucune PR montrée.
        let (_, folder) = checkout_kind(&projects.db(), &req.project_id)?;
        let known = projects.forge_of(&req.project_id);
        let Some(f) = known.filter(|f| !folder && f.state != "git_trust_required") else {
            return Ok(v1::ForgeState::default());
        };
        return Ok(v1::ForgeState {
            hosts: Vec::new(),
            open_reviews: open_reviews(projects, &f)?,
        });
    }
    let found = detect_project(projects, terminals, &req.project_id, true).await?;
    let Some(f) = found else {
        return Ok(v1::ForgeState::default());
    };
    let hosts = vec![host_row(cli_of(&f.provider), &f.host, terminals).await];
    Ok(v1::ForgeState {
        hosts,
        open_reviews: open_reviews(projects, &f)?,
    })
}

/// PR ouvertes du dépôt de `f`, du cache (`OPEN_REVIEWS_MAX` au plus).
fn open_reviews(
    projects: &Projects,
    f: &v1::ForgeRef,
) -> Result<Vec<v1::ReviewSummary>, v1::Error> {
    let rows = projects
        .db()
        .cache_open(&f.provider, &f.host, &f.repo)
        .map_err(db_err)?;
    Ok(rows
        .iter()
        .take(OPEN_REVIEWS_MAX)
        .filter_map(|r| summary_of(&r.summary_json))
        .collect())
}

/// PR ou MR ouverte (brouillon compris), d'après son `state`.
pub(crate) fn is_open(state: &str) -> bool {
    matches!(state, "open" | "draft")
}

/// `ReviewSummary` d'une ligne de `review_cache` (`summary_json` aux clés du contrat, écrit par la
/// cadence) ; illisible ou sans numéro : rien.
pub(crate) fn summary_of(json: &str) -> Option<v1::ReviewSummary> {
    let v: Value = serde_json::from_str(json).ok()?;
    let s = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    Some(v1::ReviewSummary {
        number: u32::try_from(v.get("number")?.as_u64()?).ok()?,
        provider: s("provider"),
        title: s("title"),
        state: s("state"),
        checks: s("checks"),
        decision: s("decision"),
        url: s("url"),
        fetched_at: v.get("fetched_at").and_then(Value::as_i64).unwrap_or(0),
        stale: b("stale"),
        head_branch: s("head_branch"),
        fork: b("fork"),
        head_sha: s("head_sha"),
    })
}

/// Détection de fond : tous les projets au démarrage, chaque projet ajouté, et le projet d'un emplacement
/// dont les références changent. Ne lance que git (jamais de sonde ni de `ssh`).
pub(crate) fn spawn(
    projects: Arc<Projects>,
    terminals: Arc<Terminals>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut events = projects.events();
        let mut seen = HashSet::new();
        detect_new(&projects, &terminals, &mut seen).await;
        loop {
            match events.recv().await {
                Ok(v1::Event {
                    kind: Some(v1::event::Kind::GitChanged(c)),
                }) if c.kinds.iter().any(|k| k == "refs") => {
                    let checkouts = projects.db().checkouts().unwrap_or_default();
                    let owner = checkouts.into_iter().find(|o| o.id == c.checkout_id);
                    if let Some(o) = owner {
                        let _ = detect_project(&projects, &terminals, &o.project_id, false).await;
                    }
                }
                Ok(v1::Event {
                    kind: Some(v1::event::Kind::ProjectsChanged(_)),
                }) => detect_new(&projects, &terminals, &mut seen).await,
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    seen.clear();
                    detect_new(&projects, &terminals, &mut seen).await;
                }
                Err(broadcast::error::RecvError::Closed) => return,
                Ok(_) => {}
            }
        }
    })
}

/// Détecte les projets pas encore vus ; oublie ceux qui sont partis.
async fn detect_new(projects: &Projects, terminals: &Terminals, seen: &mut HashSet<String>) {
    let ids: Vec<String> = projects
        .db()
        .projects()
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.id)
        .collect();
    seen.retain(|id| {
        let kept = ids.contains(id);
        if !kept {
            projects.set_forge(id, None);
        }
        kept
    });
    for id in ids {
        if seen.insert(id.clone()) {
            let _ = detect_project(projects, terminals, &id, false).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_of_cache_rows() {
        let json = r#"{"provider":"github","number":412,"title":"Ajoute X","state":"open",
            "checks":"pending","url":"https://github.com/o/r/pull/412","fetched_at":7,"head_branch":"x"}"#;
        let s = summary_of(json).unwrap();
        assert_eq!(
            (s.number, s.state.as_str(), s.head_branch.as_str()),
            (412, "open", "x")
        );
        assert_eq!((s.fetched_at, s.stale, s.fork), (7, false, false));
        assert_eq!(summary_of(r#"{"number":4294967296}"#), None);
        assert_eq!(summary_of(r#"{"title":"x"}"#), None);
        assert_eq!(summary_of("pas du json"), None);
    }

    #[test]
    fn chosen_remote_setting() {
        assert_eq!(
            chosen_remote(r#"{"scripts":{},"forge":{"remote":"up"}}"#).as_deref(),
            Some("up")
        );
        assert_eq!(chosen_remote(r#"{"scripts":{}}"#), None);
        assert_eq!(chosen_remote(""), None);
    }
}
