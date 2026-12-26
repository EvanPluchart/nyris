//! Ajouter, créer et retirer un projet (tâche 5).
//!
//! Valeurs et règles d'Orca (MIT), code écrit pour Nyris : doublons d'ajout
//! (`local-repo-registration.ts`), création d'un dépôt (`repo-creation-handlers.ts`, identité absente
//! au commit d'après `repository-git-init.ts:34`), couleurs automatiques (`repo-badge-color.ts`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use nyris_protocol::v1;

use super::discovery::{db_err, refresh_checkout};
use super::git::{Mode, git, toplevel, worktrees};
use super::mutate::{forget_rows, forgotten};
use super::{Projects, err, path_key};
use crate::db::{CheckoutRow, Db, ProjectRow, WorkspaceRow, now_ms};
use crate::scm;

/// Couleurs automatiques des projets ajoutés (Orca `repo-badge-color.ts`), jamais le neutre.
pub(crate) const AUTO_COLORS: [&str; 7] = [
    "#8b5cf6", "#ec4899", "#ef4444", "#f97316", "#eab308", "#22c55e", "#14b8a6",
];

/// Hôte des emplacements ajoutés depuis cette machine.
const LOCAL_HOST: &str = "local";

/// Déclare le dossier `path` (Orca `local-repo-registration.ts`) : un dépôt git par sa racine, ou un
/// simple dossier si `as_folder`. Un chemin déjà déclaré (même clé que l'un des emplacements, ou même
/// checkout principal) rend ce projet, `already_known`.
pub(crate) async fn add(
    projects: &Projects,
    path: &Path,
    as_folder: bool,
) -> Result<v1::Created, v1::Error> {
    register(projects, path, as_folder, "imported-existing-folder").await
}

pub(crate) async fn register(
    projects: &Projects,
    path: &Path,
    as_folder: bool,
    setup_method: &str,
) -> Result<v1::Created, v1::Error> {
    let found = inspect(path, as_folder).await?;
    let written = declare(projects, &found, setup_method)?;
    Ok(announce(projects, written).await)
}

/// Ce que git dit d'un dossier à déclarer, lu avant toute écriture.
pub(crate) struct Found {
    root: PathBuf,
    /// `main`, `worktree` ou `folder` : l'espace racine.
    root_kind: &'static str,
    /// Chemin donné, racine, checkout principal.
    keys: Vec<String>,
    name: String,
    /// `git` ou `folder`.
    kind: &'static str,
}

