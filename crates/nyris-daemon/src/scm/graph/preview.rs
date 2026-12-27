//! `GitMergePreview` : `git merge-tree --write-tree` dont les objets écrits vont dans un dossier jetable,
//! le vrai magasin lu en alternatif. D'après Orca (MIT, `src/shared/git/objects/git-object-quarantine.ts`),
//! code écrit pour Nyris.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nyris_protocol::v1;

use crate::projects::err;
use crate::projects::git::GIT_TIMEOUT;
use crate::projects::operations::OpCtx;
use crate::scm::admission::Queue;
use crate::scm::catfile::is_sha;
use crate::scm::config::{Classified, is_executable};
use crate::scm::exec::{GitCmd, Kind};
use crate::scm::journal::ref_ok;
use crate::scm::{Reader, read_location, workspace_location};

/// Durée d'un aperçu au plus.
const PREVIEW_TIMEOUT: Duration = Duration::from_secs(15);
/// Chemins en conflit rendus au plus (au-delà, `truncated`), et octets gardés de chacun.
const CONFLICTS_MAX: usize = 5000;
const PATH_MAX: usize = 4096;

/// Clés qui feraient tourner une commande du dépôt pendant la fusion (`merge.<n>.driver`, `filter.<n>.*`),
/// relevées d'un emplacement non approuvé ; approuvé : aucune (comme le terminal).
pub(crate) fn blocking_keys(c: &Classified, approved: bool) -> Vec<String> {
    if approved {
        return Vec::new();
    }
    c.keys
        .iter()
        .filter(|e| e.key.starts_with("merge.") || e.key.starts_with("filter."))
        .filter(|e| is_executable(&e.key, &e.value))
        .map(|e| e.key.clone())
        .collect()
}

fn unavailable(why: &str) -> v1::Error {
    err(
        "merge_preview_unavailable",
        format!("Preview unavailable: {why}"),
    )
}

/// Dossiers de quarantaine (`<données>/git/quarantine`) laissés par un démon précédent : effacés.
pub(crate) fn clear_orphans() {
    let dir = crate::projects::git::quarantine_dir();
    if let Err(e) = std::fs::remove_dir_all(&dir)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(dir = %dir.display(), error = %e, "quarantaine d'avant non effacée");
    }
}

/// Dossier d'objets jetable, effacé quand il est lâché (réussite, erreur, délai).
struct Quarantine(PathBuf);

impl Drop for Quarantine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `GitMergePreview` : `ours` et `theirs` en sha hexadécimal ou en nom complet `refs/…` ; lu dans l'espace
/// qui demande, neutralisé par son relevé. Non approuvé avec un pilote de fusion ou un filtre local :
/// `merge_preview_unavailable`, rien ne tourne. Au plus `PREVIEW_TIMEOUT`.
pub(crate) async fn merge_preview(
    ctx: &OpCtx,
    req: v1::GitMergePreview,
) -> Result<v1::MergePreview, v1::Error> {
    for (field, rev) in [("ours", &req.ours), ("theirs", &req.theirs)] {
        if !is_sha(rev) && !ref_ok(rev) {
            return Err(err("invalid_argument", format!("invalid {field} {rev:?}")));
        }
    }
    let (path, checkout_id) = workspace_location(ctx, &req.workspace_id)?;
    let r = read_location(&ctx.projects, path, checkout_id, Queue::Interactive).await?;
    if !blocking_keys(&r.classified, r.approved).is_empty() {
        return Err(unavailable("local configuration not approved"));
    }
    let merge = [
        "merge-tree",
        "--write-tree",
        "--name-only",
        "--no-messages",
        "-z",
        &req.ours,
        &req.theirs,
    ];
    in_quarantine(
        &r,
        Queue::Interactive,
        &merge,
        PREVIEW_TIMEOUT,
        |cmd| async move {
            tokio::time::timeout(PREVIEW_TIMEOUT, read(cmd))
                .await
                .unwrap_or_else(|_| Err(unavailable("timed out")))
        },
    )
    .await
}

