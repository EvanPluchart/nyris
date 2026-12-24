//! Parcours d'un dossier (J3d, spec §5.11) : ses dépôts git, ajoutés comme projets séparés ou rangés
//! dans un groupe adossé au dossier.
//!
//! Valeurs et règles d'Orca (MIT), code écrit pour Nyris : dossiers écartés, profondeur, `.gitignore`
//! et enfants de la racine (`src/main/project-groups/nested-repo-scan-rules.ts`,
//! `src/main/project-groups/nested-repo-discovery.ts`), groupe repris par sa clé de chemin
//! (`src/main/project-groups/folder-scan-group-reuse.ts`).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ignore::WalkBuilder;
use nyris_protocol::v1;

use super::discovery::db_err;
use super::{Projects, add, err, lock, path_key};
use crate::db::{GroupRow, ProjectRow, WorkspaceRow, now_ms};

/// Dossiers jamais parcourus (Orca) : outillage, VCS ; tout dossier caché aussi (`skipped`).
const SKIPPED: &[&str] = &[
    "node_modules",
    ".next",
    "dist",
    "build",
    ".cache",
    "vendor",
    "__pycache__",
    ".turbo",
    ".parcel-cache",
    ".git",
    ".svn",
    ".hg",
    ".jj",
    ".sl",
    ".repo",
    "CVS",
];
/// Dossiers lus jusqu'à 3 niveaux sous la racine, leurs enfants examinés : un dépôt à 4 niveaux est
/// trouvé (Orca, C8).
const MAX_DEPTH: usize = 4;
const MAX_REPOS: usize = 100;

/// Dépôts trouvés sous un dossier, triés par chemin ; `truncated` : plus de 100.
pub(crate) struct Found {
    pub repos: Vec<PathBuf>,
    pub truncated: bool,
}

/// Dossier caché (dont le clonage en cours de J3c, `.nyris-clone-*`) ou écarté.
fn skipped(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    name.starts_with('.') || SKIPPED.contains(&name.as_ref())
}

/// `dir/.git`, dossier ou fichier (`gitdir: …`). Un dépôt nu n'en a pas : écarté.
/// ponytail: dépôts nus ignorés là où Orca les relève ; les reconnaître (`HEAD` + `objects/`) si
/// on le demande.
fn is_repo(dir: &Path) -> bool {
    dir.join(".git").symlink_metadata().is_ok()
}

/// Dépôts sous `root` (parcouru tel quel) : la racine seule si elle en est un ; sinon les dossiers
/// qui contiennent `.git`, relevés sans y descendre, jusqu'à `MAX_DEPTH`, sans suivre de lien, en
/// respectant les `.gitignore` (pas `.ignore`, ni ceux de git global), 100 au plus.
/// ponytail: parcours en profondeur trié là où Orca va en largeur ; la limite de 100 peut garder
/// d'autres dépôts qu'Orca sur un très gros dossier.
pub(crate) fn walk(root: &Path) -> Found {
    if is_repo(root) {
        return Found {
            repos: vec![root.to_path_buf()],
            truncated: false,
        };
    }
    // Enfants de la racine d'abord : un dépôt y est gardé même ignoré par son `.gitignore` (Orca),
    // que le parcours, qui l'applique avant tout filtre, ne montrerait pas.
    let mut repos: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !skipped(&e.file_name()))
        .map(|e| e.path())
        .filter(|p| is_repo(p))
        .collect();
    let found = Arc::new(Mutex::new(Vec::new()));
    let record = found.clone();
    let walker = WalkBuilder::new(root)
        .max_depth(Some(MAX_DEPTH))
        .follow_links(false)
        .hidden(false)
        .ignore(false)
        .git_ignore(true)
        .require_git(false)
        .git_global(false)
        .git_exclude(false)
        .parents(false)
        .sort_by_file_name(|a, b| a.cmp(b))
        .filter_entry(move |e| {
            let mut found = lock(&record);
            // Au-delà du 101e, plus rien n'est lu.
            if found.len() > MAX_REPOS
                || !e.file_type().is_some_and(|t| t.is_dir())
                || skipped(e.file_name())
            {
                return false;
            }
            if is_repo(e.path()) {
                found.push(e.path().to_path_buf());
                return false;
            }
            true
        })
        .build();
    walker.for_each(drop);
    // Ordre du parcours (noms triés) = ordre des chemins : les 101 premiers suffisent à la fusion.
    repos.append(&mut lock(&found));
    repos.sort();
    repos.dedup();
    let truncated = repos.len() > MAX_REPOS;
    repos.truncate(MAX_REPOS);
    Found { repos, truncated }
}

