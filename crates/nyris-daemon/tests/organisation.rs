//! Organisation de la barre de bout en bout (J3d) : parcours de dossier sur un vrai démon (lancé par
//! le test, git isolé, `HOME` au dossier du test) et un vrai pty-host (tué par son PID).

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nyris_daemon::db::{self, Db, GroupRow, WorkspaceRow};
use nyris_protocol::v1::{self, ClientKind, request::Method, response};
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, Connection, connect};

/// Dossier temporaire, pty-host lancé par le test et démon (copié de `tests/projects.rs`, C11) ;
/// démon arrêté, puis pty-host tué par son PID, à la destruction.
struct Home {
    daemon: Option<common::Proc>,
    paths: Paths,
    _host: common::Proc,
    _dir: tempfile::TempDir,
}

impl Home {
    async fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().to_path_buf()).unwrap();
        let host = common::launch_host(&paths).await;
        Home {
            daemon: None,
            paths,
            _host: host,
            _dir: dir,
        }
    }

    /// Démon lancé par le test : git isolé (`<dossier du test>/gitconfig`, sans identité héritée),
    /// `HOME` et `USERPROFILE` au dossier du test, sans `XDG_CONFIG_HOME` (C11).
    async fn desktop_git(&mut self) -> Connection {
        // Réveillé à chaque changement du dossier du démon (jeton, socket), pas à intervalle fixe.
        let (tx, mut changed) = tokio::sync::mpsc::unbounded_channel();
        let mut watcher = notify::recommended_watcher(move |_: notify::Result<notify::Event>| {
            let _ = tx.send(());
        })
        .unwrap();
        notify::Watcher::watch(
            &mut watcher,
            &self.paths.runtime_dir,
            notify::RecursiveMode::NonRecursive,
        )
        .unwrap();
        let mut cmd = Command::new(common::daemon_bin());
        for var in common::test_git::IDENTITY_VARS {
            cmd.env_remove(var);
        }
        let child = cmd
            .envs(common::test_git::isolated_env(self._dir.path()))
            .env("NYRIS_HOME", &self.paths.data_dir)
            .env("HOME", self._dir.path())
            .env("USERPROFILE", self._dir.path())
            .env_remove("XDG_CONFIG_HOME")
            .current_dir(&self.paths.data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        self.daemon = Some(common::Proc(child));
        let deadline = Instant::now() + common::GUARD;
        loop {
            if let Ok(conn) = connect(&self.paths, ClientKind::Desktop).await {
                return conn;
            }
            assert!(Instant::now() < deadline, "démon pas prêt");
            // Garde : l'écoute peut suivre le dernier changement vu.
            let _ = tokio::time::timeout(Duration::from_millis(500), changed.recv()).await;
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        common::stop_daemons(&self.paths);
    }
}

/// Écrit dans la base de `paths` avant le lancement du démon.
fn seed(paths: &Paths, f: impl FnOnce(&Db)) {
    f(&db::open(&paths.db_path).unwrap());
}

/// Dossier des dépôts du test, git isolé.
fn repos() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    common::test_git::isolated_env(dir.path());
    dir
}

/// Dépôt `root/rel` (un commit vide).
fn repo(root: &Path, rel: &str) -> PathBuf {
    let path = root.join(rel);
    std::fs::create_dir_all(&path).unwrap();
    common::git(&path, &["init", "-q", "-b", "main"]);
    common::git(
        &path,
        &["commit", "-q", "--allow-empty", "--no-verify", "-m", "init"],
    );
    path
}

async fn scan(
    conn: &Connection,
    path: &str,
    dry_run: bool,
    as_group: bool,
) -> Result<v1::FolderScan, ClientError> {
    let req = v1::ScanFolder {
        path: path.into(),
        dry_run,
        as_group,
        group_id: String::new(),
    };
    conn.scan_folder(req).await
}

async fn snapshot(conn: &Connection) -> v1::ProjectSnapshot {
    match conn.request(Method::ProjectList(v1::ProjectList {})).await {
        Ok(response::Result::ProjectSnapshot(s)) => s,
        other => panic!("ProjectSnapshot attendu : {other:?}"),
    }
}

fn code<T: std::fmt::Debug>(r: Result<T, ClientError>) -> String {
    match r {
        Err(ClientError::Daemon(e)) => e.code,
        other => panic!("erreur du démon attendue : {other:?}"),
    }
}

fn same_dir(a: &str, b: &Path) -> bool {
    std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok()
}

