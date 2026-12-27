//! Indexer, désindexer, marquer résolu, garder un côté d'un conflit, abandonner (spec §5.6). Chaque geste
//! passe par `gesture_guard`, puis le `write_lock` de l'espace ; chemins relatifs à l'espace, littéraux
//! (`:(literal)`), toujours après `--`. Chemins par `--pathspec-from-file` d'après Orca (MIT, commit `aa011193`,
//! `src/main/git/source-control/mutations/staging.ts:130,189`), code écrit pour Nyris.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;

use nyris_protocol::v1;
use tokio::sync::OwnedMutexGuard;

use super::admission::Queue;
use super::config::Neutral;
use super::exec::{GitCmd, Kind};
use super::hunk::{HunkMode, apply_hunk_locked};
use super::journal::{self, OP_DISCARD};
use super::{Gesture, snapshot};
use crate::projects::err;
use crate::projects::git::GIT_TIMEOUT;
use crate::projects::operations::OpCtx;

/// Au-delà, les chemins passent par l'entrée de git (`--pathspec-from-file`, Orca).
const ARGV_PATHS: usize = 50;
/// Chemins par lecture (`ls-files`, `diff` n'ont pas `--pathspec-from-file`).
const READ_CHUNK: usize = 200;
/// Non suivis au-delà desquels un abandon est définitif, sans instantané (spec §5.6).
const UNTRACKED_MAX: u64 = 100_000_000;
/// Début d'un fichier où un NUL dit « binaire ».
const BINARY_PROBE: usize = 8192;

/// Une ligne de marqueur de conflit : commence par `<<<<<<< ` ou `>>>>>>> `, ou vaut exactement `=======`
/// (`\r` final retiré). Un fichier binaire (NUL dans les `BINARY_PROBE` premiers octets) n'en a jamais.
pub(crate) fn has_markers(text: &[u8]) -> bool {
    if text[..text.len().min(BINARY_PROBE)].contains(&0) {
        return false;
    }
    text.split(|&b| b == b'\n').any(|line| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        line.starts_with(b"<<<<<<< ") || line.starts_with(b">>>>>>> ") || line == b"======="
    })
}

/// Un bloc (`hunk`) vient d'un seul fichier.
fn hunk_path(hunk: bool, paths: &[String]) -> Result<(), v1::Error> {
    match hunk && paths.len() != 1 {
        true => Err(err(
            "invalid_argument",
            "a hunk belongs to exactly one path",
        )),
        false => Ok(()),
    }
}

/// Chemins d'un geste : au moins un, relatifs à l'espace sans `..` ni `.git` (`snapshot::checked`), jamais
/// une option.
pub(crate) fn paths_ok(paths: &[String]) -> Result<(), v1::Error> {
    if paths.is_empty() {
        return Err(err("invalid_argument", "no paths"));
    }
    for p in paths {
        if p.starts_with('-') {
            return Err(err("invalid_argument", format!("invalid path {p:?}")));
        }
        snapshot::checked(p)?;
    }
    Ok(())
}

pub(crate) fn literal(path: &str) -> String {
    format!(":(literal){path}")
}

/// `git <args> -- <chemins littéraux>` qui écrit, neutralisé, sans les chemins `excluded`
/// (`:(exclude,literal)`) ; au-delà de `ARGV_PATHS`, par l'entrée de git (`--pathspec-from-file=-
/// --pathspec-file-nul`). `paths` jamais vide : des exclusions seules prendraient tout l'arbre.
pub(crate) async fn write_paths(
    ws: &Path,
    args: &[&str],
    paths: &[String],
    excluded: &[String],
    neutral: &Neutral,
) -> Result<(), v1::Error> {
    let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Write, args);
    let specs = paths.iter().map(|p| literal(p));
    let specs: Vec<String> = specs
        .chain(excluded.iter().map(|p| format!(":(exclude,literal){p}")))
        .collect();
    if specs.len() > ARGV_PATHS {
        cmd.args.push("--pathspec-from-file=-".into());
        cmd.args.push("--pathspec-file-nul".into());
        let mut input = Vec::new();
        for p in specs {
            input.extend_from_slice(p.as_bytes());
            input.push(0);
        }
        cmd.stdin = Some(input);
    } else {
        cmd.operands = specs.into_iter().map(Into::into).collect();
    }
    neutral.apply(&mut cmd);
    cmd.run(None, |_| {}).await.map(drop)
}

