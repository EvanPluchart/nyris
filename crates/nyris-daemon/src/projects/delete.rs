//! Suppression d'un espace (worktree) et de sa branche : vérification et opération.
//!
//! Étapes d'Orca (MIT, commit `aa011193`, `src/main/ipc/worktrees/removal/execute-worktree-removal.ts` et
//! `src/renderer/src/components/sidebar/workspace-actions/deletion/delete-worktree-flow.ts`), code écrit
//! pour Nyris. Rien n'est effacé ici que git ne liste comme worktree lié de l'emplacement : ni le checkout
//! principal, ni un autre worktree, ni la cible d'un lien partagé (délié avant, et seulement s'il est le
//! nôtre).

use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use nyris_protocol::v1;

use super::config::{self, LocalHooks};
use super::create::review_mark;
use super::creatures::CREATURES;
use super::discovery::{db_err, refresh_lock};
use super::git::{self, Mode, WorktreeEntry};
use super::mutate::{forget_rows, forgotten};
use super::naming::{Naming, branch_segment, workspace_settings};
use super::operations::{self, OpCtx, OpHandle};
use super::runner::{ARCHIVE_TIMEOUT, ArchiveError, run_archive};
use super::trust::Setup;
use super::{bases, err, path_key, shared_files};
use crate::db::{CheckoutRow, ProjectRow, WorkspaceRow};
use crate::scm;
use crate::scm::admission::Queue;
use crate::server::close_workspaces;

/// Fichiers modifiés listés au plus.
const MAX_DIRTY: usize = 50;
/// Attente de la mort des terminaux fermés avant que git efface le dossier.
const CLOSE_WAIT: Duration = Duration::from_secs(5);
/// Noms essayés pour une branche de sauvegarde.
const MAX_TRIES: u32 = 100;

/// L'espace visé. `checkout` : absent pour un espace hors emplacement.
struct Target {
    ws: WorkspaceRow,
    checkout: Option<CheckoutRow>,
    /// `main`, `folder` ou `worktree`.
    mode: &'static str,
}

fn target(ctx: &OpCtx, workspace_id: &str) -> Result<Target, v1::Error> {
    let db = ctx.projects.db();
    let ws = db.workspace(workspace_id).map_err(db_err)?;
    let unknown = || {
        err(
            "unknown_workspace",
            format!("unknown workspace {workspace_id}"),
        )
    };
    let ws = ws.ok_or_else(unknown)?;
    let checkouts = db.checkouts().map_err(db_err)?;
    let projects = db.projects().map_err(db_err)?;
    // Avant `path_key`, qui lit le disque.
    drop(db);
    let checkout = checkouts
        .into_iter()
        .find(|c| Some(&c.id) == ws.checkout_id.as_ref());
    let project = checkout
        .as_ref()
        .and_then(|c| projects.iter().find(|p| p.id == c.project_id));
    let mode = mode_of(&ws, checkout.as_ref(), project);
    Ok(Target { ws, checkout, mode })
}

/// `main`, `folder` ou `worktree`, d'après les lignes de la base (et `path_key`, qui lit le disque) :
/// hors emplacement, ou d'un projet dossier, `folder` ; au chemin de l'emplacement, `main`.
pub(crate) fn mode_of(
    ws: &WorkspaceRow,
    checkout: Option<&CheckoutRow>,
    project: Option<&ProjectRow>,
) -> &'static str {
    let folder = project.is_some_and(|p| p.kind == "folder");
    let root = |c: &CheckoutRow| path_key(Path::new(&c.path)) == path_key(Path::new(&ws.path));
    match checkout {
        None => "folder",
        _ if folder || ws.kind == "folder" => "folder",
        Some(c) if ws.kind == "main" || root(c) => "main",
        Some(_) => "worktree",
    }
}

/// Worktree lié de `t` tel que git le liste, et les autres ; dossier disparu ou inconnu de git :
/// `not_found`. Le premier de la liste, le checkout principal, n'est jamais rendu.
async fn listed(t: &Target) -> Result<(WorktreeEntry, Vec<WorktreeEntry>), v1::Error> {
    let gone = || err("not_found", format!("the worktree is gone: {}", t.ws.path));
    let Some(checkout) = t.checkout.as_ref().filter(|_| t.mode == "worktree") else {
        return Err(err("invalid_argument", "not a worktree"));
    };
    if t.ws.gone_at.is_some() || !Path::new(&t.ws.path).is_dir() {
        return Err(gone());
    }
    let mut list = git::worktrees(Path::new(&checkout.path)).await?;
    let key = path_key(Path::new(&t.ws.path));
    let at = list.iter().skip(1).position(|e| path_key(&e.path) == key);
    let entry = list.remove(at.ok_or_else(gone)? + 1);
    Ok((entry, list))
}

