//! Création d'un espace (worktree) : aperçu et opération.
//!
//! Étapes d'Orca (MIT, commit `aa011193`, `src/main/runtime/workspaces/creation/runtime-local-worktree-create.ts`
//! et `src/main/git/worktrees/creation/worktree-add.ts`), code écrit pour Nyris.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use nyris_protocol::v1;

use super::bases::{self, Base, ExistingBranch, Refresh};
use super::config::{LocalHooks, Tab, checkout_kind};
use super::default_tabs::{self, SetupWait};
use super::discovery::{db_err, refresh_lock};
use super::git::{self, Mode, WorktreeEntry};
use super::mutate::{forget_rows, forgotten, workspace_parent};
use super::naming::{
    NamePlan, Planned, branch_prefix, generated_name, plan_name, random_index, validate_branch,
    workspace_settings, workspaces_root,
};
use super::operations::{self, OpCtx, OpHandle};
use super::runner::{start_setup, target};
use super::shared_files;
use super::trust::{self, Setup};
use super::{GitFacts, Projects, err, lock, path_key};
use crate::db::{CheckoutRow, Db, WorkspaceRow, now_ms};
use crate::forge::items::{IssueStart, ReviewStart};
use crate::scm;
use crate::scm::admission::Queue;
use crate::terminals::home_dir;

pub(crate) async fn preview(
    ctx: &OpCtx,
    req: v1::WorkspaceCreatePreview,
) -> Result<v1::response::Result, v1::Error> {
    if !req.workspace_id.is_empty() {
        let (ws, checkout) = target(ctx, &req.workspace_id)?;
        let (mut setup, _) = setup_info(ctx, &checkout, Path::new(&ws.path)).await?;
        // Espace créé depuis une PR : ni « toujours » ni une approbation d'un autre contenu ne valent.
        if review_mark(&ws.extra_json).is_some() && !setup.hash.is_empty() {
            setup.trusted = false;
        }
        return Ok(v1::response::Result::CreatePreview(v1::CreatePreview {
            setup: Some(setup),
            ..Default::default()
        }));
    }
    let p = plan(&ctx.projects, &ctx.settings, Path::new(&home_dir()), &req).await?;
    let (checkout, folder) = checkout_kind(&ctx.projects.db(), &req.project_id)?;
    let (mut branch, mut base_ref) = (p.branch, String::new());
    if !folder {
        let repo = Path::new(&checkout.path);
        if req.existing_branch {
            match bases::existing_branch(repo, &branch).await {
                Ok(found) => branch = found.branch,
                // Recherche en cours de frappe : le texte reste.
                Err(e) if e.code == "invalid_argument" => {}
                Err(e) => return Err(e),
            }
        }
        base_ref = match bases::resolve(repo, &req.base_ref, checkout.base_ref.as_deref()).await {
            // Base choisie mais inconnue ; ni une base introuvable (dépôt vide), ni celle dont une
            // branche existante n'a pas besoin.
            Err(e) if !req.existing_branch && !req.base_ref.trim().is_empty() => return Err(e),
            base => base.unwrap_or_default(),
        };
    }
    let (setup, _) = main_setup(ctx, &checkout, folder).await?;
    let issue_command = match folder {
        true => None,
        false => issue_info(ctx, &checkout).await,
    };
    Ok(v1::response::Result::CreatePreview(v1::CreatePreview {
        name: p.display,
        branch,
        path: p.path.display().to_string(),
        base_ref,
        setup: Some(setup),
        issue_command,
    }))
}

/// `issueCommand` du checkout principal : fichier, commande avant substitution, empreinte, approuvée ou
/// non (empreinte exacte seulement). Fichier refusé : `file_error`. Aucun : `None`.
async fn issue_info(ctx: &OpCtx, checkout: &CheckoutRow) -> Option<v1::SetupInfo> {
    let root = PathBuf::from(&checkout.path);
    let found = tokio::task::spawn_blocking(move || super::config::issue_command(&root))
        .await
        .ok()??;
    Some(match found {
        Ok((file, command)) => v1::SetupInfo {
            source: "file".into(),
            hash: trust::hash(&command),
            trusted: trust::issue_trusted(&ctx.projects.db(), &checkout.id, &file, &command),
            file,
            script: command,
            ..Default::default()
        },
        Err(e) => v1::SetupInfo {
            file_error: e,
            ..Default::default()
        },
    })
}

/// Setup du checkout principal, et s'il est local seul (`Setup::local_only`). Projet dossier :
/// aucun, un setup tourne dans un worktree git.
async fn main_setup(
    ctx: &OpCtx,
    checkout: &CheckoutRow,
    folder: bool,
) -> Result<(v1::SetupInfo, bool), v1::Error> {
    if folder {
        let info = v1::SetupInfo {
            trusted: true,
            policy: LocalHooks::from_json(&checkout.hook_settings_json).setup_run_policy,
            ..Default::default()
        };
        return Ok((info, false));
    }
    setup_info(ctx, checkout, Path::new(&checkout.path)).await
}

/// Setup de `checkout` tel que le porte son worktree `root`.
async fn setup_info(
    ctx: &OpCtx,
    checkout: &CheckoutRow,
    root: &Path,
) -> Result<(v1::SetupInfo, bool), v1::Error> {
    let hooks = LocalHooks::from_json(&checkout.hook_settings_json);
    let policy = hooks.setup_run_policy.clone();
    let setup = Setup::load(root, hooks).await?;
    let info = setup.info(&ctx.projects.db(), &checkout.id, policy);
    Ok((info, setup.local_only()))
}

/// Nom, branche et chemin de l'espace demandé. Branche donnée (`branch`) : gardée telle quelle, à
/// l'appelant de vérifier si elle existe. `existing_branch` : texte brut, à passer par
/// `bases::existing_branch`.
/// Projet dossier : son propre chemin, sans branche.
pub(crate) async fn plan(
    projects: &Projects,
    settings: &Path,
    home: &Path,
    req: &v1::WorkspaceCreatePreview,
) -> Result<Planned, v1::Error> {
    let (checkout, folder, workspaces, (retired, exhausted_tiers)) = {
        let db = projects.db();
        let (checkout, folder) = checkout_kind(&db, &req.project_id)?;
        let retired = db.retired(&checkout.id).map_err(db_err)?;
        (checkout, folder, db.workspaces().map_err(db_err)?, retired)
    };
    let settings = workspace_settings(settings);
    let repo = Path::new(&checkout.path);
    let live = workspaces.iter().filter(|w| w.gone_at.is_none());
    // Les espaces d'un projet dossier partagent leur chemin : c'est leur nom qui les distingue.
    let mut used: HashSet<String> = live
        .clone()
        .filter_map(|w| match &w.display_name {
            Some(name) if w.kind == "folder" => Some(name.clone()),
            _ => Some(Path::new(&w.path).file_name()?.to_string_lossy().into()),
        })
        .collect();

    if folder {
        used.extend(retired);
        let display = match req.name.trim() {
            "" => generated_name(&settings.naming, &used, exhausted_tiers, &mut random_index),
            name => name.to_owned(),
        };
        return Ok(Planned {
            display,
            dir: String::new(),
            branch: String::new(),
            path: repo.to_path_buf(),
        });
    }

    let given = req.branch.trim();
    let auto_branch = given.is_empty() && !req.existing_branch;
    let (prefix, branches) = if auto_branch {
        let imported = checkout.git_username.as_deref();
        let prefix = branch_prefix(repo, &settings.branch_prefix, imported).await;
        let branches = branch_names(repo).await?;
        let prefix = prefix.map(|p| joined_prefix(&branches, &p));
        (prefix.unwrap_or_default(), branches)
    } else {
        Default::default()
    };
    let name = repo.file_name().unwrap_or_default().to_string_lossy();
    // Worktree encore inscrit dont le dossier a disparu : git refuserait son chemin. Sa liste compte aussi,
    // la base peut ne pas encore connaître celui qu'un démon mort a laissé.
    let listed = git::worktrees(repo).await?;
    let paths: HashSet<String> = live
        .map(|w| path_key(Path::new(&w.path)))
        .chain(listed.iter().map(|w| path_key(&w.path)))
        .collect();
    let mut planned = plan_name(
        &req.name,
        &NamePlan {
            naming: &settings.naming,
            used: &used,
            retired: &retired,
            exhausted_tiers,
            root: &workspaces_root(&settings, &checkout, home),
            repo: name.strip_suffix(".git").unwrap_or(&name),
            prefix: &prefix,
            windows: cfg!(windows),
        },
        &|path, branch| {
            paths.contains(&path_key(path)) || (auto_branch && branch_taken(&branches, branch))
        },
        &mut random_index,
    )?;
    if !auto_branch {
        planned.branch = given.to_owned();
    }
    // Branche existante : texte de recherche (`feat/`) à chaque frappe, pas encore un nom.
    if !req.existing_branch {
        validate_branch(repo, &planned.branch).await?;
    }
    Ok(planned)
}

/// Noms de branches, en minuscules : sous macOS et Windows, deux branches de même nom à la casse près
/// sont le même fichier.
#[derive(Default)]
struct Branches {
    local: HashSet<String>,
    /// Sans le nom du distant.
    remote: HashSet<String>,
}

async fn branch_names(repo: &Path) -> Result<Branches, v1::Error> {
    let mut names = Branches::default();
    for b in bases::branches(repo, "--sort=refname").await? {
        let side = if b.remote {
            &mut names.remote
        } else {
            &mut names.local
        };
        side.insert(b.branch.to_lowercase());
    }
    Ok(names)
}

/// `<prefix>/`, chaque `/` précédé d'une branche locale devenant `-` : à côté d'une branche `evan`, git
/// refuse `evan/x`, donc `evan-x` (Orca, `flattenBlockedBranchSegment`). Un distant ne gêne pas.
fn joined_prefix(branches: &Branches, prefix: &str) -> String {
    prefix.split('/').fold(String::new(), |mut joined, part| {
        joined += part;
        let blocked = branches.local.contains(&joined.to_lowercase());
        joined.push(if blocked { '-' } else { '/' });
        joined
    })
}

/// `branch` existe, ou une branche est au-dessous d'elle : git ne garde pas `a` et `a/b` ensemble.
/// Au-dessus : voir `joined_prefix`.
fn branch_taken(branches: &Branches, branch: &str) -> bool {
    let branch = branch.to_lowercase();
    let blocks = |b: &String| {
        b.strip_prefix(&branch)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    branches.local.iter().chain(&branches.remote).any(blocks)
}

/// `WorkspaceCreate` : refus immédiats, avant tout git, puis l'opération, dans sa propre tâche.
pub(crate) async fn start(
    ctx: &OpCtx,
    req: v1::WorkspaceCreate,
) -> Result<v1::response::Result, v1::Error> {
    if !["", "run", "skip"].contains(&req.setup.as_str()) {
        let message = format!("unknown setup choice {:?}", req.setup);
        return Err(err("invalid_argument", message));
    }
    let (checkout, folder) = {
        let db = ctx.projects.db();
        let (checkout, folder) = checkout_kind(&db, &req.project_id)?;
        if !req.parent_id.is_empty() {
            let child = WorkspaceRow {
                checkout_id: Some(checkout.id.clone()),
                ..Default::default()
            };
            workspace_parent(&db, &child, &req.parent_id).map_err(db_err)??;
        }
        (checkout, folder)
    };
    // Agent demandé : refusé avant tout git s'il ne peut pas partir (non installé, désactivé, invalide).
    if let (Some(launch), Some(agents)) = (&req.agent, &ctx.agents) {
        agents.prepare_launch(launch).await?;
    }
    let (setup, local_only) = main_setup(ctx, &checkout, folder).await?;
    if needs_decision(&req, &setup, local_only) {
        return Err(err(
            "setup_decision_required",
            "the setup script needs a decision first",
        ));
    }
    let label = [&req.name, &req.branch].map(|s| s.trim());
    let op = operations::start(
        &ctx.projects,
        v1::Operation {
            kind: "create".into(),
            project_id: req.project_id.clone(),
            label: label
                .into_iter()
                .find(|l| !l.is_empty())
                .unwrap_or("")
                .into(),
            retry: Some(req.clone()),
            ..Default::default()
        },
    )?;
    let started = v1::OperationStarted {
        op_id: op.op_id.clone(),
    };
    let ctx = ctx.clone();
    // Hors de la requête, qui tient la barrière d'écriture : la tâche la prend elle-même.
    tokio::spawn(async move {
        let outcome = create(&ctx, &op, &req).await;
        match &outcome {
            Ok(_) => trust_for_codex(&ctx, &req.project_id),
            Err(e) => {
                tracing::warn!(op = %op.op_id, code = %e.code, "création d'espace : {}", e.message)
            }
        }
        op.done(outcome);
    });
    Ok(v1::response::Result::OperationStarted(started))
}

/// Projet `pre-trust` (importé d'Orca) : Codex fait confiance à la racine de son checkout principal, jamais à
/// un worktree (Codex résout la confiance d'un worktree sur elle ; J6b, spec §5.5). Dans sa propre tâche,
/// sous la barrière d'écriture, lectures de la base hors du runtime ; jamais bloquant, un échec est
/// journalisé. Sans effet si l'intégration de Codex est coupée, Codex absent ou `NYRIS_AGENT_INTEGRATIONS=0`.
pub(crate) fn trust_for_codex(ctx: &OpCtx, project_id: &str) {
    spawn_codex_trust(ctx, Project::Id(project_id.to_owned()));
}

/// `WorkspaceActivate` : à la première ouverture d'un projet depuis le démarrage du démon (tant que la
/// confiance n'a pas été posée), `trust_for_codex`.
pub(crate) fn trust_on_open(ctx: &OpCtx, workspace_id: &str) {
    spawn_codex_trust(ctx, Project::OfWorkspace(workspace_id.to_owned()));
}

/// Projet dont Codex doit approuver la racine.
enum Project {
    Id(String),
    /// Projet de l'espace ; ignoré si sa confiance est déjà posée depuis le démarrage.
    OfWorkspace(String),
}

fn spawn_codex_trust(ctx: &OpCtx, project: Project) {
    let Some(agents) = ctx.agents.clone() else {
        return;
    };
    let (projects, writes) = (ctx.projects.clone(), ctx.writes.clone());
    tokio::spawn(async move {
        let lookup = {
            let agents = agents.clone();
            tokio::task::spawn_blocking(move || codex_trust_target(&projects, &agents, &project))
        };
        let Ok(Some((project_id, root))) = lookup.await else {
            return;
        };
        let Ok(_entered) = writes.enter().await else {
            return;
        };
        match agents.trust_codex_project(root.clone()).await {
            Ok(true) => {
                agents.mark_opened(&project_id);
                tracing::info!(root = %root.display(), "dossier approuvé dans Codex");
            }
            Ok(false) => {}
            Err(e) => tracing::warn!(
                root = %root.display(),
                code = e.code,
                "confiance de Codex non posée : {}",
                e.message
            ),
        }
    });
}

/// Projet `pre-trust` visé et racine de son checkout principal ; `None` : rien à faire. Lit la base.
fn codex_trust_target(
    projects: &Projects,
    agents: &crate::agents::Agents,
    project: &Project,
) -> Option<(String, PathBuf)> {
    let db = projects.db();
    let project_id = match project {
        Project::Id(id) => id.clone(),
        Project::OfWorkspace(workspace_id) => {
            let checkout_id = db.workspace(workspace_id).ok()??.checkout_id?;
            let id = db
                .checkouts()
                .ok()?
                .into_iter()
                .find(|c| c.id == checkout_id)?
                .project_id;
            if agents.opened(&id) {
                return None;
            }
            id
        }
    };
    let pre_trust = db
        .projects()
        .ok()?
        .iter()
        .any(|p| p.id == project_id && p.agent_trust.as_deref() == Some("pre-trust"));
    if !pre_trust {
        return None;
    }
    let (checkout, _) = checkout_kind(&db, &project_id).ok()?;
    Some((project_id, PathBuf::from(checkout.path)))
}

/// Script du dépôt pas encore approuvé, ou politique `ask`, sans que la demande ait tranché.
/// `local_only` : setup local seul, il part sans attendre les commandes d'onglet du dépôt.
fn needs_decision(req: &v1::WorkspaceCreate, setup: &v1::SetupInfo, local_only: bool) -> bool {
    let unapproved = !local_only && !setup.trusted && setup.hash != req.approved_setup_hash;
    match req.setup.as_str() {
        "run" => unapproved,
        "skip" => false,
        _ => match setup.policy.as_str() {
            "ask" => !setup.source.is_empty(),
            "skip-by-default" => false,
            _ => unapproved,
        },
    }
}

/// Mène la création à son terme, ou défait ce qu'elle a posé.
async fn create(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::WorkspaceCreate,
) -> Result<v1::OperationResult, v1::Error> {
    op.progress("Préparation", None, "");
    let checkout_id = checkout_kind(&ctx.projects.db(), &req.project_id)?.0.id;
    let serial = ctx.projects.operations.serial(&checkout_id);
    let _serial = op.or_cancelled(serial).await?;
    // Relu : l'attente a pu être longue.
    let (checkout, folder) = checkout_kind(&ctx.projects.db(), &req.project_id)?;
    let sourced = !req.from_review.is_empty() || !req.from_issue.is_empty();
    if folder && sourced {
        return Err(err(
            "invalid_argument",
            "a folder project has no review or issue workspace",
        ));
    }
    if folder {
        return create_folder(ctx, op, req, &checkout).await;
    }
    let item = item_of(ctx, op, req, &checkout).await?;
    let req = &item_request(req, item.as_ref(), Path::new(&checkout.path)).await?;
    let mut made = None;
    let outcome = create_worktree(ctx, op, req, &checkout, &mut made, item.as_ref()).await;
    if let (Err(_), Some(made)) = (&outcome, made) {
        undo(ctx, &checkout, made).await;
    }
    outcome
}

/// Clé d'`extra_json` d'un espace créé depuis une PR (T11 tour 1) : `{"fork": …}`. Son setup ne
/// part que sur l'empreinte exacte de son contenu, jamais « toujours » (`runner::setup_run`, l'aperçu) ; fork,
/// tout git de Nyris qui y écrit coupe ses crochets, toujours (ruling I4 révisé : lier une approbation à tout
/// le code qu'un crochet peut lancer n'est pas tenable ; git au terminal reste libre). Seule la création la pose
/// (l'import d'Orca ne la connaît pas ; posée à la main, elle ne fait que restreindre).
const REVIEW_KEY: &str = "nyrisReview";

/// Marque d'un espace créé depuis une PR.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReviewMark {
    pub fork: bool,
}

