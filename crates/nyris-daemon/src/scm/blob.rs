//! `GitBlobGet` (J5b) : un côté d'un diff, du worktree, d'une étape d'index (`:0`–`:3`) ou d'une révision.
//! 10 Mio au plus (Orca `MAX_GIT_SHOW_BYTES`, MIT, commit `aa011193`,
//! `src/main/git/source-control/git-show-max-bytes.ts`).

use std::io::Read;
use std::path::{Path, PathBuf};

use nyris_protocol::v1;

use super::{catfile, diff, snapshot, stage};
use crate::projects::err;
use crate::projects::operations::OpCtx;

/// Blob lu au plus.
pub(crate) const BLOB_MAX: u64 = 10 << 20;

/// Fichier `rel` de l'espace `root` : chemin relatif sans `..`, racine ni `.git` (`snapshot::checked`), dont
/// aucun dossier parent n'est un lien (`snapshot::inside`). Le dernier composant n'est jamais suivi.
pub(crate) fn worktree_file(root: &Path, rel: &str) -> Result<PathBuf, v1::Error> {
    let path = snapshot::checked(rel)?;
    if !snapshot::inside(root, &path) {
        return Err(err(
            "invalid_argument",
            format!("{rel} is outside the worktree"),
        ));
    }
    Ok(root.join(path))
}

/// Fichier `rel` du worktree, `max` octets au plus (au-delà : `too_large`, rien lu). Un lien rend sa cible
/// en texte, comme git ; sinon fichier ordinaire exigé.
pub(crate) fn read_worktree(root: &Path, rel: &str, max: u64) -> Result<v1::Blob, v1::Error> {
    let path = worktree_file(root, rel)?;
    let io = |e: std::io::Error| err("io", format!("{rel}: {e}"));
    let meta = std::fs::symlink_metadata(&path).map_err(io)?;
    let data = if meta.is_symlink() {
        snapshot::link_target(&path).map_err(io)?
    } else {
        if meta.len() > max {
            return Ok(too_large(meta.len(), String::new()));
        }
        let mut data = Vec::new();
        let file = snapshot::open_regular(&path).map_err(io)?;
        file.take(max + 1).read_to_end(&mut data).map_err(io)?;
        if data.len() as u64 > max {
            return Ok(too_large(data.len() as u64, String::new()));
        }
        data
    };
    Ok(blob(data, String::new()))
}

/// `n` premiers octets du fichier ordinaire `rel` du worktree.
pub(crate) fn worktree_prefix(root: &Path, rel: &str, n: u64) -> Option<Vec<u8>> {
    let file = snapshot::open_regular(&worktree_file(root, rel).ok()?).ok()?;
    let mut data = Vec::new();
    file.take(n).read_to_end(&mut data).ok()?;
    Some(data)
}

fn too_large(size: u64, sha: String) -> v1::Blob {
    v1::Blob {
        size,
        too_large: true,
        sha,
        ..Default::default()
    }
}

fn blob(data: Vec<u8>, sha: String) -> v1::Blob {
    v1::Blob {
        size: data.len() as u64,
        binary: diff::looks_binary(&data),
        data,
        sha,
        too_large: false,
    }
}

/// `path` est un lien de sous-module (mode 160000) à l'étape ou à la révision `spec`.
async fn gitlink(r: &super::Reader, spec: &str, path: &str) -> bool {
    let literal = stage::literal(path);
    let args: Vec<&str> = match spec.strip_prefix(':') {
        Some(_) => vec!["ls-files", "-s", "-z", "--", &literal],
        None => vec!["ls-tree", "-z", "--end-of-options", spec, "--", &literal],
    };
    diff::read(r, &args, None)
        .await
        .is_ok_and(|out| out.starts_with(b"160000 "))
}

/// `GitBlobGet`.
pub(crate) async fn get(ctx: &OpCtx, req: v1::GitBlobGet) -> Result<v1::Blob, v1::Error> {
    let max = match req.max_bytes {
        0 => BLOB_MAX,
        n => n.min(BLOB_MAX),
    };
    let spec = req.rev_or_stage.as_str();
    if !matches!(spec, "" | ":0" | ":1" | ":2" | ":3") {
        diff::rev_ok(spec)?;
    }
    snapshot::checked(&req.path)?;
    let (r, held) = super::reader(ctx, &req.workspace_id).await?;
    if spec.is_empty() {
        drop(held);
        return read_worktree(&r.path, &req.path, max);
    }
    let object = format!("{spec}:{}", req.path);
    let args = [
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        &object,
    ];
    let sha = match diff::read(&r, &args, None).await {
        Ok(out) => String::from_utf8_lossy(&out).trim().to_owned(),
        Err(e) if e.code == "git_failed" => {
            let message = format!("no {} in {spec}", req.path);
            return Err(err("git_failed", message));
        }
        Err(e) => Err(e)?,
    };
    let sizes = diff::blob_sizes(&r, &[&sha]).await?;
    let gone = || err("stale_diff", "blob gone since the diff was listed");
    let size = match sizes.get(&sha) {
        Some(Some(size)) => *size,
        // Un lien de sous-module désigne un commit d'un autre dépôt : absent d'ici, jamais élagué.
        Some(None) if !gitlink(&r, spec, &req.path).await => return Err(gone()),
        _ => return Err(err("invalid_argument", format!("{object} is not a file"))),
    };
    if size > max {
        return Ok(too_large(size, sha));
    }
    // Élagué entre la liste et la lecture : jamais le texte d'annulation de J5a.
    let data = catfile::read_blob(&r.path, &sha, max as usize)
        .await
        .map_err(|e| if e.code == "undo_stale" { gone() } else { e })?;
    drop(held);
    Ok(blob(data, sha))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktree_path_confined() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let ws = root.join("ws");
        std::fs::create_dir_all(ws.join("src")).unwrap();
        std::fs::write(ws.join("src/a.rs"), "fn a() {}\n").unwrap();
        for bad in ["../x", "/etc/passwd", "a/../../x", ".git/config", ""] {
            assert_eq!(
                worktree_file(&ws, bad).unwrap_err().code,
                "invalid_argument",
                "{bad}"
            );
        }
        assert_eq!(worktree_file(&ws, "src/a.rs").unwrap(), ws.join("src/a.rs"));
        let b = read_worktree(&ws, "src/a.rs", BLOB_MAX).unwrap();
        assert_eq!(
            (b.data.as_slice(), b.size, b.binary),
            (&b"fn a() {}\n"[..], 10, false)
        );
        let big = read_worktree(&ws, "src/a.rs", 4).unwrap();
        assert!(big.too_large && big.data.is_empty() && big.size == 10);
    }

    #[cfg(unix)]
    #[test]
    fn worktree_links_never_followed() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let ws = root.join("ws");
        let outside = root.join("dehors");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret"), "secret").unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("lien")).unwrap();
        let e = worktree_file(&ws, "lien/secret").unwrap_err();
        assert_eq!(e.code, "invalid_argument");
        std::os::unix::fs::symlink(outside.join("secret"), ws.join("final")).unwrap();
        let b = read_worktree(&ws, "final", BLOB_MAX).unwrap();
        assert_eq!(b.data, outside.join("secret").to_str().unwrap().as_bytes());
        assert!(worktree_prefix(&ws, "final", 4).is_none());
    }
}
