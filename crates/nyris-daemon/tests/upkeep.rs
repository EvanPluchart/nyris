//! Ports d'un espace de bout en bout, sur les trois systèmes : vrai démon (dossier personnel du test,
//! sans `XDG_CONFIG_HOME`), vrai scanner, et un écouteur lancé par le test (le binaire de test relancé
//! sur `listen_helper`), seul processus que ces tests arrêtent. Sous macOS et Linux, son dossier
//! courant est dans l'espace ; sous Windows, son exécutable y est copié.

mod common;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nyris_daemon::db::{self, GroupRow, WorkspaceRow};
use nyris_runtime::client::{ClientError, Connection};

/// Fichier où l'écouteur écrit son port ; absent : `listen_helper` ne fait rien. Jamais dans la ligne
/// de commande, qui attribuerait l'écouteur à l'espace qui contient ce fichier.
const HELPER: &str = "NYRIS_LISTEN_HELPER";

/// L'écouteur : sur `127.0.0.1:0`, écrit son port, puis lit son entrée jusqu'à la fin, sans dormir.
#[test]
fn listen_helper() {
    let Some(file) = std::env::var_os(HELPER) else {
        return;
    };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let file = PathBuf::from(file);
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, port.to_string()).unwrap();
    std::fs::rename(&tmp, &file).unwrap();
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
}

/// Écouteur lancé par le test et son port ; tué par son PID à la destruction.
struct Helper {
    proc: common::Proc,
    port: u16,
}