/// Toute la git d'une déclaration : aucune écriture en base ne l'attend.
pub(crate) async fn inspect(path: &Path, as_folder: bool) -> Result<Found, v1::Error> {
    if !path.is_absolute() || !path.is_dir() {
        return Err(err(
            "not_found",
            format!("{} is not an absolute directory", path.display()),
        ));
    }
    let (root, main, root_kind) = if as_folder {
        // `components` retire les `.` intérieurs et le slash final.
        (path.components().collect::<PathBuf>(), None, "folder")
    } else {
        let root = toplevel(path).await?;
        let first = worktrees(&root).await?.into_iter().next();
        // Le libellé que la relecture donne (elle corrige tout autre) : `main` seulement pour le
        // checkout principal non nu, sinon la racine est un worktree lié.
        let is_main = first
            .as_ref()
            .is_some_and(|e| !e.bare && path_key(&e.path) == path_key(&root));
        let kind = if is_main { "main" } else { "worktree" };
        (root, first.map(|e| e.path), kind)
    };
    // Dans l'ordre : chemin donné, racine, checkout principal.
    let keys: Vec<String> = [Some(path), Some(root.as_path()), main.as_deref()]
        .into_iter()
        .flatten()
        .map(path_key)
        .collect();
    let name = root.file_name().map_or_else(
        || root.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let kind = if as_folder { "folder" } else { "git" };
    Ok(Found {
        root,
        root_kind,
        keys,
        name,
        kind,
    })
}

/// Projet et emplacement de `found` en une transaction, la seule part d'une déclaration à tenir sous la
/// barrière d'écriture : la veille ne voit jamais l'emplacement sans son espace racine, et un ajout
/// concurrent du même dossier, terminé pendant la git, est retrouvé ici. Rend l'identifiant du projet, et
/// l'emplacement créé (aucun : projet déjà connu).
pub(crate) fn declare(
    projects: &Projects,
    found: &Found,
    setup_method: &str,
) -> Result<(String, Option<String>), v1::Error> {
    declare_in(projects, found, setup_method, None)
}

/// `declare`, le projet nouveau rangé dans `group` dans la même transaction (parcours de dossier).
pub(crate) fn declare_in(
    projects: &Projects,
    found: &Found,
    setup_method: &str,
    group: Option<&str>,
) -> Result<(String, Option<String>), v1::Error> {
    projects
        .db()
        .in_transaction(|db| {
            if let Some(id) = known(db, &found.keys)? {
                return Ok((id, None));
            }
            let now = now_ms();
            let existing = db.projects()?;
            let project = ProjectRow {
                id: uuid::Uuid::now_v7().to_string(),
                name: found.name.clone(),
                kind: found.kind.to_owned(),
                badge_color: auto_color(&existing).to_owned(),
                group_id: group.map(Into::into),
                external_visibility: "hide".to_owned(),
                created_at: now,
                updated_at: now,
                ..Default::default()
            };
            db.project_upsert(&project)?;
            let checkout = CheckoutRow {
                id: uuid::Uuid::now_v7().to_string(),
                project_id: project.id.clone(),
                host_id: LOCAL_HOST.to_owned(),
                path: found.root.to_string_lossy().into_owned(),
                setup_method: setup_method.to_owned(),
                ..Default::default()
            };
            db.checkout_upsert(&checkout)?;
            write_root(db, &checkout, found.root_kind)?;
            Ok((project.id, Some(checkout.id)))
        })
        .map_err(db_err)
}

/// Fin d'une déclaration (`declare`) : l'emplacement neuf relu, comme le fait la veille, puis annoncé.
pub(crate) async fn announce(
    projects: &Projects,
    (id, checkout_id): (String, Option<String>),
) -> v1::Created {
    let Some(checkout_id) = checkout_id else {
        return v1::Created {
            id,
            already_known: true,
        };
    };
    // Lignes validées : un échec de la relecture n'annule pas l'ajout, la veille y reviendra.
    if let Err(e) = refresh_checkout(projects, &checkout_id).await {
        tracing::warn!(
            "relecture de l'emplacement {checkout_id} : {} {}",
            e.code,
            e.message
        );
    }
    projects.changed();
    v1::Created {
        id,
        already_known: false,
    }
}

/// Projet dont un emplacement local a l'une des `keys`, essayées dans l'ordre.
pub(crate) fn known(db: &Db, keys: &[String]) -> rusqlite::Result<Option<String>> {
    let checkouts: Vec<(String, String)> = db
        .checkouts()?
        .into_iter()
        .filter(|c| c.host_id == LOCAL_HOST)
        .map(|c| (path_key(Path::new(&c.path)), c.project_id))
        .collect();
    Ok(keys.iter().find_map(|k| {
        checkouts
            .iter()
            .find(|(ck, _)| ck == k)
            .map(|(_, p)| p.clone())
    }))
}

/// Première couleur que nul projet ne porte, sinon `AUTO_COLORS[nombre de projets % 7]`.
fn auto_color(existing: &[ProjectRow]) -> &'static str {
    AUTO_COLORS
        .iter()
        .find(|c| existing.iter().all(|p| p.badge_color != **c))
        .unwrap_or(&AUTO_COLORS[existing.len() % AUTO_COLORS.len()])
}

/// Espace racine (`main` ou `folder`, `origin = nyris`) de `checkout`. Une ligne vivante déjà écrite
/// à ce chemin par la veille est adoptée. `created_at` est pris ici, après toute la git : une liste
/// commencée avant ne retire jamais la ligne.
fn write_root(db: &Db, checkout: &CheckoutRow, kind: &str) -> rusqlite::Result<()> {
    let key = path_key(Path::new(&checkout.path));
    let now = now_ms();
    let adopted = db.workspaces()?.into_iter().find(|w| {
        w.checkout_id.as_deref() == Some(checkout.id.as_str())
            && w.gone_at.is_none()
            && path_key(Path::new(&w.path)) == key
    });
    let row = match adopted {
        Some(w) => WorkspaceRow {
            kind: kind.to_owned(),
            origin: "nyris".to_owned(),
            ..w
        },
        None => WorkspaceRow {
            id: uuid::Uuid::now_v7().to_string(),
            checkout_id: Some(checkout.id.clone()),
            path: checkout.path.clone(),
            kind: kind.to_owned(),
            instance_id: uuid::Uuid::now_v7().to_string(),
            origin: "nyris".to_owned(),
            last_activity_at: now,
            created_at: now,
            ..Default::default()
        },
    };
    db.workspace_upsert(&row)
}