/// `ScanFolder` (dans `mutates()`, sous la barrière d'écriture). Parcours hors du runtime ; puis,
/// sauf `dry_run`, chaque dépôt ajouté par `add::add` (sa git, puis sa transaction et son
/// `ProjectsChanged`) ; `as_group` : groupe, rangement et espace dossier en une transaction de plus.
/// ponytail: l'arrêt du démon attend jusqu'à 100 ajouts, et les projets paraissent à la racine avant
/// d'entrer dans le groupe ; un ajout groupé en une transaction si cela gêne.
pub(crate) async fn scan_folder(
    projects: &Arc<Projects>,
    req: v1::ScanFolder,
) -> Result<v1::FolderScan, v1::Error> {
    let given = Path::new(&req.path);
    if req.path.is_empty() || !given.is_absolute() {
        return Err(err(
            "invalid_argument",
            format!("{:?} is not an absolute path", req.path),
        ));
    }
    // `components` retire les `.` intérieurs et le slash final.
    let root: PathBuf = given.components().collect();
    // Racine réelle parcourue (un lien n'est suivi que là) ; chemins rendus sous la racine donnée.
    let real = match std::fs::canonicalize(&root) {
        Ok(real) if real.is_dir() => real,
        _ => {
            return Err(err(
                "not_found",
                format!("{} is not a directory", root.display()),
            ));
        }
    };
    let found = {
        let real = real.clone();
        tokio::task::spawn_blocking(move || walk(&real))
            .await
            .map_err(|e| err("io", format!("parcours interrompu : {e}")))?
    };
    let shown = |repo: &Path| match repo.strip_prefix(&real) {
        Ok(rel) if rel.as_os_str().is_empty() => root.clone(),
        Ok(rel) => root.join(rel),
        Err(_) => repo.to_path_buf(),
    };
    let repos: Vec<PathBuf> = found.repos.iter().map(|r| shown(r)).collect();
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let mut out = v1::FolderScan {
        repos: repos.iter().map(|r| text(r)).collect(),
        truncated: found.truncated,
        ..Default::default()
    };
    if req.dry_run {
        return Ok(out);
    }
    let mut added = Vec::new();
    for repo in &repos {
        match add::add(projects, repo, false).await {
            Ok(c) if !c.already_known => {
                out.added.push(text(repo));
                added.push(c.id);
            }
            Ok(_) => {}
            Err(e) => {
                let rel = repo.strip_prefix(&root).unwrap_or(repo);
                out.warnings.push(format!("{}\t{}", rel.display(), e.code));
            }
        }
    }
    if req.as_group {
        out.group_id = file_in_group(projects, &root, &added)?;
        projects.changed();
    }
    Ok(out)
}