/// Sortie de `git <args> -z -- <chemins littéraux>`, par paquets de `READ_CHUNK`, enregistrements NUL.
pub(crate) async fn read_paths(
    ws: &Path,
    args: &[&str],
    paths: &[String],
    neutral: &Neutral,
) -> Result<Vec<String>, v1::Error> {
    let mut records = Vec::new();
    for chunk in paths.chunks(READ_CHUNK) {
        let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Read(GIT_TIMEOUT), args);
        cmd.operands = chunk.iter().map(|p| literal(p).into()).collect();
        neutral.apply(&mut cmd);
        let out = cmd.run(None, |_| {}).await?.stdout;
        let text = String::from_utf8_lossy(&out);
        records.extend(
            text.split('\0')
                .filter(|r| !r.is_empty())
                .map(str::to_owned),
        );
    }
    Ok(records)
}

/// Fichiers en conflit sous `paths`, et les étapes d'index (1 base, 2 actuel, 3 entrant) de chacun.
/// Liens de sous-module (mode 160000, toute étape) de l'index sous `paths`.
async fn gitlinks(
    ws: &Path,
    paths: &[String],
    neutral: &Neutral,
) -> Result<BTreeSet<String>, v1::Error> {
    let records = read_paths(ws, &["ls-files", "-s", "-z"], paths, neutral).await?;
    let links = records.iter().filter(|r| r.starts_with("160000 "));
    let links = links.filter_map(|r| r.split_once('\t').map(|(_, p)| p.to_owned()));
    Ok(links.collect())
}

pub(crate) async fn unmerged(
    ws: &Path,
    paths: &[String],
    neutral: &Neutral,
) -> Result<BTreeMap<String, BTreeSet<u8>>, v1::Error> {
    let mut found: BTreeMap<String, BTreeSet<u8>> = BTreeMap::new();
    for record in read_paths(ws, &["ls-files", "-u", "-z"], paths, neutral).await? {
        // `<mode> <sha> <étape>\t<chemin>`.
        let Some((meta, path)) = record.split_once('\t') else {
            continue;
        };
        if let Some(stage) = meta.rsplit(' ').next().and_then(|s| s.parse().ok()) {
            found.entry(path.to_owned()).or_default().insert(stage);
        }
    }
    Ok(found)
}

/// Le fichier en conflit `rel` porte encore un marqueur (lu sans suivre de lien, `FILE_MAX` octets au
/// plus ; absent ou lien : non).
fn markers_left(ws: &Path, rel: &str) -> Result<bool, v1::Error> {
    let path = snapshot::checked(rel)?;
    if !snapshot::inside(ws, &path) {
        return Err(err(
            "invalid_argument",
            format!("{rel} is outside the worktree"),
        ));
    }
    let full = ws.join(&path);
    match std::fs::symlink_metadata(&full) {
        Ok(m) if m.is_file() => {}
        _ => return Ok(false),
    }
    let file = snapshot::open_regular(&full).map_err(|e| err("io", format!("{rel}: {e}")))?;
    let mut text = Vec::new();
    file.take(snapshot::FILE_MAX)
        .read_to_end(&mut text)
        .map_err(|e| err("io", format!("{rel}: {e}")))?;
    Ok(has_markers(&text))
}