/// Marque lue dans `extra_json` ; un champ illisible vaut le plus strict, une colonne illisible qui nomme la
/// marque aussi (fork).
pub(crate) fn review_mark(extra_json: &str) -> Option<ReviewMark> {
    let Ok(extra) = serde_json::from_str::<serde_json::Value>(extra_json) else {
        return extra_json
            .contains(REVIEW_KEY)
            .then_some(ReviewMark { fork: true });
    };
    let mark = extra.get(REVIEW_KEY)?;
    Some(ReviewMark {
        fork: mark.get("fork").and_then(serde_json::Value::as_bool) != Some(false),
    })
}

/// `extra_json` avec la marque `mark`, ses autres clés gardées.
pub(crate) fn with_review_mark(extra_json: &str, mark: &ReviewMark) -> String {
    let mut extra: serde_json::Value = serde_json::from_str(extra_json).unwrap_or_default();
    if !extra.is_object() {
        extra = serde_json::json!({});
    }
    extra[REVIEW_KEY] = serde_json::json!({ "fork": mark.fork });
    extra.to_string()
}

/// PR (tête récupérée et vérifiée, et sa référence locale) ou issue d'où part l'espace.
enum Item {
    Review(ReviewStart, String),
    Issue(IssueStart),
}

/// Lecture de l'hébergeur dans la tâche de l'opération (jamais sous la barrière d'écriture), menée à sa
/// fin même annulée.
async fn item_of(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::WorkspaceCreate,
    checkout: &CheckoutRow,
) -> Result<Option<Item>, v1::Error> {
    use crate::forge::exec::{Cli, locate};
    let (review, issue) = (req.from_review.trim(), req.from_issue.trim());
    if review.is_empty() && issue.is_empty() {
        return Ok(None);
    }
    if !review.is_empty() && !issue.is_empty() {
        return Err(err(
            "invalid_argument",
            "from_review or from_issue, not both",
        ));
    }
    op.progress("Lecture de l'hébergeur", None, "");
    let rc = crate::forge::review::Ctx {
        forge: crate::forge::exec::forge(),
        projects: ctx.projects.clone(),
        writes: ctx.writes.clone(),
        gh: locate(Cli::Gh, &ctx.terminals).await,
        glab: locate(Cli::Glab, &ctx.terminals).await,
        gesture: true,
    };
    if !review.is_empty() {
        let place = (Path::new(&checkout.path), checkout.id.as_str());
        let started = crate::forge::items::review_start(&rc, op, &req.project_id, place, review);
        let (start, fetched) = started.await?;
        return Ok(Some(Item::Review(start, fetched)));
    }
    let start = crate::forge::items::issue_start(&rc, op, &req.project_id, issue).await?;
    Ok(Some(Item::Issue(start)))
}

/// Note d'un espace sur la PR d'un fork, sans amont.
const FORK_NOTE: &str = "PR d'un fork : pousser demande les droits du fork";

/// Titre de l'hébergeur en nom d'espace : sans caractère caché, 80 caractères au plus.
fn title_name(title: &str) -> String {
    let kept: String = title
        .chars()
        .map(|c| {
            if nyris_runtime::hidden::hidden(c) {
                ' '
            } else {
                c
            }
        })
        .take(80)
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// La demande que la création mène : nom tiré du titre (sauf nom saisi) ; PR du même dépôt, sa branche de
/// tête (existante) ; fork, `pr-<n>` (suffixée si prise), sans amont, et la note ; issue, branche tirée du
/// nom (règles de J3c).
async fn item_request(
    req: &v1::WorkspaceCreate,
    item: Option<&Item>,
    repo: &Path,
) -> Result<v1::WorkspaceCreate, v1::Error> {
    let mut r = req.clone();
    let title = match item {
        None => return Ok(r),
        Some(Item::Review(s, _)) => &s.title,
        Some(Item::Issue(i)) => &i.title,
    };
    if r.name.trim().is_empty() {
        r.name = title_name(title);
    }
    match item {
        Some(Item::Review(s, _)) if !s.fork => {
            r.branch.clone_from(&s.head);
            r.existing_branch = true;
        }
        Some(Item::Review(s, _)) => {
            r.existing_branch = false;
            r.branch = String::new();
            for k in 1..=100 {
                let name = match k {
                    1 => format!("pr-{}", s.number),
                    k => format!("pr-{}-{k}", s.number),
                };
                if absent(repo, &name).await.is_ok() {
                    r.branch = name;
                    break;
                }
            }
            if r.branch.is_empty() {
                return Err(err("branch_exists", "no free pr-<n> branch"));
            }
            r.comment = match r.comment.trim() {
                "" => FORK_NOTE.to_owned(),
                c => format!("{c}\n{FORK_NOTE}"),
            };
        }
        _ => {
            r.branch = String::new();
            r.existing_branch = false;
        }
    }
    Ok(r)
}

/// Départ d'un espace sur une PR, toujours au commit vérifié par `review_start` (jamais relu chez le
/// distant : il a pu bouger depuis). Fork : une branche neuve, sans amont. Même dépôt : la branche de tête,
/// créée à ce commit, ou la locale de ce nom si elle y est (ou en retard : avancée, `advance`), sinon refus
/// `branch_diverged` ; amont `<distant>/<tête>` posé ensuite (`upstream`). Base : celle de la PR chez le
/// distant, si connue.
async fn review_origin(repo: &Path, s: &ReviewStart, fetched: &str) -> Result<Origin, v1::Error> {
    let base = match s.base.is_empty() {
        true => None,
        false => {
            let at = format!("refs/remotes/{}/{}", s.remote, s.base);
            bases::pin(repo, &at).await.ok()
        }
    };
    let at = |name: &str| Base {
        name: name.to_owned(),
        rev: s.sha.clone(),
        remote: None,
    };
    if s.fork {
        return Ok(Origin {
            base,
            existing: None,
            from: Some(at(&s.sha)),
            upstream: None,
            advance: None,
        });
    }
    let local = format!("refs/heads/{}", s.head);
    let list = git::worktrees(repo).await?;
    if let Some(w) = list.iter().find(|w| w.branch.as_ref() == Some(&local)) {
        let message = format!("{} is checked out at {}", s.head, w.path.display());
        return Err(err("branch_exists", message));
    }
    let existing = Some(ExistingBranch {
        branch: s.head.clone(),
        track: None,
    });
    let upstream = Some((s.remote.clone(), s.head.clone()));
    let Some(tip) = bases::commit(repo, &local).await? else {
        return Ok(Origin {
            base,
            existing,
            from: Some(at(fetched)),
            upstream,
            advance: None,
        });
    };
    let advance = if tip.eq_ignore_ascii_case(&s.sha) {
        None
    } else if ancestor(repo, &tip, &s.sha).await {
        Some((tip, s.sha.clone()))
    } else {
        let message = format!("local branch {} differs from the review head", s.head);
        return Err(err("branch_diverged", message));
    };
    Ok(Origin {
        base,
        existing,
        from: None,
        upstream,
        advance,
    })
}

/// `old` est un ancêtre de `new` (deux SHA lus ou vérifiés).
async fn ancestor(repo: &Path, old: &str, new: &str) -> bool {
    let args = ["merge-base", "--is-ancestor", old, new];
    git::git(repo, &args, &[], Mode::Read).await.is_ok()
}

/// Avance la branche `branch` de `old` à `new`, si elle est toujours à `old` (sinon `branch_diverged`).
async fn advance(
    op: &OpHandle,
    repo: &Path,
    branch: &str,
    (old, new): &(String, String),
    env: &[(String, String)],
) -> Result<(), v1::Error> {
    let lock = op.or_cancelled(git::write_lock(repo)).await?;
    let _common = op.or_cancelled(git::common_lock(repo, env)).await??;
    let full = format!("refs/heads/{branch}");
    let operands = [OsStr::new(&full), OsStr::new(new), OsStr::new(old)];
    let moved = git::git_locked(
        Some(lock),
        repo,
        &["update-ref"],
        &operands,
        Mode::Write,
        env,
    );
    match moved.await {
        Ok(_) => Ok(()),
        Err(e) if e.code == "git_failed" => {
            let message = format!("local branch {branch} moved: {}", e.message);
            Err(err("branch_diverged", message))
        }
        Err(e) => Err(e),
    }
}

/// Amont `<remote>/<head>` de la branche `branch`, écrit à la main : `git branch -u` refuse quand aucune
/// règle `fetch` du distant ne range la tête (clone à branche unique). `@{u}` toujours introuvable : une
/// règle `fetch` pour cette branche, là où `review_start` l'a récupérée (ruling J5d T11). La règle est un
/// motif (`<head>*`, ruling T11 tour 3) : une règle exacte ferait échouer tout `git fetch` du distant une
/// fois la branche de la PR supprimée chez l'hébergeur ; le motif prend aussi les branches qui commencent
/// par ce nom.
async fn track(
    repo: &Path,
    branch: &str,
    (remote, head): &(String, String),
    env: &[(String, String)],
) -> Result<(), v1::Error> {
    // Une référence validée ne contient jamais `*` ; vérifié quand même, avant toute écriture : le motif
    // du refspec en dépend.
    if head.contains('*') {
        return Err(err("invalid_argument", "head branch contains '*'"));
    }
    let set = async |args: &[&str]| git::git_with(repo, args, &[], Mode::Write, env).await;
    set(&[
        "config",
        "--local",
        &format!("branch.{branch}.remote"),
        remote,
    ])
    .await?;
    let merge = format!("refs/heads/{head}");
    set(&[
        "config",
        "--local",
        &format!("branch.{branch}.merge"),
        &merge,
    ])
    .await?;
    let tracking = format!("refs/remotes/{remote}/{head}");
    let upstream = format!("{branch}@{{u}}");
    let args = ["rev-parse", "--symbolic-full-name", &upstream];
    let found = git::git_with(repo, &args, &[], Mode::Read, env).await;
    if found.is_ok_and(|f| f.trim() == tracking) {
        return Ok(());
    }
    let spec = format!("+{merge}*:{tracking}*");
    let key = format!("remote.{remote}.fetch");
    set(&["config", "--local", "--add", &key, &spec])
        .await
        .map(drop)
}

fn asked(req: &v1::WorkspaceCreate) -> v1::WorkspaceCreatePreview {
    v1::WorkspaceCreatePreview {
        project_id: req.project_id.clone(),
        name: req.name.clone(),
        branch: req.branch.clone(),
        existing_branch: req.existing_branch,
        ..Default::default()
    }
}

/// Un espace de plus sur le dossier du projet, sans git.
async fn create_folder(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::WorkspaceCreate,
    checkout: &CheckoutRow,
) -> Result<v1::OperationResult, v1::Error> {
    let (home, asked) = (home_dir(), asked(req));
    let p = plan(&ctx.projects, &ctx.settings, Path::new(&home), &asked);
    let p = op.or_cancelled(p).await??;
    op.set_label(&p.display);
    let _gate = ctx.writes.enter().await?;
    op.check()?;
    let row = WorkspaceRow {
        path: checkout.path.clone(),
        kind: "folder".into(),
        display_name: Some(p.display),
        ..new_row(req, checkout)
    };
    let id = ctx
        .projects
        .db()
        .in_transaction(|db| write_metadata(db, row.clone()));
    let id = id.map_err(db_err)?;
    ctx.projects.changed();
    let mut warnings = Vec::new();
    if let Some(launch) = &req.agent {
        let ws = WorkspaceRow {
            id: id.clone(),
            ..row
        };
        warnings = agent_tab(ctx, &ws, launch, None, None, SetupWait::No).await;
    }
    Ok(v1::OperationResult {
        project_id: req.project_id.clone(),
        workspace_id: id,
        warnings,
        ..Default::default()
    })
}

/// Ce qu'une création a posé.
struct Made {
    /// Dossier créé par `claim`, qu'un autre a pu remplir ou remplacer depuis : `ours` tranche.
    path: PathBuf,
    key: String,
    /// Branche de l'espace.
    branch: String,
    /// Commit où `create_branch` a créé `branch`. Absent : elle n'est pas à nous.
    created: Option<String>,
    /// Espaces connus avant `git worktree add`.
    known: HashSet<String>,
    /// Dossiers partagés, peut-être liés dans le worktree : déliés avant que git ne l'efface.
    shared: Vec<String>,
    /// `Neutral::env` de l'emplacement non approuvé (vide : approuvé), pour la défaite aussi.
    env: Vec<(String, String)>,
}

impl Made {
    /// `entry`, au chemin de `self`, est notre worktree : il est sur notre branche.
    fn ours(&self, entry: &WorktreeEntry) -> bool {
        let branch = entry.branch.as_deref();
        branch.and_then(|b| b.strip_prefix("refs/heads/")) == Some(&self.branch)
    }

    /// Ce que git liste au chemin de `self`.
    async fn listed(&self, repo: &Path) -> Result<Option<WorktreeEntry>, v1::Error> {
        let list = git::worktrees(repo).await?;
        Ok(list.into_iter().find(|e| path_key(&e.path) == self.key))
    }
}

async fn create_worktree(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::WorkspaceCreate,
    checkout: &CheckoutRow,
    made: &mut Option<Made>,
    item: Option<&Item>,
) -> Result<v1::OperationResult, v1::Error> {
    let repo = Path::new(&checkout.path);
    let mut warnings: Vec<String> = Vec::new();
    // Contenu d'une PR (du fork ou non) : crochets du nouveau worktree et setup coupés tant que
    // l'utilisateur n'a pas approuvé ce contenu-là.
    let strict = matches!(item, Some(Item::Review(..)));

    // Avant tout git du dépôt : configuration exécutable neutralisée tant que l'emplacement n'est pas
    // approuvé ; illisible, ou une clé que Nyris ne sait pas neutraliser : refus, aucun git ne tourne.
    let location = scm::read_location(
        &ctx.projects,
        repo.to_path_buf(),
        checkout.id.clone(),
        Queue::Interactive,
    );
    let location = op.or_cancelled(location).await??;
    let env_of = |l: &scm::Reader| {
        if l.approved {
            Vec::new()
        } else {
            l.neutral.env()
        }
    };
    let mut env = env_of(&location);
    let origin = match item {
        Some(Item::Review(s, fetched)) => {
            op.or_cancelled(review_origin(repo, s, fetched)).await??
        }
        _ => op.or_cancelled(origin(repo, req, checkout)).await??,
    };
    let (home, asked) = (home_dir(), asked(req));
    let first = plan(&ctx.projects, &ctx.settings, Path::new(&home), &asked);
    let first = op.or_cancelled(first).await??;
    op.set_label(&first.display);
    let existing = origin.existing.as_ref();
    if origin.from.is_some() {
        // Avant la récupération, qui peut être longue ; `create_branch` a le dernier mot.
        let branch = existing.map_or(&first.branch, |e| &e.branch);
        op.or_cancelled(absent(repo, branch)).await??;
    }

    op.progress("Récupération de la base", None, "");
    if let Some(from) = &origin.from {
        // Récupération sans geste : crochets coupés, approuvé ou non.
        let mut neutral = location.neutral.clone();
        neutral
            .config
            .extend(scm::config::hooks_off(&location.classified));
        let fetched = op.or_cancelled(bases::fetch_base(repo, from, &neutral));
        if let Err(message) = fetched.await? {
            tracing::warn!(base = %from.name, "base non récupérée : {message}");
            warnings.push("base_fetch_failed".into());
        }
        if existing.is_none() && !strict && workspace_settings(&ctx.settings).refresh_base_on_create
        {
            // Dans sa propre tâche : annulée, l'opération finit, et git n'est coupé nulle part.
            let (root, base) = (repo.to_path_buf(), from.clone());
            let (projects, id) = (ctx.projects.clone(), checkout.id.clone());
            let refresh =
                tokio::spawn(async move { bases::refresh(&projects, &id, &root, &base).await });
            // Tâche perdue : peut-être au milieu du `merge`, comme un `merge` encore en cours.
            let refreshed = op.or_cancelled(refresh).await?;
            let refreshed = refreshed.unwrap_or(Some(Refresh::MergeStillRunning));
            warnings.extend(match refreshed {
                None | Some(Refresh::Updated) => None,
                Some(Refresh::SkippedDirtyWorktree) => Some("base_refresh_dirty".into()),
                Some(Refresh::SkippedNotFastForward) => Some("base_refresh_diverged".into()),
                Some(Refresh::SkippedError | Refresh::MergeStillRunning) => {
                    Some("base_refresh_failed".into())
                }
                // L'espace part de la dernière base locale.
                Some(Refresh::SkippedUntrusted) => Some("base_refresh_untrusted".into()),
                Some(Refresh::SkippedTerminal) => Some("base_refresh_terminal".into()),
            });
            // L'avance a pu changer l'arbre (crochets suivis, cibles d'inclusion) : l'approbation prise
            // avant ne vaut peut-être plus. Relue ; un refus arrête la création.
            let again = scm::read_location(
                &ctx.projects,
                repo.to_path_buf(),
                checkout.id.clone(),
                Queue::Interactive,
            );
            let again = op.or_cancelled(again).await??;
            env = if refreshed == Some(Refresh::MergeStillRunning) {
                // Une inclusion, ou une clé que Nyris ne sait pas neutraliser, peut changer avec l'arbre :
                // refus, avant tout dossier.
                if let Some(e) = again.classified.unknown() {
                    let message = format!(
                        "base still updating and repository sets {}: try again once it finishes",
                        e.key
                    );
                    return Err(err("git_config_unknown", message));
                }
                // L'arbre change peut-être encore : neutralisé, approuvé ou non.
                let mut n = scm::config::neutralize(&again.classified);
                n.config.extend(scm::config::hooks_off(&again.classified));
                n.env()
            } else {
                env_of(&again)
            };
        }
    }

    op.progress("Création", None, "");
    let rows = ctx.projects.db().workspaces().map_err(db_err)?;
    let p = op.or_cancelled(claim(ctx, repo, &asked, first)).await??;
    let made = made.insert(Made {
        key: path_key(&p.path),
        path: p.path.clone(),
        branch: existing.map_or(&p.branch, |e| &e.branch).clone(),
        created: None,
        known: rows.into_iter().map(|w| w.id).collect(),
        shared: Vec::new(),
        env: env.clone(),
    });
    op.set_label(&p.display);
    if let Some(from) = &origin.from {
        let track = existing.is_some_and(|e| e.track.is_some());
        create_branch(op, repo, from, track, made, &env).await?;
    }
    if let Some(moved) = &origin.advance {
        advance(op, repo, &made.branch, moved, &env).await?;
    }
    if let Some(upstream) = &origin.upstream {
        op.or_cancelled(track(repo, &made.branch, upstream, &env))
            .await??;
    }
    let env = tree_env(ctx, op, repo, checkout, env, strict).await?;
    let entry = add(op, repo, made, &mut warnings, &env).await?;
    if existing.is_none()
        && let Some(base) = &origin.base
    {
        configure(repo, &made.branch, &base.name).await;
    }
    op.check()?;

    // Fichier du checkout principal illisible : ni lien ni avertissement (`setup_file_invalid` ne parle que
    // de celui du nouvel espace).
    made.shared = shared_files::declared(repo);
    let shared = async {
        let mut found = shared_files::link_shared(repo, &entry.path, &made.shared).await;
        found.extend(shared_files::copy_includes(repo, &entry.path, shared_files::BUDGET).await);
        found
    };
    warnings.extend(op.or_cancelled(shared).await?);

    let row = WorkspaceRow {
        path: entry.path.to_string_lossy().into_owned(),
        kind: "worktree".into(),
        // Le nom du dossier s'affiche de lui-même.
        display_name: (p.display != p.dir).then_some(p.display),
        base_ref: origin.base.as_ref().map(|b| b.name.clone()),
        preserve_branch: existing.is_some(),
        // Retenus pour la suppression : le fichier du checkout principal peut changer d'ici là. Espace
        // d'une PR : sa marque (`review_mark`).
        extra_json: match item {
            Some(Item::Review(s, _)) => {
                let mark = ReviewMark { fork: s.fork };
                with_review_mark(&shared_files::links_json(&made.shared), &mark)
            }
            _ => shared_files::links_json(&made.shared),
        },
        ..new_row(req, checkout)
    };
    let ws = {
        let _gate = ctx.writes.enter().await?;
        op.check()?;
        let links = match item {
            Some(Item::Review(s, _)) => (Some(s.link.as_str()), None),
            Some(Item::Issue(i)) => (None, Some(i.link.as_str())),
            None => (None, None),
        };
        let id = ctx.projects.db().in_transaction(|db| {
            let id = write_metadata(db, row.clone())?;
            if links != (None, None) {
                db.set_links(&id, links.0, links.1)?;
            }
            Ok(id)
        });
        let id = id.map_err(db_err)?;
        lock(&ctx.projects.git).insert(id.clone(), GitFacts::from(&entry));
        ctx.projects.changed();
        WorkspaceRow { id, ..row }
    };

    op.progress("Setup", None, "");
    let before = warnings.len();
    let setup = run_setup(ctx, op, req, checkout, &ws, &mut warnings, strict).await?;
    // `wait-for-setup` (J6b) : les commandes d'onglet et l'agent attendent la réussite du setup ; un
    // setup voulu mais pas lancé (confiance refusée, lancement en échec) vaut un échec.
    let commands = setup.tabs.iter().any(|t| t.command.is_some());
    let not_started = setup.skipped == "setup_trust_mismatch"
        || warnings[before..].iter().any(|w| w == "setup_start_failed");
    let wait_setup =
        match (commands || req.agent.is_some()) && waits_for_setup(ctx, checkout, &ws).await {
            false => SetupWait::No,
            true if not_started => SetupWait::NotStarted,
            true => SetupWait::Outcome,
        };
    // Sans attendre la fin du setup ; créés avant la fin de l'opération, l'espace activé les montre.
    if op.check().is_ok() {
        let tabs = default_tabs::open(ctx, &ws, &setup.tabs, setup.approved, wait_setup).await;
        warnings.extend(tabs);
    }
    // PR ou issue : `issueCommand` (spec §5.15), URL et numéro de l'élément.
    let linked = match item {
        Some(Item::Issue(i)) => Some((format!("#{}", i.number), &i.url, &i.host, i.number)),
        Some(Item::Review(s, _)) => {
            let sign = if s.link.starts_with("gitlab:") {
                '!'
            } else {
                '#'
            };
            Some((format!("{sign}{}", s.number), &s.url, &s.host, s.number))
        }
        None => None,
    };
    match (linked, &req.agent) {
        _ if op.check().is_err() => {}
        // L'agent remplace `issueCommand` : l'URL de l'élément (validée) pour invite si elle est vide.
        (Some((title, url, host, _)), Some(launch)) => {
            let url = nyris_runtime::quote::artifact_url_ok(url, host).then_some(url.as_str());
            warnings.extend(agent_tab(ctx, &ws, launch, Some(title), url, wait_setup).await);
        }
        (Some((title, url, host, number)), None) => {
            let linked = Linked {
                title,
                url,
                host,
                number,
            };
            warnings.extend(issue_tab(ctx, req, checkout, &ws, &linked, strict).await);
        }
        (None, Some(launch)) => {
            warnings.extend(agent_tab(ctx, &ws, launch, None, None, wait_setup).await);
        }
        (None, None) => {}
    }
    Ok(v1::OperationResult {
        project_id: req.project_id.clone(),
        workspace_id: ws.id,
        warnings,
        setup_skipped: setup.skipped,
        ..Default::default()
    })
}

/// Politique `wait-for-setup` de l'espace `ws` (`config::waits_for_setup`), lue hors du runtime.
async fn waits_for_setup(ctx: &OpCtx, checkout: &CheckoutRow, ws: &WorkspaceRow) -> bool {
    let hooks = LocalHooks::from_json(&checkout.hook_settings_json);
    let (root, settings) = (PathBuf::from(&ws.path), ctx.settings.clone());
    let read = move || {
        let fallback = crate::agents::settings::read(&settings, None).setup_startup;
        super::config::waits_for_setup(&hooks, &root, fallback.as_deref())
    };
    tokio::task::spawn_blocking(read).await.unwrap_or(false)
}

/// Onglet d'agent d'un nouvel espace (`WorkspaceCreate.agent`, J6b) : titre `title` (élément lié), invite
/// `issue_url` si celle demandée est vide ; `wait_setup` : ce que la commande attend du setup.
/// Un échec n'est qu'un avertissement (`agent_launch_failed`) : l'espace existe.
async fn agent_tab(
    ctx: &OpCtx,
    ws: &WorkspaceRow,
    launch: &v1::AgentLaunch,
    title: Option<String>,
    issue_url: Option<&str>,
    wait_setup: SetupWait,
) -> Vec<String> {
    let Some(agents) = &ctx.agents else {
        return vec!["agent_launch_failed".into()];
    };
    let mut launch = launch.clone();
    if launch.prompt.trim().is_empty()
        && let Some(url) = issue_url
    {
        launch.prompt = url.into();
    }
    let create = v1::TerminalCreate {
        workspace_id: ws.id.clone(),
        cwd: ws.path.clone(),
        background: true,
        tab_title: title.unwrap_or_default(),
        agent: Some(launch),
        ..Default::default()
    };
    let hold = wait_setup.hold(&ctx.projects, &ws.id);
    match agents.launch_terminal(create, hold).await {
        Ok(_) => Vec::new(),
        Err(e) => {
            tracing::warn!(workspace = %ws.id, code = %e.code, "agent non lancé : {}", e.message);
            vec!["agent_launch_failed".into()]
        }
    }
}

/// PR ou issue d'où part un espace, pour `issue_tab` : titre de l'onglet (`#5`, `!45`), URL, hôte, numéro.
struct Linked<'a> {
    title: String,
    url: &'a str,
    host: &'a str,
    number: u32,
}

