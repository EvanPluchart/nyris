//! Ports d'un espace de bout en bout, sur les trois systèmes : vrai démon (dossier personnel du test,
//! sans `XDG_CONFIG_HOME`), vrai scanner, et un écouteur lancé par le test (le binaire de test relancé
//! sur `listen_helper`), seul processus que ces tests arrêtent. Sous macOS et Linux, son dossier
//! courant est dans l'espace ; sous Windows, son exécutable y est copié.

mod common;

use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nyris_daemon::db::{self, CheckoutRow, GroupRow, ProjectRow, WorkspaceRow};
use nyris_protocol::v1;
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
    let root = dunce::canonicalize(home.dir.path()).unwrap();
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

/// Banc (`--ignored`, macOS : sous Windows chaque écouteur copierait l'exécutable) : 200 écouteurs dans
/// l'espace, tous attribués, un scan ≤ 500 ms. Chiffres dans le rapport.
#[cfg(target_os = "macos")]
#[ignore]
#[tokio::test]
async fn ports_scan_200_listeners() {
    let (_home, conn, root, space) = setup().await;
    let mut helpers = Vec::new();
    for i in 0..200 {
        helpers.push(Helper::start(&root, &space, &format!("banc{i}"), true).await);
    }
    let warm = conn.ports_list("", true).await.unwrap();
    assert_eq!(warm.items.len(), 200, "tous attribués");
    let mut times = Vec::new();
    for _ in 0..3 {
        let at = Instant::now();
        let ports = conn.ports_list("", true).await.unwrap();
        times.push(at.elapsed());
        assert_eq!((ports.items.len(), ports.backoff_until), (200, 0));
    }
    eprintln!("ports_scan_200_listeners : {times:?}");
    assert!(
        times.iter().all(|t| *t <= Duration::from_millis(500)),
        "{times:?}"
    );
    drop(helpers);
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
    let root = dunce::canonicalize(home.dir.path()).unwrap();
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

// Nettoyage, côté écriture (tâche 5).

/// Dépôt `repo` et ses worktrees `names` sous la racine des espaces (`<HOME>/nyris/workspaces/<nom>`,
/// branche `<nom>`) ; espace principal `m`, espaces worktree `<nom>`, tous inactifs depuis deux jours.
/// `prepare` touche le dépôt avant les worktrees ; démon lancé ensuite avec `env`.
struct Cleanup {
    /// Démon et HOME synthétique : arrêtés à la destruction ; lu seulement par le test d'arrêt (unix).
    #[cfg_attr(not(unix), allow(dead_code))]
    home: common::Home,
    conn: Connection,
    root: PathBuf,
    repo: PathBuf,
}

impl Cleanup {
    async fn new(names: &[&str], prepare: impl FnOnce(&Path), env: &[(&str, &OsStr)]) -> Cleanup {
        Self::with_base(names, prepare, env, None).await
    }

    /// `new`, l'emplacement rangé avec la base `base_ref`.
    async fn with_base(
        names: &[&str],
        prepare: impl FnOnce(&Path),
        env: &[(&str, &OsStr)],
        base_ref: Option<&str>,
    ) -> Cleanup {
        let mut home = common::Home::new().await;
        let root = dunce::canonicalize(home.dir.path()).unwrap();
        let repo = common::git_repo(&root);
        prepare(&repo);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let two_days_ago = now.unwrap().as_millis() as i64 - 2 * 24 * 3600 * 1000;
        let spaces = root.join("nyris").join("workspaces");
        {
            let db = db::open(&home.paths.db_path).unwrap();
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
                host_id: "local".into(),
                path: repo.display().to_string(),
                base_ref: base_ref.map(Into::into),
                ..Default::default()
            })
            .unwrap();
            let row = |id: &str, path: &Path, kind: &str| WorkspaceRow {
                id: id.into(),
                checkout_id: Some("c".into()),
                path: path.display().to_string(),
                kind: kind.into(),
                instance_id: format!("{id}-i"),
                origin: "nyris".into(),
                last_activity_at: two_days_ago,
                created_at: two_days_ago,
                ..Default::default()
            };
            db.workspace_upsert(&row("m", &repo, "main")).unwrap();
            for name in names {
                let wt = spaces.join(name);
                let arg = wt.to_str().unwrap();
                common::git(&repo, &["worktree", "add", "-q", "-b", name, arg]);
                db.workspace_upsert(&row(name, &wt, "worktree")).unwrap();
            }
        }
        let conn = home.desktop_git_with(env).await;
        Cleanup {
            home,
            conn,
            root,
            repo,
        }
    }

    fn space(&self, name: &str) -> PathBuf {
        self.root.join("nyris").join("workspaces").join(name)
    }

    /// Règle « Inchangé » à 1 jour.
    async fn unchanged_rule(&self) {
        let mut policy = self
            .conn
            .cleanup_preview(false)
            .await
            .unwrap()
            .policy
            .unwrap();
        let unchanged = policy.unchanged.as_mut().unwrap();
        unchanged.enabled = true;
        unchanged.after_days = 1;
        let set = self.conn.cleanup_policy_set(policy);
        self.announced(set).await.unwrap();
    }

    /// Aperçu frais ; l'espace `ws` y est à supprimer : sa cible.
    async fn target(&self, ws: &str) -> v1::CleanupTarget {
        let plan = self.announced(self.conn.cleanup_preview(true)).await;
        let plan = plan.unwrap();
        let c = plan
            .items
            .iter()
            .find(|c| c.workspace_id == ws)
            .unwrap_or_else(|| panic!("{ws} évalué : {plan:?}"));
        assert_eq!(c.action, "delete", "{c:?}");
        v1::CleanupTarget {
            workspace_id: ws.into(),
            fingerprint: c.fingerprint.clone(),
        }
    }

    /// `call`, puis l'annonce `UpkeepChanged{cleanup}` qu'elle pousse (aperçu frais, politique) : lue ici,
    /// elle ne peut plus arriver en retard dans `run` et passer pour la fin d'un lot.
    async fn announced<T>(&self, call: impl std::future::Future<Output = T>) -> T {
        let mut events = self.conn.events();
        let out = call.await;
        cleanup_announced(&mut events, "annonce de l'appel").await;
        out
    }

    /// `CleanupRun` : répond avant le lot (son identifiant) ; rend, une fois le lot fini, l'issue de chaque
    /// cible, portée par l'`UpkeepChanged{cleanup}` de ce lot (une autre annonce ne compte pas).
    async fn run(&self, req: v1::CleanupRun) -> Vec<v1::CleanupDone> {
        let mut events = self.conn.events();
        let id = self.conn.cleanup_run(req).await.unwrap();
        assert!(!id.is_empty(), "identifiant de lot");
        tokio::time::timeout(common::GUARD, async {
            loop {
                if let Some(v1::event::Kind::UpkeepChanged(u)) = events.recv().await.unwrap().kind
                    && u.batch_id == id
                {
                    return u.done;
                }
            }
        })
        .await
        .expect("fin du lot annoncée")
    }

    /// Ligne gardée de l'espace `ws` (aperçu en mémoire, sans réévaluer).
    async fn kept(&self, ws: &str) -> v1::CleanupCandidate {
        let plan = self.conn.cleanup_preview(false).await.unwrap();
        let c = plan.items.into_iter().find(|c| c.workspace_id == ws);
        c.unwrap_or_else(|| panic!("{ws} absent de l'aperçu"))
    }

    async fn alive(&self, ws: &str) -> bool {
        let snapshot = self.conn.project_list().await.unwrap();
        snapshot.workspaces.iter().any(|w| w.id == ws)
    }

    fn branch(&self, name: &str) -> Option<String> {
        branch_sha(&self.root, &self.repo, name)
    }
}