/// `git <args>` dans l'espace de `r` (neutralisé, file `queue`, aucun transport) dont les objets écrits
/// vont dans un dossier jetable (0700, effacé quand il est lâché), le vrai magasin lu en alternatif ; sa
/// sortie lue par `run`. `limit` : délai de git (`Kind::Read`), que `run` borne aussi s'il lit en flux.
pub(crate) async fn in_quarantine<T, F, Fut>(
    r: &Reader,
    queue: Queue,
    args: &[&str],
    limit: Duration,
    run: F,
) -> Result<T, v1::Error>
where
    F: FnOnce(GitCmd) -> Fut,
    Fut: Future<Output = Result<T, v1::Error>>,
{
    let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let common = git(r, queue, Kind::Read(GIT_TIMEOUT), &common)
        .run(None, |_| {})
        .await?
        .stdout;
    let common = String::from_utf8(common).map_err(|_| err("io", "non-UTF-8 git directory"))?;
    let objects = Path::new(common.trim_end_matches(['\n', '\r'])).join("objects");
    let dir = crate::projects::git::quarantine_dir().join(uuid::Uuid::now_v7().to_string());
    crate::private::dir(&dir).map_err(|e| err("io", format!("quarantine: {e}")))?;
    let _quarantine = Quarantine(dir.clone());
    let mut cmd = git(r, queue, Kind::Read(limit), args);
    cmd.env.push((
        "GIT_OBJECT_DIRECTORY".into(),
        dir.to_string_lossy().into_owned(),
    ));
    cmd.env.push((
        "GIT_ALTERNATE_OBJECT_DIRECTORIES".into(),
        alternate(&objects.to_string_lossy()),
    ));
    run(cmd).await
}

/// Git dans l'espace de `r`, neutralisé, file `queue`, aucun transport.
fn git(r: &Reader, queue: Queue, kind: Kind, args: &[&str]) -> GitCmd {
    let mut cmd = GitCmd::new(&r.path, queue, kind, args);
    r.neutral.apply(&mut cmd);
    cmd.no_net = true;
    cmd
}

/// Git coupe `GIT_ALTERNATE_OBJECT_DIRECTORIES` aux `:` (`;` sous Windows) et lit entre guillemets à la C
/// une entrée qui commence par `"`.
fn alternate(path: &str) -> String {
    let special: &[char] = if cfg!(windows) {
        &[';', '"']
    } else {
        &[':', '"', '\\']
    };
    if !path.contains(special) {
        return path.to_owned();
    }
    format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Sortie de `merge-tree -z --name-only` : l'arbre, puis les chemins en conflit. Sortie 0 : propre ;
/// sortie 1 après l'arbre : conflits ; toute autre fin : l'erreur de git.
async fn read(cmd: GitCmd) -> Result<v1::MergePreview, v1::Error> {
    let mut stream = cmd.stream().await?;
    let (mut tree, mut clean, mut conflicted, mut truncated) = (false, true, Vec::new(), false);
    while let Some(rec) = stream.next_record_capped(0, PATH_MAX).await {
        match rec {
            Ok(_) if !tree => tree = true,
            Ok(path) if path.is_empty() => {}
            Ok(path) => {
                clean = false;
                if conflicted.len() == CONFLICTS_MAX {
                    truncated = true;
                    break; // git lâché, tué
                }
                conflicted.push(String::from_utf8_lossy(&path).into_owned());
            }
            Err(_) if tree && stream.code() == Some(1) => clean = false,
            Err(e) => return Err(e),
        }
    }
    if !tree {
        return Err(err("git_failed", "merge-tree printed no tree"));
    }
    Ok(v1::MergePreview {
        clean,
        conflicted,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scm::config::ConfigEntry;

    fn entry(key: &str, value: &str) -> ConfigEntry {
        ConfigEntry {
            scope: "local".into(),
            origin: "file:.git/config".into(),
            key: key.into(),
            value: value.into(),
        }
    }

    /// Pilote de fusion local non approuvé : bloquant ; approuvé : rien ; filtre `lfs` ordinaire : rien.
    #[test]
    fn blocking_keys_cases() {
        let c = Classified {
            keys: vec![
                entry("merge.x.driver", "./drv %O %A %B"),
                entry("filter.lfs.clean", "git-lfs clean -- %f"),
                entry("core.fsmonitor", "./fsm"),
                entry("filter.evil.smudge", "./smudge"),
            ],
            ..Default::default()
        };
        assert_eq!(
            blocking_keys(&c, false),
            ["merge.x.driver", "filter.evil.smudge"]
        );
        assert!(blocking_keys(&c, true).is_empty());
        let lfs = Classified {
            keys: vec![entry("filter.lfs.clean", "git-lfs clean -- %f")],
            ..Default::default()
        };
        assert!(blocking_keys(&lfs, false).is_empty());
    }

    #[test]
    fn alternate_quoted_when_needed() {
        assert_eq!(alternate("/a/objects"), "/a/objects");
        if cfg!(unix) {
            assert_eq!(alternate("/a:b/\"o\""), "\"/a:b/\\\"o\\\"\"");
        }
    }
}