/// Onglet `#<n>` d'un espace créé depuis une PR ou une issue : `issueCommand` du checkout principal, développé
/// (`quote::issue_command` : URL validée et numéro, cités) et écrit à la première invite, si cette
/// commande exacte est approuvée (dans le dialogue : `approved_issue_hash`, alors retenue) ; sinon
/// l'onglet s'ouvre sans commande (`issue_command_not_run`, `issue_command_refused`). Espace d'une PR
/// (`strict`) : approuvée par cette création seule.
async fn issue_tab(
    ctx: &OpCtx,
    req: &v1::WorkspaceCreate,
    checkout: &CheckoutRow,
    ws: &WorkspaceRow,
    issue: &Linked<'_>,
    strict: bool,
) -> Vec<String> {
    let root = PathBuf::from(&checkout.path);
    let found = tokio::task::spawn_blocking(move || super::config::issue_command(&root)).await;
    let (file, command) = match found.ok().flatten() {
        None => return Vec::new(),
        Some(Ok(found)) => found,
        Some(Err(e)) => {
            tracing::warn!(workspace = %ws.id, "issueCommand refusée : {e}");
            return vec!["issue_command_refused".into()];
        }
    };
    let hash = trust::hash(&command);
    // Espace d'une PR : la commande tournerait sur le contenu de la PR ; seule l'approbation de cette
    // création-ci vaut, jamais une passée.
    let exact = req.approved_issue_hash == hash;
    let mut trusted = match strict {
        true => exact,
        false => trust::issue_trusted(&ctx.projects.db(), &checkout.id, &file, &command),
    };
    if !trusted
        && exact
        && let Ok(_gate) = ctx.writes.enter().await
    {
        let db = ctx.projects.db();
        let added = db.trust_add(&checkout.id, &file, trust::ISSUE_KIND, &hash, now_ms());
        trusted = added.is_ok();
    }
    let windows = cfg!(windows);
    let expanded =
        nyris_runtime::quote::issue_command(&command, issue.url, issue.host, issue.number, windows);
    let mut warnings = Vec::new();
    let command = match (trusted, expanded) {
        (_, None) => {
            warnings.push("issue_command_refused".into());
            None
        }
        (false, Some(_)) => {
            warnings.push("issue_command_not_run".into());
            None
        }
        (true, Some(c)) => Some(c),
    };
    let tab = super::config::Tab {
        title: Some(issue.title.clone()),
        command,
        color: None,
    };
    warnings.extend(default_tabs::open(ctx, ws, &[tab], true, SetupWait::No).await);
    warnings
}

/// D'où part un espace.
struct Origin {
    /// Base rangée avec l'espace. À côté d'une branche existante, elle ne sert que d'information :
    /// introuvable, elle est absente.
    base: Option<Base>,
    existing: Option<ExistingBranch>,
    /// Départ de la branche à créer : la base, ou la branche distante à suivre (`existing.track`), ou le
    /// commit vérifié d'une PR. Absent : la branche locale existe déjà.
    from: Option<Base>,
    /// PR du même dépôt : `(distant, tête)`, amont posé après coup (`track`).
    upstream: Option<(String, String)>,
    /// PR du même dépôt, branche locale en retard : `(son commit, la tête vérifiée)`.
    advance: Option<(String, String)>,
}

async fn origin(
    repo: &Path,
    req: &v1::WorkspaceCreate,
    checkout: &CheckoutRow,
) -> Result<Origin, v1::Error> {
    let base = async {
        let base = bases::resolve(repo, &req.base_ref, checkout.base_ref.as_deref()).await?;
        bases::pin(repo, &base).await
    };
    if !req.existing_branch {
        let base = Some(base.await?);
        return Ok(Origin {
            from: base.clone(),
            base,
            existing: None,
            upstream: None,
            advance: None,
        });
    }
    let existing = bases::existing_branch(repo, &req.branch).await?;
    let local = format!("refs/heads/{}", existing.branch);
    let list = git::worktrees(repo).await?;
    if let Some(w) = list.iter().find(|w| w.branch.as_ref() == Some(&local)) {
        let message = format!("{} is checked out at {}", existing.branch, w.path.display());
        return Err(err("branch_exists", message));
    }
    let from = match &existing.track {
        Some(track) => Some(bases::pin(repo, track).await?),
        None => None,
    };
    Ok(Origin {
        base: base.await.ok(),
        existing: Some(existing),
        from,
        upstream: None,
        advance: None,
    })
}

/// `branch_exists` si la branche locale `branch` existe. Demandé à git : à la casse près, une branche peut
/// en être une autre selon le disque.
async fn absent(repo: &Path, branch: &str) -> Result<(), v1::Error> {
    match bases::commit(repo, &format!("refs/heads/{branch}")).await? {
        Some(_) => Err(err(
            "branch_exists",
            format!("branch {branch} already exists"),
        )),
        None => Ok(()),
    }
}

/// Crée le dossier, vide, que git remplira : celui de `first` s'il est resté libre pendant la récupération,
/// sinon le nom suivant.
async fn claim(
    ctx: &OpCtx,
    repo: &Path,
    asked: &v1::WorkspaceCreatePreview,
    first: Planned,
) -> Result<Planned, v1::Error> {
    let home = home_dir();
    let auto_branch = !asked.existing_branch && asked.branch.trim().is_empty();
    let mut next = Some(first);
    for _ in 0..10 {
        let p = match next.take() {
            Some(p) if auto_branch && absent(repo, &p.branch).await.is_err() => continue,
            Some(p) => p,
            None => plan(&ctx.projects, &ctx.settings, Path::new(&home), asked).await?,
        };
        // Aucune attente après : le dossier créé est toujours rendu à l'appelant.
        if claim_dir(&p.path)? {
            return Ok(p);
        }
    }
    Err(err("invalid_name", "no free workspace folder"))
}

/// Crée `path` et ses parents ; faux s'il existe déjà.
fn claim_dir(path: &Path) -> Result<bool, v1::Error> {
    let created = match path.parent() {
        Some(parent) => std::fs::create_dir_all(parent).and_then(|()| std::fs::create_dir(path)),
        None => std::fs::create_dir(path),
    };
    match created {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::AlreadyExists && path.symlink_metadata().is_ok() => {
            Ok(false)
        }
        Err(e) => Err(err("io", format!("cannot create {}: {e}", path.display()))),
    }
}

/// Crée la branche de `made` depuis `from`, ou la suit (`track`). À part de `worktree add` : son issue dit
/// si la branche est à nous. L'attente du verrou s'annule, jamais git : il est bref et borné.
async fn create_branch(
    op: &OpHandle,
    repo: &Path,
    from: &Base,
    track: bool,
    made: &mut Made,
    env: &[(String, String)],
) -> Result<(), v1::Error> {
    let lock = op.or_cancelled(git::write_lock(repo)).await?;
    // Références partagées : le verrou commun, comme l'annulation et la suppression d'une branche.
    let _common = op.or_cancelled(git::common_lock(repo, env)).await??;
    let start = bases::commit(repo, &from.rev).await?;
    let start = start.ok_or_else(|| err("invalid_argument", format!("{} is gone", from.name)))?;
    let (track, rev) = match track {
        true => ("--track", &from.rev),
        false => ("--no-track", &start),
    };
    let operands = [OsStr::new(&made.branch), OsStr::new(rev)];
    let args = ["branch", "--quiet", track];
    match git::git_locked(Some(lock), repo, &args, &operands, Mode::Write, env).await {
        Ok(_) => {
            made.created = Some(start);
            Ok(())
        }
        Err(e) if e.code == "git_failed" => absent(repo, &made.branch).await.and(Err(e)),
        Err(e) => Err(e),
    }
}