/// Dossiers partagés de `ws` : ceux que sa création a retenus, et ceux que déclare aujourd'hui le fichier
/// du checkout principal `repo` (qui a pu changer, ou devenir invalide, depuis).
pub(crate) fn shared(repo: &Path, ws: &WorkspaceRow) -> Vec<String> {
    let mut dirs = shared_files::remembered(&ws.extra_json);
    for d in shared_files::declared(repo) {
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    dirs
}

/// Chemins de `git status --porcelain -z` : `XY <chemin>`, suivi de l'ancien chemin pour un renommage ou
/// une copie.
fn status_paths(out: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut fields = out.split('\0');
    while let Some(field) = fields.next() {
        let Some(path) = field.get(3..).filter(|p| !p.is_empty()) else {
            continue;
        };
        if field.starts_with(['R', 'C']) {
            fields.next();
        }
        paths.push(path.to_owned());
    }
    paths
}

/// Environnement de tout git de la suppression de `t` : `scm::neutral_env` du checkout principal et du
/// worktree ; `git_config_unknown` et les autres refus du relevé arrêtent tout.
async fn location_env(
    ctx: &OpCtx,
    t: &Target,
    checkout: &CheckoutRow,
) -> Result<Vec<(String, String)>, v1::Error> {
    let paths = [Path::new(&checkout.path), Path::new(&t.ws.path)];
    scm::neutral_env(&ctx.projects, &paths, &checkout.id, Queue::Interactive).await
}

/// Changements non commités de `worktree`, sans nos liens partagés (git les voit comme des fichiers non
/// suivis : `node_modules/` ne désigne qu'un dossier).
async fn dirty_files(
    worktree: &Path,
    repo: &Path,
    shared: &[String],
    env: &[(String, String)],
) -> Result<Vec<String>, v1::Error> {
    let args = git::status_args(&["status", "--porcelain", "-z"], env);
    let out = git::git_with(worktree, &args, &[], Mode::Read, env).await?;
    let paths = status_paths(&out).into_iter();
    Ok(paths
        .filter(|p| !our_shared_link(repo, worktree, shared, p))
        .collect())
}

/// `path` (de `git status`) est un des dossiers partagés `shared` de `worktree`, lié par nous au checkout
/// principal `repo` (`our_link`) : git le voit comme un fichier non suivi (`node_modules/` ne désigne
/// qu'un dossier), ce n'est pas un changement.
pub(crate) fn our_shared_link(repo: &Path, worktree: &Path, shared: &[String], path: &str) -> bool {
    let rel = path.trim_end_matches('/');
    shared.iter().any(|d| d == rel) && shared_files::our_link(repo, worktree, rel) == Some(true)
}

fn short(entry: &WorktreeEntry) -> Option<&str> {
    entry.branch.as_deref()?.strip_prefix("refs/heads/")
}

/// `WorkspaceDeleteCheck` : ce que la suppression emporterait. Lit seulement.
pub(crate) async fn check(
    ctx: &OpCtx,
    req: v1::WorkspaceDeleteCheck,
) -> Result<v1::response::Result, v1::Error> {
    let t = target(ctx, &req.workspace_id)?;
    let live = ctx.terminals.live_by_workspace();
    let mut c = v1::DeleteCheck {
        mode: t.mode.into(),
        path: t.ws.path.clone(),
        live_terminals: live.get(&t.ws.id).copied().unwrap_or(0),
        ..Default::default()
    };
    let (Some(checkout), "worktree") = (&t.checkout, t.mode) else {
        return Ok(v1::response::Result::DeleteCheck(c));
    };
    let env = location_env(ctx, &t, checkout).await?;
    let (entry, _) = listed(&t).await?;
    let repo = Path::new(&checkout.path);
    c.branch = short(&entry).unwrap_or_default().into();
    let dirty = dirty_files(Path::new(&t.ws.path), repo, &shared(repo, &t.ws), &env).await?;
    c.dirty = !dirty.is_empty();
    c.dirty_files = dirty.into_iter().take(MAX_DIRTY).collect();
    // Script du checkout principal, comme Orca : celui du worktree vient d'une branche jamais relue.
    let hooks = LocalHooks::from_json(&checkout.hook_settings_json);
    let archive = Setup::load_archive(repo, hooks).await?;
    let mut info = archive.info(&ctx.projects.db(), &checkout.id, String::new());
    // Espace d'une PR : le script tourne sur son contenu ; ni « toujours » ni une approbation passée ne
    // valent, seule celle de cette suppression (T11 tour 2, comme le setup).
    // Un script seulement local n'y tourne jamais (`archive`, mode strict) : dit avant le clic.
    if review_mark(&t.ws.extra_json).is_some() {
        if !info.hash.is_empty() {
            info.trusted = false;
        } else if info.source == "local" {
            info.source = "local_skipped".into();
        }
    }
    c.archive_script = info.script;
    c.archive_hash = info.hash;
    c.archive_trusted = info.trusted;
    c.archive_file = info.file;
    c.archive_source = info.source;
    Ok(v1::response::Result::DeleteCheck(c))
}

/// `WorkspaceDelete` : refus immédiats (dont `dirty_worktree` et `shared_link_left`), puis l'opération,
/// dans sa propre tâche.
pub(crate) async fn start(
    ctx: &OpCtx,
    req: v1::WorkspaceDelete,
) -> Result<v1::response::Result, v1::Error> {
    start_guarded(ctx, req, false).await
}

/// `start` ; `guarded` (nettoyage automatique, J5e) : un terminal vivant dans l'espace arrête la suppression
/// (`conflict`) au lieu d'être fermé. Le dialogue de J3c, lui, les ferme.
pub(crate) async fn start_guarded(
    ctx: &OpCtx,
    req: v1::WorkspaceDelete,
    guarded: bool,
) -> Result<v1::response::Result, v1::Error> {
    let t = target(ctx, &req.workspace_id)?;
    let Some(checkout) = t.checkout.clone().filter(|_| t.mode == "worktree") else {
        let message = "the main checkout and folder spaces are removed from Nyris, never deleted";
        return Err(err("invalid_argument", message));
    };
    // Avant git : le worktree d'une suppression en cours peut être à moitié effacé. `operations::start`
    // tranche les demandes simultanées.
    let running = |op: &v1::Operation| op.workspace_id == t.ws.id && op.error.is_none();
    if ctx.projects.operations.list().iter().any(running) {
        return Err(err("conflict", "this workspace is already being deleted"));
    }
    let repo = Path::new(&checkout.path);
    // Sous la barrière d'écriture : relevé et lectures lâchés dès que l'arrêt commence.
    let scan = async {
        let env = location_env(ctx, &t, &checkout).await?;
        settled(&t, repo).await?;
        dirty_files(Path::new(&t.ws.path), repo, &shared(repo, &t.ws), &env).await
    };
    let dirty = tokio::select! {
        biased;
        () = ctx.writes.closing() => Err(err("db", "daemon shutting down")),
        dirty = scan => dirty,
    }?;
    if !dirty.is_empty() && !req.force {
        let message = format!("{} uncommitted change(s) would be lost", dirty.len());
        return Err(err("dirty_worktree", message));
    }
    let name = Path::new(&t.ws.path).file_name().unwrap_or_default();
    let label = t.ws.display_name.clone();
    let mut op = operations::start(
        &ctx.projects,
        v1::Operation {
            kind: "delete".into(),
            project_id: checkout.project_id.clone(),
            workspace_id: t.ws.id.clone(),
            label: label.unwrap_or_else(|| name.to_string_lossy().into()),
            ..Default::default()
        },
    )?;
    // Le nettoyage dit lui-même ses refus (cause dans le plan) : aucune carte en échec côté app (L2).
    if guarded {
        op.quiet();
    }
    let started = v1::OperationStarted {
        op_id: op.op_id.clone(),
    };
    let ctx = ctx.clone();
    // Hors de la requête, qui tient la barrière d'écriture : la tâche la prend à chaque écriture.
    tokio::spawn(async move {
        let outcome = delete(&ctx, &op, &req, guarded).await;
        match &outcome {
            // Le message porte la sortie du script, qui peut contenir un secret : au client seulement.
            Err(e) if e.code == "archive_hook_failed" => {
                tracing::warn!(op = %op.op_id, workspace = %req.workspace_id, code = %e.code, "suppression d'espace");
            }
            Err(e) => {
                tracing::warn!(op = %op.op_id, workspace = %req.workspace_id, code = %e.code, "suppression d'espace : {}", e.message);
            }
            Ok(_) => {}
        }
        op.done(outcome);
    });
    Ok(v1::response::Result::OperationStarted(started))
}

/// `t` tel que git le liste, prêt à partir : aucun worktree logé dedans (`git worktree remove` l'effacerait
/// aussi), aucun lien partagé qui mène ailleurs que dans le checkout principal (`shared_link_left`).
async fn settled(t: &Target, repo: &Path) -> Result<WorktreeEntry, v1::Error> {
    let (entry, others) = listed(t).await?;
    let path = Path::new(&t.ws.path);
    let inside = format!("{}/", path_key(path));
    if others
        .iter()
        .any(|o| path_key(&o.path).starts_with(&inside))
    {
        let message = "another worktree lives inside this one";
        return Err(err("invalid_argument", message));
    }
    let shared = shared(repo, &t.ws);
    if let Some(rel) = shared
        .iter()
        .find(|rel| shared_files::our_link(repo, path, rel) == Some(false))
    {
        let message = format!("{rel} links somewhere else: nothing deleted");
        return Err(err("shared_link_left", message));
    }
    Ok(entry)
}

/// Terminaux, archive, worktree, lignes et nom, branche.
async fn delete(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::WorkspaceDelete,
    guarded: bool,
) -> Result<v1::OperationResult, v1::Error> {
    // Gardée : refusée s'il reste un terminal vivant ou si une fenêtre montre l'espace (m2), sinon il n'y a
    // rien à fermer.
    // `step` : la garde (1 à 3), que les tests arrêtent juste avant (`Operations::before_guard`).
    let close = |id: String, step: u8| async move {
        #[cfg(test)]
        {
            let pause =
                (ctx.projects.operations.before_guard.lock().unwrap()).take_if(|p| p.0 == step);
            if let Some((_, reached, resume)) = pause {
                reached.notify_one();
                resume.notified().await;
            }
        }
        #[cfg(not(test))]
        let _ = step;
        if !guarded {
            close_terminals(ctx, &id).await;
        } else if !ctx.terminals.live_in(&id).is_empty() {
            return Err(err("conflict", "a terminal is live in this workspace"));
        } else if crate::upkeep::shown(&ctx.projects).contains(&id) {
            return Err(err("conflict", "a window shows this workspace"));
        }
        Ok(())
    };
    op.progress("Préparation", None, "");
    let checkout = target(ctx, &req.workspace_id)?.checkout;
    let checkout_id = checkout.map(|c| c.id).unwrap_or_default();
    let _serial = op
        .or_cancelled(ctx.projects.operations.serial(&checkout_id))
        .await?;
    // Relu : l'attente a pu être longue.
    let t = target(ctx, &req.workspace_id)?;
    let ws = &t.ws;
    let Some(checkout) = &t.checkout else {
        return Err(err("invalid_argument", "not a worktree"));
    };
    let (repo, path) = (Path::new(&checkout.path), Path::new(&ws.path));
    let env = location_env(ctx, &t, checkout).await?;
    // La branche de l'espace : celle d'avant l'archive, qui a pu en changer.
    let original = settled(&t, repo).await?;
    let mut result = v1::OperationResult {
        project_id: checkout.project_id.clone(),
        workspace_id: ws.id.clone(),
        ..Default::default()
    };
    // Avant l'archive : plus personne ne change le worktree pendant qu'elle tourne.
    close(ws.id.clone(), 1).await?;
    archive(ctx, op, req, checkout, ws, &mut result).await?;

    // Dernière occasion d'annuler : ensuite, tout va au bout.
    op.progress("Suppression", None, "");
    op.check()?;
    // Fermés encore (le terminal de l'archive, un shell ouvert entre-temps) avant de relire HEAD : plus
    // rien ne commite ensuite.
    close(ws.id.clone(), 2).await?;
    // Relu après l'archive, qui a pu commiter, détacher HEAD ou changer de branche.
    let entry = settled(&t, repo).await?;
    let name = path.file_name().unwrap_or_default();
    let name = name.to_string_lossy().into_owned();
    // Avant que git oublie la HEAD du worktree ; sans sauvegarde possible, rien n'est effacé.
    let saved = match entry.detached {
        true => save_commits(repo, &entry.head, &name, &env).await?,
        false => None,
    };
    // La sauvegarde reste, même en échec : `git worktree remove` a pu effacer `.git/worktrees/<id>`, et
    // avec lui la seule référence à ces commits.
    let saved_on = |mut e: v1::Error| {
        if let Some(saved) = &saved {
            e.message = format!("{} (commits saved on branch {saved})", e.message);
        }
        e
    };
    // ponytail: gardée, un terminal ouvert pendant `git worktree remove` est encore fermé par `forget` ;
    // fenêtre de la durée de `remove`.
    if guarded {
        close(ws.id.clone(), 3).await.map_err(saved_on)?;
    }
    remove(req, repo, path, &shared(repo, ws), &env)
        .await
        .map_err(saved_on)?;
    let generated = generated(&name, &workspace_settings(&ctx.settings).naming);
    let retire = generated.then_some(name.as_str());
    forget(ctx, &checkout.id, ws, retire)
        .await
        .map_err(saved_on)?;

    match (saved, short(&original)) {
        (Some(saved), branch) => {
            result.saved_branch = saved;
            result.branch_kept = branch.is_some();
        }
        (None, Some(branch)) if ws.preserve_branch => {
            tracing::info!(branch, "branche choisie à la création : gardée");
            result.branch_kept = true;
        }
        (None, Some(branch)) if merged(ctx, repo, checkout, ws, branch).await => {
            let operands = [OsStr::new(branch)];
            let deleted = git::git_shared(repo, &["branch", "-D"], &operands, &env);
            let deleted = deleted.await;
            if let Err(e) = deleted {
                tracing::warn!(branch, "branche gardée : {}", e.message);
                result.branch_kept = true;
            }
        }
        (None, Some(_)) => result.branch_kept = true,
        (None, None) => {}
    }
    Ok(result)
}

/// Script d'archive du checkout principal : local, approuvé, ou approuvé par `approved_archive_hash`
/// (retenu). Part du fichier non approuvée : sautée, `archive_untrusted` ; la part locale, écrite dans
/// Nyris, tourne quand même. Espace d'une PR (T11 tour 2) : seule l'empreinte exacte approuvée par cette
/// suppression vaut, jamais « toujours » ni une approbation passée, et un script local seul est sauté (il
/// tournerait sur le contenu de la PR), comme le setup. Un échec bloque, sauf `ignore_archive_failure` ;
/// annulée, elle est tuée.
async fn archive(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::WorkspaceDelete,
    checkout: &CheckoutRow,
    ws: &WorkspaceRow,
    result: &mut v1::OperationResult,
) -> Result<(), v1::Error> {
    let hooks = LocalHooks::from_json(&checkout.hook_settings_json);
    let archive = Setup::load_archive(Path::new(&checkout.path), hooks).await?;
    if archive.is_empty() {
        return Ok(());
    }
    let info = archive.info(&ctx.projects.db(), &checkout.id, String::new());
    let strict = review_mark(&ws.extra_json).is_some();
    let local = archive.local().filter(|_| !strict);
    let exact = archive.needs_trust() && archive.content_hash() == req.approved_archive_hash;
    let approved = {
        let _gate = ctx.writes.enter().await?;
        op.check()?;
        let db = ctx.projects.db();
        match strict && !exact {
            true => Err(err(
                "setup_trust_mismatch",
                "review workspace: exact approval only",
            )),
            false => archive.approve(&db, &checkout.id, &req.approved_archive_hash, false),
        }
    };
    let script = match approved {
        Ok(script) => {
            // Vide pour un script seulement local.
            result.archive_hash = info.hash;
            script
        }
        Err(e) if e.code == "setup_trust_mismatch" => {
            result.warnings.push("archive_untrusted".into());
            match local {
                Some(local) => local,
                None => return Ok(()),
            }
        }
        Err(e) => return Err(e),
    };
    op.progress("Archive", None, "");
    // Pas `or_cancelled` : lâcher l'attente laisserait le script tourner.
    let ran = run_archive(ctx, ws, &script, ARCHIVE_TIMEOUT, op.cancelled()).await;
    match ran {
        Ok(()) => Ok(()),
        Err(ArchiveError::Cancelled) => Err(err("cancelled", "cancelled")),
        // Pas un échec du script : `ignore_archive_failure` ne passe pas outre.
        Err(ArchiveError::Busy) => {
            Err(err("conflict", "a setup is being started in this worktree"))
        }
        // La sortie reste hors du journal : elle peut porter un secret.
        Err(ArchiveError::Failed { status, .. }) if req.ignore_archive_failure => {
            tracing::warn!(workspace = %ws.id, status, "archive en échec, ignoré");
            Ok(())
        }
        Err(ArchiveError::Failed { status, message }) => {
            tracing::warn!(workspace = %ws.id, status, "archive en échec");
            Err(err("archive_hook_failed", message))
        }
    }
}

/// Liens partagés `shared` déliés, puis `git worktree remove`. Un lien qui reste : `shared_link_left`, et
/// git n'est pas appelé. Échec : les liens déliés sont remis, eux seuls.
async fn remove(
    req: &v1::WorkspaceDelete,
    repo: &Path,
    path: &Path,
    shared: &[String],
    env: &[(String, String)],
) -> Result<(), v1::Error> {
    // Nos liens d'abord : git n'a pas à décider s'il les suit (une jonction, sous Windows).
    let unlinked = shared_files::unlink_shared(repo, path, shared);
    let removed = match shared_files::links_left(path, shared) {
        true => {
            let message = "a shared-folder link could not be removed: nothing deleted";
            Err(err("shared_link_left", message))
        }
        false => {
            let mut args = vec!["worktree", "remove"];
            if req.force {
                args.push("--force");
            }
            // Verrou du worktree aussi, celui que prennent ses gestes git (annuler…) : jamais pendant eux.
            let _worktree = git::write_lock(path).await;
            let removed = git::git_with(repo, &args, &[path.as_os_str()], Mode::Long, env).await;
            // Sali depuis la vérification (par l'archive, par exemple). Un sous-module : refus durable
            // (`submodule_refused`), distinct d'un `git_failed` passager (verrou, disque…).
            removed.map_err(|e| {
                if e.message.contains("containing submodules") {
                    err("submodule_refused", e.message)
                } else if e.message.contains("--force") && !req.force {
                    err("dirty_worktree", e.message)
                } else {
                    e
                }
            })
        }
    };
    if removed.is_err() {
        shared_files::link_shared(repo, path, &unlinked).await;
    }
    removed.map(drop)
}

/// Ferme les terminaux de l'espace et attend leur mort, `CLOSE_WAIT` au plus.
async fn close_terminals(ctx: &OpCtx, workspace_id: &str) {
    let mut events = ctx.terminals.events();
    let _ = close_workspaces(&ctx.terminals, Ok(vec![workspace_id.to_owned()])).await;
    let dead = async {
        while ctx.terminals.live_by_workspace().contains_key(workspace_id) {
            if let Err(tokio::sync::broadcast::error::RecvError::Closed) = events.recv().await {
                return;
            }
        }
    };
    if tokio::time::timeout(CLOSE_WAIT, dead).await.is_err() {
        tracing::warn!(workspace_id, "terminaux encore vivants à la suppression");
    }
}

/// HEAD détachée sur `head` : s'il porte des commits qu'aucune branche (locale ou distante) n'a, branche
/// `nyris/sauvegarde-<nom>` (`-2`, `-3`… si prise) créée dessus, et rendue. Toute erreur, ou plus aucun
/// nom libre : `Err`, et la suppression s'arrête.
async fn save_commits(
    repo: &Path,
    head: &str,
    name: &str,
    env: &[(String, String)],
) -> Result<Option<String>, v1::Error> {
    let args = [
        "rev-list",
        "-n",
        "1",
        head,
        "--not",
        "--branches",
        "--remotes",
    ];
    if git::git(repo, &args, &[], Mode::Read)
        .await?
        .trim()
        .is_empty()
    {
        return Ok(None);
    }
    let segment = branch_segment(name, cfg!(windows));
    let segment = if segment.is_empty() {
        "espace"
    } else {
        &segment
    };
    let stem = format!("nyris/sauvegarde-{segment}");
    for n in 1..=MAX_TRIES {
        let branch = match n {
            1 => stem.clone(),
            n => format!("{stem}-{n}"),
        };
        if bases::commit(repo, &format!("refs/heads/{branch}"))
            .await?
            .is_some()
        {
            continue;
        }
        let operands = [OsStr::new(&branch), OsStr::new(head)];
        git::git_shared(repo, &["branch"], &operands, env).await?;
        return Ok(Some(branch));
    }
    let message = format!("no free name for a backup branch of {head}: nothing deleted");
    Err(err("conflict", message))
}

/// `branch` est contenue dans la base de l'espace (rangée, sinon détectée, relue par `pin`), et n'est ni
/// la branche par défaut ni la base rangée de l'emplacement ou d'un autre espace (`bases::protected`, les
/// noms normalisés). Base introuvable, une base illisible, ou un dépôt non approuvé qui lancerait une commande
/// (le git de J3 n'y tourne pas, `Reader::unapproved_commands`) : non, la branche est gardée.
async fn merged(
    ctx: &OpCtx,
    repo: &Path,
    checkout: &CheckoutRow,
    ws: &WorkspaceRow,
    branch: &str,
) -> bool {
    let location = scm::read_location(
        &ctx.projects,
        repo.to_path_buf(),
        checkout.id.clone(),
        Queue::Interactive,
    );
    // Relevé refusé (clé que Nyris ne sait pas neutraliser) : gardée aussi.
    if !location.await.is_ok_and(|r| !r.unapproved_commands()) {
        tracing::info!("branche gardée : dépôt non approuvé");
        return false;
    }
    let detected = match bases::detect(repo).await.as_str() {
        "" => None,
        d => bases::pin(repo, d).await.ok(),
    };
    let default = detected
        .as_ref()
        .map_or("", |d| d.remote.as_ref().map_or(&d.name, |(_, b)| b));
    let own = ws.base_ref.as_deref();
    let protected = bases::protected(&ctx.projects.db(), checkout, default, own);
    if protected.is_none_or(|p| p.contains(branch)) {
        return false;
    }
    // Rangée, elle a pu disparaître depuis.
    let stored = match ws.base_ref.as_deref().filter(|b| !b.is_empty()) {
        Some(b) => bases::pin(repo, b).await.ok(),
        None => None,
    };
    let Some(base) = stored.or(detected) else {
        return false;
    };
    let tip = format!("refs/heads/{branch}");
    let args = ["merge-base", "--is-ancestor", &tip, &base.rev];
    git::git(repo, &args, &[], Mode::Read).await.is_ok()
}

/// Efface l'espace (et toute ligne parue à son chemin), sa disposition, clôt ses sessions d'agents
/// (`workspace_deleted`), et remonte ses enfants à la racine ; retire `retire` des noms de
/// l'emplacement. Une seule transaction, puis les terminaux de ces lignes fermés.
async fn forget(
    ctx: &OpCtx,
    checkout_id: &str,
    ws: &WorkspaceRow,
    retire: Option<&str>,
) -> Result<(), v1::Error> {
    let gate = ctx.writes.enter().await?;
    // Une relecture commencée avant `worktree remove` écrirait encore la ligne : elle finit d'abord.
    let settled = refresh_lock(checkout_id).lock_owned().await;
    let key = path_key(Path::new(&ws.path));
    let ids = ctx.projects.db().in_transaction(|db| {
        let all = db.workspaces()?;
        let at_path = |w: &WorkspaceRow| {
            w.checkout_id == ws.checkout_id && path_key(Path::new(&w.path)) == key
        };
        let ids: Vec<String> = all
            .iter()
            .filter(|w| w.id == ws.id || at_path(w))
            .map(|w| w.id.clone())
            .collect();
        let orphan = |w: &&WorkspaceRow| {
            !ids.contains(&w.id) && w.parent_id.as_ref().is_some_and(|p| ids.contains(p))
        };
        for child in all.iter().filter(orphan) {
            let mut child = child.clone();
            (child.parent_id, child.parent_instance_id) = (None, None);
            db.workspace_upsert(&child)?;
        }
        // Sessions d'agents closes, gardées dans l'historique (J6b) : avant `forget_rows`, qui les
        // clôt en « oubliées ».
        let now = crate::db::now_ms();
        for id in &ids {
            let deleted = crate::agents::sessions::EndReason::WorkspaceDeleted;
            crate::agents::sessions::close_workspace(db, id, now, deleted)?;
        }
        forget_rows(db, &ids)?;
        for id in &ids {
            db.workspace_delete(id)?;
        }
        if let Some(name) = retire {
            db.retire(checkout_id, name)?;
        }
        Ok(ids)
    });
    let ids = ids.map_err(db_err)?;
    forgotten(&ctx.projects, &ids);
    // Un terminal ouvert depuis la dernière fermeture (dans l'espace, ou une ligne au même chemin) ne
    // survit pas à sa ligne. Hors de la barrière et du verrou de relecture : la fermeture attend le
    // pty-host.
    drop((gate, settled));
    let _ = close_workspaces(&ctx.terminals, Ok(ids)).await;
    Ok(())
}

/// Nom donné par Nyris (règle : décidé sur le nom seul) : une créature (`-n` admis), ou `<préfixe>-n`
/// du réglage `prefix`.
fn generated(dir: &str, naming: &Naming) -> bool {
    let lower = dir.to_lowercase();
    let numbered = lower
        .rsplit_once('-')
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map(|(stem, _)| stem);
    let creature = |name: &str| CREATURES.iter().any(|c| c.to_lowercase() == name);
    let prefixed =
        matches!(naming, Naming::Prefix(p) if numbered == Some(p.to_lowercase().as_str()));
    creature(&lower) || numbered.is_some_and(creature) || prefixed
}

/// `BranchDelete` : `git branch -D`, sous le verrou d'écriture du dépôt. Extraite dans un worktree :
/// `conflict` ; absente : `not_found`.
pub(crate) async fn branch_delete(
    ctx: &OpCtx,
    req: v1::BranchDelete,
) -> Result<v1::response::Result, v1::Error> {
    let (checkout, folder) = config::checkout_kind(&ctx.projects.db(), &req.project_id)?;
    let branch = req.branch.as_str();
    if folder || branch.is_empty() || branch.starts_with('-') {
        let message = format!("cannot delete branch {branch:?}");
        return Err(err("invalid_argument", message));
    }
    let repo = Path::new(&checkout.path);
    // Avant le verrou : le relevé lance git.
    let env = scm::neutral_env(&ctx.projects, &[repo], &checkout.id, Queue::Interactive).await?;
    // Sous la barrière d'écriture : l'attente des verrous (qu'un git abandonné peut garder) est lâchée dès
    // que l'arrêt commence.
    let locks = async {
        let lock = git::write_lock(repo).await;
        // Références partagées : le verrou commun, comme l'annulation d'un worktree lié.
        let common = git::common_lock(repo, &env).await?;
        Ok::<_, v1::Error>((lock, common))
    };
    let (lock, _common) = tokio::select! {
        biased;
        () = ctx.writes.closing() => Err(err("db", "daemon shutting down")),
        locks = locks => locks,
    }?;
    let full = format!("refs/heads/{branch}");
    if bases::commit(repo, &full).await?.is_none() {
        return Err(err("not_found", format!("no branch {branch}")));
    }
    let list = git::worktrees(repo).await?;
    if let Some(e) = list.iter().find(|e| e.branch.as_deref() == Some(&full)) {
        let message = format!("branch {branch} is checked out at {}", e.path.display());
        return Err(err("conflict", message));
    }
    let operands = [OsStr::new(branch)];
    git::git_locked(
        Some(lock),
        repo,
        &["branch", "-D"],
        &operands,
        Mode::Write,
        &env,
    )
    .await?;
    Ok(v1::response::Result::Ok(v1::Empty {}))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use nyris_protocol::v1;

    use super::*;
    use crate::db::WorkspaceRow;
    use crate::projects::create::tests::{ctx, project};
    use crate::projects::creatures::CREATURES;
    use crate::projects::git::{self, Mode};
    use crate::projects::naming::Naming;
    use crate::projects::operations::{self, OpCtx};
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    /// Dépôt `<dir>/repo` déclaré (projet `p`, emplacement `c`), worktree lié `<dir>/<name>` sur la branche
    /// `branch`, espace `w`.
    struct Fixture {
        ctx: OpCtx,
        repo: PathBuf,
        path: PathBuf,
        _dir: tempfile::TempDir,
    }

    fn fixture(name: &str, branch: &str) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let path = dir.path().join(name);
        let arg = path.to_str().unwrap();
        sh_git(&repo, &["worktree", "add", "-q", "-b", branch, arg]);
        let projects = project(dir.path(), "git", &repo);
        let ctx = ctx(&projects, dir.path());
        space(&ctx, "w", &path, "worktree");
        Fixture {
            ctx,
            repo,
            path,
            _dir: dir,
        }
    }

    fn space(ctx: &OpCtx, id: &str, path: &Path, kind: &str) {
        let row = WorkspaceRow {
            id: id.into(),
            checkout_id: Some("c".into()),
            path: path.display().to_string(),
            kind: kind.into(),
            instance_id: format!("{id}-i"),
            origin: "nyris".into(),
            ..Default::default()
        };
        ctx.projects.db().workspace_upsert(&row).unwrap();
    }

    fn req(force: bool) -> v1::WorkspaceDelete {
        v1::WorkspaceDelete {
            workspace_id: "w".into(),
            force,
            ..Default::default()
        }
    }

    /// Supprime et attend la fin de l'opération.
    async fn deleted(
        ctx: &OpCtx,
        req: v1::WorkspaceDelete,
    ) -> Result<v1::OperationResult, v1::Error> {
        let mut events = ctx.projects.events();
        let op_id = match start(ctx, req).await? {
            v1::response::Result::OperationStarted(s) => s.op_id,
            other => panic!("OperationStarted attendu : {other:?}"),
        };
        let done = async {
            loop {
                if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                    && d.op_id == op_id
                {
                    return d.outcome;
                }
            }
        };
        match tokio::time::timeout(Duration::from_secs(20), done)
            .await
            .unwrap()
        {
            Some(v1::operation_done::Outcome::Result(r)) => Ok(r),
            Some(v1::operation_done::Outcome::Error(e)) => Err(e),
            None => panic!("issue vide"),
        }
    }

    async fn checked(ctx: &OpCtx) -> v1::DeleteCheck {
        let req = v1::WorkspaceDeleteCheck {
            workspace_id: "w".into(),
        };
        match check(ctx, req).await.unwrap() {
            v1::response::Result::DeleteCheck(c) => c,
            other => panic!("DeleteCheck attendu : {other:?}"),
        }
    }

    async fn rev(repo: &Path, rev: &str) -> Option<String> {
        crate::projects::bases::commit(repo, rev).await.unwrap()
    }

    fn row(ctx: &OpCtx, id: &str) -> Option<WorkspaceRow> {
        ctx.projects.db().workspace(id).unwrap()
    }

    /// Dépôt non approuvé : `status` (relevé, suppression), `branch -D` et `worktree remove` ne lancent ni
    /// `fsmonitor`, ni filtre `clean`, ni `reference-transaction` ; approuvé, `status` les lance.
    #[cfg(unix)]
    #[tokio::test]
    async fn delete_in_unapproved_repo_runs_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture("x", "tester/x");
        let dir = f._dir.path();
        std::fs::write(f.path.join(".gitattributes"), "f filter=x\n").unwrap();
        std::fs::write(f.path.join("f"), "x\n").unwrap();
        sh_git(&f.path, &["add", "-A"]);
        sh_git(&f.path, &["commit", "-q", "--no-verify", "-m", "f"]);
        sh_git(&f.repo, &["branch", "autre"]);
        let marker = |m: &str| dir.join(m);
        let touch = |m: &str| format!("touch '{}'", marker(m).display());
        let hook = f
            .repo
            .join(".git")
            .join("hooks")
            .join("reference-transaction");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, format!("#!/bin/sh\n{}\n", touch("RT"))).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        sh_git(&f.repo, &["config", "core.fsmonitor", &touch("FSM")]);
        sh_git(
            &f.repo,
            &[
                "config",
                "filter.x.clean",
                &format!("{}; cat", touch("CLEAN")),
            ],
        );
        let fired = || ["RT", "FSM", "CLEAN"].map(|m| marker(m).exists());
        let stale = || {
            let at = f.path.join("f");
            let stamp = std::process::Command::new("touch")
                .args(["-m", "-t", "202001010000"])
                .arg(&at)
                .status();
            assert!(stamp.unwrap().success());
        };
        stale();
        checked(&f.ctx).await;
        let req = v1::BranchDelete {
            project_id: "p".into(),
            branch: "autre".into(),
        };
        branch_delete(&f.ctx, req).await.unwrap();
        stale();
        deleted(&f.ctx, super::tests::req(true)).await.unwrap();
        assert_eq!(fired(), [false; 3], "non approuvé");
        // Approuvé : les témoins tournent bien pour `status`.
        let f = fixture("y", "tester/y");
        let dir = f._dir.path();
        let touch = |m: &str| format!("touch '{}'", dir.join(m).display());
        sh_git(&f.repo, &["config", "core.fsmonitor", &touch("FSM")]);
        let c = crate::scm::config::classify(&f.repo, Queue::Status)
            .await
            .unwrap();
        crate::scm::approve_created(&f.ctx.projects, "c", &c);
        checked(&f.ctx).await;
        assert!(dir.join("FSM").exists(), "approuvé : fsmonitor attendu");
    }

    /// Sous-module à dépôt embarqué (`.git` dans le dossier, jamais relevé) : `status` le parcourrait et
    /// lancerait sa configuration. Non approuvé, ni son `fsmonitor` ni son filtre `clean` ne tournent.
    #[cfg(unix)]
    #[tokio::test]
    async fn embedded_submodule_stays_silent_unapproved() {
        // Dépôt embarqué seul ; `ignore = none` dans `.gitmodules` (suivi) ; `submodule.<n>.ignore=none` local :
        // les deux derniers passent devant `diff.ignoreSubmodules=all`, pas devant `--ignore-submodules=all`.
        for variant in ["embarqué", "gitmodules", "local"] {
            let f = fixture("x", "tester/x");
            let dir = f._dir.path();
            let inner = f.path.join("dedans");
            sh_git(&f.path, &["init", "-q", "dedans"]);
            std::fs::write(inner.join(".gitattributes"), "g filter=e\n").unwrap();
            std::fs::write(inner.join("g"), "x\n").unwrap();
            sh_git(&inner, &["add", "-A"]);
            sh_git(&inner, &["commit", "-q", "--no-verify", "-m", "g"]);
            if variant != "embarqué" {
                let ignore = if variant == "gitmodules" {
                    "\tignore = none\n"
                } else {
                    ""
                };
                let modules =
                    format!("[submodule \"dedans\"]\n\tpath = dedans\n\turl = ./dedans\n{ignore}");
                std::fs::write(f.path.join(".gitmodules"), modules).unwrap();
                sh_git(&f.path, &["add", ".gitmodules"]);
            }
            if variant == "local" {
                sh_git(&f.repo, &["config", "submodule.dedans.ignore", "none"]);
            }
            sh_git(&f.path, &["add", "dedans"]);
            let commit = ["commit", "-q", "--no-verify", "-m", "sous-module"];
            sh_git(&f.path, &commit);
            let touch = |m: &str| format!("touch '{}'", dir.join(m).display());
            sh_git(&inner, &["config", "core.fsmonitor", &touch("SFSM")]);
            let clean = format!("{}; cat", touch("SCLEAN"));
            sh_git(&inner, &["config", "filter.e.clean", &clean]);
            let stamp = std::process::Command::new("touch")
                .args(["-m", "-t", "202001010000"])
                .arg(inner.join("g"))
                .status();
            assert!(stamp.unwrap().success());
            checked(&f.ctx).await;
            assert!(
                !dir.join("SFSM").exists(),
                "{variant} : fsmonitor du sous-module lancé"
            );
            assert!(
                !dir.join("SCLEAN").exists(),
                "{variant} : filtre du sous-module lancé"
            );
        }
    }

    #[test]
    fn status_paths_skip_rename_sources() {
        let out = " M a.rs\0R  neuf.rs\0vieux.rs\0?? dossier/\0C  copie\0source\0A  b c\0";
        assert_eq!(
            status_paths(out),
            ["a.rs", "neuf.rs", "dossier/", "copie", "b c"]
        );
        assert!(status_paths("").is_empty());
    }

    #[test]
    fn generated_names() {
        let prefix = Naming::Prefix("tache".into());
        for (name, naming, want) in [
            ("nautilus", &Naming::Creatures, true),
            ("Nautilus-12", &Naming::Creatures, true),
            ("coral", &prefix, true),
            ("tache-3", &prefix, true),
            ("tache", &prefix, false),
            ("tache-3", &Naming::Creatures, false),
            ("nautilus-x", &Naming::Creatures, false),
            ("mon-espace", &Naming::Creatures, false),
        ] {
            assert_eq!(generated(name, naming), want, "{name}");
        }
    }

    /// Sale : `dirty_worktree` sans rien toucher, fichiers listés ; un lien partagé n'est pas un
    /// changement.
    #[tokio::test]
    async fn dirty_refused_without_force() {
        let f = fixture("wt", "b");
        let c = checked(&f.ctx).await;
        assert_eq!(
            (c.mode.as_str(), c.dirty, c.branch.as_str()),
            ("worktree", false, "b")
        );
        #[cfg(unix)]
        {
            std::fs::write(f.repo.join(".gitignore"), "node_modules/\n").unwrap();
            let yaml = "worktree:\n  sharedDirectories:\n    - node_modules\n";
            std::fs::write(f.repo.join("orca.yaml"), yaml).unwrap();
            std::fs::create_dir(f.repo.join("node_modules")).unwrap();
            let link = f.path.join("node_modules");
            std::os::unix::fs::symlink(f.repo.join("node_modules"), link).unwrap();
            assert!(!checked(&f.ctx).await.dirty, "lien partagé compté");
        }
        std::fs::write(f.path.join("brouillon.txt"), "x").unwrap();
        let c = checked(&f.ctx).await;
        assert!(c.dirty);
        assert_eq!(c.dirty_files, ["brouillon.txt"]);
        let e = start(&f.ctx, req(false)).await.unwrap_err();
        assert_eq!(e.code, "dirty_worktree");
        assert!(f.path.join("brouillon.txt").exists() && row(&f.ctx, "w").is_some());
        assert!(f.ctx.projects.operations.list().is_empty());
    }

    /// Forcé : le worktree part avec ses fichiers ; le checkout principal, un autre worktree et la cible
    /// d'un lien partagé restent.
    #[tokio::test]
    async fn force_removes_dirty() {
        let f = fixture("wt", "b");
        let other = f.path.with_file_name("autre");
        sh_git(
            &f.repo,
            &["worktree", "add", "-q", "-b", "o", other.to_str().unwrap()],
        );
        std::fs::write(other.join("garde.txt"), "x").unwrap();
        std::fs::write(f.repo.join("garde.txt"), "x").unwrap();
        #[cfg(unix)]
        {
            std::fs::write(f.repo.join(".gitignore"), "node_modules/\n").unwrap();
            let yaml = "worktree:\n  sharedDirectories:\n    - node_modules\n";
            std::fs::write(f.repo.join("orca.yaml"), yaml).unwrap();
            std::fs::create_dir(f.repo.join("node_modules")).unwrap();
            std::fs::write(f.repo.join("node_modules/a"), "A").unwrap();
            let link = f.path.join("node_modules");
            std::os::unix::fs::symlink(f.repo.join("node_modules"), link).unwrap();
        }
        std::fs::write(f.path.join("brouillon.txt"), "x").unwrap();
        f.ctx
            .projects
            .db()
            .layout_set("ws:w", "{}", None)
            .unwrap()
            .unwrap();
        let result = deleted(&f.ctx, req(true)).await.unwrap();
        assert_eq!(result.workspace_id, "w");
        assert!(!f.path.exists());
        assert!(row(&f.ctx, "w").is_none());
        assert_eq!(f.ctx.projects.db().layout_get("ws:w").unwrap().1, 0);
        assert!(f.repo.join("garde.txt").exists() && other.join("garde.txt").exists());
        #[cfg(unix)]
        assert!(f.repo.join("node_modules/a").exists());
        let listed = git::worktrees(&f.repo).await.unwrap();
        assert_eq!(listed.len(), 2, "{listed:?}");
    }

    /// Lien au nom d'un dossier partagé qui mène ailleurs : rien n'est effacé, ni lui, ni à travers lui, ni
    /// le worktree.
    #[cfg(unix)]
    #[tokio::test]
    async fn foreign_shared_link_refuses() {
        let f = fixture("wt", "b");
        let yaml = "worktree:\n  sharedDirectories:\n    - node_modules\n";
        std::fs::write(f.repo.join("orca.yaml"), yaml).unwrap();
        let elsewhere = f.repo.with_file_name("ailleurs");
        std::fs::create_dir(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("f"), "F").unwrap();
        std::os::unix::fs::symlink(&elsewhere, f.path.join("node_modules")).unwrap();
        // Refusé avant toute opération : ni terminal fermé, ni archive lancée.
        let e = start(&f.ctx, req(true)).await.unwrap_err();
        assert_eq!(e.code, "shared_link_left");
        assert!(f.ctx.projects.operations.list().is_empty());
        assert_eq!(std::fs::read_to_string(elsewhere.join("f")).unwrap(), "F");
        assert!(f.path.join("node_modules").symlink_metadata().is_ok());
        assert!(f.path.join(".git").exists() && row(&f.ctx, "w").is_some());
        assert!(rev(&f.repo, "refs/heads/b").await.is_some());
    }

    /// Liens faits par la création (`link_shared`) : les nôtres. Pas un changement, déliés, le worktree
    /// part, leur cible reste.
    #[tokio::test]
    async fn created_shared_links_are_ours() {
        let f = fixture("wt", "b");
        std::fs::write(f.repo.join(".gitignore"), "node_modules/\n").unwrap();
        let yaml = "worktree:\n  sharedDirectories:\n    - node_modules\n";
        std::fs::write(f.repo.join("orca.yaml"), yaml).unwrap();
        std::fs::create_dir(f.repo.join("node_modules")).unwrap();
        std::fs::write(f.repo.join("node_modules").join("a"), "A").unwrap();
        let shared = shared_files::declared(&f.repo);
        let warnings = shared_files::link_shared(&f.repo, &f.path, &shared).await;
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(f.path.join("node_modules").symlink_metadata().is_ok());
        assert!(!checked(&f.ctx).await.dirty, "lien partagé compté");
        deleted(&f.ctx, req(false)).await.unwrap();
        assert!(!f.path.exists());
        let kept = std::fs::read_to_string(f.repo.join("node_modules").join("a"));
        assert_eq!(kept.unwrap(), "A");
    }

    /// Liens retenus sur la ligne à la création, puis le fichier du checkout principal change (clé
    /// retirée) ou devient invalide : toujours les nôtres. Pas un changement, déliés sans « Forcer », le
    /// worktree part, leur cible reste.
    #[cfg(unix)]
    #[tokio::test]
    async fn remembered_shared_links_outlive_the_file() {
        for later in ["worktree:\n  sharedDirectories: []\n", "worktree: [\n"] {
            let f = fixture("wt", "b");
            std::fs::write(f.repo.join(".gitignore"), "node_modules/\n").unwrap();
            let yaml = "worktree:\n  sharedDirectories:\n    - node_modules\n";
            std::fs::write(f.repo.join("orca.yaml"), yaml).unwrap();
            std::fs::create_dir(f.repo.join("node_modules")).unwrap();
            std::fs::write(f.repo.join("node_modules").join("a"), "A").unwrap();
            let linked = shared_files::declared(&f.repo);
            let warnings = shared_files::link_shared(&f.repo, &f.path, &linked).await;
            assert!(warnings.is_empty(), "{warnings:?}");
            let mut ws = row(&f.ctx, "w").unwrap();
            ws.extra_json = shared_files::links_json(&linked);
            f.ctx.projects.db().workspace_upsert(&ws).unwrap();
            std::fs::write(f.repo.join("orca.yaml"), later).unwrap();
            let c = checked(&f.ctx).await;
            assert!(!c.dirty, "{later:?} : {:?}", c.dirty_files);
            deleted(&f.ctx, req(false)).await.unwrap();
            assert!(!f.path.exists(), "{later:?}");
            let kept = std::fs::read_to_string(f.repo.join("node_modules").join("a"));
            assert_eq!(kept.unwrap(), "A");
        }
    }

    /// Notre lien, qu'on ne peut pas délier (worktree en lecture seule) : `shared_link_left`, git n'est
    /// pas appelé, rien n'est effacé.
    #[cfg(unix)]
    #[tokio::test]
    async fn stuck_shared_link_refuses() {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture("wt", "b");
        std::fs::write(f.repo.join(".gitignore"), "node_modules/\n").unwrap();
        let yaml = "worktree:\n  sharedDirectories:\n    - node_modules\n";
        std::fs::write(f.repo.join("orca.yaml"), yaml).unwrap();
        std::fs::create_dir(f.repo.join("node_modules")).unwrap();
        std::fs::write(f.repo.join("node_modules").join("a"), "A").unwrap();
        let warnings =
            shared_files::link_shared(&f.repo, &f.path, &shared_files::declared(&f.repo)).await;
        assert!(warnings.is_empty(), "{warnings:?}");
        let mode = |m| std::fs::set_permissions(&f.path, std::fs::Permissions::from_mode(m));
        mode(0o555).unwrap();
        let e = deleted(&f.ctx, req(true)).await.unwrap_err();
        mode(0o755).unwrap();
        assert_eq!(e.code, "shared_link_left", "{e:?}");
        assert!(f.path.join("node_modules").symlink_metadata().is_ok());
        assert!(f.path.join(".git").exists() && row(&f.ctx, "w").is_some());
        let kept = std::fs::read_to_string(f.repo.join("node_modules").join("a"));
        assert_eq!(kept.unwrap(), "A");
        let listed = git::git(&f.repo, &["worktree", "list"], &[], Mode::Read).await;
        assert!(listed.unwrap().contains("[b]"));
    }

    /// Branche sans commit à elle : contenue dans la base, supprimée.
    #[tokio::test]
    async fn merged_branch_deleted() {
        let f = fixture("wt", "b");
        let result = deleted(&f.ctx, req(false)).await.unwrap();
        assert!(
            !result.branch_kept && result.saved_branch.is_empty(),
            "{result:?}"
        );
        assert_eq!(rev(&f.repo, "refs/heads/b").await, None);
        assert!(rev(&f.repo, "refs/heads/main").await.is_some());
    }

    /// Dépôt non approuvé dont la configuration lancerait une commande : `merged` ne lance pas le git de J3
    /// (détection, `pin`, `merge-base`, non neutralisés), la branche est gardée (comme m3).
    #[tokio::test]
    async fn unapproved_repo_keeps_branch() {
        let f = fixture("wt", "b");
        let witness = f.repo.with_file_name("temoin");
        let driver = format!("touch {} ; false", witness.display());
        sh_git(&f.repo, &["config", "merge.x.driver", &driver]);
        let result = deleted(&f.ctx, req(false)).await.unwrap();
        assert!(result.branch_kept, "{result:?}");
        assert!(rev(&f.repo, "refs/heads/b").await.is_some());
    }

    /// Branche fusionnée qui sert de base rangée à un autre espace (nom complet ou court) : gardée, l'espace
    /// frère garde sa base (L1).
    #[tokio::test]
    async fn sibling_base_kept() {
        for base in ["refs/heads/b", "b"] {
            let f = fixture("wt", "b");
            space(&f.ctx, "frere", &f.path.with_file_name("frere"), "worktree");
            let mut sibling = row(&f.ctx, "frere").unwrap();
            sibling.base_ref = Some(base.into());
            f.ctx.projects.db().workspace_upsert(&sibling).unwrap();
            let result = deleted(&f.ctx, req(false)).await.unwrap();
            assert!(result.branch_kept, "{base} : {result:?}");
            assert!(rev(&f.repo, "refs/heads/b").await.is_some(), "{base}");
        }
    }

    /// Commit propre à la branche : gardée ; branche choisie à la création (`preserve_branch`) : gardée
    /// même contenue dans la base.
    #[tokio::test]
    async fn unmerged_branch_kept() {
        let f = fixture("wt", "b");
        sh_git(&f.path, &["commit", "-q", "--allow-empty", "-m", "à moi"]);
        let result = deleted(&f.ctx, req(false)).await.unwrap();
        assert!(result.branch_kept, "{result:?}");
        assert!(rev(&f.repo, "refs/heads/b").await.is_some());

        let f = fixture("wt", "c");
        let mut ws = row(&f.ctx, "w").unwrap();
        ws.preserve_branch = true;
        f.ctx.projects.db().workspace_upsert(&ws).unwrap();
        assert!(deleted(&f.ctx, req(false)).await.unwrap().branch_kept);
        assert!(rev(&f.repo, "refs/heads/c").await.is_some());
    }

    /// Base rangée disparue : la base détectée la remplace ; la branche par défaut n'est jamais supprimée.
    #[tokio::test]
    async fn stale_base_and_default_branch() {
        let f = fixture("wt", "b");
        let mut ws = row(&f.ctx, "w").unwrap();
        ws.base_ref = Some("disparue".into());
        f.ctx.projects.db().workspace_upsert(&ws).unwrap();
        assert!(!deleted(&f.ctx, req(false)).await.unwrap().branch_kept);
        assert_eq!(rev(&f.repo, "refs/heads/b").await, None);

        // `main` extrait dans l'espace, le checkout principal détaché.
        let f = fixture("wt", "b");
        sh_git(&f.repo, &["checkout", "-q", "--detach"]);
        sh_git(&f.path, &["checkout", "-q", "main"]);
        assert!(deleted(&f.ctx, req(false)).await.unwrap().branch_kept);
        assert!(rev(&f.repo, "refs/heads/main").await.is_some());
    }

    /// HEAD détachée sur des commits qu'aucune branche ne porte : sauvés dans une branche.
    #[tokio::test]
    async fn detached_commits_saved() {
        let f = fixture("Nautilus", "b");
        sh_git(&f.path, &["checkout", "-q", "--detach"]);
        sh_git(
            &f.path,
            &["commit", "-q", "--allow-empty", "-m", "orphelin"],
        );
        let head = rev(&f.path, "HEAD").await.unwrap();
        // Nom déjà pris : le suivant.
        sh_git(&f.repo, &["branch", "nyris/sauvegarde-Nautilus"]);
        let result = deleted(&f.ctx, req(false)).await.unwrap();
        assert_eq!(result.saved_branch, "nyris/sauvegarde-Nautilus-2");
        let saved = rev(&f.repo, "refs/heads/nyris/sauvegarde-Nautilus-2").await;
        assert_eq!(saved, Some(head));
        assert!(!result.branch_kept);

        // Détachée sur un commit d'une branche : rien à sauver.
        let f = fixture("wt", "b");
        sh_git(&f.path, &["checkout", "-q", "--detach"]);
        let result = deleted(&f.ctx, req(false)).await.unwrap();
        assert!(result.saved_branch.is_empty(), "{result:?}");
    }

    /// Sauvegarde impossible (le nom bute sur `nyris/sauvegarde-wt/x`) : rien n'est effacé.
    #[tokio::test]
    async fn unsaved_commits_stop_the_delete() {
        let f = fixture("wt", "b");
        sh_git(&f.path, &["checkout", "-q", "--detach"]);
        sh_git(
            &f.path,
            &["commit", "-q", "--allow-empty", "-m", "orphelin"],
        );
        sh_git(&f.repo, &["branch", "nyris/sauvegarde-wt/x"]);
        let e = deleted(&f.ctx, req(false)).await.unwrap_err();
        assert_eq!(e.code, "git_failed", "{e:?}");
        assert!(f.path.join(".git").exists() && row(&f.ctx, "w").is_some());
        let listed = git::git(&f.repo, &["worktree", "list"], &[], Mode::Read).await;
        assert!(listed.unwrap().contains("detached"));
    }

    /// `git worktree remove` en échec après avoir oublié le worktree (sous-dossier en lecture seule) : la
    /// branche de sauvegarde reste, nommée dans l'erreur, et porte toujours les commits.
    #[cfg(unix)]
    #[tokio::test]
    async fn backup_branch_survives_failed_remove() {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture("wt", "b");
        sh_git(&f.path, &["checkout", "-q", "--detach"]);
        sh_git(
            &f.path,
            &["commit", "-q", "--allow-empty", "-m", "orphelin"],
        );
        let head = rev(&f.path, "HEAD").await.unwrap();
        let ro = f.path.join("ro");
        std::fs::create_dir(&ro).unwrap();
        std::fs::write(ro.join("f"), "x").unwrap();
        let mode = |m| std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(m));
        mode(0o555).unwrap();
        let e = deleted(&f.ctx, req(true)).await.unwrap_err();
        mode(0o755).unwrap();
        assert!(e.message.contains("nyris/sauvegarde-wt"), "{e:?}");
        let saved = rev(&f.repo, "refs/heads/nyris/sauvegarde-wt").await;
        assert_eq!(saved, Some(head.clone()));
        let args = ["rev-list", "-n", "1", &head, "--not", "--branches"];
        let alone = git::git(&f.repo, &args, &[], Mode::Read).await.unwrap();
        assert!(alone.trim().is_empty(), "{alone}");
    }

    /// Un autre worktree logé dans le nôtre : refusé, les deux restent.
    #[tokio::test]
    async fn nested_worktree_refuses() {
        let f = fixture("wt", "b");
        let inner = f.path.join("dedans");
        sh_git(
            &f.repo,
            &["worktree", "add", "-q", "-b", "c", inner.to_str().unwrap()],
        );
        let e = start(&f.ctx, req(true)).await.unwrap_err();
        assert_eq!(e.code, "invalid_argument", "{e:?}");
        assert!(f.ctx.projects.operations.list().is_empty());
        assert!(f.path.join(".git").exists() && inner.join(".git").exists());
    }

    #[tokio::test]
    async fn children_lifted_to_root() {
        let f = fixture("wt", "b");
        space(
            &f.ctx,
            "enfant",
            &f.path.with_file_name("ailleurs"),
            "worktree",
        );
        let mut child = row(&f.ctx, "enfant").unwrap();
        child.parent_id = Some("w".into());
        child.parent_instance_id = Some("w-i".into());
        f.ctx.projects.db().workspace_upsert(&child).unwrap();
        deleted(&f.ctx, req(false)).await.unwrap();
        let child = row(&f.ctx, "enfant").unwrap();
        assert_eq!((child.parent_id, child.parent_instance_id), (None, None));
    }

    /// Terminal ouvert entre la dernière fermeture et `git worktree remove` (dans l'espace ou une autre
    /// ligne au même chemin) : `forget` le ferme avec les lignes, il ne survit pas. Un autre espace garde
    /// le sien.
    #[tokio::test]
    async fn forget_closes_late_terminals() {
        use crate::terminals::tests::{add_live_in, bare, kill_requested};
        let f = fixture("wt", "b");
        // Même dossier écrit autrement : la contrainte d'unicité porte sur le texte du chemin.
        space(&f.ctx, "w2", &f.path.join("."), "worktree");
        let (terminals, host) = bare();
        for (id, ws) in [("t", "w"), ("t2", "w2"), ("hors", "autre")] {
            add_live_in(&terminals, &host, id, ws);
        }
        let ctx = OpCtx {
            terminals: std::sync::Arc::new(terminals),
            ..f.ctx.clone()
        };
        forget(&ctx, "c", &row(&ctx, "w").unwrap(), None)
            .await
            .unwrap();
        assert!(row(&ctx, "w").is_none() && row(&ctx, "w2").is_none());
        let closed = ["t", "t2", "hors"].map(|id| kill_requested(&ctx.terminals, id));
        assert_eq!(closed, [true, true, false]);
    }

    /// Suppression gardée (nettoyage) avec un terminal vivant dans l'espace : refusée (`conflict`), le
    /// terminal n'est pas fermé, le worktree et la ligne restent.
    #[tokio::test]
    async fn guarded_delete_spares_live_terminal() {
        use crate::terminals::tests::{add_live_in, bare, kill_requested};
        let f = fixture("wt", "b");
        let (terminals, host) = bare();
        add_live_in(&terminals, &host, "t", "w");
        let ctx = OpCtx {
            terminals: std::sync::Arc::new(terminals),
            ..f.ctx.clone()
        };
        let mut events = ctx.projects.events();
        let op_id = match start_guarded(&ctx, req(false), true).await.unwrap() {
            v1::response::Result::OperationStarted(s) => s.op_id,
            other => panic!("OperationStarted attendu : {other:?}"),
        };
        let done = async {
            loop {
                if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                    && d.op_id == op_id
                {
                    return d.outcome;
                }
            }
        };
        let outcome = tokio::time::timeout(Duration::from_secs(20), done)
            .await
            .unwrap();
        let Some(v1::operation_done::Outcome::Error(e)) = outcome else {
            panic!("refus attendu : {outcome:?}");
        };
        assert_eq!(e.code, "conflict");
        assert!(!kill_requested(&ctx.terminals, "t"), "terminal épargné");
        assert!(f.path.is_dir() && row(&ctx, "w").is_some());
    }

    /// Suppression gardée arrêtée à sa garde `step`, où un terminal s'ouvre dans l'espace ; rend l'issue.
    async fn guarded_with_late_terminal(f: &Fixture, step: u8) -> (OpCtx, v1::Error) {
        let open =
            |ctx: &OpCtx| crate::terminals::tests::add_in_phase(&ctx.terminals, "tard", "w", None);
        guarded_with_late(f, step, open).await
    }

    /// Suppression gardée arrêtée à sa garde `step`, où `late` change l'espace ; rend l'issue.
    async fn guarded_with_late(
        f: &Fixture,
        step: u8,
        late: impl FnOnce(&OpCtx),
    ) -> (OpCtx, v1::Error) {
        use std::sync::Arc;
        use tokio::sync::Notify;
        let (terminals, _host) = crate::terminals::tests::bare();
        let ctx = OpCtx {
            terminals: Arc::new(terminals),
            ..f.ctx.clone()
        };
        let (reached, resume) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        *ctx.projects.operations.before_guard.lock().unwrap() =
            Some((step, reached.clone(), resume.clone()));
        let mut events = ctx.projects.events();
        let op_id = match start_guarded(&ctx, req(false), true).await.unwrap() {
            v1::response::Result::OperationStarted(s) => s.op_id,
            other => panic!("OperationStarted attendu : {other:?}"),
        };
        tokio::time::timeout(Duration::from_secs(20), reached.notified())
            .await
            .expect("garde atteinte");
        late(&ctx);
        resume.notify_one();
        let done = async {
            loop {
                if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                    && d.op_id == op_id
                {
                    return d.outcome;
                }
            }
        };
        let outcome = tokio::time::timeout(Duration::from_secs(20), done).await;
        match outcome.unwrap() {
            Some(v1::operation_done::Outcome::Error(e)) => (ctx, e),
            other => panic!("refus attendu : {other:?}"),
        }
    }

    /// Espace d'une PR dont le dépôt a un script d'archive (fichier du checkout principal, ou local si
    /// `local`) ; « toujours pour ce projet » et une approbation passée de ce contenu retenues. Les
    /// terminaux de test n'ont pas d'hôte de PTY : une archive lancée finit en `archive_hook_failed`
    /// (« unknown workspace »), une archive sautée laisse supprimer.
    async fn review_archive(local: bool) -> Fixture {
        let f = fixture("wt", "b");
        if local {
            let db = f.ctx.projects.db();
            let mut c = db.checkouts().unwrap().remove(0);
            c.hook_settings_json =
                serde_json::json!({ "scripts": { "archive": "true" } }).to_string();
            db.checkout_upsert(&c).unwrap();
        } else {
            std::fs::write(f.repo.join("orca.yaml"), "scripts:\n  archive: echo fin\n").unwrap();
            let hash = checked(&f.ctx).await.archive_hash;
            assert!(!hash.is_empty());
            let hooks = LocalHooks::from_json("");
            let archive = Setup::load_archive(&f.repo, hooks).await.unwrap();
            archive
                .approve(&f.ctx.projects.db(), "c", &hash, true)
                .unwrap();
            assert!(
                checked(&f.ctx).await.archive_trusted,
                "approuvé hors d'une PR"
            );
        }
        let db = f.ctx.projects.db();
        let mut ws = db.workspace("w").unwrap().unwrap();
        let mark = crate::projects::create::ReviewMark { fork: false };
        ws.extra_json = crate::projects::create::with_review_mark("", &mark);
        db.workspace_upsert(&ws).unwrap();
        drop(db);
        f
    }

    /// T11 tour 2 : espace d'une PR (le script tourne sur son contenu) : ni « toujours » ni une approbation
    /// passée ne valent ; l'archive est sautée, dite, l'espace supprimé.
    #[tokio::test]
    async fn review_archive_ignores_always_and_past_approval() {
        let f = review_archive(false).await;
        assert!(!checked(&f.ctx).await.archive_trusted);
        let result = deleted(&f.ctx, req(false)).await.unwrap();
        assert_eq!(result.warnings, ["archive_untrusted"]);
        assert!(!f.path.exists());
    }

    /// L'empreinte exacte approuvée par cette suppression : l'archive est lancée.
    #[tokio::test]
    async fn review_archive_runs_on_exact_approval() {
        let f = review_archive(false).await;
        let approve = v1::WorkspaceDelete {
            approved_archive_hash: checked(&f.ctx).await.archive_hash,
            ..req(false)
        };
        let e = deleted(&f.ctx, approve).await.unwrap_err();
        assert_eq!(e.code, "archive_hook_failed", "lancée : {e:?}");
    }

    /// Script local seul : sauté aussi (rien à approuver à l'empreinte exacte, comme le setup).
    #[tokio::test]
    async fn review_archive_skips_a_local_script() {
        let f = review_archive(true).await;
        let check = checked(&f.ctx).await;
        assert_eq!(check.archive_source, "local_skipped", "dit avant le clic");
        let result = deleted(&f.ctx, req(false)).await.unwrap();
        assert_eq!(result.warnings, ["archive_untrusted"]);
        assert!(!f.path.exists());
    }

    /// Terminal ouvert pendant l'archive (garde 2, avant de relire HEAD) : refusée avant toute sauvegarde
    /// de commits, rien d'écrit (N4).
    #[tokio::test]
    async fn guarded_delete_stops_after_archive() {
        let f = fixture("wt", "b");
        sh_git(&f.path, &["checkout", "-q", "--detach"]);
        sh_git(
            &f.path,
            &["commit", "-q", "--allow-empty", "-m", "orphelin"],
        );
        let (ctx, e) = guarded_with_late_terminal(&f, 2).await;
        assert_eq!(e.code, "conflict", "{e:?}");
        assert!(!e.message.contains("sauvegarde"), "{e:?}");
        assert_eq!(rev(&f.repo, "refs/heads/nyris/sauvegarde-wt").await, None);
        assert!(f.path.join(".git").exists() && row(&ctx, "w").is_some());
    }

    /// Terminal ouvert juste avant `git worktree remove` (garde 3) : refusée, le worktree et la ligne
    /// restent (N4).
    #[tokio::test]
    async fn guarded_delete_stops_before_remove() {
        let f = fixture("wt", "b");
        let (ctx, e) = guarded_with_late_terminal(&f, 3).await;
        assert_eq!(e.code, "conflict", "{e:?}");
        // L2 : le refus n'est pas une suppression de l'utilisateur en échec, rien ne reste listé.
        assert!(ctx.projects.operations.list().is_empty());
        assert!(f.path.join(".git").exists() && row(&ctx, "w").is_some());
        assert!(rev(&f.repo, "refs/heads/b").await.is_some());
    }

    /// Espace ouvert dans une fenêtre juste avant `git worktree remove` (garde 3, après une archive qui a pu
    /// durer) : refusée, le worktree et la ligne restent (m2).
    #[tokio::test]
    async fn guarded_delete_stops_when_shown() {
        let f = fixture("wt", "b");
        let show = |ctx: &OpCtx| {
            ctx.projects.active.lock().unwrap().insert(1, "w".into());
        };
        let (ctx, e) = guarded_with_late(&f, 3, show).await;
        assert_eq!(e.code, "conflict", "{e:?}");
        assert!(f.path.join(".git").exists() && row(&ctx, "w").is_some());
    }

    /// Nom généré : retiré, la création suivante ne le reprend pas ; nom saisi : jamais retiré.
    #[tokio::test]
    async fn name_retired_after_delete() {
        let f = fixture("nautilus", "b");
        deleted(&f.ctx, req(false)).await.unwrap();
        let retired = f.ctx.projects.db().retired("c").unwrap().0;
        assert_eq!(retired, ["nautilus"]);
        // Toutes les autres créatures retirées : seule `nautilus`, retirée elle aussi, restait au premier
        // palier.
        let others: Vec<String> = CREATURES[1..].iter().map(|c| c.to_lowercase()).collect();
        for name in &others {
            f.ctx.projects.db().retire("c", name).unwrap();
        }
        let asked = v1::WorkspaceCreatePreview {
            project_id: "p".into(),
            ..Default::default()
        };
        let home = f.repo.with_file_name("home");
        let settings = f.repo.with_file_name("settings.json");
        let p = crate::projects::create::plan(&f.ctx.projects, &settings, &home, &asked);
        // Palier 1 épuisé : une créature du palier 2, jamais `nautilus`.
        let dir = p.await.unwrap().dir;
        assert!(dir.ends_with("-2"), "{dir}");

        let f = fixture("mon-espace", "b");
        deleted(&f.ctx, req(false)).await.unwrap();
        assert!(f.ctx.projects.db().retired("c").unwrap().0.is_empty());
    }

    /// Checkout principal et espace dossier : jamais supprimés ici, le dossier reste.
    #[tokio::test]
    async fn main_and_folder_refused() {
        let f = fixture("wt", "b");
        for kind in ["main", "folder"] {
            space(&f.ctx, "w", &f.repo, kind);
            assert_eq!(checked(&f.ctx).await.mode, kind);
            let e = start(&f.ctx, req(true)).await.unwrap_err();
            assert_eq!(e.code, "invalid_argument");
        }
        assert!(f.repo.join(".git").exists());
        let e = start(&f.ctx, v1::WorkspaceDelete::default())
            .await
            .unwrap_err();
        assert_eq!(e.code, "unknown_workspace");
    }

    /// Une suppression déjà en cours sur l'espace : `conflict`, rien ne bouge.
    #[tokio::test]
    async fn second_delete_conflicts() {
        let f = fixture("wt", "b");
        let running = operations::start(
            &f.ctx.projects,
            v1::Operation {
                kind: "delete".into(),
                workspace_id: "w".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(start(&f.ctx, req(true)).await.unwrap_err().code, "conflict");
        assert!(f.path.exists());
        drop(running);
    }

    #[tokio::test]
    async fn branch_delete_refuses_checked_out() {
        let f = fixture("wt", "b");
        sh_git(&f.repo, &["branch", "libre"]);
        sh_git(&f.repo, &["commit", "-q", "--allow-empty", "-m", "x"]);
        sh_git(&f.repo, &["checkout", "-q", "-b", "pas-fusionnee"]);
        sh_git(&f.repo, &["commit", "-q", "--allow-empty", "-m", "y"]);
        sh_git(&f.repo, &["checkout", "-q", "main"]);
        let delete = |branch: &str| {
            let req = v1::BranchDelete {
                project_id: "p".into(),
                branch: branch.into(),
            };
            branch_delete(&f.ctx, req)
        };
        for (branch, code) in [
            ("b", "conflict"),
            ("main", "conflict"),
            ("absente", "not_found"),
            ("-x", "invalid_argument"),
        ] {
            assert_eq!(delete(branch).await.unwrap_err().code, code, "{branch}");
        }
        for branch in ["libre", "pas-fusionnee"] {
            delete(branch).await.unwrap();
            assert_eq!(rev(&f.repo, &format!("refs/heads/{branch}")).await, None);
        }
    }

    /// n2 : supprimer une branche prend le verrou du dossier git commun, celui des références partagées
    /// que l'annulation d'un worktree lié prend aussi.
    #[tokio::test]
    async fn branch_delete_waits_for_the_common_lock() {
        let f = fixture("wt", "b");
        sh_git(&f.repo, &["branch", "libre"]);
        let common = git::common_dir(&f.repo).await.unwrap();
        let held = git::write_lock(&common).await;
        let req = v1::BranchDelete {
            project_id: "p".into(),
            branch: "libre".into(),
        };
        let ctx = f.ctx.clone();
        let task = tokio::spawn(async move { branch_delete(&ctx, req).await });
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert!(!task.is_finished(), "supprimée sans le verrou commun");
        drop(held);
        task.await.unwrap().unwrap();
        assert_eq!(rev(&f.repo, "refs/heads/libre").await, None);
    }

    /// Un verrou gardé (par un git réseau abandonné) ne retient pas l'arrêt : l'attente sous la barrière
    /// d'écriture sort en `db` dès que l'arrêt commence, sans rien supprimer.
    #[tokio::test]
    async fn branch_delete_lets_shutdown_go() {
        let f = fixture("wt", "b");
        sh_git(&f.repo, &["branch", "libre"]);
        let held = git::write_lock(&f.repo).await;
        let req = v1::BranchDelete {
            project_id: "p".into(),
            branch: "libre".into(),
        };
        let ctx = f.ctx.clone();
        let task = tokio::spawn(async move { branch_delete(&ctx, req).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        f.ctx.writes.close().await;
        let done = tokio::time::timeout(Duration::from_secs(2), task).await;
        assert_eq!(
            done.expect("attente jamais lâchée")
                .unwrap()
                .unwrap_err()
                .code,
            "db"
        );
        drop(held);
        assert!(rev(&f.repo, "refs/heads/libre").await.is_some());
    }
}