/// Crée `parent/name` puis le déclare (Orca `repo-creation-handlers.ts`). `kind` `""` ou `git` : dépôt
/// avec un commit vide, l'identité git vérifiée d'abord ; `folder` : simple dossier. Un échec de git
/// retire ce qui a été créé.
pub(crate) async fn create(
    projects: &Projects,
    parent: &Path,
    name: &str,
    kind: &str,
) -> Result<v1::Created, v1::Error> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
        return Err(err(
            "invalid_name",
            format!("invalid project name {name:?}"),
        ));
    }
    let as_folder = match kind {
        "" | "git" => false,
        "folder" => true,
        _ => {
            return Err(err(
                "invalid_argument",
                format!("unknown project kind {kind:?}"),
            ));
        }
    };
    if !parent.is_absolute() || !parent.is_dir() {
        return Err(err(
            "not_found",
            format!("{} is not an absolute directory", parent.display()),
        ));
    }
    let target = parent.join(name);
    let declared = known(&projects.db(), &[path_key(&target)]).map_err(db_err)?;
    if let Some(id) = declared {
        return Ok(v1::Created {
            id,
            already_known: true,
        });
    }
    let existed = target.exists();
    // Un fichier, ou un dossier illisible, compte comme non vide.
    if existed && std::fs::read_dir(&target).map_or(true, |mut d| d.next().is_some()) {
        return Err(err(
            "target_not_empty",
            format!("{} is not empty", target.display()),
        ));
    }
    if !as_folder {
        git(parent, &["var", "GIT_COMMITTER_IDENT"], &[], Mode::Read)
            .await
            .map_err(|e| match e.code.as_str() {
                "git_failed" => err("git_identity_missing", e.message),
                _ => e,
            })?;
    }
    if !existed && let Err(e) = std::fs::create_dir(&target) {
        let message = format!("cannot create {}: {e}", target.display());
        return match e.kind() {
            // Une création concurrente l'a emporté (Orca, EEXIST) : son projet, s'il est déjà écrit.
            std::io::ErrorKind::AlreadyExists => {
                match known(&projects.db(), &[path_key(&target)]).map_err(db_err)? {
                    Some(id) => Ok(v1::Created {
                        id,
                        already_known: true,
                    }),
                    None => Err(err("target_not_empty", message)),
                }
            }
            std::io::ErrorKind::NotFound => Err(err("not_found", message)),
            _ => Err(err("invalid_argument", message)),
        };
    }
    if !as_folder && let Err(e) = init_repo(&target).await {
        // Rien d'autre que ce qu'on a créé : le dossier, ou seulement `.git`.
        let _ = if existed {
            std::fs::remove_dir_all(target.join(".git"))
        } else {
            std::fs::remove_dir_all(&target)
        };
        return Err(e);
    }
    let found = inspect(&target, as_folder).await?;
    let written = declare(projects, &found, "provisioned")?;
    // `git init` de Nyris : emplacement approuvé dès sa déclaration (spec §5.2). Sans relevé : `ProjectCreate`
    // tient la barrière d'écriture, et `init` puis un commit vide n'écrivent aucune clé exécutable (un
    // `init.templateDir` global qui en sèmerait redemanderait une fois).
    if let Some(checkout_id) = &written.1
        && !as_folder
    {
        scm::approve_created(projects, checkout_id, &scm::config::Classified::default());
    }
    Ok(announce(projects, written).await)
}

