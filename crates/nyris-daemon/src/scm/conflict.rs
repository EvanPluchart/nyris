//! Conflits à trois volets (J5b, spec §5.9) : `GitConflictGet` lit les étages de l'index de l'espace et le
//! résultat sur disque ; `GitConflictResolve` enregistre (⌘S), marque résolu, garde un côté ou supprime,
//! refusé en `conflict_stale` si le fichier a changé depuis sa lecture (`read_hash`).

use nyris_protocol::v1;

use super::{catfile, diff, snapshot, stage, status};
use crate::projects::operations::OpCtx;
use crate::projects::{err, path_key};

/// Étage montré au plus (trois volets), en octets puis en lignes ; au-delà, un seul volet.
const STAGE_MAX: u64 = 2 << 20;
const STAGE_LINES: usize = 20_000;
/// Résultat lu sur disque au plus ; au-delà, `too_large`.
const RESULT_MAX: u64 = 8 << 20;
/// Mode d'un lien de sous-module.
const GITLINK: u32 = 0o160000;
/// Mode d'un lien symbolique : son conflit se résout en gardant un côté, jamais en texte.
const SYMLINK: u32 = 0o120000;

/// Une entrée non fusionnée de l'index (`ls-files -u`).
#[derive(Debug, PartialEq)]
pub(crate) struct Unmerged {
    pub stage: u8,
    pub mode: u32,
    pub sha: String,
    pub path: String,
}

/// Enregistrements `<mode> <sha> <étage>\t<chemin>` de `ls-files -u -z` ; un enregistrement illisible est
/// sauté.
pub(crate) fn parse_unmerged_z(z: &[u8]) -> Vec<Unmerged> {
    let records = z.split(|&b| b == 0).filter(|r| !r.is_empty());
    records
        .filter_map(|r| {
            let text = std::str::from_utf8(r).ok()?;
            let (meta, path) = text.split_once('\t')?;
            let mut meta = meta.split(' ');
            let mode = u32::from_str_radix(meta.next()?, 8).ok()?;
            let sha = meta.next()?.to_owned();
            let stage = meta.next()?.parse().ok().filter(|s| (1..=3).contains(s))?;
            Some(Unmerged {
                stage,
                mode,
                sha,
                path: path.to_owned(),
            })
        })
        .collect()
}

/// Sorte d'un conflit d'après ses étages (1 base, 2 actuel, 3 entrant), comme `git status`.
pub(crate) fn kind(stages: &[u8]) -> &'static str {
    let has = |s| stages.contains(&s);
    match (has(1), has(2), has(3)) {
        (true, true, true) => "UU",
        (false, true, true) => "AA",
        (true, true, false) => "UD",
        (true, false, true) => "DU",
        (false, true, false) => "AU",
        (false, false, true) => "UA",
        _ => "DD",
    }
}

fn stale_stage() -> v1::Error {
    err("conflict_stale", "stage gone, reload")
}

/// Texte UTF-8 valide, marque UTF-8 permise.
fn is_utf8(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).is_ok()
}

/// Libellés « Actuel » et « Entrant » de l'opération en cours de `ws` ; sans opération (conflit d'un stash
/// restauré), les rôles seuls.
fn labels(ws: &std::path::Path) -> (String, String) {
    let op = status::git_dir(ws).and_then(|d| status::operation(&d, &status::head_branch(&d)));
    match op {
        Some(op) => (op.current_label, op.incoming_label),
        None => ("Actuel".into(), "Entrant".into()),
    }
}