/// Prochain `UpkeepChanged{cleanup}` de `events`.
async fn cleanup_announced(events: &mut tokio::sync::broadcast::Receiver<v1::Event>, what: &str) {
    tokio::time::timeout(common::GUARD, async {
        loop {
            if let Some(v1::event::Kind::UpkeepChanged(u)) = events.recv().await.unwrap().kind
                && u.kinds == ["cleanup"]
            {
                return;
            }
        }
    })
    .await
    .expect(what);
}

/// SHA de la branche `name` de `repo`, si elle existe.
fn branch_sha(root: &Path, repo: &Path, name: &str) -> Option<String> {
    let out = Command::new("git")
        .envs(common::test_git::isolated_env(root))
        .args(["rev-parse", "--verify", "-q", &format!("refs/heads/{name}")])
        .current_dir(repo)
        .output()
        .unwrap();
    out.status
        .success()
        .then(|| String::from_utf8(out.stdout).unwrap().trim().to_owned())
}

fn delete_of(targets: Vec<v1::CleanupTarget>) -> v1::CleanupRun {
    v1::CleanupRun {
        delete: targets,
        ..Default::default()
    }
}

/// Espace « inchangé » depuis 2 jours, règle active : aperçu, puis `CleanupRun{delete}` ; l'opération
/// J3c finit, l'espace et son dossier sont partis.
#[tokio::test]
async fn run_deletes_confirmed() {
    let b = Cleanup::new(&["w"], |_| {}, &[]).await;
    b.unchanged_rule().await;
    let target = b.target("w").await;
    let done = b.run(delete_of(vec![target])).await;
    assert_eq!(
        (
            done.len(),
            done[0].workspace_id.as_str(),
            done[0].outcome.as_str()
        ),
        (1, "w", "deleted"),
        "{done:?}"
    );
    assert!(
        done[0].branch_deleted,
        "branche fusionnée emportée : {done:?}"
    );
    assert!(!b.alive("w").await, "espace oublié");
    assert!(!b.space("w").exists(), "dossier effacé");
    assert!(b.alive("m").await);
}

