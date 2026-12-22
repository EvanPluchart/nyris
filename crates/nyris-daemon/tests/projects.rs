//! Projets du démon de bout en bout : vrai pty-host lancé par le test (tué par son PID), vrai démon
//! (arrêté à la fin). La base est semée avant le lancement du démon.

mod common;

use std::time::Duration;

use nyris_daemon::db::{self, Db, GroupRow, WorkspaceRow};
use nyris_protocol::v1::{self, ClientKind, request::Method, response};
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, Connection, ensure_daemon_with};
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(15);

/// Dossier temporaire, pty-host lancé par le test et démon ; démon arrêté, puis pty-host tué par son
/// PID, à la destruction.
struct Home {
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