/// `GitConflictGet` : étages lus dans l'index de l'espace (`ls-files -u`, lecture neutralisée sous
/// `status_lock`), puis par le `cat-file` partagé ; résultat lu sur disque.
pub(crate) async fn get(ctx: &OpCtx, ws: &str, path: &str) -> Result<v1::Conflict, v1::Error> {
    stage::paths_ok(&[path.to_owned()])?;
    let (r, held) = super::reader(ctx, ws).await?;
    let literal = stage::literal(path);
    let out = diff::read(&r, &["ls-files", "-u", "-z", "--", &literal], None).await?;
    // Un dossier `path` prendrait aussi les fichiers sous lui.
    let mut entries: Vec<Unmerged> = parse_unmerged_z(&out)
        .into_iter()
        .filter(|u| u.path == path)
        .collect();
    entries.sort_by_key(|u| u.stage);
    if entries.is_empty() {
        return Err(err("invalid_argument", "not in conflict"));
    }
    if entries.iter().any(|u| u.mode == GITLINK) {
        let message = format!("{path} is a submodule conflict: resolve it in a terminal");
        return Err(err("invalid_argument", message));
    }
    // Tailles d'abord : `read_blob` refuse au-delà de son plafond, il ne tronque pas.
    let shas: Vec<&str> = entries.iter().map(|u| u.sha.as_str()).collect();
    let sizes = diff::blob_sizes(&r, &shas).await?;
    let mut single_pane = false;
    for u in &entries {
        match sizes.get(&u.sha) {
            Some(Some(size)) => single_pane |= *size > STAGE_MAX,
            _ => return Err(stale_stage()),
        }
    }
    let mut parts: [Option<Vec<u8>>; 3] = Default::default();
    if !single_pane {
        for u in &entries {
            let data = catfile::read_blob(&r.path, &u.sha, STAGE_MAX as usize)
                .await
                .map_err(|e| match e.code.as_str() {
                    "undo_stale" => stale_stage(),
                    _ => e,
                })?;
            parts[usize::from(u.stage - 1)] = Some(data);
        }
    }
    drop(held);
    // Empreinte avant la lecture : un fichier écrit entre les deux rend la résolution `conflict_stale`, jamais
    // une empreinte d'un contenu que l'app n'a pas vu.
    let (root, rel) = (r.path.clone(), path.to_owned());
    let (read_hash, result, (current_label, incoming_label), on_disk_link) =
        tokio::task::spawn_blocking(move || {
            let hash = snapshot::fingerprint(&root, &rel)
                .filter(|h| h != "dir")
                .ok_or_else(|| err("io", format!("{rel}: not a regular file")))?;
            let result = match hash.is_empty() {
                true => None,
                false => Some(super::blob::read_worktree(&root, &rel, RESULT_MAX)?),
            };
            Ok::<_, v1::Error>((hash, result, labels(&root), is_link(&root, &rel)))
        })
        .await
        .map_err(|e| err("io", format!("conflict read: {e}")))??;
    if let Some(b) = result.as_ref().filter(|b| b.too_large) {
        return Err(err("too_large", format!("{path}: {} bytes", b.size)));
    }
    let result = result.map(|b| b.data);
    let present = || parts.iter().flatten().chain(&result);
    // Un lien (un étage, ou le fichier sur disque) : son texte est une cible, jamais un contenu à éditer.
    let link = on_disk_link || entries.iter().any(|u| u.mode == SYMLINK);
    single_pane |= link;
    let binary = link || present().any(|p| diff::looks_binary(p));
    let utf8 = present().all(|p| is_utf8(p));
    let lines = parts.iter().flatten().map(|p| bytecount(p));
    single_pane |= !utf8 || lines.max().unwrap_or(0) > STAGE_LINES;
    let has = |s: u8| entries.iter().any(|u| u.stage == s);
    let stages: Vec<u8> = entries.iter().map(|u| u.stage).collect();
    let [base, current, incoming] = match single_pane {
        true => Default::default(),
        false => parts.map(Option::unwrap_or_default),
    };
    Ok(v1::Conflict {
        path: path.to_owned(),
        kind: kind(&stages).into(),
        binary,
        single_pane,
        base,
        current,
        incoming,
        has_base: has(1),
        has_current: has(2),
        has_incoming: has(3),
        has_result: result.is_some(),
        result: result.unwrap_or_default(),
        read_hash,
        current_label,
        incoming_label,
        utf8,
    })
}

/// `rel` est un lien symbolique sur disque (jamais suivi).
fn is_link(root: &std::path::Path, rel: &str) -> bool {
    std::fs::symlink_metadata(root.join(rel)).is_ok_and(|m| m.file_type().is_symlink())
}

fn bytecount(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&b| b == b'\n').count()
}

/// Empreinte actuelle de `rel` (`snapshot::fingerprint`, bloquant).
async fn fingerprint(root: &std::path::Path, rel: &str) -> Result<Option<String>, v1::Error> {
    let (root, rel) = (root.to_path_buf(), rel.to_owned());
    tokio::task::spawn_blocking(move || snapshot::fingerprint(&root, &rel))
        .await
        .map_err(|e| err("io", format!("fingerprint: {e}")))
}