/// Un commit entre l'aperçu et `CleanupRun` : rien n'est supprimé.
#[tokio::test]
async fn run_skips_changed_fingerprint() {
    let b = Cleanup::new(&["w"], |_| {}, &[]).await;
    b.unchanged_rule().await;
    let target = b.target("w").await;
    let wt = b.space("w");
    std::fs::write(wt.join("f"), "x").unwrap();
    common::git(&wt, &["add", "f"]);
    common::git(&wt, &["commit", "-q", "--no-verify", "-m", "f"]);
    b.run(delete_of(vec![target])).await;
    assert!(b.alive("w").await && wt.join("f").exists());
    assert_eq!(b.kept("w").await.action, "keep");
}

/// Verdict toujours `delete`, seule l'empreinte confirmée diffère de la fraîche : rien n'est supprimé, la
/// cause est `changed`.
#[tokio::test]
async fn run_skips_when_only_fingerprint_differs() {
    let b = Cleanup::new(&["w"], |_| {}, &[]).await;
    b.unchanged_rule().await;
    let mut target = b.target("w").await;
    target.fingerprint = format!("{}-autre", target.fingerprint);
    let done = b.run(delete_of(vec![target])).await;
    assert_eq!(
        (done[0].outcome.as_str(), done[0].keep_cause.as_str()),
        ("skipped", "changed")
    );
    let kept = b.kept("w").await;
    assert_eq!(kept.action, "keep");
    assert_eq!(kept.keep_cause, "changed");
    assert!(b.alive("w").await && b.space("w").is_dir());
}

/// Script d'archive non approuvé : cible sautée, cause `archive-script`, rien de lancé.
#[tokio::test]
async fn untrusted_archive_skipped() {
    let witness = "lance";
    let b = Cleanup::new(
        &["w"],
        |repo| {
            let yaml = format!("scripts:\n  archive: |\n    touch \"$ORCA_ROOT_PATH/{witness}\"\n");
            std::fs::write(repo.join("orca.yaml"), yaml).unwrap();
            common::git(repo, &["add", "orca.yaml"]);
            common::git(repo, &["commit", "-q", "--no-verify", "-m", "archive"]);
        },
        &[],
    )
    .await;
    b.unchanged_rule().await;
    let target = b.target("w").await;
    b.run(delete_of(vec![target])).await;
    assert!(b.alive("w").await && b.space("w").is_dir());
    assert_eq!(b.kept("w").await.keep_cause, "archive-script");
    assert!(!b.repo.join(witness).exists() && !b.space("w").join(witness).exists());
}