/// Environnement de `worktree add`, qui lance filtres et `post-checkout` : relevé refait juste avant.
/// Approuvé, `env` tel quel (crochets et configuration tournent, comme au terminal) ; sinon, la
/// neutralisation de ce relevé-là, crochets coupés (`hook.<n>.command` compris) : l'emplacement a pu cesser
/// d'être approuvé depuis le premier relevé.
async fn tree_env(
    ctx: &OpCtx,
    op: &OpHandle,
    repo: &Path,
    checkout: &CheckoutRow,
    env: Vec<(String, String)>,
    strict: bool,
) -> Result<Vec<(String, String)>, v1::Error> {
    let at = scm::read_location(
        &ctx.projects,
        repo.to_path_buf(),
        checkout.id.clone(),
        Queue::Interactive,
    );
    let at = op.or_cancelled(at).await??;
    if at.approved && !strict {
        return Ok(env);
    }
    let mut n = at.neutral.clone();
    n.config.extend(scm::config::hooks_off(&at.classified));
    Ok(n.env())
}

/// `git worktree add` dans le dossier réservé ; rend notre worktree tel que git le liste, jamais celui qu'un
/// autre aurait mis là.
async fn add(
    op: &OpHandle,
    repo: &Path,
    made: &Made,
    warnings: &mut Vec<String>,
    env: &[(String, String)],
) -> Result<WorktreeEntry, v1::Error> {
    // Nom court : d'un nom complet, git détacherait la tête.
    let operands = [made.path.as_os_str(), OsStr::new(&made.branch)];
    let added = git::git_with(repo, &["worktree", "add"], &operands, Mode::Long, env);
    let added = op.or_cancelled(added).await?;
    let listed = op.or_cancelled(made.listed(repo)).await??;
    match (added, listed.filter(|e| !e.locked && made.ours(e))) {
        (Ok(_), Some(entry)) => Ok(entry),
        (Ok(_), None) => Err(err("git_failed", "git does not list the new worktree")),
        // Un `add` raté ne laisse rien ; un worktree complet, c'est `post-checkout` qui a échoué.
        (Err(e), Some(entry)) if made.path.join(".git").exists() => {
            tracing::warn!("crochet post-checkout : {}", e.message);
            warnings.push("checkout_hook_failed".into());
            Ok(entry)
        }
        (Err(e), _) => Err(e),
    }
}

/// Réglages git d'une branche neuve, comme Orca : sa base, et `git push` sans amont. Un échec n'empêche
/// rien.
async fn configure(repo: &Path, branch: &str, base: &str) {
    let key = format!("branch.{branch}.base");
    let set = async |args: &[&str]| {
        if let Err(e) = git::git(repo, args, &[], Mode::Write).await {
            tracing::warn!("git {args:?} : {}", e.message);
        }
    };
    set(&["config", "--local", "--replace-all", &key, base]).await;
    let push = "push.autoSetupRemote";
    let read = git::git(repo, &["config", "--get", push], &[], Mode::Read).await;
    // `git_failed` : réglé nulle part.
    if read.is_err_and(|e| e.code == "git_failed") {
        set(&["config", "--local", push, "true"]).await;
    }
}

/// Champs communs d'un espace créé ici, maintenant (après toute la git : une relecture commencée avant ne
/// le retire pas).
fn new_row(req: &v1::WorkspaceCreate, checkout: &CheckoutRow) -> WorkspaceRow {
    let now = now_ms();
    WorkspaceRow {
        id: uuid::Uuid::now_v7().to_string(),
        checkout_id: Some(checkout.id.clone()),
        instance_id: uuid::Uuid::now_v7().to_string(),
        origin: "nyris".into(),
        comment: req.comment.clone(),
        parent_id: Some(req.parent_id.clone()).filter(|p| !p.is_empty()),
        last_activity_at: now,
        created_at: now,
        ..Default::default()
    }
}

/// Écrit l'espace `row`, en tête du tri manuel, et rend son identifiant : celui de la ligne que la veille
/// a pu écrire avant, à ce chemin. Un parent parti entre-temps est oublié.
pub(crate) fn write_metadata(db: &Db, mut row: WorkspaceRow) -> rusqlite::Result<String> {
    let all = db.workspaces()?;
    // Les espaces d'un projet dossier partagent leur chemin avec sa racine : rien à adopter.
    if row.kind != "folder" {
        let key = path_key(Path::new(&row.path));
        let written = all.iter().find(|w| {
            w.checkout_id == row.checkout_id
                && w.gone_at.is_none()
                && path_key(Path::new(&w.path)) == key
        });
        if let Some(written) = written {
            row.id.clone_from(&written.id);
        }
    }
    // Rang décroissant, comme la barre le lit.
    let rank = |w: &WorkspaceRow| {
        w.manual_order
            .or((w.sort_order != 0).then_some(w.sort_order as f64))
    };
    let top = all.iter().filter_map(rank).max_by(f64::total_cmp);
    row.manual_order = Some(top.unwrap_or(0.0) + 1.0);
    let parent = all.iter().find(|w| Some(&w.id) == row.parent_id.as_ref());
    row.parent_id = parent.map(|p| p.id.clone());
    row.parent_instance_id = parent.map(|p| p.instance_id.clone());
    db.workspace_upsert(&row)?;
    Ok(row.id)
}

/// Ce que `run_setup` laisse aux onglets par défaut.
#[derive(Debug, Default)]
pub(crate) struct SetupOutcome {
    /// Raison d'un setup sauté (`setup_trust_mismatch`), sinon vide.
    pub skipped: String,
    /// Le contenu du fichier du worktree (setup et commandes d'onglet) approuvé à l'instant ou déjà
    /// connu : les commandes d'onglet partent.
    pub approved: bool,
    /// `defaultTabs` de la lecture approuvée, jamais relus.
    pub tabs: Vec<Tab>,
}

/// Lance le setup du nouveau worktree s'il est voulu et approuvé, et dit si les commandes d'onglet
/// peuvent partir (`setup: "skip"` compris). Seule erreur : l'annulation ou l'arrêt, avant le
/// lancement ; ensuite, l'espace existe et reste, un échec n'est qu'un avertissement.
async fn run_setup(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::WorkspaceCreate,
    checkout: &CheckoutRow,
    ws: &WorkspaceRow,
    warnings: &mut Vec<String>,
    strict: bool,
) -> Result<SetupOutcome, v1::Error> {
    let hooks = LocalHooks::from_json(&checkout.hook_settings_json);
    let (skip, ask) = match (req.setup.as_str(), hooks.setup_run_policy.as_str()) {
        ("skip", _) | ("", "skip-by-default") => (true, false),
        ("", "ask") => (false, true),
        _ => (false, false),
    };
    let setup = match Setup::load(Path::new(&ws.path), hooks).await {
        Ok(setup) => setup,
        Err(e) if skip => {
            tracing::warn!(workspace = %ws.id, code = %e.code, "onglets par défaut : {}", e.message);
            return Ok(SetupOutcome::default());
        }
        Err(e) => {
            tracing::warn!(workspace = %ws.id, code = %e.code, "setup non lancé : {}", e.message);
            warnings.push("setup_start_failed".into());
            return Ok(SetupOutcome::default());
        }
    };
    if setup.file_invalid() && !skip {
        warnings.push("setup_file_invalid".into());
    }
    // Espace d'une PR : seul le contenu exact approuvé dans le dialogue part, jamais « toujours » ni une
    // approbation passée (le fichier vient de la branche de la PR). Un setup local seul non plus : il
    // tournerait sur le contenu de la PR (`npm install`) ; « Revoir » le lance à la main.
    let exact = setup.needs_trust() && setup.content_hash() == req.approved_setup_hash;
    if strict && (setup.needs_trust() || !setup.is_empty()) && !exact {
        let skipped = match skip || setup.is_empty() {
            true => String::new(),
            false => "setup_trust_mismatch".to_owned(),
        };
        return Ok(SetupOutcome {
            skipped,
            approved: false,
            tabs: setup.tabs().to_vec(),
        });
    }
    let skipped = if skip {
        // Setup local décoché, commandes d'onglet approuvées dans la même invite : la confiance est
        // retenue (empreinte exacte), aucun script ne part.
        if setup.needs_trust() && !req.approved_setup_hash.is_empty() {
            let _gate = ctx.writes.enter().await?;
            let db = ctx.projects.db();
            let hash = &req.approved_setup_hash;
            if let Err(e) = setup.approve(&db, &checkout.id, hash, req.always_trust) {
                tracing::warn!(workspace = %ws.id, code = %e.code, "confiance non retenue : {}", e.message);
            }
        }
        String::new()
    } else if setup.is_empty() && !setup.needs_trust() {
        String::new()
    } else if ask && !setup.is_empty() {
        // Le checkout principal n'a pas de setup, la branche si : la question n'a pas été posée.
        "setup_trust_mismatch".to_owned()
    } else if ask {
        // Commandes d'onglet seules : aucun setup sauté, `default_tabs_not_run` le dit.
        String::new()
    } else {
        approve_and_start(ctx, op, req, checkout, ws, &setup, warnings).await?
    };
    Ok(SetupOutcome {
        skipped,
        approved: setup.trusted(&ctx.projects.db(), &checkout.id),
        tabs: setup.tabs().to_vec(),
    })
}

/// Approuve le contenu de `setup` et lance son script s'il en a un ; rend la raison d'un setup sauté.
async fn approve_and_start(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::WorkspaceCreate,
    checkout: &CheckoutRow,
    ws: &WorkspaceRow,
    setup: &Setup,
    warnings: &mut Vec<String>,
) -> Result<String, v1::Error> {
    let failed = |e: v1::Error, warnings: &mut Vec<String>| {
        tracing::warn!(workspace = %ws.id, code = %e.code, "setup non lancé : {}", e.message);
        warnings.push("setup_start_failed".into());
        Ok(String::new())
    };
    #[cfg(test)]
    {
        let pause = lock(&ctx.projects.operations.before_setup).clone();
        if let Some(pause) = pause {
            pause.notified().await;
        }
    }
    // Tenue jusqu'à ce que `running` soit écrit (voir `OpCtx`), jamais pendant le script.
    let _gate = ctx.writes.enter().await?;
    // Dernière occasion d'annuler : `start_setup` va ensuite à son terme, sinon personne ne suivrait le
    // script.
    op.check()?;
    let approved = setup.approve(
        &ctx.projects.db(),
        &checkout.id,
        &req.approved_setup_hash,
        req.always_trust,
    );
    let script = match approved {
        Ok(script) => script,
        // Sans script, aucun setup sauté : `default_tabs_not_run` dit ce qui ne part pas.
        Err(e) if e.code == "setup_trust_mismatch" && setup.is_empty() => return Ok(String::new()),
        Err(e) if e.code == "setup_trust_mismatch" => return Ok(e.code),
        Err(e) => return failed(e, warnings),
    };
    // Commandes d'onglet seules : rien à lancer, la confiance est retenue.
    if script.text().is_empty() {
        return Ok(String::new());
    }
    match start_setup(ctx, ws, &script).await {
        Ok(_) => Ok(String::new()),
        Err(e) => failed(e, warnings),
    }
}

/// Retire ce que la création a posé : worktree, branche, lignes. Au mieux : ce qui résiste est journalisé.
/// Seul git efface un dossier plein, et seulement notre worktree ; le contenu d'un autre reste.
async fn undo(ctx: &OpCtx, checkout: &CheckoutRow, made: Made) {
    let repo = Path::new(&checkout.path);
    // Git annulé peut mourir encore : sa liste ne vaut qu'ensuite.
    drop(git::write_lock(repo).await);
    let listed = made.listed(repo).await.ok().flatten();
    let foreign = listed.as_ref().is_some_and(|e| !made.ours(e));
    if listed.is_some() && !foreign {
        // Nos liens d'abord : git n'a pas à décider s'il les suit (une jonction, sous Windows). Un lien qui
        // reste (pas le nôtre, ou refus) : git n'efface rien, tout reste.
        shared_files::unlink_shared(repo, &made.path, &made.shared);
        let removed = if shared_files::links_left(&made.path, &made.shared) {
            tracing::warn!(
                "lien partagé resté dans {} : worktree laissé",
                made.path.display()
            );
            Ok(String::new())
        } else {
            // `--force` deux fois : interrompu, `add` laisse un worktree verrouillé.
            let args = ["worktree", "remove", "--force", "--force"];
            git::git_with(repo, &args, &[made.path.as_os_str()], Mode::Long, &made.env).await
        };
        if let Err(e) = removed {
            // Le dossier ne mène pas à notre inscription : mis là par un autre, ou entamé sans `.git`.
            tracing::warn!("worktree non retiré par git : {}", e.message);
            if let Err(e) = unregister(repo, &made).await {
                tracing::warn!("inscription non retirée : {e:?}");
            }
        }
    }
    if !foreign {
        // Vide, sinon il reste.
        let _ = std::fs::remove_dir(&made.path);
    }
    if made.path.symlink_metadata().is_ok() {
        tracing::warn!("dossier laissé : {}", made.path.display());
    }
    if let Some(start) = &made.created {
        let tip = bases::commit(repo, &format!("refs/heads/{}", made.branch)).await;
        // Ailleurs que là où nous l'avons créée : quelqu'un d'autre s'en sert. Extraite ailleurs : git refuse.
        if tip.is_ok_and(|tip| tip.as_ref() == Some(start)) {
            let operands = [OsStr::new(&made.branch)];
            let deleted = git::git_shared(repo, &["branch", "-D"], &operands, &made.env);
            if let Err(e) = deleted.await {
                tracing::warn!(made.branch, "branche non retirée : {}", e.message);
            }
        }
    }
    if !foreign {
        forget(ctx, checkout, &made).await;
    }
}

/// Efface de `.git/worktrees` l'inscription, peut-être verrouillée, du chemin de `made`. À la main : git ne
/// sait la retirer que si le dossier a disparu, et `prune` toucherait celles des autres.
async fn unregister(repo: &Path, made: &Made) -> Result<(), v1::Error> {
    let io = |e: std::io::Error| err("io", e.to_string());
    let entries = git::common_dir(repo).await?.join("worktrees");
    for entry in std::fs::read_dir(entries).map_err(io)?.flatten() {
        let entry = entry.path();
        let Ok(link) = std::fs::read_to_string(entry.join("gitdir")) else {
            continue;
        };
        // `<dossier>/.git`, relatif à l'inscription si `worktree.useRelativePaths`.
        let link = entry.join(link.trim_end_matches(['\r', '\n']));
        if link.parent().is_some_and(|dir| path_key(dir) == made.key) {
            return std::fs::remove_dir_all(entry).map_err(io);
        }
    }
    Ok(())
}

