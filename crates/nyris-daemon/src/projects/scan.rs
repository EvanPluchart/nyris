//! Parcours d'un dossier (J3d, spec §5.11) : ses dépôts git, ajoutés comme projets séparés ou rangés
//! dans un groupe adossé au dossier.
//!
//! Valeurs et règles d'Orca (MIT), code écrit pour Nyris : dossiers écartés, profondeur, `.gitignore`
//! et enfants de la racine (`src/main/project-groups/nested-repo-scan-rules.ts`,
//! `src/main/project-groups/nested-repo-discovery.ts`), groupe repris par sa clé de chemin
//! (`src/main/project-groups/folder-scan-group-reuse.ts`).

use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ignore::WalkBuilder;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use nyris_protocol::v1;

use super::add::{announce, declare, inspect};
use super::discovery::db_err;
use super::operations::OpCtx;
use super::{Projects, err, lock, path_key};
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
/// Part d'un `.gitignore` lue au plus.
const MAX_GITIGNORE: u64 = 256 * 1024;
/// Durée d'un parcours au plus (disque lent, arbre immense) : au-delà, ce qui est trouvé, `truncated`.
const WALK_BUDGET: Duration = Duration::from_secs(10);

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

/// Règles de `dir/.gitignore` : un fichier ordinaire seulement (ni FIFO, ni lien, ni périphérique,
/// vérifié avant et après l'ouverture), 256 Kio lus au plus. Le dossier parcouru vient du client : ses
/// fichiers ne doivent ni bloquer ni faire lire sans fin.
fn gitignore(dir: &Path) -> Option<Gitignore> {
    let path = dir.join(".gitignore");
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    // Échangé contre une FIFO ou un lien entre le `stat` et l'ouverture : ni attente, ni lien suivi.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut open, libc::O_NONBLOCK | libc::O_NOFOLLOW);
    let file = open.open(&path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_GITIGNORE).read_to_end(&mut bytes).ok()?;
    let mut rules = GitignoreBuilder::new(dir);
    for line in String::from_utf8_lossy(&bytes).lines() {
        // Une ligne invalide est sautée, comme git.
        let _ = rules.add_line(None, line);
    }
    rules.build().ok()
}

/// État du filtre du parcours.
#[derive(Default)]
struct Walked {
    repos: Vec<PathBuf>,
    /// Règles de chaque dossier lu (`None` : pas de `.gitignore` lisible).
    rules: HashMap<PathBuf, Option<Gitignore>>,
    timed_out: bool,
}

impl Walked {
    /// `dir` (sous `root`) ignoré par le `.gitignore` le plus proche qui en dit quelque chose.
    fn ignored(&mut self, root: &Path, dir: &Path) -> bool {
        for parent in dir.ancestors().skip(1) {
            let rules = self
                .rules
                .entry(parent.to_path_buf())
                .or_insert_with(|| gitignore(parent));
            if let Some(rules) = rules {
                let m = rules.matched(dir, true);
                if m.is_ignore() || m.is_whitelist() {
                    return m.is_ignore();
                }
            }
            if parent == root {
                break;
            }
        }
        false
    }
}

/// Dépôts sous `root` (parcouru tel quel) : la racine seule si elle en est un ; sinon les dossiers
/// qui contiennent `.git`, relevés sans y descendre, jusqu'à `MAX_DEPTH`, sans suivre de lien, en
/// respectant les `.gitignore` (lus par `gitignore`, pas `.ignore` ni la configuration de git), 100 au
/// plus, en `WALK_BUDGET` au plus.
/// ponytail: parcours en profondeur trié là où Orca va en largeur ; la limite de 100 peut garder
/// d'autres dépôts qu'Orca sur un très gros dossier. Le budget épuisé se dit `truncated` comme la
/// limite (l'app dit « Limite de 100 dépôts atteinte ») ; un champ à part si cela trompe.
pub(crate) fn walk(root: &Path) -> Found {
    walk_until(root, Instant::now() + WALK_BUDGET)
}

fn walk_until(root: &Path, deadline: Instant) -> Found {
    if is_repo(root) {
        return Found {
            repos: vec![root.to_path_buf()],
            truncated: false,
        };
    }
    let state = Arc::new(Mutex::new(Walked::default()));
    let (shared, top) = (state.clone(), root.to_path_buf());
    // Filtres d'`ignore` coupés : il ouvrirait chaque `.gitignore` sans précaution (FIFO, `/dev/zero`).
    let walker = WalkBuilder::new(root)
        .standard_filters(false)
        .require_git(false)
        .max_depth(Some(MAX_DEPTH))
        .follow_links(false)
        .sort_by_file_name(|a, b| a.cmp(b))
        .filter_entry(move |e| {
            let mut walked = lock(&shared);
            if Instant::now() >= deadline {
                walked.timed_out = true;
                return false;
            }
            // Au-delà du 101e, plus rien n'est lu.
            if walked.repos.len() > MAX_REPOS
                || !e.file_type().is_some_and(|t| t.is_dir())
                || skipped(e.file_name())
            {
                return false;
            }
            let path = e.path();
            let repo = is_repo(path);
            // Un enfant de la racine dépôt est gardé même ignoré par son `.gitignore` (Orca, C8).
            if !(repo && e.depth() == 1) && walked.ignored(&top, path) {
                return false;
            }
            if repo {
                walked.repos.push(path.to_path_buf());
                return false;
            }
            true
        })
        .build();
    walker.for_each(drop);
    let mut walked = lock(&state);
    // Ordre du parcours (noms triés) = ordre des chemins.
    let mut repos = std::mem::take(&mut walked.repos);
    let truncated = repos.len() > MAX_REPOS || walked.timed_out;
    repos.truncate(MAX_REPOS);
    Found { repos, truncated }
}