/// Branche fusionnée sans espace : listée (preuve `base`), supprimée, puis `GitUndo` de l'espace
/// principal la rend au même sha.
#[tokio::test]
async fn kept_branch_deleted_and_undone() {
    let b = Cleanup::new(
        &[],
        |repo| {
            common::git(repo, &["branch", "fini"]);
            common::git(
                repo,
                &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "--no-verify",
                    "-m",
                    "après",
                ],
            );
        },
        &[],
    )
    .await;
    let sha = b.branch("fini").unwrap();
    let plan = b.announced(b.conn.cleanup_preview(true)).await.unwrap();
    let kept = v1::KeptBranch {
        project_id: "p".into(),
        branch: "fini".into(),
        sha: sha.clone(),
        proof: "base".into(),
    };
    assert_eq!(plan.branches, std::slice::from_ref(&kept));
    let done = b
        .run(v1::CleanupRun {
            branches: vec![kept],
            ..Default::default()
        })
        .await;
    let one = &done[0];
    assert_eq!(
        (one.branch.as_str(), one.outcome.as_str(), one.journaled),
        ("fini", "deleted", true),
        "{done:?}"
    );
    assert_eq!(b.branch("fini"), None, "branche supprimée");
    assert!(
        b.conn
            .cleanup_preview(false)
            .await
            .unwrap()
            .branches
            .is_empty()
    );
    b.conn
        .git_undo(v1::GitUndo {
            workspace_id: "m".into(),
            dry_run: false,
        })
        .await
        .unwrap();
    assert_eq!(b.branch("fini"), Some(sha), "rendue au même sha");
}

/// Dépôt approuvé dont un crochet `reference-transaction` touche un témoin : la suppression d'une branche
/// gardée (passage du nettoyage) ne le lance pas, alors qu'un `git branch` ordinaire, si.
#[tokio::test]
async fn kept_branch_delete_runs_no_hook() {
    use std::os::unix::fs::PermissionsExt;
    let b = Cleanup::new(
        &[],
        |repo| {
            common::git(repo, &["branch", "fini"]);
            common::git(
                repo,
                &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "--no-verify",
                    "-m",
                    "après",
                ],
            );
        },
        &[],
    )
    .await;
    let marker = b.root.join("transaction");
    let hook = b
        .repo
        .join(".git")
        .join("hooks")
        .join("reference-transaction");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::git(&b.repo, &["branch", "temoin"]);
    assert!(marker.exists(), "le crochet tourne pour git");
    common::git(&b.repo, &["branch", "-D", "temoin"]);
    std::fs::remove_file(&marker).unwrap();
    // L'emplacement approuvé tel que relevé (crochet compris).
    let deadline = Instant::now() + common::GUARD;
    let trust = loop {
        let s = match b
            .conn
            .request(nyris_protocol::v1::request::Method::ProjectList(
                v1::ProjectList {},
            ))
            .await
        {
            Ok(nyris_protocol::v1::response::Result::ProjectSnapshot(s)) => s,
            other => panic!("ProjectSnapshot attendu : {other:?}"),
        };
        let t = s.projects[0].checkouts[0].git_trust.clone();
        if let Some(t) = t.filter(|t| !t.hooks.is_empty()) {
            break t;
        }
        assert!(Instant::now() < deadline, "relevé jamais fait");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let approve = v1::HookTrust {
        project_id: "p".into(),
        file: "c".into(),
        kind: "git-checkout".into(),
        hash: trust.hash,
        always: false,
    };
    b.conn.hook_trust(approve).await.unwrap();
    let sha = b.branch("fini").unwrap();
    let plan = b.announced(b.conn.cleanup_preview(true)).await.unwrap();
    assert_eq!(plan.branches.len(), 1, "{plan:?}");
    let kept = v1::KeptBranch {
        project_id: "p".into(),
        branch: "fini".into(),
        sha,
        proof: "base".into(),
    };
    let done = b
        .run(v1::CleanupRun {
            branches: vec![kept],
            ..Default::default()
        })
        .await;
    assert_eq!(done[0].outcome, "deleted", "{done:?}");
    assert_eq!(b.branch("fini"), None);
    assert!(!marker.exists(), "crochet lancé par la suppression");
}