impl Helper {
    /// `in_space` : dans l'espace (dossier courant, ou exécutable copié sous Windows), sinon dehors.
    async fn start(root: &Path, space: &Path, name: &str, in_space: bool) -> Helper {
        let mut exe = std::env::current_exe().unwrap();
        let cwd = if in_space {
            if cfg!(windows) {
                let copy = space.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
                std::fs::copy(&exe, &copy).unwrap();
                exe = copy;
            }
            space.to_path_buf()
        } else {
            let outside = root.join("dehors");
            std::fs::create_dir_all(&outside).unwrap();
            outside
        };
        let file = root.join(format!("{name}.port"));
        let child = Command::new(&exe)
            .args([
                "listen_helper",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(HELPER, &file)
            .current_dir(&cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut proc = common::Proc(child);
        let deadline = Instant::now() + common::GUARD;
        let port = loop {
            if let Some(port) = std::fs::read_to_string(&file)
                .ok()
                .and_then(|p| p.parse().ok())
            {
                break port;
            }
            assert!(proc.0.try_wait().unwrap().is_none(), "l'écouteur est sorti");
            assert!(
                Instant::now() < deadline,
                "pas de port en {:?}",
                common::GUARD
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        Helper { proc, port }
    }

    fn pid(&self) -> u32 {
        self.proc.0.id()
    }

    fn alive(&mut self) -> bool {
        self.proc.0.try_wait().unwrap().is_none()
    }
}

/// Démon et espace dossier `w` à `<racine>/space`, rangé avant le lancement.
async fn setup() -> (common::Home, Connection, PathBuf, PathBuf) {
    let mut home = common::Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let space = root.join("space");
    std::fs::create_dir_all(&space).unwrap();
    {
        let db = db::open(&home.paths.db_path).unwrap();
        db.group_upsert(&GroupRow {
            id: "g".into(),
            name: "G".into(),
            created_from: "manual".into(),
            ..Default::default()
        })
        .unwrap();
        db.workspace_upsert(&WorkspaceRow {
            id: "w".into(),
            group_id: Some("g".into()),
            path: space.display().to_string(),
            kind: "folder".into(),
            instance_id: "w-i".into(),
            origin: "nyris".into(),
            ..Default::default()
        })
        .unwrap();
    }
    let conn = home.desktop_git().await;
    (home, conn, root, space)
}

fn code(r: Result<(), ClientError>) -> String {
    match r {
        Err(ClientError::Daemon(e)) => e.code,
        other => panic!("erreur du démon attendue : {other:?}"),
    }
}

/// Le port de l'écouteur, relu par le démon.
async fn find(conn: &Connection, port: u16) -> Option<nyris_protocol::v1::Port> {
    let ports = conn.ports_list("", true).await.unwrap();
    assert_eq!(ports.backoff_until, 0, "scan en échec");
    ports.items.into_iter().find(|p| p.port == u32::from(port))
}

#[tokio::test]
async fn listener_attributed_listed_killed() {
    let (_home, conn, root, space) = setup().await;
    let mut helper = Helper::start(&root, &space, "attribue", true).await;
    let found = find(&conn, helper.port).await.expect("port attribué");
    assert_eq!(found.workspace_id, "w");
    assert_eq!(found.pid, helper.pid());
    let by = if cfg!(windows) { "image" } else { "cwd" };
    assert_eq!(found.matched_by, by);
    let snapshot = conn.project_list().await.unwrap();
    let w = snapshot.workspaces.iter().find(|w| w.id == "w").unwrap();
    assert!(w.ports.contains(&u32::from(helper.port)), "{:?}", w.ports);
    conn.port_kill(found.pid, found.start).await.unwrap();
    helper.proc.exited().await;
    assert!(find(&conn, helper.port).await.is_none());
}

/// Même PID, autre instant de départ : `not_found`, et l'écouteur vit toujours.
#[tokio::test]
async fn kill_refuses_reassigned_pid() {
    let (_home, conn, root, space) = setup().await;
    let mut helper = Helper::start(&root, &space, "reattribue", true).await;
    let found = find(&conn, helper.port).await.expect("port attribué");
    assert_eq!(
        code(conn.port_kill(found.pid, found.start + 1).await),
        "not_found"
    );
    assert!(helper.alive());
    assert!(find(&conn, helper.port).await.is_some());
}

/// Un écouteur hors de tout espace : pas listé, `invalid_argument`, et il vit toujours.
#[tokio::test]
async fn kill_refuses_unattributed() {
    let (_home, conn, root, space) = setup().await;
    let mut helper = Helper::start(&root, &space, "dehors", false).await;
    assert!(find(&conn, helper.port).await.is_none());
    assert_eq!(
        code(conn.port_kill(helper.pid(), 0).await),
        "invalid_argument"
    );
    assert!(helper.alive());
}

/// `SpaceScan` → opération finie, `UpkeepChanged{space}`, `SpaceReportGet` contient l'espace, et
/// l'instantané porte `disk_bytes`.
#[tokio::test]
async fn space_scan_reports_and_snapshots() {
    let (_home, conn, _root, space) = setup().await;
    std::fs::write(space.join("f"), vec![7u8; 64 * 1024]).unwrap();
    let mut events = conn.events();
    let op = conn.space_scan(vec!["w".into()]).await.unwrap();
    let (mut announced, mut finished) = (false, false);
    tokio::time::timeout(common::GUARD, async {
        while !(announced && finished) {
            match events.recv().await.unwrap().kind {
                Some(nyris_protocol::v1::event::Kind::UpkeepChanged(u)) => {
                    announced |= u.kinds == ["space"] && u.workspace_ids == ["w"];
                }
                Some(nyris_protocol::v1::event::Kind::OperationDone(d)) if d.op_id == op => {
                    assert!(matches!(
                        d.outcome,
                        Some(nyris_protocol::v1::operation_done::Outcome::Result(_))
                    ));
                    finished = true;
                }
                _ => {}
            }
        }
    })
    .await
    .expect("mesure finie et annoncée");
    let report = conn.space_report_get().await.unwrap();
    let entry = report
        .items
        .iter()
        .find(|e| e.workspace_id == "w")
        .expect("espace mesuré");
    assert!(entry.bytes >= 64 * 1024, "{entry:?}");
    assert!(!entry.incomplete && entry.scanned_at > 0);
    assert_eq!(report.total_bytes, entry.bytes);
    let snapshot = conn.project_list().await.unwrap();
    let w = snapshot.workspaces.iter().find(|w| w.id == "w").unwrap();
    assert_eq!(w.disk_bytes, Some(entry.bytes));
}