/// Espaces dossier de groupe au chemin `root`.
fn root_spaces<'a>(s: &'a v1::ProjectSnapshot, root: &Path) -> Vec<&'a v1::Workspace> {
    s.workspaces
        .iter()
        .filter(|w| w.kind == "folder" && !w.group_id.is_empty() && same_dir(&w.path, root))
        .collect()
}

fn names(s: &v1::ProjectSnapshot, group: &str) -> Vec<String> {
    let mut names: Vec<String> = s
        .projects
        .iter()
        .filter(|p| p.group_id == group)
        .map(|p| p.name.clone())
        .collect();
    names.sort();
    names
}

/// À blanc : les dépôts, rien d'écrit. Puis 3 dépôts → 3 projets dans un groupe `folder-scan` au
/// nom du dossier, un espace `folder` au chemin de la racine. Chemin relatif ou absent : refusé.
#[tokio::test]
async fn scan_as_group_adds_projects_and_root_space() {
    let mut home = Home::new().await;
    let dir = repos();
    let root = dir.path().join("travail");
    for rel in ["a", "b", "x/c"] {
        repo(&root, rel);
    }
    let conn = home.desktop_git().await;
    let path = root.to_string_lossy().into_owned();

    let dry = scan(&conn, &path, true, true).await.unwrap();
    let expected: Vec<String> = ["a", "b", "x/c"]
        .iter()
        // Composant par composant : `\` sous Windows, comme le démon.
        .map(|r| r.split('/').fold(root.clone(), |p, c| p.join(c)))
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    assert_eq!((dry.repos, dry.truncated), (expected.clone(), false));
    assert!(dry.added.is_empty() && dry.group_id.is_empty());
    assert!(snapshot(&conn).await.projects.is_empty());

    let done = scan(&conn, &path, false, true).await.unwrap();
    assert_eq!(done.added, expected);
    assert!(done.warnings.is_empty(), "{:?}", done.warnings);
    let s = snapshot(&conn).await;
    let g = s.groups.iter().find(|g| g.id == done.group_id).unwrap();
    assert_eq!(
        (
            g.name.as_str(),
            g.created_from.as_str(),
            g.parent_group_id.as_str()
        ),
        ("travail", "folder-scan", "")
    );
    assert!(same_dir(&g.path, &root));
    assert_eq!(names(&s, &g.id), ["a", "b", "c"]);
    let spaces = root_spaces(&s, &root);
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0].group_id, g.id);

    assert_eq!(code(scan(&conn, "", true, false).await), "invalid_argument");
    assert_eq!(
        code(scan(&conn, "rel/x", true, false).await),
        "invalid_argument"
    );
    let absent = root.join("absent").to_string_lossy().into_owned();
    assert_eq!(code(scan(&conn, &absent, true, false).await), "not_found");
}