/// Efface les lignes parues au chemin de `made` depuis `git worktree add` : celle de la création, ou celle
/// de la veille, qui deviendrait une carte « Dossier introuvable ».
async fn forget(ctx: &OpCtx, checkout: &CheckoutRow, made: &Made) {
    let Ok(_gate) = ctx.writes.enter().await else {
        return;
    };
    // Une relecture commencée avant le retrait écrirait encore la ligne : elle finit d'abord.
    let _settled = refresh_lock(&checkout.id).lock_owned().await;
    let forgot = ctx.projects.db().in_transaction(|db| {
        let ids: Vec<String> = db
            .workspaces()?
            .into_iter()
            .filter(|w| {
                w.checkout_id.as_ref() == Some(&checkout.id)
                    && !made.known.contains(&w.id)
                    && path_key(Path::new(&w.path)) == made.key
            })
            .map(|w| w.id)
            .collect();
        forget_rows(db, &ids)?;
        for id in &ids {
            db.workspace_delete(id)?;
        }
        Ok(ids)
    });
    match forgot {
        Ok(ids) if ids.is_empty() => {}
        Ok(ids) => {
            forgotten(&ctx.projects, &ids);
            let _ = crate::server::close_workspaces(&ctx.terminals, Ok(ids)).await;
        }
        Err(e) => tracing::error!(error = %e, "base : création annulée"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::db::{ProjectRow, WorkspaceRow};
    use crate::projects::creatures::CREATURES;
    use crate::projects::git;
    use crate::projects::test_git::{isolated_env, repo, sh_git};
    use crate::projects::tests::projects_in;

    /// Tête refusée (`*`, qui entrerait dans le motif du refspec) : refus avant toute écriture de
    /// configuration (une branche réutilisée ne retrouverait pas la sienne).
    #[tokio::test]
    async fn track_refuses_before_writing() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        let remote = ("origin".to_owned(), "a*b".to_owned());
        let e = track(&repo, "b", &remote, &[]).await.unwrap_err();
        assert_eq!(e.code, "invalid_argument");
        let config = std::fs::read_to_string(repo.join(".git").join("config")).unwrap();
        assert!(!config.contains("[branch \"b\"]"), "{config}");
    }

    /// T11 tour 3 (N3) : une marque illisible vaut la plus stricte (fork) ; sans marque, ou colonne vide,
    /// aucune.
    #[test]
    fn review_mark_fails_closed() {
        let fork = Some(ReviewMark { fork: true });
        assert_eq!(
            review_mark(r#"{"nyrisReview": {"fork": false}}"#),
            Some(ReviewMark { fork: false })
        );
        assert_eq!(review_mark(r#"{"nyrisReview": {}}"#), fork);
        assert_eq!(
            review_mark(r#"{"nyrisReview": {"fork": fal"#),
            fork,
            "JSON coupé"
        );
        assert_eq!(review_mark(r#"{"autre": 1}"#), None);
        assert_eq!(review_mark(""), None);
        assert_eq!(review_mark("pas du json"), None);
    }

    /// Projet `p` (emplacement `c`) de type `kind` sur `path`.
    pub(crate) fn project(dir: &Path, kind: &str, path: &Path) -> Arc<Projects> {
        let projects = projects_in(dir);
        let db = projects.db();
        db.project_upsert(&ProjectRow {
            id: "p".into(),
            name: "P".into(),
            kind: kind.into(),
            ..Default::default()
        })
        .unwrap();
        db.checkout_upsert(&CheckoutRow {
            id: "c".into(),
            project_id: "p".into(),
            host_id: "local".into(),
            path: path.display().to_string(),
            ..Default::default()
        })
        .unwrap();
        drop(db);
        projects
    }

    /// Contexte d'une requête : réglages dans `<dir>/settings.json`.
    pub(crate) fn ctx(projects: &Arc<Projects>, dir: &Path) -> OpCtx {
        OpCtx {
            projects: projects.clone(),
            terminals: Arc::new(crate::terminals::tests::bare().0),
            writes: Default::default(),
            settings: dir.join("settings.json"),
            agents: None,
        }
    }

    fn workspace(projects: &Projects, id: &str, path: &Path, kind: &str, name: Option<&str>) {
        let row = WorkspaceRow {
            id: id.into(),
            checkout_id: Some("c".into()),
            path: path.display().to_string(),
            kind: kind.into(),
            instance_id: id.into(),
            origin: "nyris".into(),
            display_name: name.map(str::to_owned),
            ..Default::default()
        };
        projects.db().workspace_upsert(&row).unwrap();
    }

    fn asked(name: &str, branch: &str, existing_branch: bool) -> v1::WorkspaceCreatePreview {
        v1::WorkspaceCreatePreview {
            project_id: "p".into(),
            name: name.into(),
            branch: branch.into(),
            existing_branch,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn plans_name_branch_and_path() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        sh_git(&repo, &["config", "github.user", "tester"]);
        sh_git(&repo, &["branch", "tester/Pris"]);
        sh_git(&repo, &["branch", "tester/sous/branche"]);
        sh_git(
            &repo,
            &["update-ref", "refs/remotes/origin/tester/loin", "HEAD"],
        );
        // Branche distante nommée comme le préfixe : ne gêne aucune branche locale.
        sh_git(&repo, &["update-ref", "refs/remotes/autre/tester", "HEAD"]);
        let projects = project(dir.path(), "git", &repo);
        let home = dir.path().join("home");
        let root = home.join("nyris").join("workspaces").join("repo");
        let settings = dir.path().join("settings.json");
        let plan = async |req| plan(&projects, &settings, &home, &req).await;

        let p = plan(asked("Ma Tâche 🚀", "", false)).await.unwrap();
        assert_eq!(p.display, "Ma Tâche 🚀");
        assert_eq!(p.branch, "tester/Ma-Tâche");
        assert_eq!(p.path, root.join("Ma-Tâche"));
        // Branche locale (casse ignorée), branche au-dessous, branche distante.
        for name in ["pris", "sous", "loin"] {
            let p = plan(asked(name, "", false)).await.unwrap();
            assert_eq!(p.branch, format!("tester/{name}-2"));
        }
        // Worktree inscrit dont le dossier a disparu.
        workspace(&projects, "w", &root.join("perdu"), "worktree", None);
        let p = plan(asked("perdu", "", false)).await.unwrap();
        assert_eq!(p.dir, "perdu-2");
        // Branche donnée : telle quelle, même si elle existe ; pas encore choisie : vide.
        let p = plan(asked("x", "tester/Pris", true)).await.unwrap();
        assert_eq!((p.branch.as_str(), p.dir.as_str()), ("tester/Pris", "x"));
        let p = plan(asked("x", "", true)).await.unwrap();
        assert_eq!((p.branch.as_str(), p.dir.as_str()), ("", "x"));
        // Recherche en cours dans l'onglet « Branche » : pas une erreur.
        let p = plan(asked("x", "feat/", true)).await.unwrap();
        assert_eq!(p.branch, "feat/");
        let e = plan(asked("x", "a..b", false)).await.unwrap_err();
        assert_eq!(e.code, "invalid_name");
        // Préfixe réglé que git refuse.
        std::fs::write(
            &settings,
            r#"{"workspaces":{"branch_prefix":"custom","branch_prefix_custom":"a b"}}"#,
        )
        .unwrap();
        let e = plan(asked("x", "", false)).await.unwrap_err();
        assert_eq!(e.code, "invalid_name");
        // Branche locale nommée comme le préfixe : git refuse `bloc/x`, d'où la forme plate.
        std::fs::write(
            &settings,
            r#"{"workspaces":{"branch_prefix":"custom","branch_prefix_custom":"bloc"}}"#,
        )
        .unwrap();
        assert_eq!(plan(asked("x", "", false)).await.unwrap().branch, "bloc/x");
        sh_git(&repo, &["branch", "bloc"]);
        let p = plan(asked("x", "", false)).await.unwrap();
        assert_eq!((p.branch.as_str(), p.dir.as_str()), ("bloc-x", "x"));
        sh_git(&repo, &["branch", &p.branch]);
        let p = plan(asked("x", "", false)).await.unwrap();
        assert_eq!(p.branch, "bloc-x-2");
        let unknown = v1::WorkspaceCreatePreview::default();
        assert_eq!(plan(unknown).await.unwrap_err().code, "unknown_project");
    }

    #[test]
    fn flat_prefix_cases() {
        let names = |n: &[&str]| n.iter().map(|n| n.to_string()).collect();
        let branches = Branches {
            local: names(&["evan", "equipe", "a", "a-b", "x/y"]),
            remote: names(&["loin"]),
        };
        for (prefix, want) in [
            ("libre", "libre/"),
            ("evan", "evan-"),
            ("Evan", "Evan-"),
            ("equipe/evan", "equipe-evan/"),
            ("a/b", "a-b-"),
            ("x/y", "x/y-"),
            ("x", "x/"),
            ("loin", "loin/"),
        ] {
            assert_eq!(joined_prefix(&branches, prefix), want, "{prefix}");
        }
    }

    /// Dossier personnel inconnu : `~` est refusé, jamais pris pour un dossier du dépôt.
    #[tokio::test]
    async fn tilde_without_home_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let projects = project(dir.path(), "git", &repo);
        let settings = dir.path().join("settings.json");
        for (root, home) in [("~", ""), ("~/x", ""), ("~autre/x", ""), ("~autre/x", "/h")] {
            let json = format!(r#"{{"workspaces":{{"dir":"{root}"}}}}"#);
            std::fs::write(&settings, json).unwrap();
            let e = plan(
                &projects,
                &settings,
                Path::new(home),
                &asked("x", "", false),
            )
            .await
            .unwrap_err();
            assert_eq!(e.code, "invalid_name", "{root} {home}");
        }
    }

    /// Branche existante ramenée à son nom local, base résolue ; un texte en cours de frappe passe.
    #[tokio::test]
    async fn preview_fills_branch_and_base() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        sh_git(&origin, &["branch", "feat/x"]);
        sh_git(dir.path(), &["clone", "-q", "repo", "clone"]);
        let clone = dir.path().join("clone");
        let projects = project(dir.path(), "git", &clone);
        let ctx = ctx(&projects, dir.path());
        // Jamais le vrai dossier personnel.
        let settings = serde_json::json!({"workspaces": {"dir": dir.path().join("wt")}});
        std::fs::write(&ctx.settings, settings.to_string()).unwrap();
        let show = async |branch: &str, existing: bool, base: &str| {
            let req = v1::WorkspaceCreatePreview {
                base_ref: base.into(),
                ..asked("x", branch, existing)
            };
            match preview(&ctx, req).await? {
                v1::response::Result::CreatePreview(p) => Ok((p.branch, p.base_ref)),
                other => panic!("{other:?}"),
            }
        };
        let is = |branch: &str, base: &str| Ok::<_, v1::Error>((branch.into(), base.into()));

        assert_eq!(show("", false, "").await, is("x", "origin/main"));
        assert_eq!(show("", false, "main").await, is("x", "main"));
        assert_eq!(
            show("", false, "gone").await.unwrap_err().code,
            "invalid_argument"
        );
        assert_eq!(
            show("origin/feat/x", true, "").await,
            is("feat/x", "origin/main")
        );
        for typing in ["", "origin/fe", "-x"] {
            assert_eq!(show(typing, true, "gone").await, is(typing, ""), "{typing}");
        }

        std::fs::write(clone.join("orca.yaml"), "scripts:\n  setup: make\n").unwrap();
        let setup = match preview(&ctx, asked("x", "", false)).await.unwrap() {
            v1::response::Result::CreatePreview(p) => p.setup.unwrap(),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            (setup.source.as_str(), setup.script.as_str(), setup.trusted),
            ("file", "make", false)
        );
        assert_eq!(setup.policy, "run-by-default");

        let (dir2, empty) = (tempfile::tempdir().unwrap(), dir.path().join("vide"));
        sh_git(dir.path(), &["init", "-q", "-b", "main", "vide"]);
        for (kind, branch) in [("git", "x"), ("folder", "")] {
            let sub = dir2.path().join(kind);
            std::fs::create_dir(&sub).unwrap();
            let ctx = OpCtx {
                projects: project(&sub, kind, &empty),
                ..ctx.clone()
            };
            match preview(&ctx, asked("x", "", false)).await.unwrap() {
                v1::response::Result::CreatePreview(p) => {
                    assert_eq!((p.branch.as_str(), p.base_ref.as_str()), (branch, ""));
                }
                other => panic!("{other:?}"),
            }
        }
    }

    /// Une seule créature ni vivante ni retirée : elle est proposée.
    #[tokio::test]
    async fn generated_name_skips_live_and_retired() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let projects = project(dir.path(), "git", &repo);
        assert_eq!(projects.db().retired("c").unwrap(), (Vec::new(), 0));
        workspace(
            &projects,
            "w",
            Path::new("/ailleurs/Nautilus"),
            "worktree",
            None,
        );
        let retired: Vec<String> = CREATURES[2..].iter().map(|c| c.to_lowercase()).collect();
        projects
            .db()
            .conn()
            .execute(
                "INSERT INTO retired_names (checkout_id, names_json) VALUES ('c', ?1)",
                [serde_json::to_string(&retired).unwrap()],
            )
            .unwrap();
        assert_eq!(projects.db().retired("c").unwrap(), (retired, 0));
        let settings = dir.path().join("settings.json");
        let p = plan(&projects, &settings, dir.path(), &asked("", "", false))
            .await
            .unwrap();
        // `user.name = Nyris Test` ne fait pas un préfixe.
        assert_eq!(
            (p.dir.as_str(), p.branch.as_str()),
            ("seahorse", "seahorse")
        );
    }

    #[tokio::test]
    async fn folder_project_keeps_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let projects = project(dir.path(), "folder", dir.path());
        let settings = dir.path().join("settings.json");
        std::fs::write(
            &settings,
            r#"{"workspaces":{"naming":"prefix","naming_prefix":"tache"}}"#,
        )
        .unwrap();
        workspace(&projects, "w", dir.path(), "folder", Some("tache-1"));
        for (name, want) in [("", "tache-2"), (" Notes ", "Notes")] {
            let p = plan(&projects, &settings, dir.path(), &asked(name, "", false))
                .await
                .unwrap();
            assert_eq!(p.display, want);
            assert_eq!((p.branch.as_str(), p.path.as_path()), ("", dir.path()));
        }
    }

    /// Une création s'arrête avant sa dernière occasion d'annuler jusqu'à `notify_one` : annulée après
    /// la phase « Setup », elle l'est toujours avant le lancement, quel que soit l'ordre des tâches.
    fn pause_before_setup(ctx: &OpCtx) -> Arc<tokio::sync::Notify> {
        let pause = Arc::new(tokio::sync::Notify::new());
        *lock(&ctx.projects.operations.before_setup) = Some(pause.clone());
        pause
    }

    /// Dépôt `<dir>/repo` déclaré, préfixe `tester`, espaces sous `<dir>/wt/repo`.
    fn bench(dir: &Path) -> (PathBuf, OpCtx) {
        let repo = repo(dir);
        git::set_env(isolated_env(dir));
        sh_git(&repo, &["config", "github.user", "tester"]);
        let ctx = ctx(&project(dir, "git", &repo), dir);
        workspaces(&ctx, dir, "{}");
        (repo, ctx)
    }

    /// Espaces sous `<dir>/wt`, avec les réglages `more`.
    fn workspaces(ctx: &OpCtx, dir: &Path, more: &str) {
        let mut settings: serde_json::Value = serde_json::from_str(more).unwrap();
        settings["dir"] = dir.join("wt").to_str().unwrap().into();
        let settings = serde_json::json!({ "workspaces": settings });
        std::fs::write(&ctx.settings, settings.to_string()).unwrap();
    }

    fn request(name: &str) -> v1::WorkspaceCreate {
        v1::WorkspaceCreate {
            project_id: "p".into(),
            name: name.into(),
            ..Default::default()
        }
    }

    async fn begin(ctx: &OpCtx, req: v1::WorkspaceCreate) -> Result<String, v1::Error> {
        match start(ctx, req).await? {
            v1::response::Result::OperationStarted(s) => Ok(s.op_id),
            other => panic!("{other:?}"),
        }
    }

    type Events = tokio::sync::broadcast::Receiver<v1::Event>;

    /// Phases annoncées, puis la fin de l'opération.
    async fn ended(events: &mut Events) -> (Vec<String>, Result<v1::OperationResult, v1::Error>) {
        let mut phases = Vec::new();
        let done = async {
            loop {
                match events.recv().await.unwrap().kind {
                    Some(v1::event::Kind::OperationProgress(p)) => phases.push(p.phase),
                    Some(v1::event::Kind::OperationDone(d)) => return d.outcome.unwrap(),
                    _ => {}
                }
            }
        };
        let done = tokio::time::timeout(std::time::Duration::from_secs(30), done).await;
        let outcome = match done.expect("opération jamais finie") {
            v1::operation_done::Outcome::Result(r) => Ok(r),
            v1::operation_done::Outcome::Error(e) => Err(e),
        };
        (phases, outcome)
    }

    /// Crée un espace et attend la fin.
    async fn made(
        ctx: &OpCtx,
        req: v1::WorkspaceCreate,
    ) -> Result<(WorkspaceRow, v1::OperationResult), v1::Error> {
        let mut events = ctx.projects.events();
        begin(ctx, req).await?;
        let result = ended(&mut events).await.1?;
        let rows = ctx.projects.db().workspaces().unwrap();
        let row = rows.into_iter().find(|w| w.id == result.workspace_id);
        Ok((row.unwrap(), result))
    }

    async fn out(cwd: &Path, args: &[&str]) -> String {
        let out = git::git(cwd, args, &[], Mode::Read).await;
        out.map_or_else(|e| e.code, |out| out.trim().to_owned())
    }

    /// Ce qu'une création peut laisser : worktrees et branches de git, lignes, dossiers.
    async fn traces(ctx: &OpCtx, repo: &Path, dir: &Path) -> (String, String, usize, Vec<String>) {
        let folders = std::fs::read_dir(dir.join("wt").join("repo"));
        let names = folders.into_iter().flatten();
        let mut names: Vec<String> = names
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        (
            out(repo, &["worktree", "list", "--porcelain"]).await,
            out(repo, &["for-each-ref"]).await,
            ctx.projects.db().workspaces().unwrap().len(),
            names,
        )
    }

    #[test]
    fn setup_needs_a_decision() {
        let info = |policy: &str, trusted: bool, source: &str| v1::SetupInfo {
            policy: policy.into(),
            trusted,
            source: source.into(),
            hash: if source == "file" {
                "h".into()
            } else {
                String::new()
            },
            ..Default::default()
        };
        // (politique, approuvé, source) → besoin pour `""`, `run`, `skip`, `""` + empreinte, `run` + empreinte.
        for (policy, trusted, source, want) in [
            (
                "run-by-default",
                false,
                "file",
                [true, true, false, false, false],
            ),
            ("run-by-default", true, "file", [false; 5]),
            ("run-by-default", true, "local", [false; 5]),
            ("run-by-default", true, "", [false; 5]),
            (
                "skip-by-default",
                false,
                "file",
                [false, true, false, false, false],
            ),
            ("ask", false, "file", [true, true, false, true, false]),
            ("ask", true, "local", [true, false, false, true, false]),
            ("ask", true, "", [false; 5]),
        ] {
            let cases = [("", ""), ("run", ""), ("skip", ""), ("", "h"), ("run", "h")];
            let got = cases.map(|(setup, hash)| {
                let req = v1::WorkspaceCreate {
                    setup: setup.into(),
                    approved_setup_hash: hash.into(),
                    ..Default::default()
                };
                needs_decision(&req, &info(policy, trusted, source), false)
            });
            assert_eq!(got, want, "{policy} {trusted} {source}");
        }
    }

    /// Sans nom, sans distant : créature, dossier, branche, réglages git, phases, carte en tête.
    #[tokio::test]
    async fn create_basic() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        workspace(&ctx.projects, "main", &repo, "main", None);
        let mut events = ctx.projects.events();
        let req = v1::WorkspaceCreate {
            comment: "note".into(),
            parent_id: "main".into(),
            ..request("")
        };
        let op = begin(&ctx, req.clone()).await.unwrap();
        let listed = ctx.projects.operations.list();
        assert_eq!(
            (listed[0].op_id.as_str(), &listed[0].retry),
            (op.as_str(), &Some(req))
        );
        let (phases, result) = ended(&mut events).await;
        let want = [
            "Préparation",
            "Récupération de la base",
            "Création",
            "Setup",
        ];
        assert_eq!(phases, want);
        assert!(ctx.projects.operations.list().is_empty());
        let result = result.unwrap();
        assert!(
            result.warnings.is_empty() && result.setup_skipped.is_empty(),
            "{result:?}"
        );

        let rows = ctx.projects.db().workspaces().unwrap();
        let ws = rows.iter().find(|w| w.id == result.workspace_id).unwrap();
        let path = Path::new(&ws.path);
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(
            CREATURES.iter().any(|c| c.eq_ignore_ascii_case(name)),
            "{name}"
        );
        assert_eq!(
            path_key(path),
            path_key(&dir.path().join("wt/repo").join(name))
        );
        let branch = format!("tester/{name}");
        assert_eq!(out(path, &["branch", "--show-current"]).await, branch);
        let base = format!("branch.{branch}.base");
        assert_eq!(out(&repo, &["config", "--local", &base]).await, "main");
        assert_eq!(
            out(&repo, &["config", "--local", "push.autoSetupRemote"]).await,
            "true"
        );
        let head = lock(&ctx.projects.git).get(&ws.id).unwrap().clone();
        assert!(
            format!("{head:?}").contains(&branch),
            "carte complète tout de suite"
        );
        assert_eq!(
            (
                ws.origin.as_str(),
                ws.kind.as_str(),
                ws.comment.as_str(),
                ws.preserve_branch
            ),
            ("nyris", "worktree", "note", false)
        );
        assert_eq!(ws.base_ref.as_deref(), Some("main"));
        assert_eq!(ws.parent_id.as_deref(), Some("main"));
        let first = ws.manual_order;

        // Le suivant passe devant ; un nom que le dossier ne peut pas porter reste affiché.
        let (next, _) = made(&ctx, request("Ma Tâche 🚀")).await.unwrap();
        assert!(next.manual_order > first && first.is_some());
        assert_eq!(next.display_name.as_deref(), Some("Ma Tâche 🚀"));
        assert_eq!(
            out(Path::new(&next.path), &["branch", "--show-current"]).await,
            "tester/Ma-Tâche"
        );
    }

    /// Base distante : récupérée d'abord, sans suivre `main` ; branche locale avancée si le réglage le dit ;
    /// distant injoignable : un avertissement.
    #[tokio::test]
    async fn create_with_remote() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        sh_git(dir.path(), &["clone", "-q", "repo", "clone"]);
        let clone = dir.path().join("clone");
        sh_git(&clone, &["config", "push.autoSetupRemote", "false"]);
        let ctx = ctx(&project(dir.path(), "git", &clone), dir.path());
        workspaces(&ctx, dir.path(), "{}");
        let push = |m: &str| sh_git(&origin, &["commit", "-q", "--allow-empty", "-m", m]);
        let head = async |at: &Path, rev: &str| bases::commit(at, rev).await.unwrap().unwrap();

        push("deux");
        let (ws, result) = made(&ctx, request("a")).await.unwrap();
        assert_eq!(ws.base_ref.as_deref(), Some("origin/main"));
        let new = head(&origin, "HEAD").await;
        assert_eq!(head(Path::new(&ws.path), "HEAD").await, new);
        assert_ne!(head(&clone, "main").await, new);
        assert_eq!(
            out(&clone, &["config", "branch.a.base"]).await,
            "origin/main"
        );
        assert_eq!(
            out(&clone, &["config", "branch.a.merge"]).await,
            "git_failed"
        );
        // Déjà réglé : gardé.
        assert_eq!(
            out(&clone, &["config", "push.autoSetupRemote"]).await,
            "false"
        );
        assert!(result.warnings.is_empty(), "{result:?}");

        workspaces(&ctx, dir.path(), r#"{"refresh_base_on_create":true}"#);
        push("trois");
        made(&ctx, request("b")).await.unwrap();
        assert_eq!(head(&clone, "main").await, head(&origin, "HEAD").await);

        sh_git(&clone, &["config", "remote.origin.url", "../absent"]);
        let (ws, result) = made(&ctx, request("c")).await.unwrap();
        assert_eq!(result.warnings, ["base_fetch_failed"]);
        assert_eq!(
            head(Path::new(&ws.path), "HEAD").await,
            head(&clone, "origin/main").await
        );
    }

    /// Une étiquette du nom de la base ne la remplace pas.
    #[tokio::test]
    async fn base_named_like_a_tag() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        sh_git(&repo, &["tag", "main"]);
        sh_git(&repo, &["commit", "-q", "--allow-empty", "-m", "deux"]);
        let (ws, _) = made(&ctx, request("a")).await.unwrap();
        let of = async |rev: &str| bases::commit(&repo, rev).await.unwrap();
        assert_eq!(of("tester/a").await, of("refs/heads/main").await);
        assert_ne!(of("tester/a").await, of("refs/tags/main").await);
        assert_eq!(ws.base_ref.as_deref(), Some("main"));
    }

    /// Dossier et branche déjà pris, puis restes d'une création coupée par la mort du démon (branche,
    /// inscription verrouillée, dossier disparu) : le nom suivant, et rien de ce qui était là ne bouge.
    #[tokio::test]
    async fn name_and_branch_collision() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let root = dir.path().join("wt").join("repo");
        std::fs::create_dir_all(root.join("nautilus")).unwrap();
        std::fs::write(root.join("nautilus").join("moi"), "x").unwrap();
        sh_git(&repo, &["branch", "tester/nautilus"]);
        let name = |ws: &WorkspaceRow| Path::new(&ws.path).file_name().unwrap().to_owned();
        let (ws, _) = made(&ctx, request("nautilus")).await.unwrap();
        assert_eq!(name(&ws), "nautilus-2");
        assert!(root.join("nautilus").join("moi").exists());

        let left = root.join("calmar");
        let arg = left.to_str().unwrap();
        let add = ["worktree", "add", "-q", "--lock", "--detach", arg];
        sh_git(&repo, &add);
        std::fs::remove_dir_all(&left).unwrap();
        let (ws, _) = made(&ctx, request("calmar")).await.unwrap();
        assert_eq!(name(&ws), "calmar-2");
    }

    /// Onglet « Branche » : extraite telle quelle, gardée à la suppression ; distante : créée et suivie.
    /// Déjà extraite, ou neuve mais existante : `branch_exists`, sans rien laisser.
    #[tokio::test]
    async fn existing_branch_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        sh_git(&origin, &["branch", "feat/loin"]);
        sh_git(dir.path(), &["clone", "-q", "repo", "clone"]);
        let clone = dir.path().join("clone");
        sh_git(&clone, &["branch", "--no-track", "feat/x"]);
        let ctx = ctx(&project(dir.path(), "git", &clone), dir.path());
        workspaces(&ctx, dir.path(), "{}");
        let on = |branch: &str, existing_branch: bool| v1::WorkspaceCreate {
            branch: branch.into(),
            existing_branch,
            ..request("x")
        };

        let (ws, _) = made(&ctx, on("feat/x", true)).await.unwrap();
        assert!(ws.preserve_branch);
        assert_eq!(
            out(Path::new(&ws.path), &["branch", "--show-current"]).await,
            "feat/x"
        );
        // Pas la nôtre : ses réglages ne changent pas.
        assert_eq!(
            out(&clone, &["config", "branch.feat/x.base"]).await,
            "git_failed"
        );

        let (ws, _) = made(&ctx, on("origin/feat/loin", true)).await.unwrap();
        assert!(ws.preserve_branch);
        let upstream = ["rev-parse", "--abbrev-ref", "feat/loin@{upstream}"];
        assert_eq!(
            out(Path::new(&ws.path), &upstream).await,
            "origin/feat/loin"
        );

        let before = traces(&ctx, &clone, dir.path()).await;
        for (branch, existing) in [
            ("feat/x", true),
            ("origin/feat/loin", true),
            ("feat/x", false),
        ] {
            let e = made(&ctx, on(branch, existing)).await.unwrap_err();
            assert_eq!(e.code, "branch_exists", "{branch} {existing}");
        }
        assert_eq!(traces(&ctx, &clone, dir.path()).await, before);
        // Neuve et libre : le nom donné, sans préfixe.
        let (ws, _) = made(&ctx, on("neuve", false)).await.unwrap();
        assert!(!ws.preserve_branch);
        assert_eq!(
            out(Path::new(&ws.path), &["branch", "--show-current"]).await,
            "neuve"
        );
    }

    /// Fichier pas encore approuvé, aucune décision : refus immédiat, aucune opération, aucun git.
    #[tokio::test]
    async fn setup_decision_required_before_git() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        std::fs::write(repo.join("orca.yaml"), "scripts:\n  setup: echo A\n").unwrap();
        let before = traces(&ctx, &repo, dir.path()).await;
        for setup in ["", "run"] {
            let req = v1::WorkspaceCreate {
                setup: setup.into(),
                ..request("x")
            };
            let e = begin(&ctx, req).await.unwrap_err();
            assert_eq!(e.code, "setup_decision_required");
        }
        let odd = v1::WorkspaceCreate {
            setup: "oui".into(),
            ..request("x")
        };
        assert_eq!(begin(&ctx, odd).await.unwrap_err().code, "invalid_argument");
        assert!(ctx.projects.operations.list().is_empty());
        assert_eq!(traces(&ctx, &repo, dir.path()).await, before);
        // Sauté : rien à approuver.
        let req = v1::WorkspaceCreate {
            setup: "skip".into(),
            ..request("x")
        };
        let (_, result) = made(&ctx, req).await.unwrap();
        assert!(result.setup_skipped.is_empty() && result.warnings.is_empty());
    }

    /// Script approuvé sur `main`, autre script dans la base : rien ne tourne et rien n'est retenu, même
    /// « toujours pour ce projet ».
    #[tokio::test]
    async fn changed_setup_in_branch_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let file = repo.join("orca.yaml");
        std::fs::write(&file, "scripts:\n  setup: echo B\n").unwrap();
        sh_git(&repo, &["add", "orca.yaml"]);
        sh_git(&repo, &["commit", "-q", "-m", "B"]);
        // Arbre du checkout principal modifié : c'est lui que l'app a montré.
        std::fs::write(&file, "scripts:\n  setup: echo A\n").unwrap();
        let shown = v1::WorkspaceCreatePreview {
            workspace_id: String::new(),
            ..asked("x", "", false)
        };
        let v1::response::Result::CreatePreview(shown) = preview(&ctx, shown).await.unwrap() else {
            panic!("aperçu attendu");
        };
        let hash = shown.setup.unwrap().hash;
        let req = |setup: &str| v1::WorkspaceCreate {
            setup: setup.into(),
            approved_setup_hash: hash.clone(),
            always_trust: true,
            ..request("x")
        };
        for setup in ["", "run"] {
            let (ws, result) = made(&ctx, req(setup)).await.unwrap();
            assert_eq!(result.setup_skipped, "setup_trust_mismatch");
            assert_eq!(
                (ws.setup_state, ws.setup_terminal_id),
                (String::new(), None)
            );
        }
        let db = ctx.projects.db();
        assert!(
            db.trust_hashes("c", "orca.yaml", "setup")
                .unwrap()
                .is_empty()
        );
        assert_eq!(db.checkouts().unwrap()[0].always_trusted_at, None);
    }

    /// Setup d'un espace déjà là : lu dans son worktree, pas dans le checkout principal.
    #[tokio::test]
    async fn preview_reads_the_setup_of_a_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        std::fs::write(repo.join("orca.yaml"), "scripts:\n  setup: echo A\n").unwrap();
        let there = dir.path().join("w");
        sh_git(&repo, &["worktree", "add", "-q", there.to_str().unwrap()]);
        std::fs::write(there.join("orca.yaml"), "scripts:\n  setup: echo B\n").unwrap();
        workspace(&ctx.projects, "w", &there, "worktree", None);
        let show = async |id: &str| {
            let req = v1::WorkspaceCreatePreview {
                workspace_id: id.into(),
                ..Default::default()
            };
            match preview(&ctx, req).await? {
                v1::response::Result::CreatePreview(p) => Ok::<_, v1::Error>(p),
                other => panic!("{other:?}"),
            }
        };
        let shown = show("w").await.unwrap();
        assert_eq!(shown.setup.as_ref().unwrap().script, "echo B");
        assert_eq!((shown.name, shown.path), (String::new(), String::new()));
        assert_eq!(show("?").await.unwrap_err().code, "unknown_workspace");
        std::fs::remove_dir_all(&there).unwrap();
        assert_eq!(show("w").await.unwrap_err().code, "not_found");
    }

    /// Échec : gardé dans la liste avec la demande, et rien d'autre. Un dossier déjà là, au chemin que
    /// l'espace aurait pris, est intact.
    #[tokio::test]
    async fn failed_operation_listed_for_retry() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let mine = dir.path().join("wt").join("repo").join("x");
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::write(mine.join("moi"), "x").unwrap();
        let before = traces(&ctx, &repo, dir.path()).await;
        let req = v1::WorkspaceCreate {
            base_ref: "gone".into(),
            ..request("x")
        };
        let e = made(&ctx, req.clone()).await.unwrap_err();
        assert_eq!(e.code, "invalid_argument");
        let list = ctx.projects.operations.list();
        assert_eq!(list[0].retry, Some(req));
        assert_eq!(list[0].error, Some(e));

        // Git échoue après le choix du dossier : le nôtre est retiré, avec sa branche.
        let hold = repo.join(".git").join("worktrees");
        std::fs::write(&hold, "").unwrap();
        assert_eq!(
            made(&ctx, request("x")).await.unwrap_err().code,
            "git_failed"
        );
        std::fs::remove_file(&hold).unwrap();
        assert_eq!(traces(&ctx, &repo, dir.path()).await, before);
        assert!(mine.join("moi").exists());
        // Course entre le choix du nom et la création : jamais pris pour le nôtre.
        assert!(!claim_dir(&mine).unwrap());
        assert!(claim_dir(&mine.with_file_name("y")).unwrap());
    }

    #[tokio::test]
    async fn folder_project_adds_folder_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(&project(dir.path(), "folder", dir.path()), dir.path());
        workspace(&ctx.projects, "root", dir.path(), "folder", Some("Racine"));
        let (ws, _) = made(&ctx, request("Notes")).await.unwrap();
        assert_ne!(ws.id, "root");
        assert_eq!(ws.path, dir.path().display().to_string());
        assert_eq!(
            (
                ws.kind.as_str(),
                ws.origin.as_str(),
                ws.display_name.as_deref()
            ),
            ("folder", "nyris", Some("Notes"))
        );
        assert_eq!(ctx.projects.db().workspaces().unwrap().len(), 2);
    }

    /// Ligne écrite par la veille avant la nôtre : adoptée, une seule carte.
    #[tokio::test]
    async fn create_adopts_row_inserted_by_watcher() {
        let dir = tempfile::tempdir().unwrap();
        let projects = project(dir.path(), "git", dir.path());
        workspace(&projects, "veille", &dir.path().join("w"), "worktree", None);
        let db = projects.db();
        let mut seen = db.workspaces().unwrap().remove(0);
        seen.origin = "external".into();
        db.workspace_upsert(&seen).unwrap();
        let checkout = db.checkouts().unwrap().remove(0);
        let row = WorkspaceRow {
            path: seen.path.clone(),
            kind: "worktree".into(),
            ..new_row(&request("w"), &checkout)
        };
        let id = write_metadata(&db, row.clone()).unwrap();
        assert_eq!(id, "veille");
        let rows = db.workspaces().unwrap();
        assert_eq!((rows.len(), rows[0].origin.as_str()), (1, "nyris"));
        assert_eq!(rows[0].instance_id, row.instance_id);
    }

    /// Annulée pendant `git worktree add`, à moitié fait et verrouillé : git et son enfant meurent, puis
    /// dossier, branche, inscription et ligne de la veille disparaissent. Un dossier d'avant reste.
    #[cfg(unix)]
    #[tokio::test]
    async fn cancel_during_add_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let root = dir.path().join("wt").join("repo");
        std::fs::create_dir_all(root.join("x")).unwrap();
        std::fs::write(root.join("x").join("moi"), "x").unwrap();
        let before = traces(&ctx, &repo, dir.path()).await;
        let bin = dir.path().join("bin");
        let path = crate::projects::test_git::stuck_worktree_add(&bin);
        let mut env = isolated_env(dir.path());
        env.push(("PATH".into(), path));
        git::set_env(env);

        let mut events = ctx.projects.events();
        let op = begin(&ctx, request("x")).await.unwrap();
        let pid = bin.join("pid");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !pid.exists() {
            assert!(std::time::Instant::now() < deadline, "git jamais lancé");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(root.join("x-2").join("moitie").exists());
        workspace(&ctx.projects, "veille", &root.join("x-2"), "worktree", None);
        assert_ne!(traces(&ctx, &repo, dir.path()).await, before);
        operations::cancel(&ctx.projects, &op).unwrap();
        assert_eq!(ended(&mut events).await.1.unwrap_err().code, "cancelled");
        assert_eq!(traces(&ctx, &repo, dir.path()).await, before);
        assert!(root.join("x").join("moi").exists());
        let child: i32 = std::fs::read_to_string(&pid)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: `kill(pid, 0)` ne fait que tester l'existence d'un processus lancé par ce test.
        while unsafe { libc::kill(child, 0) } == 0 {
            assert!(std::time::Instant::now() < deadline, "enfant vivant");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    /// Script `<dir>/bin/<name>` (hors de tout arbre) qui exécute `body`. Rend son chemin.
    #[cfg(unix)]
    fn script_outside(dir: &Path, name: &str, body: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("bin").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.display().to_string()
    }

    /// Attend que la création ait réservé `path`.
    async fn reserved(path: &Path) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !path.exists() {
            assert!(std::time::Instant::now() < deadline, "dossier jamais créé");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    /// Fichier, puis worktree d'un autre, posés dans le dossier réservé avant que git ne le remplisse : ils
    /// survivent à l'échec comme à l'annulation, avec leur ligne, et aucun n'est pris pour le nôtre. Notre
    /// branche part, une branche locale choisie reste.
    #[tokio::test]
    async fn what_others_put_in_our_folder_survives() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let exists = async |branch: &str| {
            let found = bases::commit(&repo, &format!("refs/heads/{branch}")).await;
            found.unwrap().is_some()
        };
        let mut n = 0;
        for existing in [false, true] {
            for worktree in [false, true] {
                for cancel in [false, true] {
                    n += 1;
                    let case = format!("branche {existing}, worktree {worktree}, annulée {cancel}");
                    let name = format!("x{n}");
                    let branch = format!("tester/{name}");
                    let mut req = request(&name);
                    if existing {
                        sh_git(&repo, &["branch", &branch]);
                        req.branch = branch.clone();
                        req.existing_branch = true;
                    }
                    // Git attend ce verrou une fois le dossier réservé.
                    let lock = git::write_lock(&repo).await;
                    let mut events = ctx.projects.events();
                    let op = begin(&ctx, req).await.unwrap();
                    let path = dir.path().join("wt").join("repo").join(&name);
                    reserved(&path).await;
                    let rows = ctx.projects.db().workspaces().unwrap().len();
                    if worktree {
                        let theirs = format!("autre-{n}");
                        let add = ["worktree", "add", "-q", "-b", &theirs];
                        sh_git(&repo, &[&add[..], &[path.to_str().unwrap()]].concat());
                        workspace(&ctx.projects, &theirs, &path, "worktree", None);
                    }
                    std::fs::write(path.join("moi"), "x").unwrap();
                    if cancel {
                        operations::cancel(&ctx.projects, &op).unwrap();
                    }
                    drop(lock);
                    let e = ended(&mut events).await.1.unwrap_err();
                    let code = if cancel { "cancelled" } else { "git_failed" };
                    assert_eq!(e.code, code, "{case}");
                    assert!(path.join("moi").exists(), "{case}");
                    assert_eq!(path.join(".git").exists(), worktree, "{case}");
                    assert_eq!(exists(&branch).await, existing, "{case}");
                    let left = ctx.projects.db().workspaces().unwrap();
                    assert_eq!(left.len(), rows + usize::from(worktree), "{case}");
                    assert!(left.iter().all(|w| w.setup_state.is_empty()), "{case}");
                }
            }
        }
    }

    /// Branche du même nom créée par un autre une fois le nôtre choisi : refus, et elle reste.
    #[tokio::test]
    async fn branch_of_someone_else_survives() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        for cancel in [false, true] {
            let name = format!("x{}", u8::from(cancel));
            let lock = git::write_lock(&repo).await;
            let mut events = ctx.projects.events();
            let op = begin(&ctx, request(&name)).await.unwrap();
            let path = dir.path().join("wt").join("repo").join(&name);
            reserved(&path).await;
            sh_git(&repo, &["branch", &format!("tester/{name}")]);
            if cancel {
                operations::cancel(&ctx.projects, &op).unwrap();
            }
            drop(lock);
            let e = ended(&mut events).await.1.unwrap_err();
            assert_eq!(e.code, if cancel { "cancelled" } else { "branch_exists" });
            let theirs = format!("refs/heads/tester/{name}");
            assert!(bases::commit(&repo, &theirs).await.unwrap().is_some());
            assert!(!path.exists());
        }
    }

    /// Dossier plein mis à la place de notre worktree, encore inscrit et verrouillé : il reste ;
    /// l'inscription et la branche partent, celles des autres non.
    #[tokio::test]
    async fn undo_spares_a_folder_put_in_place_of_ours() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let checkout = ctx.projects.db().checkouts().unwrap().remove(0);
        let root = dir.path().join("wt").join("repo");
        let other = root.join("autre");
        sh_git(
            &repo,
            &["worktree", "add", "-q", "--detach", other.to_str().unwrap()],
        );
        // Inscrit, dossier disparu : `prune` l'effacerait.
        std::fs::remove_dir_all(&other).unwrap();
        let before = traces(&ctx, &repo, dir.path()).await;
        for relative in ["false", "true"] {
            sh_git(&repo, &["config", "worktree.useRelativePaths", relative]);
            let path = root.join("x");
            let add = ["worktree", "add", "-q", "--lock", "-b", "tester/x"];
            sh_git(&repo, &[&add[..], &[path.to_str().unwrap()]].concat());
            std::fs::remove_dir_all(&path).unwrap();
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join("moi"), "x").unwrap();
            let made = Made {
                key: path_key(&path),
                path: path.clone(),
                branch: "tester/x".into(),
                created: bases::commit(&repo, "HEAD").await.unwrap(),
                known: HashSet::new(),
                shared: Vec::new(),
                env: Vec::new(),
            };
            undo(&ctx, &checkout, made).await;
            assert!(path.join("moi").exists(), "{relative}");
            std::fs::remove_dir_all(&path).unwrap();
            assert_eq!(traces(&ctx, &repo, dir.path()).await, before, "{relative}");
        }
    }

    /// Dossier partagé lié dans notre worktree : délié par nous avant git, le contenu du checkout principal
    /// reste. Un lien au même nom qui mène ailleurs : git n'est pas appelé, tout reste. Sur les trois systèmes.
    #[tokio::test]
    async fn undo_unlinks_shared_dirs_before_git() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let checkout = ctx.projects.db().checkouts().unwrap().remove(0);
        std::fs::write(repo.join(".gitignore"), "node_modules/\n").unwrap();
        std::fs::create_dir_all(repo.join("node_modules").join("pkg")).unwrap();
        let kept = repo.join("node_modules").join("pkg").join("index.js");
        std::fs::write(&kept, "x").unwrap();
        let elsewhere = dir.path().join("ailleurs");
        std::fs::create_dir(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("f"), "F").unwrap();
        let before = traces(&ctx, &repo, dir.path()).await;
        let path = dir.path().join("wt").join("repo").join("x");
        let shared = vec!["node_modules".to_string()];
        let made = |path: &Path| Made {
            key: path_key(path),
            path: path.to_path_buf(),
            branch: "tester/x".into(),
            created: None,
            known: HashSet::new(),
            shared: shared.clone(),
            env: Vec::new(),
        };
        let add = ["worktree", "add", "-q", "-b", "tester/x"];
        sh_git(&repo, &[&add[..], &[path.to_str().unwrap()]].concat());

        // Le nôtre.
        let warnings = shared_files::link_shared(&repo, &path, &shared).await;
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(shared_files::links_left(&path, &shared));
        undo(&ctx, &checkout, made(&path)).await;
        assert!(!path.exists());
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "x");
        sh_git(&repo, &["branch", "-D", "tester/x"]);
        assert_eq!(traces(&ctx, &repo, dir.path()).await, before);

        // Un autre : rien n'est effacé, ni à travers lui, ni le worktree.
        sh_git(&repo, &[&add[..], &[path.to_str().unwrap()]].concat());
        let link = path.join("node_modules");
        shared_files::link_dir(&elsewhere, &link).unwrap();
        undo(&ctx, &checkout, made(&path)).await;
        assert!(shared_files::links_left(&path, &shared));
        assert_eq!(std::fs::read_to_string(elsewhere.join("f")).unwrap(), "F");
        let listed = out(&repo, &["worktree", "list", "--porcelain"]).await;
        assert!(listed.contains("tester/x"), "{listed}");
        std::fs::remove_dir(&link)
            .or_else(|_| std::fs::remove_file(&link))
            .unwrap();
        let remove = ["worktree", "remove", "--force"];
        sh_git(&repo, &[&remove[..], &[path.to_str().unwrap()]].concat());
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "x");
    }

    /// Dossier en lecture seule (`0o555`) copié par `.worktreeinclude` : l'annulation efface quand même tout
    /// le worktree.
    #[cfg(unix)]
    #[tokio::test]
    async fn undo_removes_a_read_only_copied_dir() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |m: u32| std::fs::Permissions::from_mode(m);
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let checkout = ctx.projects.db().checkouts().unwrap().remove(0);
        std::fs::write(repo.join(".gitignore"), ".ro/\n").unwrap();
        // Commité : la branche du nouvel espace doit l'ignorer aussi.
        sh_git(&repo, &["add", ".gitignore"]);
        sh_git(&repo, &["commit", "-q", "--no-verify", "-m", "ignore"]);
        std::fs::write(repo.join(".worktreeinclude"), ".ro\n").unwrap();
        std::fs::create_dir(repo.join(".ro")).unwrap();
        std::fs::write(repo.join(".ro/f"), "F").unwrap();
        std::fs::set_permissions(repo.join(".ro"), mode(0o555)).unwrap();
        let path = dir.path().join("wt").join("repo").join("x");
        let add = ["worktree", "add", "-q", "-b", "tester/x"];
        sh_git(&repo, &[&add[..], &[path.to_str().unwrap()]].concat());
        let warnings = shared_files::copy_includes(&repo, &path, shared_files::BUDGET).await;
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(std::fs::read_to_string(path.join(".ro/f")).unwrap(), "F");
        let made = Made {
            key: path_key(&path),
            path: path.clone(),
            branch: "tester/x".into(),
            created: None,
            known: HashSet::new(),
            shared: Vec::new(),
            env: Vec::new(),
        };
        undo(&ctx, &checkout, made).await;
        let gone = !path.exists();
        if !gone {
            std::fs::set_permissions(path.join(".ro"), mode(0o755)).unwrap();
        }
        std::fs::set_permissions(repo.join(".ro"), mode(0o755)).unwrap();
        assert!(gone, "worktree laissé");
    }

    /// Distant muet : annulée pendant la récupération, la création ne laisse rien, et le checkout n'est pas
    /// bloqué. Le nom pris entre-temps : le suivant.
    #[tokio::test]
    async fn cancel_during_fetch_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let remote = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("git://{}/repo", remote.local_addr().unwrap());
        sh_git(&repo, &["config", "remote.origin.url", &url]);
        sh_git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let wait = std::time::Duration::from_secs(20);
        let asked = async || {
            let accepted = tokio::time::timeout(wait, remote.accept()).await;
            accepted.expect("git jamais venu").unwrap().0
        };
        let before = traces(&ctx, &repo, dir.path()).await;
        let mut events = ctx.projects.events();
        let op = begin(&ctx, request("x")).await.unwrap();
        let socket = asked().await;
        let free = tokio::time::timeout(wait, git::write_lock(&repo)).await;
        drop(free.expect("checkout bloqué par la récupération"));
        // Dossier pas encore réservé.
        assert_eq!(traces(&ctx, &repo, dir.path()).await, before);
        operations::cancel(&ctx.projects, &op).unwrap();
        assert_eq!(ended(&mut events).await.1.unwrap_err().code, "cancelled");
        assert_eq!(traces(&ctx, &repo, dir.path()).await, before);
        drop(socket);

        begin(&ctx, request("x")).await.unwrap();
        let socket = asked().await;
        let mine = dir.path().join("wt").join("repo").join("x");
        std::fs::create_dir_all(&mine).unwrap();
        drop(socket);
        let result = ended(&mut events).await.1.unwrap();
        assert_eq!(result.warnings, ["base_fetch_failed"]);
        let rows = ctx.projects.db().workspaces().unwrap();
        assert!(rows[0].path.ends_with("x-2"), "{}", rows[0].path);
        assert_eq!(std::fs::read_dir(&mine).unwrap().count(), 0);
    }

    /// Annulée une fois la carte écrite, avant le lancement du setup : tout part, la carte aussi ; une
    /// branche locale choisie reste.
    #[tokio::test]
    async fn cancel_after_the_row_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        std::fs::write(repo.join("orca.yaml"), "scripts:\n  setup: echo A\n").unwrap();
        sh_git(&repo, &["add", "orca.yaml"]);
        sh_git(&repo, &["commit", "-q", "-m", "A"]);
        sh_git(&repo, &["branch", "mienne"]);
        let before = traces(&ctx, &repo, dir.path()).await;
        let pause = pause_before_setup(&ctx);
        for branch in ["", "mienne"] {
            let req = v1::WorkspaceCreate {
                branch: branch.into(),
                existing_branch: !branch.is_empty(),
                setup: "run".into(),
                approved_setup_hash: crate::projects::trust::hash("echo A"),
                ..request("x")
            };
            let mut events = ctx.projects.events();
            let op = begin(&ctx, req).await.unwrap();
            loop {
                match events.recv().await.unwrap().kind {
                    Some(v1::event::Kind::OperationProgress(p)) if p.phase == "Setup" => break,
                    Some(v1::event::Kind::OperationDone(d)) => panic!("{d:?}"),
                    _ => {}
                }
            }
            assert_eq!(ctx.projects.db().workspaces().unwrap().len(), 1);
            operations::cancel(&ctx.projects, &op).unwrap();
            pause.notify_one();
            let e = ended(&mut events).await.1.unwrap_err();
            assert_eq!(e.code, "cancelled", "{branch:?}");
            let after = traces(&ctx, &repo, dir.path()).await;
            assert_eq!(after, before, "{branch:?}");
        }
    }

    /// Annulée une fois le dossier partagé lié et `.env` copié : le lien part sans être suivi, le contenu du
    /// checkout principal reste, et rien d'autre ne traîne.
    #[cfg(unix)]
    #[tokio::test]
    async fn undo_never_follows_a_shared_link() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let yaml =
            "scripts:\n  setup: echo A\nworktree:\n  sharedDirectories:\n    - node_modules\n";
        std::fs::write(repo.join("orca.yaml"), yaml).unwrap();
        std::fs::write(repo.join(".gitignore"), "node_modules/\n.env\n").unwrap();
        std::fs::write(repo.join(".worktreeinclude"), ".env\n").unwrap();
        sh_git(&repo, &["add", "."]);
        sh_git(&repo, &["commit", "-q", "-m", "A"]);
        std::fs::create_dir_all(repo.join("node_modules/pkg")).unwrap();
        std::fs::write(repo.join("node_modules/pkg/index.js"), "x").unwrap();
        std::fs::write(repo.join(".env"), "SECRET=1").unwrap();
        let before = traces(&ctx, &repo, dir.path()).await;
        let pause = pause_before_setup(&ctx);
        let req = v1::WorkspaceCreate {
            setup: "run".into(),
            approved_setup_hash: crate::projects::trust::hash("echo A"),
            ..request("x")
        };
        let mut events = ctx.projects.events();
        let op = begin(&ctx, req).await.unwrap();
        loop {
            match events.recv().await.unwrap().kind {
                Some(v1::event::Kind::OperationProgress(p)) if p.phase == "Setup" => break,
                Some(v1::event::Kind::OperationDone(d)) => panic!("{d:?}"),
                _ => {}
            }
        }
        let wt = dir.path().join("wt/repo/x");
        let link = wt.join("node_modules").symlink_metadata().unwrap();
        assert!(link.file_type().is_symlink());
        assert_eq!(
            std::fs::read_to_string(wt.join(".env")).unwrap(),
            "SECRET=1"
        );
        operations::cancel(&ctx.projects, &op).unwrap();
        pause.notify_one();
        assert_eq!(ended(&mut events).await.1.unwrap_err().code, "cancelled");
        assert_eq!(traces(&ctx, &repo, dir.path()).await, before);
        let kept = std::fs::read_to_string(repo.join("node_modules/pkg/index.js"));
        assert_eq!(kept.unwrap(), "x");
        assert_eq!(
            std::fs::read_to_string(repo.join(".env")).unwrap(),
            "SECRET=1"
        );
    }

    /// Les dossiers partagés de la création sont retenus sur la ligne : la suppression les reconnaît même
    /// si le fichier du checkout principal change d'ici là.
    #[tokio::test]
    async fn shared_dirs_remembered_on_the_row() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let yaml = "worktree:\n  sharedDirectories:\n    - node_modules\n";
        std::fs::write(repo.join("orca.yaml"), yaml).unwrap();
        std::fs::write(repo.join(".gitignore"), "node_modules/\n").unwrap();
        std::fs::create_dir(repo.join("node_modules")).unwrap();
        let (ws, _) = made(&ctx, request("x")).await.unwrap();
        assert_eq!(shared_files::remembered(&ws.extra_json), ["node_modules"]);
    }

    /// Filtre `smudge` qui ne finit pas (l'avance coupe les crochets, pas la configuration approuvée) :
    /// l'annulation rend la main, git n'est pas coupé, et la création suivante passe.
    #[cfg(unix)]
    #[tokio::test]
    async fn cancel_during_refresh_lets_the_merge_finish() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        sh_git(dir.path(), &["clone", "-q", "repo", "clone"]);
        let clone = dir.path().join("clone");
        std::fs::write(origin.join(".gitattributes"), "lent filter=lent\n").unwrap();
        std::fs::write(origin.join("lent"), "x").unwrap();
        sh_git(&origin, &["add", "."]);
        sh_git(&origin, &["commit", "-q", "-m", "deux"]);
        let pid = dir.path().join("pid");
        // Lent la première fois seulement : l'espace suivant extrait le même fichier.
        let slow = format!(
            "if [ -e '{0}' ]; then exec cat; fi; echo $$ > '{0}.tmp'; mv '{0}.tmp' '{0}'; exec sleep 60",
            pid.display()
        );
        let slow = script_outside(dir.path(), "lent", &slow);
        sh_git(&clone, &["config", "filter.lent.smudge", &slow]);
        let ctx = ctx(&project(dir.path(), "git", &clone), dir.path());
        workspaces(&ctx, dir.path(), r#"{"refresh_base_on_create":true}"#);
        // Non approuvé, le filtre ne tournerait pas.
        approve(&ctx, &clone).await;
        let mut events = ctx.projects.events();
        let op = begin(&ctx, request("x")).await.unwrap();
        reserved(&pid).await;
        operations::cancel(&ctx.projects, &op).unwrap();
        assert_eq!(ended(&mut events).await.1.unwrap_err().code, "cancelled");
        made(&ctx, request("y")).await.unwrap();
        let hook: i32 = std::fs::read_to_string(&pid)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: `kill(2)` n'a pas de précondition mémoire ; le PID est celui du crochet de ce test.
        assert_eq!(unsafe { libc::kill(hook, libc::SIGTERM) }, 0, "git coupé");
    }

    /// Approuve l'emplacement de `repo` tel qu'il est.
    #[cfg(unix)]
    async fn approve(ctx: &OpCtx, repo: &Path) {
        let c = crate::scm::config::classify(repo, Queue::Status)
            .await
            .unwrap();
        let checkouts = ctx.projects.db().checkouts().unwrap();
        let ck = checkouts
            .iter()
            .find(|c| path_key(Path::new(&c.path)) == path_key(repo));
        crate::scm::approve_created(&ctx.projects, &ck.unwrap().id, &c);
    }

    /// Dépôt non approuvé : `branch`, `worktree add` et l'avance de la base ne lancent ni crochet ni filtre
    /// local ; approuvé, si. Une clé que Nyris ne sait pas neutraliser : refus avant tout git, avec son code.
    #[cfg(unix)]
    #[tokio::test]
    async fn create_in_unapproved_repo_runs_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        workspaces(&ctx, dir.path(), r#"{"refresh_base_on_create":true}"#);
        let marker = |name: &str| dir.path().join(name);
        let hooks = repo.join(".git").join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        for hook in ["post-checkout", "reference-transaction"] {
            let path = hooks.join(hook);
            let script = format!("#!/bin/sh\ntouch '{}'\n", marker(hook).display());
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let smudge = dir.path().join("bin").join("smudge");
        std::fs::create_dir_all(smudge.parent().unwrap()).unwrap();
        let body = format!("#!/bin/sh\ntouch '{}'\ncat\n", marker("smudge").display());
        std::fs::write(&smudge, body).unwrap();
        std::fs::set_permissions(&smudge, std::fs::Permissions::from_mode(0o755)).unwrap();
        sh_git(
            &repo,
            &["config", "filter.x.smudge", smudge.to_str().unwrap()],
        );
        std::fs::write(repo.join(".gitattributes"), "f filter=x\n").unwrap();
        std::fs::write(repo.join("f"), "x\n").unwrap();
        sh_git(&repo, &["add", "-A"]);
        sh_git(&repo, &["commit", "-q", "--no-verify", "-m", "f"]);
        let fired =
            || ["post-checkout", "reference-transaction", "smudge"].map(|m| marker(m).exists());
        let clear = || {
            for m in ["post-checkout", "reference-transaction", "smudge"] {
                let _ = std::fs::remove_file(marker(m));
            }
        };
        clear();
        made(&ctx, request("a")).await.unwrap();
        assert_eq!(fired(), [false; 3], "non approuvé");
        approve(&ctx, &repo).await;
        made(&ctx, request("b")).await.unwrap();
        assert_eq!(fired(), [true; 3], "approuvé");
        clear();
        sh_git(
            &repo,
            &[
                "config",
                "trailer.t.cmd",
                &format!("touch '{}'", marker("t").display()),
            ],
        );
        let e = made(&ctx, request("c")).await.unwrap_err();
        assert_eq!(e.code, "git_config_unknown", "{}", e.message);
        assert_eq!(fired(), [false; 3]);
        assert!(!dir.path().join("wt/repo/c").exists());
    }

    /// Approuvé, un filtre qui lance un script de l'arbre et un `post-checkout` : `worktree add` les lance,
    /// comme le terminal (spec §5.2, l.387).
    #[cfg(unix)]
    #[tokio::test]
    async fn approved_worktree_add_runs_tree_programs_and_hooks() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let marker = |name: &str| dir.path().join(name);
        let script = repo.join("tools").join("s.sh");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(
            &script,
            format!("#!/bin/sh\ntouch '{}'\ncat\n", marker("smudge").display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        // `z` après `tools/` : écrit, donc filtré, une fois le script là.
        std::fs::write(repo.join(".gitattributes"), "z filter=x\n").unwrap();
        std::fs::write(repo.join("z"), "x\n").unwrap();
        sh_git(&repo, &["add", "-A"]);
        sh_git(&repo, &["commit", "-q", "--no-verify", "-m", "f"]);
        sh_git(&repo, &["config", "filter.x.smudge", "./tools/s.sh"]);
        script_outside(
            dir.path(),
            "pc",
            &format!("touch '{}'", marker("pc").display()),
        );
        let hook = repo.join(".git/hooks/post-checkout");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::copy(dir.path().join("bin/pc"), &hook).unwrap();
        approve(&ctx, &repo).await;
        made(&ctx, request("a")).await.unwrap();
        assert!(marker("smudge").exists(), "filtre de l'arbre non lancé");
        assert!(marker("pc").exists(), "post-checkout non lancé");
        assert!(dir.path().join("wt/repo/a/z").exists());
    }

    /// #2 : approuvé au premier relevé, puis une clé `hook.w.command` ajoutée pendant la création (par le
    /// `reference-transaction` de `git branch`) : relu avant `worktree add`, l'emplacement n'est plus
    /// approuvé, et son `post-checkout` par configuration ne tourne pas.
    #[cfg(unix)]
    #[tokio::test]
    async fn worktree_add_rereads_approval() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let witness = dir.path().join("hook-w");
        let w = script_outside(dir.path(), "w", &format!("touch '{}'", witness.display()));
        let once = dir.path().join("posé");
        let body = format!(
            "[ -e '{once}' ] && exit 0\ntouch '{once}'\ngit config hook.w.command '{w}'\ngit config hook.w.event post-checkout",
            once = once.display()
        );
        script_outside(dir.path(), "rt", &body);
        let hook = repo.join(".git/hooks/reference-transaction");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::copy(dir.path().join("bin/rt"), &hook).unwrap();
        approve(&ctx, &repo).await;
        made(&ctx, request("a")).await.unwrap();
        assert!(once.exists(), "reference-transaction non lancé");
        assert!(!witness.exists(), "hook.w.command lancé sans approbation");
    }

    /// L'avance de la base change un crochet haché (`.git/hooks/post-checkout`, lien vers un script suivi) :
    /// l'approbation, prise avant, ne vaut plus. Relu après l'avance, l'emplacement n'est plus approuvé, et
    /// `worktree add` tourne neutralisé : le nouveau `post-checkout` ne tourne pas.
    #[cfg(unix)]
    #[tokio::test]
    async fn refresh_revalidates_approval() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let script = origin.join("scripts").join("pc");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        sh_git(&origin, &["add", "-A"]);
        sh_git(&origin, &["commit", "-q", "--no-verify", "-m", "script"]);
        sh_git(dir.path(), &["clone", "-q", "repo", "clone"]);
        let clone = dir.path().join("clone");
        let hooks = clone.join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        let link = hooks.join("post-checkout");
        std::os::unix::fs::symlink(clone.join("scripts/pc"), &link).unwrap();
        let ctx = ctx(&project(dir.path(), "git", &clone), dir.path());
        workspaces(&ctx, dir.path(), r#"{"refresh_base_on_create":true}"#);
        approve(&ctx, &clone).await;
        let marker = dir.path().join("pc");
        std::fs::write(
            &script,
            format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
        )
        .unwrap();
        sh_git(&origin, &["commit", "-q", "--no-verify", "-am", "crochet"]);
        let (ws, _) = made(&ctx, request("a")).await.unwrap();
        assert!(
            std::fs::read_to_string(clone.join("scripts/pc"))
                .unwrap()
                .contains("touch"),
            "base pas avancée"
        );
        assert!(Path::new(&ws.path).is_dir());
        assert!(!marker.exists(), "crochet apporté par l'avance lancé");
    }

    /// L'avance de la base dépasse `MERGE_WAIT` (filtre lent) et git continue seul : l'arbre change peut-être
    /// encore, la création finit neutralisée. Le `post-checkout` approuvé ne tourne pas.
    #[cfg(unix)]
    #[tokio::test]
    async fn merge_still_running_neutralizes_creation() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        sh_git(dir.path(), &["clone", "-q", "repo", "clone"]);
        let clone = dir.path().join("clone");
        let (started, release) = (dir.path().join("parti"), dir.path().join("libre"));
        let slow = format!(
            "if [ -e '{0}' ]; then exec cat; fi; touch '{0}'; while [ ! -e '{1}' ]; do sleep 0.1; done; exec cat",
            started.display(),
            release.display()
        );
        let slow = script_outside(dir.path(), "lent", &slow);
        sh_git(&clone, &["config", "filter.lent.smudge", &slow]);
        let marker = dir.path().join("pc");
        let hook = clone.join(".git/hooks/post-checkout");
        std::fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(origin.join(".gitattributes"), "lent filter=lent\n").unwrap();
        std::fs::write(origin.join("lent"), "x\n").unwrap();
        sh_git(&origin, &["add", "-A"]);
        sh_git(&origin, &["commit", "-q", "--no-verify", "-m", "lent"]);
        let ctx = ctx(&project(dir.path(), "git", &clone), dir.path());
        workspaces(&ctx, dir.path(), r#"{"refresh_base_on_create":true}"#);
        approve(&ctx, &clone).await;
        let made = made(&ctx, request("a")).await;
        std::fs::write(&release, "").unwrap();
        let (_, result) = made.unwrap();
        assert!(started.exists(), "avance jamais lancée");
        assert_eq!(result.warnings, ["base_refresh_failed"]);
        assert!(!marker.exists(), "création non neutralisée");
    }

    /// Même avance trop longue, dans un dépôt approuvé à inclusion (`include.path` vers un fichier suivi que
    /// le `merge` peut encore réécrire) : l'inclusion ne se neutralise pas, la création est refusée
    /// (`git_config_unknown`) avant tout dossier, et aucun crochet ne tourne.
    #[cfg(unix)]
    #[tokio::test]
    async fn merge_still_running_refuses_unknown_keys() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        // Hors de l'arbre : une inclusion dans l'arbre refuserait l'avance elle-même (`SkippedTerminal`).
        let included = dir.path().join("inclus.cfg");
        std::fs::write(&included, "[x]\n\ty = 1\n").unwrap();
        sh_git(dir.path(), &["clone", "-q", "repo", "clone"]);
        let clone = dir.path().join("clone");
        sh_git(
            &clone,
            &["config", "include.path", included.to_str().unwrap()],
        );
        let (started, release) = (dir.path().join("parti"), dir.path().join("libre"));
        let slow = format!(
            "if [ -e '{0}' ]; then exec cat; fi; touch '{0}'; while [ ! -e '{1}' ]; do sleep 0.1; done; exec cat",
            started.display(),
            release.display()
        );
        let slow = script_outside(dir.path(), "lent", &slow);
        sh_git(&clone, &["config", "filter.lent.smudge", &slow]);
        let marker = dir.path().join("pc");
        let hook = clone.join(".git/hooks/post-checkout");
        std::fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(origin.join(".gitattributes"), "lent filter=lent\n").unwrap();
        std::fs::write(origin.join("lent"), "x\n").unwrap();
        sh_git(&origin, &["add", "-A"]);
        sh_git(&origin, &["commit", "-q", "--no-verify", "-m", "lent"]);
        let ctx = ctx(&project(dir.path(), "git", &clone), dir.path());
        workspaces(&ctx, dir.path(), r#"{"refresh_base_on_create":true}"#);
        approve(&ctx, &clone).await;
        let made = made(&ctx, request("a")).await;
        std::fs::write(&release, "").unwrap();
        assert!(started.exists(), "avance jamais lancée");
        assert_eq!(made.unwrap_err().code, "git_config_unknown");
        assert!(!marker.exists(), "crochet lancé");
        assert!(!dir.path().join("wt/clone/a").exists(), "dossier créé");
    }

    /// `includeIf "gitdir:**/worktrees/**"` : inactif au relevé (fait dans le checkout principal), actif dans
    /// le nouvel espace. Non approuvé : refusé avant tout git, et le relevé le montre.
    #[cfg(unix)]
    #[tokio::test]
    async fn conditional_include_refuses_unapproved() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let marker = dir.path().join("smudge");
        let included = dir.path().join("inclus");
        let text = format!(
            "[filter \"x\"]\n\tsmudge = touch '{}'; cat\n",
            marker.display()
        );
        std::fs::write(&included, text).unwrap();
        let key = "includeIf.gitdir:**/worktrees/**.path";
        sh_git(&repo, &["config", key, included.to_str().unwrap()]);
        std::fs::write(repo.join(".gitattributes"), "f filter=x\n").unwrap();
        std::fs::write(repo.join("f"), "x\n").unwrap();
        sh_git(&repo, &["add", "-A"]);
        sh_git(&repo, &["commit", "-q", "--no-verify", "-m", "f"]);
        let keys = crate::scm::config::classify(&repo, Queue::Status)
            .await
            .unwrap()
            .keys;
        assert!(
            keys.iter().any(|e| e.key.starts_with("includeif.")),
            "relevé muet : {keys:?}"
        );
        let e = made(&ctx, request("a")).await.unwrap_err();
        assert_eq!(e.code, "git_config_unknown", "{}", e.message);
        assert!(!marker.exists(), "filtre de l'inclusion lancé");
    }

    /// Clone partiel : `worktree add` récupère à la demande les objets manquants. Non approuvé, ni un distant
    /// `ext::` ni un `uploadpack` local ne tournent.
    #[cfg(unix)]
    #[tokio::test]
    async fn lazy_fetch_never_runs_unapproved() {
        for variant in ["ext", "uploadpack"] {
            let dir = tempfile::tempdir().unwrap();
            let origin = repo(dir.path());
            git::set_env(isolated_env(dir.path()));
            sh_git(&origin, &["config", "uploadpack.allowFilter", "true"]);
            let url = format!("file://{}", origin.display());
            let args = ["clone", "-q", "--filter=blob:none", &url, "clone"];
            sh_git(dir.path(), &args);
            let clone = dir.path().join("clone");
            std::fs::write(origin.join("lourd"), "contenu").unwrap();
            sh_git(&origin, &["add", "lourd"]);
            sh_git(&origin, &["commit", "-q", "-m", "lourd"]);
            sh_git(&clone, &["fetch", "-q", "origin"]);
            let marker = dir.path().join("paresseux");
            let touch = format!("touch '{}'", marker.display());
            match variant {
                "ext" => {
                    sh_git(&clone, &["config", "protocol.ext.allow", "always"]);
                    let ext = format!("ext::touch {}", marker.display());
                    sh_git(&clone, &["config", "remote.origin.url", &ext]);
                }
                _ => {
                    let pack = format!("{touch}; git-upload-pack");
                    sh_git(&clone, &["config", "remote.origin.uploadpack", &pack]);
                }
            }
            let ctx = ctx(&project(dir.path(), "git", &clone), dir.path());
            workspaces(&ctx, dir.path(), "{}");
            let _ = made(&ctx, request("a")).await;
            assert!(
                !marker.exists(),
                "{variant} : récupération paresseuse lancée"
            );
            // Jumeau approuvé : la création récupère bien à la demande, par l'`uploadpack` local (r2).
            if variant == "uploadpack" {
                approve(&ctx, &clone).await;
                made(&ctx, request("b")).await.unwrap();
                assert!(marker.exists(), "approuvé : rien récupéré à la demande");
            }
        }
    }

    /// Création annulée : la défaite (`worktree remove`, `branch -D`) reste neutralisée.
    #[cfg(unix)]
    #[tokio::test]
    async fn cancelled_create_undoes_neutralized() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let marker = dir.path().join("rt");
        let hook = repo
            .join(".git")
            .join("hooks")
            .join("reference-transaction");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        let script = format!("#!/bin/sh\ntouch '{}'\n", marker.display());
        std::fs::write(&hook, script).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let bin = dir.path().join("bin");
        let path = crate::projects::test_git::stuck_worktree_add(&bin);
        let mut env = isolated_env(dir.path());
        env.push(("PATH".into(), path));
        git::set_env(env);
        let mut events = ctx.projects.events();
        let op = begin(&ctx, request("x")).await.unwrap();
        let pid = bin.join("pid");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !pid.exists() {
            assert!(std::time::Instant::now() < deadline, "git jamais lancé");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        operations::cancel(&ctx.projects, &op).unwrap();
        assert_eq!(ended(&mut events).await.1.unwrap_err().code, "cancelled");
        assert!(
            !marker.exists(),
            "reference-transaction lancé par la défaite"
        );
    }

    /// `post-checkout` en échec : git sort en erreur, le worktree est complet ; gardé, avec un avertissement.
    #[cfg(unix)]
    #[tokio::test]
    async fn failing_checkout_hook_is_a_warning() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (repo, ctx) = bench(dir.path());
        let hooks = repo.join(".git").join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        let hook = hooks.join("post-checkout");
        std::fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Non approuvé, le crochet ne tournerait pas.
        approve(&ctx, &repo).await;
        let (ws, result) = made(&ctx, request("x")).await.unwrap();
        assert_eq!(result.warnings, ["checkout_hook_failed"]);
        assert!(Path::new(&ws.path).join(".git").exists());
    }
}