/// Groupe adossé à `root` : repris s'il en existe un à la même clé de chemin, quelle que soit son
/// origine (Orca, C10), de la racine d'abord, sinon créé à la racine ; les projets `added` y sont rangés ; son espace
/// dossier au chemin de la racine créé s'il n'en a pas de vivant. Une transaction.
fn file_in_group(projects: &Projects, root: &Path, added: &[String]) -> Result<String, v1::Error> {
    let key = path_key(root);
    let at_root = |p: &str| path_key(Path::new(p)) == key;
    let path = root.to_string_lossy().into_owned();
    projects
        .db()
        .in_transaction(|db| {
            let now = now_ms();
            let same: Vec<GroupRow> = db
                .groups()?
                .into_iter()
                .filter(|g| g.path.as_deref().is_some_and(at_root))
                .collect();
            // Un groupe rangé ailleurs depuis (« Réanalyser le dossier ») est repris aussi.
            let reused = same
                .iter()
                .find(|g| g.parent_group_id.is_none())
                .or(same.first())
                .cloned();
            let group = match reused {
                Some(g) => g.id,
                None => {
                    let g = GroupRow {
                        id: uuid::Uuid::now_v7().to_string(),
                        name: root
                            .file_name()
                            .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned()),
                        path: Some(path.clone()),
                        created_from: "folder-scan".to_owned(),
                        created_at: now,
                        updated_at: now,
                        ..Default::default()
                    };
                    db.group_upsert(&g)?;
                    g.id
                }
            };
            for p in db.projects()?.into_iter().filter(|p| added.contains(&p.id)) {
                db.project_upsert(&ProjectRow {
                    group_id: Some(group.clone()),
                    updated_at: now,
                    ..p
                })?;
            }
            let live = db.workspaces()?.into_iter().any(|w| {
                w.kind == "folder"
                    && w.gone_at.is_none()
                    && w.group_id.as_deref() == Some(group.as_str())
                    && at_root(&w.path)
            });
            if !live {
                db.workspace_upsert(&WorkspaceRow {
                    id: uuid::Uuid::now_v7().to_string(),
                    group_id: Some(group.clone()),
                    path,
                    kind: "folder".to_owned(),
                    instance_id: uuid::Uuid::now_v7().to_string(),
                    origin: "nyris".to_owned(),
                    last_activity_at: now,
                    created_at: now,
                    ..Default::default()
                })?;
            }
            Ok(group)
        })
        .map_err(db_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::test_git::{isolated_env, sh_git};

    /// Dossier de test, git isolé (son `gitconfig`).
    fn root() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        isolated_env(dir.path());
        dir
    }

    /// Dépôt `git init` à `root/rel`.
    fn repo(root: &Path, rel: &str) -> PathBuf {
        let path = root.join(rel);
        std::fs::create_dir_all(&path).unwrap();
        sh_git(&path, &["init", "-q"]);
        path
    }

    /// Chemins trouvés, relatifs à `root`, `/` comme séparateur.
    fn found(root: &Path) -> Vec<String> {
        walk(root)
            .repos
            .iter()
            .map(|r| {
                let rel = r.strip_prefix(root).unwrap();
                rel.to_string_lossy().replace('\\', "/")
            })
            .collect()
    }

    /// Comme Orca : un dépôt à 4 niveaux (`x/y/z/d`) est trouvé, pas à 5 (C8).
    #[test]
    fn finds_repos_to_depth_three() {
        let dir = root();
        let r = dir.path();
        for rel in ["a", "x/b", "x/y/c", "x/y/z/d", "x/y/z/w/e"] {
            repo(r, rel);
        }
        assert_eq!(found(r), ["a", "x/b", "x/y/c", "x/y/z/d"]);
    }

    /// Ni sous `node_modules/`, `.cache/`, un dossier caché, ni dans le clonage en cours de J3c
    /// (`.nyris-clone-*`), même enfant de la racine.
    #[test]
    fn skips_vendor_vcs_and_dot_dirs() {
        let dir = root();
        let r = dir.path();
        for rel in [
            "node_modules/n",
            ".cache/c",
            ".hidden/h",
            "x/.hidden/h",
            ".nyris-clone-abc",
            "vendor",
            "ok",
        ] {
            repo(r, rel);
        }
        std::fs::create_dir_all(r.join("x/.svn/s/.git")).unwrap();
        assert_eq!(found(r), ["ok"]);
    }

    /// Racine sans git : son `.gitignore` est lu ; un enfant de la racine dépôt est gardé même
    /// ignoré (C8), pas un dépôt plus bas ; `.ignore` n'est pas lu.
    #[test]
    fn respects_gitignore_without_git_root() {
        let dir = root();
        let r = dir.path();
        std::fs::write(r.join(".gitignore"), "ignored/\nkept/\n").unwrap();
        std::fs::write(r.join(".ignore"), "plain/\n").unwrap();
        for rel in ["ignored/r", "kept", "plain/p"] {
            repo(r, rel);
        }
        assert_eq!(found(r), ["kept", "plain/p"]);
    }

    #[test]
    fn does_not_descend_into_repo() {
        let dir = root();
        let r = dir.path();
        repo(r, "a");
        repo(r, "a/sub");
        assert_eq!(found(r), ["a"]);
    }

    #[test]
    fn git_file_marks_a_repo() {
        let dir = root();
        let r = dir.path();
        std::fs::create_dir_all(r.join("x/linked")).unwrap();
        std::fs::write(
            r.join("x/linked/.git"),
            "gitdir: /ailleurs/.git/worktrees/l\n",
        )
        .unwrap();
        assert_eq!(found(r), ["x/linked"]);
    }

    /// 101 dépôts : les 100 premiers par chemin, `truncated` ; 100 tout juste : non.
    #[test]
    fn caps_at_one_hundred() {
        let dir = root();
        let r = dir.path();
        for i in 0..100 {
            repo(r, &format!("d/r{i:03}"));
        }
        let all = walk(r);
        assert_eq!((all.repos.len(), all.truncated), (100, false));
        repo(r, "c/premier");
        let capped = walk(r);
        assert_eq!((capped.repos.len(), capped.truncated), (100, true));
        assert_eq!(capped.repos[0], r.join("c/premier"));
        assert_eq!(capped.repos[99], r.join("d/r098"));
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_not_followed() {
        let dir = root();
        let outside = root();
        let target = repo(outside.path(), "dehors");
        let r = dir.path().join("racine");
        std::fs::create_dir(&r).unwrap();
        std::os::unix::fs::symlink(&target, r.join("lien")).unwrap();
        std::os::unix::fs::symlink(outside.path(), r.join("lien-dossier")).unwrap();
        repo(&r, "vrai");
        assert_eq!(found(&r), ["vrai"]);
    }

    #[test]
    fn root_repo_is_alone() {
        let dir = root();
        let r = repo(dir.path(), "racine");
        repo(&r, "sous");
        let f = walk(&r);
        assert_eq!((f.repos, f.truncated), (vec![r], false));
    }
}