/// `GitStage` : `add`, `unstage` (`reset -q`, ou `rm --cached` sans commit), marquer résolu (refusé tant
/// qu'un marqueur reste, `conflicts`) ou garder un côté d'un conflit (`take`).
pub(crate) async fn stage(ctx: &OpCtx, req: v1::GitStage) -> Result<(), v1::Error> {
    let take = req.take();
    if (req.unstage || req.hunk.is_some()) && take != v1::ConflictSide::None {
        return Err(err(
            "invalid_argument",
            "unstage or a hunk cannot take a side",
        ));
    }
    hunk_path(req.hunk.is_some(), &req.paths)?;
    paths_ok(&req.paths)?;
    let ws_id = req.workspace_id.as_str();
    let first = super::gesture_guard(ctx, ws_id).await?;
    let (g, lock) = super::lock_gesture(ctx, ws_id, &first, None).await?;
    if let Some(h) = &req.hunk {
        let mode = match req.unstage {
            true => HunkMode::Unstage,
            false => HunkMode::Stage,
        };
        apply_hunk_locked(ctx, &g, ws_id, &req.paths[0], h, mode).await?;
        ctx.projects.scm.gesture_done(ws_id);
        return Ok(());
    }
    let (ws, n, paths) = (g.path.as_path(), g.writes(), &req.paths);
    if req.unstage {
        let args = ["rev-parse", "--verify", "-q", "HEAD"];
        let mut head = GitCmd::new(ws, Queue::Interactive, Kind::Read(GIT_TIMEOUT), &args);
        n.apply(&mut head);
        match head.run(None, |_| {}).await {
            Ok(_) => write_paths(ws, &["reset", "-q"], paths, &[], &n).await?,
            // Sans commit : rien à quoi revenir, l'entrée est retirée de l'index.
            Err(_) => {
                let entries = read_paths(ws, &["ls-files", "-z"], paths, &n).await?;
                let mut cmd = GitCmd::new(
                    ws,
                    Queue::Interactive,
                    Kind::Write,
                    &["update-index", "--force-remove", "-z", "--stdin"],
                );
                cmd.stdin = Some(
                    entries
                        .iter()
                        .flat_map(|e| [e.as_bytes(), b"\0"])
                        .flatten()
                        .copied()
                        .collect(),
                );
                n.apply(&mut cmd);
                cmd.run(None, |_| {}).await?;
            }
        }
    } else {
        match take {
            v1::ConflictSide::None => add_locked(&g, paths, true).await?,
            side => take_locked(ctx, &g, ws_id, paths, Some(side), &lock).await?,
        }
    }
    ctx.projects.scm.gesture_done(ws_id);
    Ok(())
}

/// Indexe `paths` pour le geste `g`, `write_lock` tenu par l'appelant : marquer résolu, refusé tant qu'un
/// fichier en conflit porte un marqueur (`check_markers`, `conflicts`). Non approuvé, un sous-module n'est
/// jamais indexé (`add` lirait son dépôt).
pub(crate) async fn add_locked(
    g: &Gesture,
    paths: &[String],
    check_markers: bool,
) -> Result<(), v1::Error> {
    let (ws, n) = (g.path.as_path(), g.writes());
    let links = gitlinks(ws, paths, &n).await?;
    if check_markers {
        let conflicts = unmerged(ws, paths, &n).await?;
        let (root, files): (_, Vec<String>) = (ws.to_path_buf(), conflicts.into_keys().collect());
        let left = tokio::task::spawn_blocking(move || {
            for f in &files {
                if markers_left(&root, f)? {
                    return Ok(Some(f.clone()));
                }
            }
            Ok::<_, v1::Error>(None)
        })
        .await
        .map_err(|e| err("io", format!("marker probe: {e}")))??;
        if let Some(f) = left {
            return Err(err("conflicts", format!("conflict markers left in {f}")));
        }
    }
    let mut excluded = Vec::new();
    if !g.approved {
        if let Some(p) = paths.iter().find(|p| links.contains(*p)) {
            let message = format!("staging submodule {p} needs an approved repository");
            return Err(err("git_trust_required", message));
        }
        excluded = links.into_iter().collect();
    }
    write_paths(ws, &["add"], paths, &excluded, &n).await
}