async fn init_repo(target: &Path) -> Result<(), v1::Error> {
    git(target, &["init"], &[], Mode::Write).await?;
    let commit = ["commit", "--allow-empty", "-m", "Initial commit"];
    git(target, &commit, &[], Mode::Write).await.map_err(|e| {
        // Identité absente au commit (Orca `repository-git-init.ts:34`) : un parent dont le dépôt
        // a la sienne passe `git var`, pas le dépôt neuf.
        let identity = ["Please tell me who you are", "user.name", "user.email"];
        if e.code == "git_failed" && identity.iter().any(|m| e.message.contains(m)) {
            err("git_identity_missing", e.message)
        } else {
            e
        }
    })?;
    Ok(())
}

/// Retire le projet de la base, jamais du disque : ses dispositions `ws:` et l'espace actif s'il en
/// était. Rend les identifiants de ses espaces (leurs terminaux sont à fermer).
pub(crate) fn remove(projects: &Projects, project_id: &str) -> Result<Vec<String>, v1::Error> {
    let ids = projects
        .db()
        .in_transaction(|db| {
            if db.projects()?.iter().all(|p| p.id != project_id) {
                return Ok(None);
            }
            let checkouts: HashSet<String> = db
                .checkouts()?
                .into_iter()
                .filter(|c| c.project_id == project_id)
                .map(|c| c.id)
                .collect();
            let ids: Vec<String> = db
                .workspaces()?
                .into_iter()
                .filter(|w| {
                    w.checkout_id
                        .as_ref()
                        .is_some_and(|c| checkouts.contains(c))
                })
                .map(|w| w.id)
                .collect();
            forget_rows(db, &ids)?;
            // Emplacements et espaces suivent par cascade.
            db.project_delete(project_id)?;
            Ok(Some(ids))
        })
        .map_err(db_err)?
        .ok_or_else(|| err("unknown_project", format!("unknown project {project_id}")))?;
    forgotten(projects, &ids);
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use tokio::sync::broadcast;

    use super::*;
    use crate::db::{ProjectRow, WorkspaceRow};
    use crate::projects::git::set_env;
    use crate::projects::path_key;
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    fn projects_in(dir: &Path) -> Arc<Projects> {
        let db = crate::db::open(&dir.join("nyris.db")).unwrap();
        Projects::new(Arc::new(Mutex::new(db)), broadcast::channel(64).0)
    }

    /// Environnement git isolé sous `dir`, avec une base neuve.
    fn setup(dir: &Path) -> Arc<Projects> {
        set_env(isolated_env(dir));
        projects_in(dir)
    }

    fn project(p: &Projects, id: &str) -> ProjectRow {
        let rows = p.db().projects().unwrap();
        rows.into_iter().find(|r| r.id == id).unwrap()
    }

    fn checkout_of(p: &Projects, project_id: &str) -> CheckoutRow {
        let rows = p.db().checkouts().unwrap();
        rows.into_iter()
            .find(|c| c.project_id == project_id)
            .unwrap()
    }

    fn workspaces_of(p: &Projects, checkout_id: &str) -> Vec<WorkspaceRow> {
        let rows = p.db().workspaces().unwrap();
        rows.into_iter()
            .filter(|w| w.checkout_id.as_deref() == Some(checkout_id))
            .collect()
    }

    fn mkdir(dir: &Path, name: &str) -> PathBuf {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[tokio::test]
    async fn add_git_repo_creates_project_checkout_main() {
        let dir = tempfile::tempdir().unwrap();
        let p = setup(dir.path());
        let repo = repo(dir.path());
        let mut events = p.events();
        let c = add(&p, &repo, false).await.unwrap();
        assert!(!c.already_known);
        let pr = project(&p, &c.id);
        assert_eq!(pr.name, "repo");
        assert_eq!(pr.kind, "git");
        assert_eq!(pr.badge_color, "#8b5cf6");
        assert_eq!(pr.external_visibility, "hide");
        let ck = checkout_of(&p, &c.id);
        assert_eq!(ck.host_id, "local");
        assert_eq!(ck.setup_method, "imported-existing-folder");
        assert_eq!(path_key(Path::new(&ck.path)), path_key(&repo));
        let ws = workspaces_of(&p, &ck.id);
        assert_eq!(ws.len(), 1, "{ws:?}");
        assert_eq!(
            (ws[0].kind.as_str(), ws[0].origin.as_str()),
            ("main", "nyris")
        );
        assert_eq!(path_key(Path::new(&ws[0].path)), path_key(&repo));
        assert!(ws[0].created_at > 0 && ws[0].gone_at.is_none());
        // Faits git relus par `refresh_checkout`.
        assert_eq!(p.git.lock().unwrap()[&ws[0].id].branch, "main");
        let mut got = false;
        while let Ok(e) = events.try_recv() {
            got |= matches!(e.kind, Some(v1::event::Kind::ProjectsChanged(_)));
        }
        assert!(got, "ProjectsChanged attendu");
    }

    #[tokio::test]
    async fn add_subfolder_resolves_toplevel() {
        let dir = tempfile::tempdir().unwrap();
        let p = setup(dir.path());
        let repo = repo(dir.path());
        let sub = mkdir(&repo, "a/b");
        let c = add(&p, &sub, false).await.unwrap();
        let ck = checkout_of(&p, &c.id);
        assert_eq!(path_key(Path::new(&ck.path)), path_key(&repo));
        assert_eq!(project(&p, &c.id).name, "repo");
    }

    #[tokio::test]
    async fn add_dedups_four_ways() {
        let dir = tempfile::tempdir().unwrap();
        let p = setup(dir.path());
        let repo = repo(dir.path());
        let first = add(&p, &repo, false).await.unwrap();
        // Worktree lié créé après l'ajout : son checkout principal est déjà déclaré.
        let wt = dir.path().join("wt");
        sh_git(
            &repo,
            &["worktree", "add", "-q", "-b", "feat", wt.to_str().unwrap()],
        );
        // Le sous-dossier est reconnu par la clé de la racine.
        let mut paths = vec![repo.clone(), repo.join(".").join(""), mkdir(&repo, "a")];
        #[cfg(unix)]
        {
            let link = dir.path().join("lien");
            std::os::unix::fs::symlink(&repo, &link).unwrap();
            paths.push(link);
        }
        paths.push(wt);
        for path in paths {
            let c = add(&p, &path, false).await.unwrap();
            assert_eq!(c.id, first.id, "{path:?}");
            assert!(c.already_known, "{path:?}");
        }
        assert_eq!(p.db().projects().unwrap().len(), 1);
        // Un dossier déjà déclaré comme dépôt est rendu tel quel.
        let c = add(&p, &repo, true).await.unwrap();
        assert!(c.already_known && c.id == first.id);
        assert_eq!(project(&p, &first.id).kind, "git");
    }

    /// Worktree lié d'un dépôt non déclaré : la racine reste le worktree lié (comme Orca), libellée
    /// `worktree` ; le seul `main` est le vrai checkout principal, écrit par la relecture.
    #[tokio::test]
    async fn add_linked_worktree_labels_root_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let p = setup(dir.path());
        let repo = repo(dir.path());
        let wt = dir.path().join("wt");
        sh_git(
            &repo,
            &["worktree", "add", "-q", "-b", "feat", wt.to_str().unwrap()],
        );
        let c = add(&p, &wt, false).await.unwrap();
        let ck = checkout_of(&p, &c.id);
        assert_eq!(path_key(Path::new(&ck.path)), path_key(&wt));
        let ws = workspaces_of(&p, &ck.id);
        let kind_at = |path: &Path| {
            let w = ws
                .iter()
                .find(|w| path_key(Path::new(&w.path)) == path_key(path))
                .unwrap_or_else(|| panic!("{path:?} absent : {ws:?}"));
            (w.kind.as_str(), w.origin.as_str())
        };
        assert_eq!(ws.len(), 2, "{ws:?}");
        assert_eq!(kind_at(&wt), ("worktree", "nyris"));
        assert_eq!(kind_at(&repo), ("main", "external"));
    }

    /// Sous-module et `--separate-git-dir` : une racine vivante `main`, jamais d'espace dans le dossier
    /// git, même après deux relectures.
    #[tokio::test]
    async fn add_submodule_and_separate_git_dir_keep_their_root() {
        let dir = tempfile::tempdir().unwrap();
        let p = setup(dir.path());
        let source = repo(dir.path());
        sh_git(
            dir.path(),
            &[
                "init",
                "-q",
                "-b",
                "main",
                "--separate-git-dir",
                "sep.git",
                "work",
            ],
        );
        let work = dir.path().join("work");
        sh_git(
            &work,
            &["commit", "-q", "--allow-empty", "--no-verify", "-m", "i"],
        );
        let outer = mkdir(dir.path(), "outer");
        sh_git(&outer, &["init", "-q", "-b", "main"]);
        let src = source.to_string_lossy().into_owned();
        sh_git(
            &outer,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                &src,
                "sub",
            ],
        );
        for root in [work, outer.join("sub")] {
            let c = add(&p, &root, false).await.unwrap();
            let ck = checkout_of(&p, &c.id);
            refresh_checkout(&p, &ck.id).await.unwrap();
            refresh_checkout(&p, &ck.id).await.unwrap();
            let ws = workspaces_of(&p, &ck.id);
            assert_eq!(ws.len(), 1, "{root:?} : {ws:?}");
            assert_eq!(path_key(Path::new(&ws[0].path)), path_key(&root));
            assert_eq!(ws[0].kind, "main", "{ws:?}");
            assert_eq!(ws[0].gone_at, None, "{ws:?}");
        }
    }

    #[tokio::test]
    async fn add_non_git_needs_folder() {
        let dir = tempfile::tempdir().unwrap();
        let p = setup(dir.path());
        let plain = mkdir(dir.path(), "plain");
        let e = add(&p, &plain, false).await.unwrap_err();
        assert_eq!(e.code, "not_a_git_repository");
        assert!(p.db().projects().unwrap().is_empty());
        let c = add(&p, &plain, true).await.unwrap();
        assert_eq!(project(&p, &c.id).kind, "folder");
        let ck = checkout_of(&p, &c.id);
        let ws = workspaces_of(&p, &ck.id);
        assert_eq!(ws.len(), 1);
        assert_eq!(
            (ws[0].kind.as_str(), ws[0].origin.as_str()),
            ("folder", "nyris")
        );
        assert_eq!(path_key(Path::new(&ws[0].path)), path_key(&plain));
        let e = add(&p, &dir.path().join("absent"), true).await.unwrap_err();
        assert_eq!(e.code, "not_found");
        let e = add(&p, Path::new("relatif"), true).await.unwrap_err();
        assert_eq!(e.code, "not_found");
    }

    #[tokio::test]
    async fn auto_colors_never_recolor() {
        let dir = tempfile::tempdir().unwrap();
        let p = setup(dir.path());
        let mut ids = Vec::new();
        for i in 0..8 {
            let d = mkdir(dir.path(), &format!("d{i}"));
            ids.push(add(&p, &d, true).await.unwrap().id);
        }
        let colors: Vec<String> = ids.iter().map(|id| project(&p, id).badge_color).collect();
        let mut want: Vec<&str> = AUTO_COLORS.to_vec();
        want.push("#8b5cf6");
        assert_eq!(colors, want);
    }

    #[tokio::test]
    async fn create_git_repo() {
        let dir = tempfile::tempdir().unwrap();
        let p = setup(dir.path());
        let parent = mkdir(dir.path(), "parent");
        let c = create(&p, &parent, "neuf", "").await.unwrap();
        assert!(!c.already_known);
        let target = parent.join("neuf");
        sh_git(&target, &["rev-parse", "HEAD"]);
        let pr = project(&p, &c.id);
        assert_eq!((pr.name.as_str(), pr.kind.as_str()), ("neuf", "git"));
        let ck = checkout_of(&p, &c.id);
        assert_eq!(ck.setup_method, "provisioned");
        assert_eq!(path_key(Path::new(&ck.path)), path_key(&target));
        // `git init` de Nyris : approuvé dès sa création (spec J5 §5.2).
        let trust = p.scm.trust_of(&ck.id).expect("relevé à la création");
        assert!(trust.approved);
        let hashes = p
            .db()
            .trust_hashes(&ck.id, &ck.id, crate::scm::GIT_CHECKOUT);
        assert_eq!(hashes.unwrap(), [trust.hash]);
        let c = create(&p, &parent, "dossier", "folder").await.unwrap();
        assert_eq!(project(&p, &c.id).kind, "folder");
        assert!(!parent.join("dossier/.git").exists());
        let e = create(&p, &parent, "x", "svn").await.unwrap_err();
        assert_eq!(e.code, "invalid_argument");
    }

    #[tokio::test]
    async fn create_refuses_bad_names() {
        let dir = tempfile::tempdir().unwrap();
        let p = setup(dir.path());
        let parent = mkdir(dir.path(), "parent");
        for name in ["", "  ", "a/b", r"a\b", ".", ".."] {
            let e = create(&p, &parent, name, "").await.unwrap_err();
            assert_eq!(e.code, "invalid_name", "{name:?}");
        }
        assert_eq!(std::fs::read_dir(&parent).unwrap().count(), 0);
        assert!(p.db().projects().unwrap().is_empty());
        let e = create(&p, &dir.path().join("absent"), "x", "")
            .await
            .unwrap_err();
        assert_eq!(e.code, "not_found");
    }

    #[tokio::test]
    async fn create_target_rules() {
        let dir = tempfile::tempdir().unwrap();
        let p = setup(dir.path());
        let parent = mkdir(dir.path(), "parent");
        let full = mkdir(&parent, "plein");
        std::fs::write(full.join("f"), "garde").unwrap();
        let e = create(&p, &parent, "plein", "").await.unwrap_err();
        assert_eq!(e.code, "target_not_empty");
        assert_eq!(std::fs::read_to_string(full.join("f")).unwrap(), "garde");
        assert!(!full.join(".git").exists());
        std::fs::write(parent.join("fichier"), "x").unwrap();
        let e = create(&p, &parent, "fichier", "").await.unwrap_err();
        assert_eq!(e.code, "target_not_empty");
        // Lien pendant : `create_dir` échoue en `AlreadyExists`, sans projet gagnant.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(parent.join("absent"), parent.join("pendant")).unwrap();
            let e = create(&p, &parent, "pendant", "").await.unwrap_err();
            assert_eq!(e.code, "target_not_empty");
        }
        mkdir(&parent, "vide");
        let first = create(&p, &parent, "vide", "").await.unwrap();
        assert!(!first.already_known);
        let again = create(&p, &parent, "vide", "").await.unwrap();
        assert_eq!(again.id, first.id);
        assert!(again.already_known);
    }

    /// Configuration sans identité : `useConfigOnly` interdit à git de la deviner.
    fn no_identity(dir: &Path) {
        let config = dir.join("noid.gitconfig");
        std::fs::write(&config, "[user]\n\tuseConfigOnly = true\n").unwrap();
        set_env(vec![
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
            ("GIT_CONFIG_GLOBAL".into(), config.display().to_string()),
        ]);
    }

    #[tokio::test]
    async fn create_without_identity_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        no_identity(dir.path());
        let parent = mkdir(dir.path(), "parent");
        let e = create(&p, &parent, "neuf", "").await.unwrap_err();
        assert_eq!(e.code, "git_identity_missing");
        assert!(!parent.join("neuf").exists());
        let empty = mkdir(&parent, "vide");
        let e = create(&p, &parent, "vide", "git").await.unwrap_err();
        assert_eq!(e.code, "git_identity_missing");
        assert!(empty.is_dir() && !empty.join(".git").exists());
        assert!(p.db().projects().unwrap().is_empty());
    }

    /// Parent dans un dépôt qui a sa propre identité : `git var` passe, puis le commit du dépôt neuf
    /// échoue faute d'identité (Orca `repository-git-init.ts:34`) : `git_identity_missing`, rien gardé.
    #[tokio::test]
    async fn commit_without_identity_is_git_identity_missing() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let parent = repo(dir.path());
        sh_git(&parent, &["config", "user.name", "Local"]);
        sh_git(&parent, &["config", "user.email", "local@example.invalid"]);
        no_identity(dir.path());
        let e = create(&p, &parent, "neuf", "").await.unwrap_err();
        assert_eq!(e.code, "git_identity_missing", "{}", e.message);
        assert!(!parent.join("neuf").exists());
        assert!(p.db().projects().unwrap().is_empty());
    }

    /// Échec après `git init` (crochet `pre-commit` qui refuse) : dossier créé retiré ; dossier vide
    /// préexistant gardé, son `.git` retiré.
    #[cfg(unix)]
    #[tokio::test]
    async fn create_rolls_back_failed_commit() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let hooks = mkdir(dir.path(), "hooks");
        let hook = hooks.join("pre-commit");
        std::fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut env = isolated_env(dir.path());
        env.push(("GIT_CONFIG_COUNT".into(), "1".into()));
        env.push(("GIT_CONFIG_KEY_0".into(), "core.hooksPath".into()));
        env.push(("GIT_CONFIG_VALUE_0".into(), hooks.display().to_string()));
        set_env(env);
        let parent = mkdir(dir.path(), "parent");
        let e = create(&p, &parent, "neuf", "").await.unwrap_err();
        assert_eq!(e.code, "git_failed");
        assert!(!parent.join("neuf").exists());
        let empty = mkdir(&parent, "vide");
        create(&p, &parent, "vide", "").await.unwrap_err();
        assert!(empty.is_dir() && !empty.join(".git").exists());
        assert!(p.db().projects().unwrap().is_empty());
    }

    #[tokio::test]
    async fn remove_project_keeps_disk() {
        let dir = tempfile::tempdir().unwrap();
        let p = setup(dir.path());
        let repo = repo(dir.path());
        let other = mkdir(dir.path(), "autre");
        let c = add(&p, &repo, false).await.unwrap();
        let kept = add(&p, &other, true).await.unwrap();
        let ck = checkout_of(&p, &c.id);
        let ids: Vec<String> = workspaces_of(&p, &ck.id)
            .into_iter()
            .map(|w| w.id)
            .collect();
        let kept_ws = workspaces_of(&p, &checkout_of(&p, &kept.id).id)[0]
            .id
            .clone();
        {
            let db = p.db();
            for id in ids.iter().chain([&kept_ws]) {
                db.layout_set(&format!("ws:{id}"), "{}", None)
                    .unwrap()
                    .unwrap();
            }
            db.meta_set("active_workspace", Some(&ids[0])).unwrap();
        }
        let mut events = p.events();
        assert_eq!(remove(&p, &c.id).unwrap(), ids);
        let db = p.db();
        assert!(db.projects().unwrap().iter().all(|r| r.id != c.id));
        assert!(db.checkouts().unwrap().iter().all(|r| r.id != ck.id));
        assert_eq!(db.layout_get(&format!("ws:{}", ids[0])).unwrap().1, 0);
        assert_eq!(db.layout_get(&format!("ws:{kept_ws}")).unwrap().1, 1);
        assert_eq!(db.meta_get("active_workspace").unwrap(), None);
        drop(db);
        assert!(repo.join(".git").exists());
        assert!(!p.git.lock().unwrap().contains_key(&ids[0]));
        assert!(matches!(
            events.try_recv().unwrap().kind,
            Some(v1::event::Kind::ProjectsChanged(_))
        ));
        assert_eq!(remove(&p, &c.id).unwrap_err().code, "unknown_project");
    }

    /// La veille a déjà écrit une ligne `external` au chemin de la racine : la ligne est adoptée.
    #[test]
    fn root_row_adopts_watcher_row() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let root = dir.path().display().to_string();
        let ck = CheckoutRow {
            id: "ck-adopt-race".into(),
            project_id: "p-adopt-race".into(),
            host_id: "local".into(),
            path: root.clone(),
            setup_method: "imported-existing-folder".into(),
            ..Default::default()
        };
        let db = p.db();
        db.project_upsert(&ProjectRow {
            id: "p-adopt-race".into(),
            name: "x".into(),
            kind: "git".into(),
            ..Default::default()
        })
        .unwrap();
        db.checkout_upsert(&ck).unwrap();
        db.workspace_upsert(&WorkspaceRow {
            id: "w-veille".into(),
            checkout_id: Some(ck.id.clone()),
            path: format!("{root}/"),
            kind: "main".into(),
            instance_id: "i".into(),
            origin: "external".into(),
            ..Default::default()
        })
        .unwrap();
        write_root(&db, &ck, "main").unwrap();
        let rows = db.workspaces().unwrap();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            (rows[0].id.as_str(), rows[0].origin.as_str()),
            ("w-veille", "nyris")
        );
    }

    /// La tâche 6 lance ces futurs sur le runtime : ils doivent être `Send`.
    #[test]
    fn futures_are_send() {
        fn send<F: Send>(_: F) {}
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        send(add(&p, dir.path(), false));
        send(create(&p, dir.path(), "x", ""));
    }
}