/// Ni une branche non fusionnée, ni la branche par défaut, ni une branche extraite ne sont listées.
#[tokio::test]
async fn unmerged_branch_never_listed() {
    let b = Cleanup::new(
        &["w"],
        |repo| {
            common::git(repo, &["checkout", "-q", "-b", "encours"]);
            common::git(
                repo,
                &["commit", "-q", "--allow-empty", "--no-verify", "-m", "x"],
            );
            common::git(repo, &["checkout", "-q", "main"]);
        },
        &[],
    )
    .await;
    assert!(b.branch("encours").is_some());
    let plan = b.conn.cleanup_preview(true).await.unwrap();
    assert!(plan.branches.is_empty(), "{:?}", plan.branches);
}

/// Branche par défaut non extraite (le principal sur une autre branche) et base rangée sous un nom complet,
/// local ou distant, fusionnées : jamais listées ; seule `fini` l'est.
#[tokio::test]
async fn protected_branches_never_listed() {
    for base in ["refs/heads/develop", "refs/remotes/origin/develop"] {
        let b = Cleanup::with_base(
            &[],
            |repo| {
                common::git(repo, &["branch", "develop"]);
                common::git(repo, &["branch", "fini"]);
                common::git(repo, &["checkout", "-q", "-b", "autre"]);
                common::git(
                    repo,
                    &["commit", "-q", "--allow-empty", "--no-verify", "-m", "x"],
                );
            },
            &[],
            Some(base),
        )
        .await;
        let plan = b.conn.cleanup_preview(true).await.unwrap();
        let names: Vec<&str> = plan.branches.iter().map(|k| k.branch.as_str()).collect();
        assert_eq!(names, ["fini"], "{base}");
    }
}

/// Base rangée sur une étiquette (N1) : elle ne garde aucune branche, et seule elle est sautée ; `fini`
/// reste proposée. Base illisible (`main~1`, N2) : aucune branche de l'emplacement n'est proposée.
#[tokio::test]
async fn tag_base_skipped_unreadable_base_stops() {
    for (base, want) in [("refs/tags/v1", &["fini"][..]), ("main~1", &[][..])] {
        let b = Cleanup::with_base(
            &[],
            |repo| {
                common::git(repo, &["tag", "v1"]);
                common::git(repo, &["branch", "fini"]);
                common::git(
                    repo,
                    &["commit", "-q", "--allow-empty", "--no-verify", "-m", "x"],
                );
            },
            &[],
            Some(base),
        )
        .await;
        let plan = b.conn.cleanup_preview(true).await.unwrap();
        let names: Vec<&str> = plan.branches.iter().map(|k| k.branch.as_str()).collect();
        assert_eq!(names, want, "{base}");
    }
}

/// Faux `ssh` qui dort jusqu'à `release` ou la disparition de son dossier (copie réduite de `tests/git.rs`) ;
/// relâché à la destruction.
#[cfg(unix)]
struct FakeSsh {
    dir: PathBuf,
}

#[cfg(unix)]
impl FakeSsh {
    fn new(root: &Path) -> FakeSsh {
        use std::os::unix::fs::PermissionsExt;
        let dir = root.join("faux-ssh");
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let at = |n: &str| dir.join(n).display().to_string();
        let body = format!(
            "#!/bin/sh\ntouch '{started}'\nwhile [ -d '{dir}' ] && [ ! -f '{release}' ]; do sleep 0.1; done\nexit 1\n",
            started = at("started"),
            release = at("release"),
            dir = dir.display(),
        );
        let ssh = dir.join("bin/ssh");
        std::fs::write(&ssh, body).unwrap();
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
        FakeSsh { dir }
    }