/// Résout les conflits sous `paths` pour le geste `g`, `write_lock` tenu par l'appelant (`_held`, jamais
/// repris ici) : garder un côté (`side`), ou supprimer le fichier (`None`). Écrit l'arbre : modèle du tirer
/// (`tree_moving`, `tree_gate`, `reclassify`), instantané et ligne `discard` au journal, annulable.
pub(crate) async fn take_locked(
    ctx: &OpCtx,
    g: &Gesture,
    ws_id: &str,
    paths: &[String],
    side: Option<v1::ConflictSide>,
    _held: &OwnedMutexGuard<()>,
) -> Result<(), v1::Error> {
    let ws = g.path.as_path();
    let n = g.writes();
    let links = gitlinks(ws, paths, &n).await?;
    let conflicts = unmerged(ws, paths, &n).await?;
    if conflicts.is_empty() {
        return Err(err("invalid_argument", "no conflict to resolve"));
    }
    if let Some(p) = conflicts.keys().find(|p| links.contains(*p)) {
        let message = format!("{p} is a submodule conflict: resolve it in a terminal");
        return Err(err("invalid_argument", message));
    }
    // Actuel = `--ours` (étape 2), entrant = `--theirs` (étape 3), en fusion comme en rebase ; supprimer :
    // aucun côté gardé.
    let (flag, wanted) = match side {
        Some(v1::ConflictSide::Current) => ("--ours", 2),
        Some(_) => ("--theirs", 3),
        None => ("", 0),
    };
    let (present, absent): (Vec<_>, Vec<_>) = conflicts
        .into_iter()
        .partition(|(_, s)| s.contains(&wanted));
    let present: Vec<String> = present.into_iter().map(|(p, _)| p).collect();
    let absent: Vec<String> = absent.into_iter().map(|(p, _)| p).collect();
    // Écrit l'arbre avec les filtres : modèle du tirer (`remote::tree_moving`, `refs::tree_gate`).
    let n = super::remote::tree_moving(g);
    super::refs::tree_gate(ctx, g, &n).await?;
    // Instantané d'abord : une résolution faite à la main dans l'éditeur revient par l'annulation.
    let all: Vec<String> = present.iter().chain(&absent).cloned().collect();
    let snap = snapshot::take(ws, &all, &n).await?;
    let label = match (side, all.len()) {
        (None, 1) => format!("Suppression de {}", all[0]),
        (None, count) => format!("Suppression de {count} fichiers"),
        (Some(_), 1) => "Côté gardé dans 1 fichier".to_owned(),
        (Some(_), count) => format!("Côté gardé dans {count} fichiers"),
    };
    let pending = journal::begin(ws, ws_id, OP_DISCARD, label, &[], &n).await?;
    let pending = pending.with_snapshot(snap);
    let wrote = async {
        if !present.is_empty() {
            write_paths(ws, &["checkout", flag], &present, &[], &n).await?;
            write_paths(ws, &["add"], &present, &[], &n).await?;
        }
        // Le côté gardé n'a pas le fichier : il est retiré.
        if !absent.is_empty() {
            write_paths(ws, &["rm", "-q"], &absent, &[], &n).await?;
        }
        Ok::<_, v1::Error>(())
    }
    .await;
    super::remote::reclassify(ctx, g).await;
    let finished = pending.finish(ctx).await;
    wrote?;
    finished
}

/// Taille des non suivis `files` (liens non suivis), comptée jusqu'à dépasser `UNTRACKED_MAX`.
fn untracked_size(ws: &Path, files: &[String]) -> u64 {
    let mut total = 0;
    for f in files {
        total += std::fs::symlink_metadata(ws.join(f)).map_or(0, |m| m.len());
        if total > UNTRACKED_MAX {
            break;
        }
    }
    total
}

/// Supprime les non suivis `files` (fichiers et liens, jamais suivis), puis les dossiers que cela vide.
/// Un chemin hors de l'arbre ou derrière un lien est refusé avant toute suppression.
fn remove_untracked(ws: &Path, files: &[String]) -> Result<(), v1::Error> {
    let mut checked = Vec::with_capacity(files.len());
    for f in files {
        let rel = snapshot::checked(f)?;
        if !snapshot::inside(ws, &rel) {
            return Err(err(
                "invalid_argument",
                format!("{f} is outside the worktree"),
            ));
        }
        checked.push(rel);
    }
    for rel in &checked {
        let full = ws.join(rel);
        match std::fs::symlink_metadata(&full) {
            Ok(m) if !m.is_dir() => std::fs::remove_file(&full)
                .map_err(|e| err("io", format!("{}: {e}", rel.display())))?,
            _ => continue,
        }
        let mut dir = rel.parent();
        while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
            if std::fs::remove_dir(ws.join(d)).is_err() {
                break;
            }
            dir = d.parent();
        }
    }
    Ok(())
}

