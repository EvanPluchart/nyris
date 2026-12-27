//! Ports d'un espace de bout en bout, sur les trois systèmes : vrai démon (dossier personnel du test,
//! sans `XDG_CONFIG_HOME`), vrai scanner, et un écouteur lancé par le test (le binaire de test relancé
//! sur `listen_helper`), seul processus que ces tests arrêtent. Sous macOS et Linux, son dossier
//! courant est dans l'espace ; sous Windows, son exécutable y est copié.

mod common;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nyris_daemon::db::{self, CheckoutRow, GroupRow, ProjectRow, WorkspaceRow};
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

/// Dépôt `repo` (`.env*` et `notes.txt` ignorés), son worktree lié `lie` sans commit au-delà de `main`
/// (espace `w`, inactif depuis deux jours), `.env` et `notes.txt` ignorés dedans ; démon lancé ensuite.
async fn worktree_setup() -> (common::Home, Connection) {
    let mut home = common::Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    std::fs::write(repo.join(".gitignore"), ".env*\nnotes.txt\n").unwrap();
    common::git(&repo, &["add", ".gitignore"]);
    common::git(&repo, &["commit", "-q", "--no-verify", "-m", "ignore"]);
    let wt = root.join("lie");
    common::git(
        &repo,
        &["worktree", "add", "-q", "-b", "lie", wt.to_str().unwrap()],
    );
    std::fs::write(wt.join("notes.txt"), "a").unwrap();
    std::fs::write(wt.join(".env"), "SECRET=1").unwrap();
    let two_days_ago = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
        - 2 * 24 * 3600 * 1000;
    {
        let db = db::open(&home.paths.db_path).unwrap();
        let host = db.host_id();
        db.project_upsert(&ProjectRow {
            id: "p".into(),
            name: "P".into(),
            kind: "git".into(),
            ..Default::default()
        })
        .unwrap();
        db.checkout_upsert(&CheckoutRow {
            id: "c".into(),
            project_id: "p".into(),
            host_id: host,
            path: repo.display().to_string(),
            ..Default::default()
        })
        .unwrap();
        db.workspace_upsert(&WorkspaceRow {
            id: "w".into(),
            checkout_id: Some("c".into()),
            path: wt.display().to_string(),
            kind: "worktree".into(),
            instance_id: "w-i".into(),
            origin: "nyris".into(),
            last_activity_at: two_days_ago,
            created_at: two_days_ago,
            ..Default::default()
        })
        .unwrap();
    }
    let conn = home.desktop_git().await;
    (home, conn)
}

/// Règle « Inactif » à 1 jour : l'espace inactif reste, gardé par ses fichiers ignorés, `.env` d'abord.
#[tokio::test]
async fn preview_names_env_first() {
    let (_home, conn) = worktree_setup().await;
    let mut policy = conn.cleanup_preview(false).await.unwrap().policy.unwrap();
    let inactive = policy.inactive.as_mut().unwrap();
    inactive.enabled = true;
    inactive.after_days = 1;
    conn.cleanup_policy_set(policy).await.unwrap();
    let plan = conn.cleanup_preview(true).await.unwrap();
    let c = plan
        .items
        .iter()
        .find(|c| c.workspace_id == "w")
        .unwrap_or_else(|| panic!("espace évalué : {plan:?}"));
    assert_eq!(
        (c.action.as_str(), c.reason.as_str(), c.keep_cause.as_str()),
        ("keep", "inactive", "ignored-files"),
        "{c:?}"
    );
    assert_eq!(c.ignored_paths, [".env", "notes.txt"]);
    assert_eq!((c.ignored_count, c.ignored_complete), (2, true));
    // Rangé : relu sans git.
    assert_eq!(conn.cleanup_preview(false).await.unwrap(), plan);
}

/// Politique rangée puis relue ; hors bornes : `invalid_argument`, rien de changé.
#[tokio::test]
async fn policy_set_round_trip() {
    let (_home, conn, _root, _space) = setup().await;
    let mut policy = conn.cleanup_preview(false).await.unwrap().policy.unwrap();
    assert_eq!(policy.keep_when, "any-local-files");
    policy.merged = true;
    policy.inactive_action = "sleep".into();
    policy.unchanged.as_mut().unwrap().after_days = 7;
    conn.cleanup_policy_set(policy.clone()).await.unwrap();
    assert_eq!(
        conn.cleanup_preview(false).await.unwrap().policy,
        Some(policy.clone())
    );
    let mut bad = policy.clone();
    bad.inactive.as_mut().unwrap().after_days = 0;
    assert_eq!(code(conn.cleanup_policy_set(bad).await), "invalid_argument");
    assert_eq!(
        conn.cleanup_preview(false).await.unwrap().policy,
        Some(policy)
    );
}