    fn env(&self) -> (String, String) {
        let path = format!(
            "{}:{}",
            self.dir.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        (path, self.dir.join("bin/ssh").display().to_string())
    }

    async fn started(&self) {
        let deadline = Instant::now() + common::GUARD;
        while !self.dir.join("started").exists() {
            assert!(Instant::now() < deadline, "faux ssh jamais lancé");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

#[cfg(unix)]
impl Drop for FakeSsh {
    fn drop(&mut self) {
        let _ = std::fs::write(self.dir.join("release"), "");
    }
}

#[cfg(unix)]
fn push(ws: &str) -> v1::GitRemoteOp {
    v1::GitRemoteOp {
        workspace_id: ws.into(),
        kind: v1::GitRemoteKind::Push.into(),
        ..Default::default()
    }
}

/// Une poussée abandonnée vit sur `w` : `CleanupRun{delete}` garde `w` (cause `busy`) et supprime `x`.
#[cfg(unix)]
#[tokio::test]
async fn busy_workspace_skipped() {
    let probe = tempfile::tempdir().unwrap();
    let ssh = FakeSsh::new(probe.path());
    let (path, command) = ssh.env();
    let env = [
        ("PATH", OsStr::new(&path)),
        ("GIT_SSH_COMMAND", OsStr::new(&command)),
    ];
    let remote = |repo: &Path| common::git(repo, &["remote", "add", "origin", "ssh://faux/x"]);
    let b = Cleanup::new(&["w", "x"], remote, &env).await;
    b.unchanged_rule().await;
    let (tw, tx) = (b.target("w").await, b.target("x").await);
    let op = b.conn.git_remote_op(push("w")).await.unwrap();
    ssh.started().await;
    b.conn.operation_cancel(&op).await.unwrap();
    let done = b.run(delete_of(vec![tw, tx])).await;
    let outcomes: Vec<_> = (done.iter())
        .map(|d| {
            (
                d.workspace_id.as_str(),
                d.outcome.as_str(),
                d.keep_cause.as_str(),
            )
        })
        .collect();
    assert_eq!(outcomes, [("w", "skipped", "busy"), ("x", "deleted", "")]);
    assert!(
        b.alive("w").await && b.space("w").is_dir(),
        "espace occupé gardé"
    );
    assert_eq!(b.kept("w").await.keep_cause, "busy");
    assert!(
        !b.alive("x").await && !b.space("x").exists(),
        "l'autre supprimé"
    );
}

/// Lot de deux branches qui attend le `write_lock` de l'emplacement, tenu par une poussée vers un faux
/// `ssh` qui dort : `Shutdown` → le démon sort sous 4 s, aucune branche supprimée.
#[cfg(unix)]
#[tokio::test]
async fn shutdown_during_cleanup_run_returns_within_budget() {
    let probe = tempfile::tempdir().unwrap();
    let ssh = FakeSsh::new(probe.path());
    let (path, command) = ssh.env();
    let env = [
        ("PATH", OsStr::new(&path)),
        ("GIT_SSH_COMMAND", OsStr::new(&command)),
    ];
    let prepare = |repo: &Path| {
        common::git(repo, &["remote", "add", "origin", "ssh://faux/x"]);
        common::git(repo, &["branch", "b1"]);
        common::git(repo, &["branch", "b2"]);
        common::git(
            repo,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "--no-verify",
                "-m",
                "après",
            ],
        );
    };
    let b = Cleanup::new(&[], prepare, &env).await;
    let branches = b.conn.cleanup_preview(true).await.unwrap().branches;
    assert_eq!(branches.len(), 2, "{branches:?}");
    b.conn.git_remote_op(push("m")).await.unwrap();
    ssh.started().await;
    b.conn
        .cleanup_run(v1::CleanupRun {
            branches,
            ..Default::default()
        })
        .await
        .unwrap();
    // Le lot peut ne pas encore attendre le verrou : l'attente elle-même est prouvée dans le crate
    // (`cleanup_run_does_not_hold_the_gate`, signal `before_lock`).
    let at = Instant::now();
    let Cleanup {
        mut home,
        conn,
        root,
        repo,
    } = b;
    conn.shutdown().await.unwrap();
    let daemon = home.daemon.as_mut().unwrap();
    while daemon.0.try_wait().unwrap().is_none() {
        assert!(
            at.elapsed() < Duration::from_secs(4),
            "démon retenu par le lot"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let left = ["b1", "b2"].map(|n| branch_sha(&root, &repo, n).is_some());
    assert_eq!(left, [true, true], "aucune branche supprimée");
}

/// Worktree avec un sous-module qui porte un commit local (branche poussée, règle « Inactif ») :
/// `git worktree remove` sans `--force` refuse ; la cible est sautée, jamais forcée, et le commit du
/// sous-module reste.
#[tokio::test]
async fn submodule_never_forced() {
    let prepare = |repo: &Path| {
        let root = repo.parent().unwrap();
        let sub = root.join("sub");
        std::fs::create_dir(&sub).unwrap();
        common::git(&sub, &["init", "-q", "-b", "main"]);
        common::git(
            &sub,
            &["commit", "-q", "--allow-empty", "--no-verify", "-m", "s"],
        );
        let file = ["-c", "protocol.file.allow=always"];
        let add = [
            &file[..],
            &["submodule", "add", "-q", sub.to_str().unwrap(), "sub"],
        ]
        .concat();
        common::git(repo, &add);
        common::git(repo, &["commit", "-q", "--no-verify", "-m", "sous-module"]);
        let origin = root.join("origin.git");
        common::git(root, &["init", "-q", "--bare", origin.to_str().unwrap()]);
        common::git(repo, &["remote", "add", "origin", origin.to_str().unwrap()]);
        common::git(repo, &["push", "-q", "origin", "main"]);
    };
    let b = Cleanup::new(&["w"], prepare, &[]).await;
    let wt = b.space("w");
    let init = [
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "update",
        "-q",
        "--init",
    ];
    common::git(&wt, &init);
    common::git(
        &wt.join("sub"),
        &[
            "commit",
            "-q",
            "--allow-empty",
            "--no-verify",
            "-m",
            "local",
        ],
    );
    common::git(&wt, &["add", "sub"]);
    common::git(&wt, &["commit", "-q", "--no-verify", "-m", "pointeur"]);
    common::git(&wt, &["push", "-q", "-u", "origin", "w"]);
    let local = Command::new("git")
        .envs(common::test_git::isolated_env(&b.root))
        .args(["rev-parse", "HEAD"])
        .current_dir(wt.join("sub"))
        .output()
        .unwrap()
        .stdout;
    let mut policy = b.conn.cleanup_preview(false).await.unwrap().policy.unwrap();
    let inactive = policy.inactive.as_mut().unwrap();
    inactive.enabled = true;
    inactive.after_days = 1;
    policy.inactive_action = "delete".into();
    b.announced(b.conn.cleanup_policy_set(policy))
        .await
        .unwrap();
    let target = b.target("w").await;
    let done = b.run(delete_of(vec![target])).await;
    assert_eq!(done[0].outcome, "failed", "{done:?}");
    assert!(b.alive("w").await, "espace gardé");
    let kept = b.kept("w").await;
    assert_eq!(
        (kept.action.as_str(), kept.keep_cause.as_str()),
        ("keep", "git-unknown"),
        "{kept:?}"
    );
    let still = Command::new("git")
        .envs(common::test_git::isolated_env(&b.root))
        .args(["rev-parse", "HEAD"])
        .current_dir(wt.join("sub"))
        .output()
        .unwrap()
        .stdout;
    assert_eq!(still, local, "commit local du sous-module perdu");
    // L2 : la suppression refusée par git n'est pas une carte en échec pour l'utilisateur.
    let snapshot = b.conn.project_list().await.unwrap();
    assert!(snapshot.operations.is_empty(), "{:?}", snapshot.operations);
    // m7 : refus durable (`submodule_refused`, un `git_failed` étant passager), la cible n'est plus
    // proposée tant que ses preuves ne changent pas.
    let plan = b.announced(b.conn.cleanup_preview(true)).await.unwrap();
    let again = plan.items.iter().find(|c| c.workspace_id == "w").unwrap();
    assert!(again.dismissed, "reproposée : {again:?}");
    common::git(
        &wt,
        &["commit", "-q", "--allow-empty", "--no-verify", "-m", "neuf"],
    );
    common::git(&wt, &["push", "-q", "origin", "w"]);
    let plan = b.announced(b.conn.cleanup_preview(true)).await.unwrap();
    let again = plan.items.iter().find(|c| c.workspace_id == "w").unwrap();
    assert!(!again.dismissed, "preuves changées : {again:?}");
}