/// `GitDiscard` : fichiers suivis remis à l'index (`restore --worktree`), non suivis supprimés. Instantané
/// d'abord (`snapshot::take`), puis l'écriture, `seal` et une ligne `discard` au journal : annulable. Plus
/// de `UNTRACKED_MAX` octets de non suivis : `too_large`, sauf `allow_permanent` (suppression définitive,
/// rien au journal ; de même si l'instantané est trop gros). Rien à abandonner : `nothing_to_discard`.
pub(crate) async fn discard(ctx: &OpCtx, req: v1::GitDiscard) -> Result<(), v1::Error> {
    hunk_path(req.hunk.is_some(), &req.paths)?;
    paths_ok(&req.paths)?;
    let ws_id = req.workspace_id.as_str();
    let first = super::gesture_guard(ctx, ws_id).await?;
    let (g, _lock) = super::lock_gesture(ctx, ws_id, &first, None).await?;
    if let Some(h) = &req.hunk {
        let wrote = apply_hunk_locked(ctx, &g, ws_id, &req.paths[0], h, HunkMode::Discard).await;
        ctx.projects.scm.gesture_done(ws_id);
        return wrote;
    }
    let (ws, n, paths) = (g.path.as_path(), g.writes(), &req.paths);
    // Sous-modules jamais abandonnés (approuvé ou non) : leur contenu n'irait pas dans l'instantané.
    let diff = [
        "diff",
        "--name-only",
        "-z",
        "--no-ext-diff",
        "--ignore-submodules=all",
    ];
    let changed = read_paths(ws, &diff, paths, &n).await?;
    let others = ["ls-files", "-z", "--others", "--exclude-standard"];
    let untracked = read_paths(ws, &others, paths, &n).await?;
    // Un dépôt embarqué est listé comme dossier : son `.git` ne serait ni gardé ni annulable.
    if let Some(nested) = untracked.iter().find(|p| p.ends_with('/')) {
        let message = format!("{nested} is a nested repository: delete it by hand");
        return Err(err("invalid_argument", message));
    }
    // Rien à abandonner : un refus, pour qu'un `Ok` veuille toujours dire une ligne au journal (sauf
    // `allow_permanent`) et que le toast « Annuler » ne vise jamais l'opération d'avant.
    if changed.is_empty() && untracked.is_empty() {
        return Err(err(
            "nothing_to_discard",
            "nothing to discard in these paths",
        ));
    }
    // `restore` écrit l'arbre avec les filtres : modèle du tirer (`remote::tree_moving`, `refs::tree_gate`).
    let n = super::remote::tree_moving(&g);
    super::refs::tree_gate(ctx, &g, &n).await?;
    let (root, list) = (ws.to_path_buf(), untracked.clone());
    let size = tokio::task::spawn_blocking(move || untracked_size(&root, &list))
        .await
        .map_err(|e| err("io", format!("untracked size: {e}")))?;
    if size > UNTRACKED_MAX && !req.allow_permanent {
        let message = format!("{size} bytes of untracked files");
        return Err(err("too_large", message));
    }
    let all: Vec<String> = changed.iter().chain(&untracked).cloned().collect();
    let snap = match size > UNTRACKED_MAX {
        true => None,
        false => match snapshot::take(ws, &all, &n).await {
            Ok(s) => Some(s),
            Err(e) if e.code == "snapshot_too_large" && req.allow_permanent => None,
            Err(e) => return Err(e),
        },
    };
    let pending = match snap {
        Some(s) => {
            let label = journal::label(OP_DISCARD, &all.len().to_string());
            let p = journal::begin(ws, ws_id, OP_DISCARD, label, &[], &n).await?;
            Some(p.with_snapshot(s))
        }
        None => None,
    };
    // Écriture ratée en route : journalisée quand même (`seal` relève l'état réel), l'annulation remet ce
    // qui a été abandonné.
    let wrote = async {
        if !changed.is_empty() {
            write_paths(ws, &["restore", "--worktree"], &changed, &[], &n).await?;
        }
        let root = ws.to_path_buf();
        tokio::task::spawn_blocking(move || remove_untracked(&root, &untracked))
            .await
            .map_err(|e| err("io", format!("discard: {e}")))?
    }
    .await;
    super::remote::reclassify(ctx, &g).await;
    let finished = match pending {
        Some(p) => p.finish(ctx).await,
        None => Ok(()),
    };
    ctx.projects.scm.gesture_done(ws_id);
    wrote?;
    finished
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_detected() {
        assert!(has_markers(b"a\n<<<<<<< HEAD\nb\n"));
        assert!(has_markers(b">>>>>>> theirs\n"));
        assert!(!has_markers(b"titre\n========\n"));
        assert!(has_markers(b"a\r\n=======\r\nb\r\n"));
        assert!(!has_markers(b"\0<<<<<<< HEAD\n"));
        assert!(!has_markers(b"<<<<<<<HEAD\n"));
    }
}
