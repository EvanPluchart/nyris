//! Projets du démon de bout en bout : vrai pty-host lancé par le test (tué par son PID), vrai démon
//! (arrêté à la fin). La base est semée avant le lancement du démon.

mod common;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nyris_daemon::db::{self, CheckoutRow, Db, GroupRow, ProjectRow, WorkspaceRow};
use nyris_protocol::v1::{self, ClientKind, request::Method, response};
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, Connection, connect, ensure_daemon_with};
use tokio::sync::broadcast;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(15);

/// Dossier temporaire, pty-host lancé par le test et démon ; démon arrêté, puis pty-host tué par son
/// PID, à la destruction.
struct Home {
    /// Démon lancé par `desktop_git`, s'il y en a un.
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

    async fn desktop(&self) -> Connection {
        ensure_daemon_with(&self.paths, ClientKind::Desktop, common::daemon_bin())
            .await
            .unwrap()
    }

    /// Démon lancé par le test avec l'environnement git isolé (`<dossier du test>/gitconfig`, sans
    /// identité héritée) : ses appels à git ne lisent rien de la configuration du propriétaire.
    async fn desktop_git(&mut self) -> Connection {
        let mut cmd = Command::new(common::daemon_bin());
        for var in common::test_git::IDENTITY_VARS {
            cmd.env_remove(var);
        }
        let child = cmd
            .envs(common::test_git::isolated_env(self._dir.path()))
            .env("NYRIS_HOME", &self.paths.data_dir)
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
            tokio::time::sleep(Duration::from_millis(50)).await;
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

/// Un groupe `g` et son espace dossier `id` au dossier `path`.
fn seed_folder_workspace(db: &Db, id: &str, path: &str) {
    db.group_upsert(&GroupRow {
        id: "g".into(),
        name: "G".into(),
        created_from: "manual".into(),
        ..Default::default()
    })
    .unwrap();
    db.workspace_upsert(&WorkspaceRow {
        id: id.into(),
        group_id: Some("g".into()),
        path: path.into(),
        kind: "folder".into(),
        instance_id: format!("{id}-i"),
        origin: "nyris".into(),
        ..Default::default()
    })
    .unwrap();
}

fn code(r: Result<impl std::fmt::Debug, ClientError>) -> String {
    match r {
        Err(ClientError::Daemon(e)) => e.code,
        other => panic!("erreur du démon attendue : {other:?}"),
    }
}

#[tokio::test]
async fn hello_ack_announces_project_caps() {
    let home = Home::new().await;
    let conn = home.desktop().await;
    assert!(conn.supports(nyris_protocol::CAP_PROJECT));
    assert!(conn.supports(nyris_protocol::CAP_LAYOUT_WORKSPACE));
}

#[tokio::test]
async fn project_list_on_fresh_daemon() {
    let home = Home::new().await;
    let conn = home.desktop().await;
    let got = conn
        .request(Method::ProjectList(v1::ProjectList {}))
        .await
        .unwrap();
    let response::Result::ProjectSnapshot(snapshot) = got else {
        panic!("ProjectSnapshot attendu : {got:?}");
    };
    assert!(snapshot.groups.is_empty() && snapshot.projects.is_empty());
    assert!(snapshot.workspaces.is_empty());
    assert_eq!(snapshot.active_workspace_id, "");
}

#[tokio::test]
async fn workspace_layout_needs_existing_workspace() {
    let home = Home::new().await;
    seed(&home.paths, |db| {
        seed_folder_workspace(db, "w1", "/nulle-part/g");
        let mut gone = db.workspace("w1").unwrap().unwrap();
        gone.id = "w2".into();
        gone.instance_id = "w2-i".into();
        gone.gone_at = Some(1);
        db.workspace_upsert(&gone).unwrap();
    });
    let conn = home.desktop().await;
    // Espace disparu : sa disposition reste lisible et inscriptible (« Oublier » la retire).
    assert_eq!(conn.layout_set_in("ws:w2", "g", None).await.unwrap(), 1);
    assert_eq!(conn.layout_get_in("ws:w2").await.unwrap().tree_json, "g");
    assert_eq!(
        code(conn.layout_set_in("ws:nope", "x", None).await),
        "unknown_workspace"
    );
    assert_eq!(
        code(conn.layout_get_in("ws:nope").await),
        "unknown_workspace"
    );
    assert_eq!(conn.layout_set_in("ws:w1", "t", None).await.unwrap(), 1);
    let layout = conn.layout_get_in("ws:w1").await.unwrap();
    assert_eq!((layout.tree_json.as_str(), layout.version), ("t", 1));
    assert_eq!(
        conn.layout_set_in("ui.sidebar", "s", None).await.unwrap(),
        1
    );
    assert_eq!(
        code(conn.layout_set_in("Ui.sidebar", "s", None).await),
        "invalid_name"
    );
}

/// Client qui n'annonce que `layout.named.v1` : ni `ui.sidebar` ni `ws:*` ne lui parviennent ; `main`,
/// écrit en dernier, est le premier `LayoutChanged` reçu.
#[tokio::test]
async fn old_client_never_sees_workspace_layouts() {
    use nyris_protocol::v1::{Envelope, envelope::Kind, hello::Auth};
    let home = Home::new().await;
    seed(&home.paths, |db| {
        seed_folder_workspace(db, "w1", "/nulle-part/g")
    });
    let conn = home.desktop().await;
    let mut old = nyris_runtime::client::open(&home.paths.endpoint().unwrap())
        .await
        .unwrap();
    let token = nyris_runtime::token::read(&home.paths.token_path()).unwrap();
    let hello = Kind::Hello(v1::Hello {
        protocol_version: nyris_protocol::PROTOCOL_VERSION,
        client_kind: ClientKind::Desktop as i32,
        client_version: "j2c2".into(),
        capabilities: vec![nyris_protocol::CAP_LAYOUT_NAMED.into()],
        auth: Some(Auth::LocalToken(token.to_vec())),
    });
    nyris_protocol::write_frame(&mut old, &Envelope { kind: Some(hello) })
        .await
        .unwrap();
    let mut recv = async || {
        timeout(WAIT, nyris_protocol::read_frame::<_, Envelope>(&mut old))
            .await
            .expect("trame attendue")
            .unwrap()
            .expect("connexion fermée")
            .kind
    };
    assert!(matches!(recv().await, Some(Kind::HelloAck(_))));
    conn.layout_set_in("ui.sidebar", "s", None).await.unwrap();
    conn.layout_set_in("ws:w1", "w", None).await.unwrap();
    conn.layout_set_in("main", "m", None).await.unwrap();
    let changed = loop {
        if let Some(Kind::Event(v1::Event {
            kind: Some(v1::event::Kind::LayoutChanged(l)),
        })) = recv().await
        {
            break l;
        }
    };
    assert_eq!(
        (changed.tree_json.as_str(), changed.name.as_str()),
        ("m", "main")
    );
}

/// Terminal de l'espace `workspace`, `cwd` vide.
fn in_workspace(workspace: &str) -> v1::TerminalCreate {
    let argv: &[&str] = if cfg!(windows) {
        &["cmd", "/d"]
    } else {
        &["sh"]
    };
    v1::TerminalCreate {
        argv: argv.iter().map(|&a| a.into()).collect(),
        cols: 80,
        rows: 24,
        workspace_id: workspace.into(),
        ..Default::default()
    }
}

fn same_dir(a: &str, b: &std::path::Path) -> bool {
    std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok()
}

/// Espace semé au dossier `P` : un terminal créé sans `cwd` y démarre, `background`, rattaché à
/// l'espace (un client J2 ne l'adopte donc jamais dans sa principale).
#[tokio::test]
async fn workspace_terminal_is_background_in_workspace_dir() {
    let home = Home::new().await;
    let p = tempfile::tempdir().unwrap();
    seed(&home.paths, |db| {
        seed_folder_workspace(db, "w1", &p.path().to_string_lossy())
    });
    let conn = home.desktop().await;
    let id = conn.terminal_create(in_workspace("w1")).await.unwrap();
    let list = conn.terminal_list().await.unwrap();
    let t = list.iter().find(|t| t.terminal_id == id).unwrap();
    assert!(t.background);
    assert_eq!(t.workspace_id, "w1");
    assert!(
        same_dir(&t.cwd, p.path()),
        "{} ≠ {}",
        t.cwd,
        p.path().display()
    );
}

#[tokio::test]
async fn unknown_workspace_terminal_refused() {
    let home = Home::new().await;
    let conn = home.desktop().await;
    assert_eq!(
        code(conn.terminal_create(in_workspace("nope")).await),
        "unknown_workspace"
    );
    assert!(conn.terminal_list().await.unwrap().is_empty());
}

/// Démon arrêté puis relancé (même pty-host) : le terminal garde son espace.
#[tokio::test]
async fn workspace_terminal_survives_daemon_restart() {
    let home = Home::new().await;
    let p = tempfile::tempdir().unwrap();
    seed(&home.paths, |db| {
        seed_folder_workspace(db, "w1", &p.path().to_string_lossy())
    });
    let conn = home.desktop().await;
    let id = conn.terminal_create(in_workspace("w1")).await.unwrap();
    conn.shutdown().await.unwrap();
    let conn = home.desktop().await;
    let list = conn.terminal_list().await.unwrap();
    let t = list.iter().find(|t| t.terminal_id == id).unwrap();
    assert_eq!((t.workspace_id.as_str(), t.background), ("w1", true));
}

/// Espace au dossier disparu, `cwd` vide : le terminal démarre dans le dossier personnel (repli de J2
/// pour un dossier absent), jamais dans le dossier disparu.
#[tokio::test]
async fn workspace_terminal_in_gone_dir_starts_at_home() {
    let p = tempfile::tempdir().unwrap();
    let gone = p.path().join("disparu");
    let home = Home::new().await;
    seed(&home.paths, |db| {
        seed_folder_workspace(db, "w1", &gone.to_string_lossy())
    });
    let conn = home.desktop().await;
    let id = conn.terminal_create(in_workspace("w1")).await.unwrap();
    let list = conn.terminal_list().await.unwrap();
    let t = list.iter().find(|t| t.terminal_id == id).unwrap();
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let user_home = std::env::var(var).unwrap();
    assert!(
        same_dir(&t.cwd, std::path::Path::new(&user_home)),
        "{} au lieu du dossier personnel",
        t.cwd
    );
    assert_eq!(t.workspace_id, "w1");
}

async fn snapshot(conn: &Connection) -> v1::ProjectSnapshot {
    match conn.request(Method::ProjectList(v1::ProjectList {})).await {
        Ok(response::Result::ProjectSnapshot(s)) => s,
        other => panic!("ProjectSnapshot attendu : {other:?}"),
    }
}

/// Prochain `ProjectsChanged` reçu (sa révision).
async fn projects_changed(events: &mut broadcast::Receiver<v1::Event>) -> u64 {
    timeout(WAIT, async {
        loop {
            if let Ok(v1::Event {
                kind: Some(v1::event::Kind::ProjectsChanged(c)),
            }) = events.recv().await
            {
                return c.revision;
            }
        }
    })
    .await
    .expect("ProjectsChanged attendu")
}

/// Instantané qui vérifie `ok`, relu à chaque `ProjectsChanged` (abonné avant la première lecture).
async fn snapshot_until(
    conn: &Connection,
    ok: impl Fn(&v1::ProjectSnapshot) -> bool,
) -> v1::ProjectSnapshot {
    let mut events = conn.events();
    loop {
        let s = snapshot(conn).await;
        if ok(&s) {
            return s;
        }
        projects_changed(&mut events).await;
    }
}

async fn add_project(conn: &Connection, path: &Path) -> v1::Created {
    let add = v1::ProjectAdd {
        path: path.to_string_lossy().into_owned(),
        as_folder: false,
    };
    match conn.request(Method::ProjectAdd(add)).await {
        Ok(response::Result::Created(c)) => c,
        other => panic!("Created attendu : {other:?}"),
    }
}

/// Requêtes brutes : chaque mutation répond (`Created`, `Ok`) puis publie `ProjectsChanged`, et
/// l'instantané la montre.
#[tokio::test]
async fn mutations_publish_projects_changed() {
    let mut home = Home::new().await;
    let repos = tempfile::tempdir().unwrap();
    let repo = common::git_repo(repos.path());
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let created = add_project(&conn, &repo).await;
    assert!(!created.already_known);
    let first = projects_changed(&mut events).await;
    let s = snapshot(&conn).await;
    let p = s.projects.iter().find(|p| p.id == created.id).unwrap();
    assert_eq!((p.name.as_str(), p.kind.as_str()), ("repo", "git"));
    let main = s.workspaces.iter().find(|w| w.kind == "main").unwrap();
    assert_eq!(
        (main.project_id.as_str(), main.branch.as_str()),
        (p.id.as_str(), "main")
    );
    // Groupe créé, projet déplacé dedans.
    let group = v1::GroupUpdate {
        name: Some("G".into()),
        ..Default::default()
    };
    let Ok(response::Result::Created(g)) = conn.request(Method::GroupUpdate(group)).await else {
        panic!("Created attendu");
    };
    assert!(projects_changed(&mut events).await > first);
    let update = v1::ProjectUpdate {
        project_id: created.id.clone(),
        group_id: Some(g.id.clone()),
        ..Default::default()
    };
    let done = conn.request(Method::ProjectUpdate(update)).await.unwrap();
    assert!(matches!(done, response::Result::Ok(_)), "{done:?}");
    projects_changed(&mut events).await;
    let s = snapshot(&conn).await;
    assert_eq!(s.groups.len(), 1);
    assert_eq!(s.projects[0].group_id, g.id);
    // Relecture : d'un projet, de tous ; un projet inconnu est refusé.
    let refresh = |project_id: &str| {
        conn.request(Method::ProjectRefresh(v1::ProjectRefresh {
            project_id: project_id.into(),
        }))
    };
    assert!(matches!(
        refresh(&created.id).await,
        Ok(response::Result::Ok(_))
    ));
    assert!(matches!(refresh("").await, Ok(response::Result::Ok(_))));
    assert_eq!(code(refresh("nope").await), "unknown_project");
}

/// `ProjectRemove` ferme le terminal de l'espace principal (sorti, puis oublié) et laisse le dossier.
#[tokio::test]
async fn project_remove_closes_workspace_terminals() {
    let mut home = Home::new().await;
    let repos = tempfile::tempdir().unwrap();
    let repo = common::git_repo(repos.path());
    let conn = home.desktop_git().await;
    let created = add_project(&conn, &repo).await;
    let s = snapshot(&conn).await;
    let main = s.workspaces.iter().find(|w| w.kind == "main").unwrap();
    let mut events = conn.events();
    let id = conn.terminal_create(in_workspace(&main.id)).await.unwrap();
    let s = snapshot_until(&conn, |s| {
        s.workspaces.iter().any(|w| w.live_terminals == 1)
    })
    .await;
    assert_eq!(s.workspaces[0].id, main.id);
    let remove = v1::ProjectRemove {
        project_id: created.id,
    };
    let done = conn.request(Method::ProjectRemove(remove)).await.unwrap();
    assert!(matches!(done, response::Result::Ok(_)), "{done:?}");
    timeout(WAIT, async {
        loop {
            if let Ok(v1::Event {
                kind: Some(v1::event::Kind::TerminalExited(e)),
            }) = events.recv().await
                && e.terminal_id == id
            {
                return;
            }
        }
    })
    .await
    .expect("TerminalExited attendu");
    // Oubli une fois la sortie accusée par le pty-host.
    let deadline = Instant::now() + common::GUARD;
    while conn
        .terminal_list()
        .await
        .unwrap()
        .iter()
        .any(|t| t.terminal_id == id)
    {
        assert!(Instant::now() < deadline, "terminal {id} toujours connu");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let s = snapshot(&conn).await;
    assert!(s.projects.is_empty() && s.workspaces.is_empty());
    assert!(repo.join(".git").is_dir(), "le dépôt reste sur le disque");
}

/// Base semée avec un dépôt qui a un worktree lié, sans espace : au lancement, la veille relit tout
/// et trouve les deux, branches comprises.
#[tokio::test]
async fn startup_refresh_discovers_worktrees() {
    let mut home = Home::new().await;
    let repos = tempfile::tempdir().unwrap();
    let repo = common::git_repo(repos.path());
    let linked = repos.path().join("lie");
    common::git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            &linked.to_string_lossy(),
        ],
    );
    seed(&home.paths, |db| {
        db.project_upsert(&ProjectRow {
            id: "p".into(),
            name: "repo".into(),
            kind: "git".into(),
            badge_color: "#8b5cf6".into(),
            ..Default::default()
        })
        .unwrap();
        db.checkout_upsert(&CheckoutRow {
            id: "c".into(),
            project_id: "p".into(),
            host_id: "local".into(),
            path: repo.to_string_lossy().into_owned(),
            setup_method: "imported-existing-folder".into(),
            ..Default::default()
        })
        .unwrap();
    });
    let conn = home.desktop_git().await;
    let s = snapshot_until(&conn, |s| {
        s.workspaces.len() == 2 && s.workspaces.iter().all(|w| !w.branch.is_empty())
    })
    .await;
    let mut branches: Vec<&str> = s.workspaces.iter().map(|w| w.branch.as_str()).collect();
    branches.sort_unstable();
    assert_eq!(branches, ["feature", "main"]);
    assert!(s.workspaces.iter().all(|w| w.project_id == "p"));
}

#[tokio::test]
async fn activate_reaches_snapshot() {
    let home = Home::new().await;
    seed(&home.paths, |db| {
        seed_folder_workspace(db, "w1", "/nulle-part/g")
    });
    let conn = home.desktop().await;
    let mut events = conn.events();
    let activate = |id: &str| {
        conn.request(Method::WorkspaceActivate(v1::WorkspaceActivate {
            workspace_id: id.into(),
        }))
    };
    assert!(matches!(activate("w1").await, Ok(response::Result::Ok(_))));
    projects_changed(&mut events).await;
    assert_eq!(snapshot(&conn).await.active_workspace_id, "w1");
    assert_eq!(code(activate("nope").await), "unknown_workspace");
    assert!(matches!(activate("").await, Ok(response::Result::Ok(_))));
    assert_eq!(snapshot(&conn).await.active_workspace_id, "");
}

/// `GroupRemove` et `WorkspaceForget` ferment aussi les terminaux des espaces retirés (C5).
#[tokio::test]
async fn group_remove_closes_folder_terminals() {
    let home = Home::new().await;
    let p = tempfile::tempdir().unwrap();
    seed(&home.paths, |db| {
        seed_folder_workspace(db, "w1", &p.path().to_string_lossy())
    });
    let conn = home.desktop().await;
    let mut events = conn.events();
    let id = conn.terminal_create(in_workspace("w1")).await.unwrap();
    let remove = v1::GroupRemove {
        group_id: "g".into(),
    };
    let done = conn.request(Method::GroupRemove(remove)).await.unwrap();
    assert!(matches!(done, response::Result::Ok(_)), "{done:?}");
    timeout(WAIT, async {
        loop {
            if let Ok(v1::Event {
                kind: Some(v1::event::Kind::TerminalExited(e)),
            }) = events.recv().await
                && e.terminal_id == id
            {
                return;
            }
        }
    })
    .await
    .expect("TerminalExited attendu");
    assert!(snapshot(&conn).await.groups.is_empty());
}

#[path = "fixtures/orca_profile.rs"]
mod orca_profile;

/// Import qui écrit `ui.sidebar` : `LayoutChanged` de `ui.sidebar` publié, version 1 (C21).
#[tokio::test]
async fn import_orca_publishes_sidebar_layout() {
    let home = Home::new().await;
    let orca = tempfile::tempdir().unwrap();
    let profile = orca_profile::orca_profile(orca.path(), "p");
    profile.put_document("ui", &serde_json::json!({ "groupBy": "repo" }), 1);
    drop(profile.close());
    let conn = home.desktop().await;
    let mut events = conn.events();
    let import = v1::ImportOrca {
        user_data: orca.path().to_string_lossy().into_owned(),
        ..Default::default()
    };
    let report = conn.request(Method::ImportOrca(import)).await.unwrap();
    let response::Result::OrcaImportReport(report) = report else {
        panic!("OrcaImportReport attendu : {report:?}");
    };
    assert_eq!((report.profile_id.as_str(), report.dry_run), ("p", false));
    let changed = timeout(WAIT, async {
        loop {
            if let Ok(v1::Event {
                kind: Some(v1::event::Kind::LayoutChanged(l)),
            }) = events.recv().await
                && l.name == "ui.sidebar"
            {
                return l;
            }
        }
    })
    .await
    .expect("LayoutChanged attendu");
    assert_eq!(changed.version, 1);
    assert_eq!(
        conn.layout_get_in("ui.sidebar").await.unwrap().tree_json,
        changed.tree_json
    );
}
