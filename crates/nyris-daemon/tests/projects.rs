//! Projets du démon de bout en bout : vrai pty-host lancé par le test (tué par son PID), vrai démon
//! (arrêté à la fin). La base est semée avant le lancement du démon.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use nyris_daemon::db::{self, CheckoutRow, Db, GroupRow, ProjectRow, WorkspaceRow};
use nyris_protocol::v1::{self, ClientKind, request::Method, response};
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, Connection};
use tokio::sync::broadcast;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(15);

use common::Home;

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

/// Client J2 (`Hello` brut, `layout.named.v1` seulement) pendant qu'un client J3 ajoute un projet,
/// écrit `ws:<id>` et `ui.sidebar` et crée un terminal d'espace : il ne reçoit ni `ProjectsChanged`
/// ni `LayoutChanged` hors `main` ; `main`, écrit en dernier, est la sentinelle (C11). Il voit le
/// terminal d'espace `background` dans `TerminalList`.
#[tokio::test]
async fn j2_client_sees_nothing_new() {
    use nyris_protocol::v1::{Envelope, envelope::Kind, hello::Auth};
    use nyris_runtime::client::LocalStream;

    /// Trame suivante du client J2 ; un événement J3 fait échouer le test.
    async fn next(old: &mut LocalStream) -> Kind {
        let kind = timeout(WAIT, nyris_protocol::read_frame::<_, Envelope>(old))
            .await
            .expect("trame attendue")
            .unwrap()
            .expect("connexion fermée")
            .kind
            .expect("trame vide");
        if let Kind::Event(v1::Event { kind: Some(event) }) = &kind {
            match event {
                v1::event::Kind::ProjectsChanged(_) => panic!("ProjectsChanged reçu en J2"),
                v1::event::Kind::LayoutChanged(l) if l.name != "main" => {
                    panic!("LayoutChanged « {} » reçu en J2", l.name)
                }
                _ => {}
            }
        }
        kind
    }

    let mut home = Home::new().await;
    let repos = tempfile::tempdir().unwrap();
    let repo = common::git_repo(repos.path());
    let conn = home.desktop_git().await;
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
    assert!(matches!(next(&mut old).await, Kind::HelloAck(_)));

    add_project(&conn, &repo).await;
    let s = snapshot_until(&conn, |s| s.workspaces.iter().any(|w| w.kind == "main")).await;
    let ws = s.workspaces[0].id.clone();
    conn.layout_set_in(&format!("ws:{ws}"), "w", None)
        .await
        .unwrap();
    conn.layout_set_in("ui.sidebar", "s", None).await.unwrap();
    let id = conn.terminal_create(in_workspace(&ws)).await.unwrap();
    // Le `ProjectsChanged` de la vivacité est publié avant la sentinelle.
    snapshot_until(&conn, |s| s.workspaces[0].live_terminals == 1).await;
    conn.layout_set_in("main", "m", None).await.unwrap();
    let main = loop {
        if let Kind::Event(v1::Event {
            kind: Some(v1::event::Kind::LayoutChanged(l)),
        }) = next(&mut old).await
        {
            break l;
        }
    };
    assert_eq!(main.tree_json, "m");

    let list = Kind::Request(v1::Request {
        id: 1,
        method: Some(Method::TerminalList(v1::TerminalList {})),
    });
    nyris_protocol::write_frame(&mut old, &Envelope { kind: Some(list) })
        .await
        .unwrap();
    let terminals = loop {
        if let Kind::Response(v1::Response {
            id: 1,
            result: Some(response::Result::Terminals(t)),
        }) = next(&mut old).await
        {
            break t.items;
        }
    };
    let t = terminals.iter().find(|t| t.terminal_id == id).unwrap();
    assert!(t.background, "{t:?}");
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

/// Premier événement que `pick` retient, `WAIT` au plus.
async fn wait_event<T>(
    events: &mut broadcast::Receiver<v1::Event>,
    pick: impl Fn(v1::event::Kind) -> Option<T>,
) -> T {
    timeout(WAIT, async {
        loop {
            if let Ok(v1::Event { kind: Some(kind) }) = events.recv().await
                && let Some(picked) = pick(kind)
            {
                return picked;
            }
        }
    })
    .await
    .expect("événement attendu")
}

/// Prochain `ProjectsChanged` reçu (sa révision).
async fn projects_changed(events: &mut broadcast::Receiver<v1::Event>) -> u64 {
    wait_event(events, |kind| match kind {
        v1::event::Kind::ProjectsChanged(c) => Some(c.revision),
        _ => None,
    })
    .await
}

/// `TerminalExited` du terminal `id`.
async fn terminal_exited(events: &mut broadcast::Receiver<v1::Event>, id: &str) {
    wait_event(events, |kind| {
        matches!(kind, v1::event::Kind::TerminalExited(e) if e.terminal_id == id).then_some(())
    })
    .await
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
    terminal_exited(&mut events, &id).await;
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

/// `GroupRemove` ferme aussi les terminaux de ses espaces dossier (C5).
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
    terminal_exited(&mut events, &id).await;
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
    let changed = wait_event(&mut events, |kind| match kind {
        v1::event::Kind::LayoutChanged(l) if l.name == "ui.sidebar" => Some(l),
        _ => None,
    })
    .await;
    assert_eq!(changed.version, 1);
    assert_eq!(
        conn.layout_get_in("ui.sidebar").await.unwrap().tree_json,
        changed.tree_json
    );
}

/// Dépôt d'Orca `id` au chemin `path`.
fn orca_repo(id: &str, path: &Path) -> serde_json::Value {
    serde_json::json!({ "id": id, "path": path, "displayName": id, "badgeColor": "#123456", "kind": "git" })
}

async fn import_orca(conn: &Connection, user_data: &Path, dry_run: bool) -> v1::OrcaImportReport {
    let import = v1::ImportOrca {
        dry_run,
        user_data: user_data.to_string_lossy().into_owned(),
        ..Default::default()
    };
    match conn.request(Method::ImportOrca(import)).await {
        Ok(response::Result::OrcaImportReport(r)) => r,
        other => panic!("OrcaImportReport attendu : {other:?}"),
    }
}

fn all_in(report: &v1::OrcaImportReport, bucket: v1::OrcaImportBucket) -> bool {
    report.items.iter().all(|i| i.bucket() == bucket)
}

/// Premier import : tout est nouveau ; relance : rien de nouveau, tout `KNOWN` ; un projet renommé
/// dans Nyris garde son nom à la relance suivante.
#[tokio::test]
async fn import_then_reimport_is_idempotent() {
    use v1::OrcaImportBucket::{Known, New};
    let mut home = Home::new().await;
    let repos = tempfile::tempdir().unwrap();
    let [a, b] = ["a", "b"].map(|name| {
        let dir = repos.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        common::git_repo(&dir)
    });
    let orca = tempfile::tempdir().unwrap();
    let profile = orca_profile::orca_profile(orca.path(), "p");
    profile.put_document(
        "projectGroups",
        &serde_json::json!([{ "id": "g", "name": "G" }]),
        1,
    );
    let mut ra = orca_repo("ra", &a);
    ra["projectGroupId"] = "g".into();
    profile.put_document("repos", &serde_json::json!([ra, orca_repo("rb", &b)]), 1);
    let main_a = format!("ra::{}", a.display());
    profile.put_document(
        "worktreeMeta",
        &serde_json::json!({ main_a: { "comment": "orca" } }),
        1,
    );
    drop(profile.close());
    let conn = home.desktop_git().await;

    let first = import_orca(&conn, orca.path(), false).await;
    assert_eq!(first.items.len(), 4, "{:?}", first.items);
    assert!(all_in(&first, New), "{:?}", first.items);
    let s = snapshot(&conn).await;
    let counts = |s: &v1::ProjectSnapshot| (s.groups.len(), s.projects.len(), s.workspaces.len());
    assert_eq!(counts(&s), (1, 2, 2), "{s:?}");

    let second = import_orca(&conn, orca.path(), false).await;
    assert_eq!(second.items.len(), 4, "{:?}", second.items);
    assert!(all_in(&second, Known), "{:?}", second.items);
    assert_eq!(counts(&snapshot(&conn).await), (1, 2, 2));

    let pa = s.projects.iter().find(|p| p.orca_id == "ra").unwrap();
    let rename = v1::ProjectUpdate {
        project_id: pa.id.clone(),
        name: Some("Nom Nyris".into()),
        ..Default::default()
    };
    let done = conn.request(Method::ProjectUpdate(rename)).await.unwrap();
    assert!(matches!(done, response::Result::Ok(_)), "{done:?}");
    let third = import_orca(&conn, orca.path(), false).await;
    assert!(all_in(&third, Known), "{:?}", third.items);
    let s = snapshot(&conn).await;
    assert_eq!(counts(&s), (1, 2, 2));
    let pa = s.projects.iter().find(|p| p.orca_id == "ra").unwrap();
    assert_eq!(pa.name, "Nom Nyris");
}

/// Aperçu puis import pendant qu'« Orca » tient sa connexion d'écriture ouverte (tout est dans le
/// `-wal`) : aucun fichier du dossier d'Orca ne change, et l'import a bien lu le profil.
#[tokio::test]
async fn import_leaves_orca_dir_untouched() {
    let mut home = Home::new().await;
    let repos = tempfile::tempdir().unwrap();
    let a = common::git_repo(repos.path());
    let orca = tempfile::tempdir().unwrap();
    let profile = orca_profile::orca_profile(orca.path(), "p");
    profile.put_document("repos", &serde_json::json!([orca_repo("ra", &a)]), 1);
    let before = orca_profile::fingerprint(orca.path());
    assert!(
        before
            .iter()
            .any(|(p, _)| p.ends_with("profile-state.db-wal")),
        "{before:?}"
    );
    let conn = home.desktop_git().await;

    let preview = import_orca(&conn, orca.path(), true).await;
    assert!(preview.dry_run && preview.items.len() == 1, "{preview:?}");
    assert_eq!(orca_profile::fingerprint(orca.path()), before);
    assert!(snapshot(&conn).await.projects.is_empty());

    import_orca(&conn, orca.path(), false).await;
    assert_eq!(orca_profile::fingerprint(orca.path()), before);
    assert_eq!(snapshot(&conn).await.projects.len(), 1);
    drop(profile);
}

/// Worktree lié retiré hors de Nyris : après `ProjectRefresh`, son espace est disparu (`gone_at`)
/// et son terminal vit encore ; `WorkspaceForget` le ferme. Le terminal démarre hors du worktree
/// (C12 : sous Windows, `git worktree remove` échoue tant qu'un shell y a son dossier courant).
#[tokio::test]
async fn gone_worktree_keeps_terminal() {
    let mut home = Home::new().await;
    let repos = tempfile::tempdir().unwrap();
    let repo = common::git_repo(repos.path());
    let linked = repos.path().join("lie");
    let linked = linked.to_string_lossy();
    common::git(&repo, &["worktree", "add", "-q", "-b", "feature", &linked]);
    let elsewhere = tempfile::tempdir().unwrap();
    let conn = home.desktop_git().await;
    let created = add_project(&conn, &repo).await;
    let s = snapshot_until(&conn, |s| s.workspaces.iter().any(|w| w.kind == "worktree")).await;
    let wt = s.workspaces.iter().find(|w| w.kind == "worktree").unwrap();
    let wt = wt.id.clone();
    let mut events = conn.events();
    let create = v1::TerminalCreate {
        cwd: elsewhere.path().to_string_lossy().into_owned(),
        ..in_workspace(&wt)
    };
    let id = conn.terminal_create(create).await.unwrap();

    common::git(&repo, &["worktree", "remove", "--force", &linked]);
    let refresh = v1::ProjectRefresh {
        project_id: created.id,
    };
    let done = conn.request(Method::ProjectRefresh(refresh)).await.unwrap();
    assert!(matches!(done, response::Result::Ok(_)), "{done:?}");
    let s = snapshot(&conn).await;
    let gone = s.workspaces.iter().find(|w| w.id == wt).unwrap();
    assert!(gone.gone_at.is_some(), "{gone:?}");
    let list = conn.terminal_list().await.unwrap();
    let t = list.iter().find(|t| t.terminal_id == id).unwrap();
    assert!(!t.exited && t.workspace_id == wt, "{t:?}");

    let forget = v1::WorkspaceForget {
        workspace_id: wt.clone(),
    };
    let done = conn.request(Method::WorkspaceForget(forget)).await.unwrap();
    assert!(matches!(done, response::Result::Ok(_)), "{done:?}");
    terminal_exited(&mut events, &id).await;
    assert!(snapshot(&conn).await.workspaces.iter().all(|w| w.id != wt));
}

/// Note de revue valide sur `src/a.rs`, lignes 40 à 52.
fn review_note(ws: &str, body: &str) -> v1::ReviewNoteSet {
    v1::ReviewNoteSet {
        workspace_id: ws.into(),
        note: Some(v1::ReviewNote {
            path: "src/a.rs".into(),
            side: "new".into(),
            line_start: 40,
            line_end: 52,
            body: body.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Deux clients `git.v1` : la note écrite par l'un arrive à l'autre en `GitChanged{notes}`, et sa liste
/// la montre.
#[tokio::test]
async fn notes_event_to_other_client() {
    let home = Home::new().await;
    let p = tempfile::tempdir().unwrap();
    seed(&home.paths, |db| {
        seed_folder_workspace(db, "w1", &p.path().to_string_lossy())
    });
    let writer = home.desktop().await;
    let other = nyris_runtime::client::connect(&home.paths, ClientKind::Desktop)
        .await
        .unwrap();
    let mut events = other.events();
    writer
        .review_note_set(review_note("w1", "à revoir"))
        .await
        .unwrap();
    let changed = timeout(Duration::from_secs(10), async {
        loop {
            if let Some(v1::event::Kind::GitChanged(c)) = events.recv().await.unwrap().kind {
                return c;
            }
        }
    })
    .await
    .expect("GitChanged{notes} jamais reçu");
    assert_eq!(changed.workspace_id, "w1");
    assert_eq!(changed.kinds, ["notes"]);
    let list = other.review_note_list("w1").await.unwrap();
    assert_eq!(list.notes.len(), 1);
    assert_eq!(list.notes[0].body, "à revoir");
}

/// Démon arrêté puis relancé sur la même base : les notes (et leur état) sont là.
#[tokio::test]
async fn notes_survive_restart() {
    let home = Home::new().await;
    let p = tempfile::tempdir().unwrap();
    seed(&home.paths, |db| {
        seed_folder_workspace(db, "w1", &p.path().to_string_lossy())
    });
    let conn = home.desktop().await;
    let made = conn
        .review_note_set(review_note("w1", "garde-moi"))
        .await
        .unwrap();
    let id = made.notes[0].id.clone();
    let sent = v1::ReviewNoteSet {
        workspace_id: "w1".into(),
        ids: vec![id.clone()],
        state: "sent".into(),
        ..Default::default()
    };
    conn.review_note_set(sent).await.unwrap();
    conn.shutdown().await.unwrap();
    let conn = home.desktop().await;
    let list = conn.review_note_list("w1").await.unwrap();
    assert_eq!(list.notes.len(), 1);
    let n = &list.notes[0];
    assert_eq!(
        (n.id.as_str(), n.body.as_str(), n.state.as_str()),
        (id.as_str(), "garde-moi", "sent")
    );
    assert!(n.sent_at > 0);
}