/// `ScanFolder`, hors de `mutates()` : la barrière d'écriture n'est tenue que pour chaque écriture en
/// base (contrat d'`OpCtx`), jamais pendant le parcours ni la git. Arrêt commencé : refusé en `db`
/// avant tout parcours. Sauf `dry_run`, chaque dépôt est déclaré comme `ProjectAdd` (git, puis sa
/// transaction sous la barrière, puis sa relecture et son `ProjectsChanged`) ; `as_group` : groupe,
/// rangement et espace dossier en une transaction de plus.
/// ponytail: les projets paraissent à la racine avant d'entrer dans le groupe ; un ajout groupé en
/// une transaction si cela gêne.
pub(crate) async fn scan_folder(
    ctx: &OpCtx,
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
    if !req.dry_run {
        drop(ctx.writes.enter().await?);
    }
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
        let declared = match inspect(repo, false).await {
            Ok(found) => {
                let _gate = ctx.writes.enter().await?;
                declare(&ctx.projects, &found, "imported-existing-folder")
            }
            Err(e) => Err(e),
        };
        match declared {
            Ok(written) => {
                let created = announce(&ctx.projects, written).await;
                if !created.already_known {
                    out.added.push(text(repo));
                    added.push(created.id);
                }
            }
            Err(e) => {
                let rel = repo.strip_prefix(&root).unwrap_or(repo);
                out.warnings.push(format!("{}\t{}", rel.display(), e.code));
            }
        }
    }
    if req.as_group {
        let _gate = ctx.writes.enter().await?;
        out.group_id = file_in_group(&ctx.projects, &root, &added)?;
        ctx.projects.changed();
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

    /// `.gitignore` plus bas : le plus proche l'emporte (`!` réintègre), un ignoré pèse au-delà des
    /// enfants de la racine.
    #[test]
    fn nested_gitignore_rules() {
        let dir = root();
        let r = dir.path();
        std::fs::write(r.join(".gitignore"), "skip/\n").unwrap();
        std::fs::create_dir_all(r.join("x")).unwrap();
        std::fs::write(r.join("x/.gitignore"), "local/\n!skip/\n").unwrap();
        for rel in ["x/local/l", "x/skip/s", "y/skip/t", "y/ok"] {
            repo(r, rel);
        }
        assert_eq!(found(r), ["x/skip/s", "y/ok"]);
    }

    /// Budget épuisé : le parcours s'arrête, `truncated`.
    #[test]
    fn walk_stops_at_its_deadline() {
        let dir = root();
        repo(dir.path(), "x/a");
        let f = walk_until(dir.path(), Instant::now());
        assert_eq!((f.repos.len(), f.truncated), (0, true));
    }

    /// `walk` sur un fil à part : un parcours qui bloque fait échouer le test au lieu de le figer.
    #[cfg(unix)]
    fn found_in_time(root: &Path) -> Vec<String> {
        let (tx, rx) = std::sync::mpsc::channel();
        let dir = root.to_path_buf();
        std::thread::spawn(move || tx.send(found(&dir)).unwrap());
        rx.recv_timeout(std::time::Duration::from_secs(30))
            .expect("parcours bloqué")
    }

    /// `.gitignore` en FIFO, à la racine et plus bas : jamais ouvert, le parcours finit et trouve
    /// les dépôts d'à côté.
    #[cfg(unix)]
    #[test]
    fn fifo_gitignore_does_not_hang() {
        let dir = root();
        let r = dir.path();
        repo(r, "a");
        repo(r, "x/b");
        for at in [r.to_path_buf(), r.join("x")] {
            let fifo = std::ffi::CString::new(at.join(".gitignore").to_str().unwrap()).unwrap();
            assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o644) }, 0);
        }
        assert_eq!(found_in_time(r), ["a", "x/b"]);
    }

    /// `.gitignore` lien vers `/dev/zero` : jamais lu, le parcours finit.
    #[cfg(unix)]
    #[test]
    fn device_gitignore_is_not_read() {
        let dir = root();
        let r = dir.path();
        repo(r, "a");
        repo(r, "x/b");
        std::os::unix::fs::symlink("/dev/zero", r.join(".gitignore")).unwrap();
        std::os::unix::fs::symlink("/dev/zero", r.join("x/.gitignore")).unwrap();
        assert_eq!(found_in_time(r), ["a", "x/b"]);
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