/// Réanalyse par `<racine>/`, puis par un lien vers la racine (Review Focus 3) : même groupe, rien
/// de rajouté, un seul groupe et un seul espace racine ; un dépôt nouveau entre dans ce groupe.
#[tokio::test]
async fn rescan_reuses_group_by_path_key() {
    let mut home = Home::new().await;
    let dir = repos();
    let root = dir.path().join("travail");
    repo(&root, "a");
    let conn = home.desktop_git().await;
    let path = root.to_string_lossy().into_owned();
    let first = scan(&conn, &path, false, true).await.unwrap();

    let slash = format!("{path}{}", std::path::MAIN_SEPARATOR);
    let again = scan(&conn, &slash, false, true).await.unwrap();
    assert_eq!(again.group_id, first.group_id);
    assert!(again.added.is_empty(), "{:?}", again.added);

    repo(&root, "b");
    #[cfg(unix)]
    let via = {
        let link = dir.path().join("lien");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        link.to_string_lossy().into_owned()
    };
    #[cfg(not(unix))]
    let via = path.clone();
    let third = scan(&conn, &via, false, true).await.unwrap();
    assert_eq!(third.group_id, first.group_id);
    assert_eq!(third.added.len(), 1, "{:?}", third.added);
    let s = snapshot(&conn).await;
    assert_eq!(s.groups.len(), 1);
    assert_eq!(names(&s, &first.group_id), ["a", "b"]);
    assert_eq!(root_spaces(&s, &root).len(), 1);

    // Rangé sous un autre groupe depuis : « Réanalyser le dossier » le reprend encore.
    let parent = conn
        .group_update(v1::GroupUpdate {
            name: Some("Clients".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    conn.group_update(v1::GroupUpdate {
        group_id: first.group_id.clone(),
        parent_group_id: Some(parent.id),
        ..Default::default()
    })
    .await
    .unwrap();
    let nested = scan(&conn, &path, false, true).await.unwrap();
    assert_eq!(nested.group_id, first.group_id);
    let s = snapshot(&conn).await;
    assert_eq!(s.groups.len(), 2);
    assert_eq!(root_spaces(&s, &root).len(), 1);
}

/// Groupe importé d'Orca adossé au même dossier (C10) : repris, son espace dossier aussi.
#[tokio::test]
async fn rescan_reuses_imported_group() {
    let mut home = Home::new().await;
    let dir = repos();
    let root = dir.path().join("travail");
    repo(&root, "a");
    let path = root.to_string_lossy().into_owned();
    seed(&home.paths, |db| {
        db.group_upsert(&GroupRow {
            id: "g-orca".into(),
            name: "Travail".into(),
            path: Some(path.clone()),
            created_from: "orca".into(),
            ..Default::default()
        })
        .unwrap();
        db.workspace_upsert(&WorkspaceRow {
            id: "w-orca".into(),
            group_id: Some("g-orca".into()),
            path: path.clone(),
            kind: "folder".into(),
            instance_id: "w-orca-i".into(),
            origin: "orca".into(),
            ..Default::default()
        })
        .unwrap();
    });
    let conn = home.desktop_git().await;
    let done = scan(&conn, &path, false, true).await.unwrap();
    assert_eq!(done.group_id, "g-orca");
    let s = snapshot(&conn).await;
    assert_eq!(s.groups.len(), 1);
    assert_eq!(names(&s, "g-orca"), ["a"]);
    let spaces = root_spaces(&s, &root);
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0].id, "w-orca");
}

/// « Réanalyser le dossier » sur un groupe rangé sous un autre, quand un groupe de la racine a le
/// même dossier : les dépôts nouveaux vont dans le groupe visé (`group_id`). Groupe inconnu : refusé.
#[tokio::test]
async fn rescan_files_into_the_clicked_group() {
    let mut home = Home::new().await;
    let dir = repos();
    let root = dir.path().join("travail");
    repo(&root, "a");
    let path = root.to_string_lossy().into_owned();
    seed(&home.paths, |db| {
        for (id, parent) in [
            ("g-top", None),
            ("g-parent", None),
            ("g-nested", Some("g-parent")),
        ] {
            db.group_upsert(&GroupRow {
                id: id.into(),
                name: id.into(),
                parent_group_id: parent.map(Into::into),
                path: (id != "g-parent").then(|| path.clone()),
                created_from: "folder-scan".into(),
                ..Default::default()
            })
            .unwrap();
        }
    });
    let conn = home.desktop_git().await;
    let rescan = |group_id: &str| {
        conn.scan_folder(v1::ScanFolder {
            path: path.clone(),
            dry_run: false,
            as_group: true,
            group_id: group_id.into(),
        })
    };
    let done = rescan("g-nested").await.unwrap();
    assert_eq!(done.group_id, "g-nested");
    let s = snapshot(&conn).await;
    assert_eq!(names(&s, "g-nested"), ["a"]);
    assert!(names(&s, "g-top").is_empty());
    assert_eq!(code(rescan("inconnu").await), "unknown_group");
}

/// Projet déjà déclaré et rangé ailleurs : ni déplacé ni dupliqué ; les autres entrent au groupe.
#[tokio::test]
async fn known_project_left_alone() {
    let mut home = Home::new().await;
    let dir = repos();
    let root = dir.path().join("travail");
    let known = repo(&root, "a");
    repo(&root, "b");
    let conn = home.desktop_git().await;
    let created = conn
        .project_add(&known.to_string_lossy(), false)
        .await
        .unwrap();
    let other = conn
        .group_update(v1::GroupUpdate {
            name: Some("Ailleurs".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    conn.project_update(v1::ProjectUpdate {
        project_id: created.id.clone(),
        group_id: Some(other.id.clone()),
        ..Default::default()
    })
    .await
    .unwrap();

    let path = root.to_string_lossy().into_owned();
    let done = scan(&conn, &path, false, true).await.unwrap();
    assert_eq!(done.added, [root.join("b").to_string_lossy().into_owned()]);
    let s = snapshot(&conn).await;
    assert_eq!(s.projects.len(), 2);
    assert_eq!(names(&s, &other.id), ["a"]);
    assert_eq!(names(&s, &done.group_id), ["b"]);
}