/// `GitConflictResolve`, sous la barrière d'écriture. `write_lock` de l'espace pris une fois, de la
/// vérification de l'empreinte jusqu'au dernier git ; son attente cède à l'arrêt (`db`). Puis, dans l'ordre :
/// garder un côté, supprimer, écrire `content` (⌘S : aucun git, aucun geste) puis l'indexer si
/// `mark_resolved`, ou indexer le fichier tel qu'il est (« Garder le fichier »). `gesture_guard` (sous le
/// verrou) précède tout git.
pub(crate) async fn resolve(
    ctx: &OpCtx,
    req: v1::GitConflictResolve,
) -> Result<v1::Conflict, v1::Error> {
    let path = req.path.clone();
    let paths = [path.clone()];
    stage::paths_ok(&paths)?;
    let take = req.take();
    let ws_id = req.workspace_id.as_str();
    let (root, _) = super::workspace_location(ctx, ws_id)?;
    let held = super::wait_write_lock(ctx, &root, None).await?;
    if fingerprint(&root, &path).await?.as_deref() != Some(req.read_hash.as_str()) {
        return Err(err(
            "conflict_stale",
            "file changed on disk since it was read",
        ));
    }
    let guard = || async {
        let g = super::gesture_guard(ctx, ws_id).await?;
        if path_key(&g.path) != path_key(&root) {
            return Err(err("conflict", format!("workspace {ws_id} moved")));
        }
        Ok(g)
    };
    if take != v1::ConflictSide::None {
        let g = guard().await?;
        stage::take_locked(ctx, &g, ws_id, &paths, Some(take), &held).await?;
    } else if req.delete {
        let g = guard().await?;
        stage::take_locked(ctx, &g, ws_id, &paths, None, &held).await?;
    } else if let Some(content) = req.content {
        // Écrire remplacerait le lien par un fichier.
        if is_link(&root, &path) {
            let message = format!("{path} is a symbolic link: keep a side");
            return Err(err("invalid_argument", message));
        }
        if req.mark_resolved && !req.allow_markers && stage::has_markers(&content) {
            let message = format!("conflict markers left in {path}");
            return Err(err("conflicts", message));
        }
        // Le fichier écrit peut être une inclusion suivie ou un programme de l'arbre : barrière d'inclusion
        // avant l'écriture (modèle du tirer). Le relevé neuf d'après l'écriture, avant `add`, ne voit rien
        // de ce contenu (la barrière l'a déjà refusé) : il défend contre une configuration changée dehors
        // (terminal, agent) pendant l'écriture.
        let first = match req.mark_resolved {
            true => {
                let g = guard().await?;
                super::refs::tree_gate(ctx, &g, &super::remote::tree_moving(&g)).await?;
                Some(g)
            }
            false => None,
        };
        let (at, rel) = (root.clone(), path.clone());
        tokio::task::spawn_blocking(move || snapshot::write_file(&at, &rel, &content))
            .await
            .map_err(|e| err("io", format!("conflict write: {e}")))?
            .map_err(|e| err("io", format!("{path}: {e}")))?;
        if let Some(first) = first {
            let after = async {
                let g = guard().await?;
                if g.classified.hash() != first.classified.hash() {
                    return Err(err(
                        "git_trust_required",
                        "this repository's configuration changed: approve it again",
                    ));
                }
                super::refs::tree_gate(ctx, &g, &super::remote::tree_moving(&g)).await?;
                stage::add_locked(&g, &paths, false).await
            };
            // Écrit mais pas indexé : l'empreinte de l'app est périmée, le message le dit.
            after.await.map_err(|mut e| {
                e.message.push_str("; the file was written: reload it");
                e
            })?;
        }
    } else if req.mark_resolved {
        let g = guard().await?;
        stage::add_locked(&g, &paths, !req.allow_markers).await?;
    } else {
        return Err(err("invalid_argument", "nothing to resolve"));
    }
    let read_hash = fingerprint(&root, &path).await?.unwrap_or_default();
    drop(held);
    ctx.projects.scm.gesture_done(ws_id);
    Ok(v1::Conflict {
        path,
        has_result: !read_hash.is_empty(),
        read_hash,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unmerged_kinds() {
        let cases: [(&[u8], &str); 7] = [
            (&[1, 2, 3], "UU"),
            (&[2, 3], "AA"),
            (&[1, 2], "UD"),
            (&[1, 3], "DU"),
            (&[2], "AU"),
            (&[3], "UA"),
            (&[1], "DD"),
        ];
        for (stages, want) in cases {
            assert_eq!(kind(stages), want, "{stages:?}");
        }
    }

    #[test]
    fn parse_unmerged_z_cases() {
        let sha = "a".repeat(40);
        let z = format!(
            "100644 {sha} 1\tsrc/a b.rs\0100755 {sha} 3\tx\ty\0160000 {sha} 2\tsub\0bad\0100644 {sha} 0\tz\0"
        );
        let got = parse_unmerged_z(z.as_bytes());
        let row = |stage, mode, path: &str| Unmerged {
            stage,
            mode,
            sha: sha.clone(),
            path: path.into(),
        };
        assert_eq!(
            got,
            [
                row(1, 0o100644, "src/a b.rs"),
                row(3, 0o100755, "x\ty"),
                row(2, 0o160000, "sub"),
            ]
        );
        assert!(parse_unmerged_z(b"").is_empty());
    }
}
