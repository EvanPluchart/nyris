//! Worktrees et scripts du démon de bout en bout : vrai pty-host et vrai démon lancés par le test, sous
//! un dossier personnel temporaire.
#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nyris_protocol::v1::{self, ClientKind, request::Method, response};
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, CloneReply, Connection, TerminalUpdate, connect};
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(15);

/// Dossier temporaire : données de Nyris, dossier personnel, configuration git et dépôts. Démon arrêté,
/// puis pty-host tué par son PID, à la destruction.
struct Home {
    daemon: Option<common::Proc>,
    paths: Paths,
    _host: common::Proc,
    dir: tempfile::TempDir,
    /// `PATH` du démon, s'il n'est pas celui du test.
    path: Option<String>,
    /// Environnement de connexion coupé (`NYRIS_LOGIN_ENV=0`) : les shells gardent le `PATH` du démon.
    no_login_env: bool,
}

impl Home {
    async fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("data")).unwrap();
        std::fs::create_dir_all(&paths.data_dir).unwrap();
        std::fs::create_dir(dir.path().join("home")).unwrap();
        // Jamais le vrai `~/nyris/workspaces`.
        let settings =
            serde_json::json!({ "workspaces": { "dir": dir.path().join("workspaces") } });
        std::fs::write(paths.settings_path(), settings.to_string()).unwrap();
        let host = common::launch_host(&paths).await;
        Home {
            daemon: None,
            paths,
            _host: host,
            dir,
            path: None,
            no_login_env: false,
        }
    }

    /// Racine du test, liens résolus (`/var` de macOS).
    fn root(&self) -> PathBuf {
        std::fs::canonicalize(self.dir.path()).unwrap()
    }

    /// Lance le démon : dossier personnel et configuration git temporaires, rien du propriétaire.
    async fn connect(&mut self) -> Connection {
        let mut cmd = Command::new(common::daemon_bin());
        for var in common::test_git::IDENTITY_VARS {
            cmd.env_remove(var);
        }
        // Aucun mandataire hérité ne reçoit les adresses (et faux secrets) des tests.
        for var in [
            "http_proxy",
            "https_proxy",
            "all_proxy",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
        ] {
            cmd.env_remove(var);
        }
        if let Some(path) = &self.path {
            cmd.env("PATH", path);
        }
        if self.no_login_env {
            cmd.env("NYRIS_LOGIN_ENV", "0");
        }
        let home = self.root().join("home");
        let child = cmd
            .envs(common::test_git::isolated_env(self.dir.path()))
            .env("NYRIS_HOME", &self.paths.data_dir)
            .env("HOME", &home)
            .env("USERPROFILE", &home)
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
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Arrête le démon (le pty-host et ses terminaux continuent).
    async fn stop(&mut self, conn: Connection) {
        conn.shutdown().await.unwrap();
        self.daemon.as_mut().unwrap().exited().await;
    }

    /// Démon, dépôt déclaré dont `orca.yaml` porte `yaml`, et un worktree lié `name` découvert.
    async fn with_worktree(&mut self, name: &str, yaml: &str) -> Fixture {
        let root = self.root();
        let repo = common::git_repo(&root);
        std::fs::write(repo.join("orca.yaml"), yaml).unwrap();
        common::git(&repo, &["add", "orca.yaml"]);
        common::git(&repo, &["commit", "-q", "-m", "setup"]);
        let path = root.join(name);
        let arg = path.to_str().unwrap();
        common::git(&repo, &["worktree", "add", "-q", "-b", "lie", arg]);
        let conn = self.connect().await;
        let add = v1::ProjectAdd {
            path: repo.to_str().unwrap().into(),
            as_folder: false,
        };
        let project = match conn.request(Method::ProjectAdd(add)).await.unwrap() {
            response::Result::Created(c) => c.id,
            other => panic!("Created attendu : {other:?}"),
        };
        let s = snapshot_until(&conn, |s| s.workspaces.iter().any(|w| w.kind == "worktree")).await;
        let ws = s.workspaces.iter().find(|w| w.kind == "worktree").unwrap();
        Fixture {
            ws: ws.id.clone(),
            conn,
            project,
            repo,
            path,
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        common::stop_daemons(&self.paths);
    }
}

struct Fixture {
    conn: Connection,
    project: String,
    ws: String,
    repo: PathBuf,
    path: PathBuf,
}

impl Fixture {
    /// Empreinte à approuver, telle que l'aperçu la donne à l'app.
    async fn hash(&self) -> String {
        let req = v1::WorkspaceCreatePreview {
            project_id: self.project.clone(),
            name: "x".into(),
            ..Default::default()
        };
        let preview = self.conn.workspace_create_preview(req).await.unwrap();
        preview.setup.unwrap().hash
    }

    async fn workspace(&self, ok: impl Fn(&v1::Workspace) -> bool) -> v1::Workspace {
        let find = |s: &v1::ProjectSnapshot| s.workspaces.iter().find(|w| w.id == self.ws).cloned();
        let s = snapshot_until(&self.conn, |s| find(s).is_some_and(|w| ok(&w))).await;
        find(&s).unwrap()
    }

    /// L'espace une fois son setup dans l'état `state`.
    async fn setup(&self, state: &str) -> v1::Workspace {
        self.workspace(|w| w.setup_state == state).await
    }

    async fn terminal(&self, id: &str) -> Option<v1::TerminalInfo> {
        let list = self.conn.terminal_list().await.unwrap();
        list.into_iter().find(|t| t.terminal_id == id)
    }
}

/// Setup `script` (une ligne) dans un `orca.yaml`.
fn yaml(script: &str) -> String {
    format!(
        "scripts:\n  setup: |\n    {}\n",
        script.replace('\n', "\n    ")
    )
}

fn code(r: Result<(), ClientError>) -> String {
    match r {
        Err(ClientError::Daemon(e)) => e.code,
        other => panic!("erreur du démon attendue : {other:?}"),
    }
}

async fn snapshot(conn: &Connection) -> v1::ProjectSnapshot {
    match conn.request(Method::ProjectList(v1::ProjectList {})).await {
        Ok(response::Result::ProjectSnapshot(s)) => s,
        other => panic!("ProjectSnapshot attendu : {other:?}"),
    }
}

/// Instantané qui vérifie `ok`, relu à chaque `ProjectsChanged` (abonné avant la première lecture).
async fn snapshot_until(
    conn: &Connection,
    ok: impl Fn(&v1::ProjectSnapshot) -> bool,
) -> v1::ProjectSnapshot {
    let mut events = conn.events();
    let mut last = None;
    let found = timeout(WAIT, async {
        loop {
            let s = snapshot(conn).await;
            if ok(&s) {
                return s;
            }
            last = Some(s);
            while !matches!(
                events.recv().await.unwrap().kind,
                Some(v1::event::Kind::ProjectsChanged(_))
            ) {}
        }
    })
    .await;
    found.unwrap_or_else(|_| panic!("instantané attendu, dernier : {last:?}"))
}

fn lines(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().map(str::to_owned).collect()
}

/// Terminal d'arrière-plan de l'espace, dans son dossier, variables des trois outils, dossier personnel
/// du test. Le nom du worktree, hostile, reste une donnée.
#[tokio::test]
async fn setup_runs_in_background_terminal() {
    let mut home = Home::new().await;
    let name = "a'b\"$(touch injecte)`touch injecte`; touch injecte #";
    let script = "printf '%s\\n' \"$ORCA_WORKSPACE_NAME\" \"$CONDUCTOR_ROOT_PATH\" \"$PWD\" \
                  \"$NYRIS_WORKSPACE_ID\" \"$HOME\" > \"$ORCA_ROOT_PATH/sortie\"";
    let f = home.with_worktree(name, &yaml(script)).await;
    f.conn.setup_run(&f.ws, &f.hash().await).await.unwrap();
    let ws = f.setup("succeeded").await;
    let t = f.terminal(&ws.setup_terminal_id).await.unwrap();
    assert!(t.background && t.exited, "{t:?}");
    assert_eq!(t.workspace_id, f.ws);
    let personal = home.root().join("home");
    let want = [
        name,
        f.repo.to_str().unwrap(),
        f.path.to_str().unwrap(),
        &f.ws,
        personal.to_str().unwrap(),
    ];
    assert_eq!(lines(&f.repo.join("sortie")), want);
    // Arbre de travail intact : ni lanceur, ni commande glissée par le nom.
    let mut files: Vec<_> = std::fs::read_dir(&f.path)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(files, [".git", "orca.yaml"]);
}

/// Rien ne part sans l'approbation du contenu exact du worktree.
#[tokio::test]
async fn changed_or_unapproved_setup_never_runs() {
    let mut home = Home::new().await;
    let f = home.with_worktree("wt", &yaml("touch lance-a")).await;
    let approved = f.hash().await;
    assert_eq!(
        code(f.conn.setup_run(&f.ws, "").await),
        "setup_trust_mismatch"
    );
    // Le worktree porte un autre script que celui approuvé sur le checkout principal.
    std::fs::write(f.path.join("orca.yaml"), yaml("touch lance-b")).unwrap();
    assert_eq!(
        code(f.conn.setup_run(&f.ws, &approved).await),
        "setup_trust_mismatch"
    );
    // Script local et `run-both` : la part du fichier bloque tout.
    let settings = v1::ProjectSettingsSet {
        project_id: f.project.clone(),
        local_setup: Some("touch lance-local".into()),
        command_source: Some("run-both".into()),
        ..Default::default()
    };
    f.conn.project_settings_set(settings).await.unwrap();
    assert_eq!(
        code(f.conn.setup_run(&f.ws, "").await),
        "setup_trust_mismatch"
    );
    let ws = f.workspace(|_| true).await;
    assert_eq!((ws.setup_state, ws.live_terminals), (String::new(), 0));
    assert!(f.conn.terminal_list().await.unwrap().is_empty());

    // Script local seul : écrit dans Nyris, aucune approbation.
    let settings = v1::ProjectSettingsSet {
        project_id: f.project.clone(),
        command_source: Some("local-only".into()),
        ..Default::default()
    };
    f.conn.project_settings_set(settings).await.unwrap();
    f.conn.setup_run(&f.ws, "").await.unwrap();
    f.setup("succeeded").await;
    let ran = |name: &str| f.path.join(name).exists();
    assert!(ran("lance-local") && !ran("lance-a") && !ran("lance-b"));
}

/// Première commande en échec : le reste ne tourne pas.
#[tokio::test]
async fn setup_failure_marks_failed() {
    let mut home = Home::new().await;
    let f = home
        .with_worktree("wt", &yaml("(exit 3)\ntouch apres"))
        .await;
    f.conn.setup_run(&f.ws, &f.hash().await).await.unwrap();
    let ws = f.setup("failed").await;
    let t = f.terminal(&ws.setup_terminal_id).await.unwrap();
    assert_eq!(t.exit_code, Some(3));
    assert!(!f.path.join("apres").exists());
}

/// Setup qui attend d'être libéré par le test.
fn waits_for_release(home: &Home) -> (PathBuf, String) {
    let fifo = home.root().join("libere");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let script = yaml("cat \"$ORCA_ROOT_PATH/../libere\"");
    (fifo, script)
}

/// Ouvre le tube nommé en écriture : le `cat` du setup finit. Sur un fil à part, borné par `WAIT`.
async fn release(fifo: PathBuf) {
    let open = tokio::task::spawn_blocking(move || std::fs::write(fifo, "x"));
    timeout(WAIT, open).await.unwrap().unwrap().unwrap();
}

#[tokio::test]
async fn setup_interrupted_marks_failed() {
    let mut home = Home::new().await;
    let (_fifo, script) = waits_for_release(&home);
    let f = home.with_worktree("wt", &script).await;
    f.conn.setup_run(&f.ws, &f.hash().await).await.unwrap();
    let ws = f.setup("running").await;
    f.conn.terminal_kill(&ws.setup_terminal_id).await.unwrap();
    f.setup("failed").await;
}

/// Encore en cours : `conflict`, même pour deux demandes simultanées ; fini : remplacé.
#[tokio::test]
async fn rerun_setup_replaces_finished_terminal() {
    let mut home = Home::new().await;
    let (fifo, script) = waits_for_release(&home);
    let f = home.with_worktree("wt", &script).await;
    let hash = f.hash().await;
    let (a, b) = tokio::join!(
        f.conn.setup_run(&f.ws, &hash),
        f.conn.setup_run(&f.ws, &hash)
    );
    assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
    assert_eq!(code(if a.is_ok() { b } else { a }), "conflict");
    let first = f.setup("running").await.setup_terminal_id;
    assert_eq!(f.conn.terminal_list().await.unwrap().len(), 1);
    release(fifo.clone()).await;
    f.setup("succeeded").await;

    // Approuvée au premier lancement : plus d'empreinte à donner.
    f.conn.setup_run(&f.ws, "").await.unwrap();
    let second = f
        .workspace(|w| w.setup_state == "running" && w.setup_terminal_id != first)
        .await;
    assert!(f.terminal(&first).await.is_none(), "l'ancien est oublié");
    assert!(f.terminal(&second.setup_terminal_id).await.is_some());
    release(fifo).await;
    f.setup("succeeded").await;
}

/// Démon relancé pendant un setup : toujours en cours, et sa fin est notée.
#[tokio::test]
async fn setup_survives_daemon_restart() {
    let mut home = Home::new().await;
    let (fifo, script) = waits_for_release(&home);
    let mut f = home.with_worktree("wt", &script).await;
    f.conn.setup_run(&f.ws, &f.hash().await).await.unwrap();
    f.setup("running").await;
    home.stop(f.conn).await;
    f.conn = home.connect().await;
    // Rendue après la restauration des terminaux.
    assert_eq!(f.conn.terminal_list().await.unwrap().len(), 1);
    assert_eq!(f.workspace(|_| true).await.setup_state, "running");
    release(fifo).await;
    f.setup("succeeded").await;
}

/// Démon mort entre la sortie notée et l'état du setup : au démarrage, le code connu fait foi.
#[tokio::test]
async fn exit_noted_before_restart_settles() {
    let mut home = Home::new().await;
    let (_fifo, script) = waits_for_release(&home);
    let mut f = home.with_worktree("wt", &script).await;
    let hash = f.hash().await;
    for (code, state) in [
        (Some(0), "succeeded"),
        (Some(3), "failed"),
        (None, "failed"),
    ] {
        f.conn.setup_run(&f.ws, &hash).await.unwrap();
        let ws = f.setup("running").await;
        home.stop(f.conn).await;
        {
            let db = nyris_daemon::db::open(&home.paths.db_path).unwrap();
            db.terminal_exited(&ws.setup_terminal_id, code).unwrap();
        }
        f.conn = home.connect().await;
        assert_eq!(f.setup(state).await.setup_terminal_id, ws.setup_terminal_id);
    }
}

/// Issue du clonage `req`.
async fn cloned(conn: &Connection, req: v1::ProjectClone) -> v1::operation_done::Outcome {
    let mut events = conn.events();
    let op = match conn.project_clone(req).await.unwrap() {
        CloneReply::Started(op) => op,
        other => panic!("opération attendue : {other:?}"),
    };
    let done = timeout(WAIT, async {
        loop {
            match events.recv().await.unwrap().kind {
                Some(v1::event::Kind::OperationDone(d)) if d.op_id == op => return d.outcome,
                _ => {}
            }
        }
    });
    done.await.expect("clonage jamais fini").unwrap()
}

/// Dépôt cloné par le vrai démon, montré avec sa racine, rendu tel quel la fois suivante ; un échec ne
/// laisse ni dossier, ni mot de passe dans le journal.
#[tokio::test]
async fn clone_through_the_daemon() {
    use v1::operation_done::Outcome;
    let mut home = Home::new().await;
    let root = home.root();
    let repo = common::git_repo(&root);
    let conn = home.connect().await;
    let parent = root.join("home").join("projects");
    let req = |url: &str| v1::ProjectClone {
        url: url.into(),
        parent: parent.to_str().unwrap().into(),
        ..Default::default()
    };
    // Port fermé de cette machine : échec aussitôt, sans réseau.
    let secret = "http://user:s3cret@127.0.0.1:1/repo?token=s3cret";
    match cloned(&conn, req(secret)).await {
        Outcome::Error(e) => {
            assert_eq!(e.code, "git_failed");
            assert!(!e.message.contains("s3cret"), "{}", e.message);
        }
        other => panic!("échec attendu : {other:?}"),
    }
    assert!(!parent.exists());

    let url = format!("file://{}", repo.display());
    let mut ids = Vec::new();
    for _ in 0..2 {
        match cloned(&conn, req(&url)).await {
            Outcome::Result(r) => ids.push(r.project_id),
            other => panic!("projet attendu : {other:?}"),
        }
    }
    assert_eq!(ids[0], ids[1]);
    let s = snapshot_until(&conn, |s| s.workspaces.iter().any(|w| w.branch == "main")).await;
    assert_eq!(s.projects.len(), 1);
    assert_eq!(s.projects[0].checkouts[0].setup_method, "cloned");
    let clone = parent.join("repo");
    assert_eq!(Path::new(&s.workspaces[0].path), clone);
    assert_eq!(std::fs::read_dir(&parent).unwrap().count(), 1);

    home.stop(conn).await;
    let logs = Command::new("grep")
        .args(["-rlF", "s3cret"])
        .arg(&home.paths.data_dir)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(logs.stdout).unwrap(), "");
    let traced = Command::new("grep")
        .args(["-rqF", "clonage :"])
        .arg(&home.paths.logs_dir)
        .status()
        .unwrap();
    assert!(traced.success(), "l'échec est journalisé");
}

/// Relance le pty-host suspendu (`SIGSTOP`) à la sortie du test, même s'il échoue avant.
struct Resume(i32);

impl Drop for Resume {
    fn drop(&mut self) {
        // SAFETY: `kill(2)` n'a pas de précondition mémoire ; le PID est celui d'un enfant du test.
        unsafe { libc::kill(self.0, libc::SIGCONT) };
    }
}

/// Pty-host trop lent : l'erreur est rendue, puis le script parti en retard est tué. `conflict` jusqu'à
/// sa mort : jamais deux setups à la fois, et le premier ne va pas au bout.
#[tokio::test]
async fn late_setup_is_killed_before_a_rerun() {
    let mut home = Home::new().await;
    let fifo = home.root().join("libere");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let script = "cd \"$ORCA_ROOT_PATH/..\"\ncat libere\necho fin >> trace";
    let f = home.with_worktree("wt", &yaml(script)).await;
    let hash = f.hash().await;
    let host = Resume(home._host.0.id() as i32);
    // SAFETY: voir `Resume`.
    assert_eq!(unsafe { libc::kill(host.0, libc::SIGSTOP) }, 0);
    let late = f.conn.setup_run(&f.ws, &hash).await;
    assert_eq!(code(late), "pty_host_unavailable");
    assert_eq!(code(f.conn.setup_run(&f.ws, "").await), "conflict");
    drop(host);

    let deadline = Instant::now() + common::GUARD;
    while let Err(ClientError::Daemon(e)) = f.conn.setup_run(&f.ws, "").await {
        assert_eq!(e.code, "conflict");
        assert!(Instant::now() < deadline, "réservation jamais rendue");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let ws = f.setup("running").await;
    let terminals = f.conn.terminal_list().await.unwrap();
    let live: Vec<_> = terminals.iter().filter(|t| !t.exited).collect();
    assert_eq!(live.len(), 1, "{terminals:?}");
    assert_eq!(live[0].terminal_id, ws.setup_terminal_id);
    release(fifo).await;
    f.setup("succeeded").await;
    assert_eq!(lines(&home.root().join("trace")), ["fin"]);
}

#[path = "fixtures/orca_profile.rs"]
mod orca_profile;

/// Crée un espace et attend la fin de l'opération.
async fn created(conn: &Connection, req: v1::WorkspaceCreate) -> v1::OperationResult {
    let mut events = conn.events();
    let op = conn.workspace_create(req).await.unwrap();
    let done = timeout(WAIT, async {
        loop {
            match events.recv().await.unwrap().kind {
                Some(v1::event::Kind::OperationDone(d)) if d.op_id == op => return d.outcome,
                _ => {}
            }
        }
    });
    match done.await.expect("création jamais finie") {
        Some(v1::operation_done::Outcome::Result(r)) => r,
        other => panic!("espace attendu : {other:?}"),
    }
}

/// L'espace `id` une fois son setup réussi ; rend son dossier.
async fn set_up(conn: &Connection, id: &str) -> PathBuf {
    let find = |s: &v1::ProjectSnapshot| s.workspaces.iter().find(|w| w.id == id).cloned();
    let ok = |s: &v1::ProjectSnapshot| find(s).is_some_and(|w| w.setup_state == "succeeded");
    let ws = find(&snapshot_until(conn, ok).await).unwrap();
    assert!(!ws.setup_terminal_id.is_empty());
    ws.path.into()
}

/// Script approuvé dans Orca, importé, inchangé : lancé sans rien demander ; modifié : décision demandée.
#[tokio::test]
async fn approved_orca_setup_runs_without_prompt() {
    let mut home = Home::new().await;
    let root = home.root();
    let repo = common::git_repo(&root);
    let commit = |script: &str| {
        std::fs::write(repo.join("orca.yaml"), yaml(script)).unwrap();
        common::git(&repo, &["add", "orca.yaml"]);
        common::git(&repo, &["commit", "-q", "-m", "setup"]);
    };
    commit("touch lance");
    let orca = root.join("orca");
    let profile = orca_profile::orca_profile(&orca, "p");
    let repos = serde_json::json!([
        { "id": "ra", "path": repo, "displayName": "ra", "badgeColor": "#123456", "kind": "git" }
    ]);
    profile.put_document("repos", &repos, 1);
    let approved = serde_json::json!({
        "contentHash": orca_profile::sha256_hex("touch lance"), "approvedAt": 5
    });
    let ui = serde_json::json!({ "trustedOrcaHooks": { "ra": { "setup": approved } } });
    profile.put_document("ui", &ui, 1);
    drop(profile.close());
    let conn = home.connect().await;
    let import = v1::ImportOrca {
        user_data: orca.to_str().unwrap().into(),
        ..Default::default()
    };
    conn.request(Method::ImportOrca(import)).await.unwrap();
    let project_id = snapshot(&conn).await.projects[0].id.clone();
    let req = |name: &str| v1::WorkspaceCreate {
        project_id: project_id.clone(),
        name: name.into(),
        ..Default::default()
    };
    let result = created(&conn, req("a")).await;
    assert!(
        result.setup_skipped.is_empty() && result.warnings.is_empty(),
        "{result:?}"
    );
    let path = set_up(&conn, &result.workspace_id).await;
    assert_eq!(path, root.join("workspaces/repo/a"));
    assert!(path.join("lance").exists() && !repo.join("lance").exists());

    commit("touch autre");
    let refused = conn.workspace_create(req("b")).await.map(drop);
    assert_eq!(code(refused), "setup_decision_required");
    assert!(!root.join("workspaces/repo/b").exists());
}

/// Approuvé avec « toujours pour ce projet » : lancé, retenu, et la version suivante part sans empreinte.
#[tokio::test]
async fn always_trusted_runs_changed_file() {
    let mut home = Home::new().await;
    let f = home.with_worktree("wt", &yaml("touch lance-a")).await;
    let req = |name: &str| v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: name.into(),
        ..Default::default()
    };
    let first = v1::WorkspaceCreate {
        setup: "run".into(),
        approved_setup_hash: f.hash().await,
        always_trust: true,
        ..req("a")
    };
    let result = created(&f.conn, first).await;
    let path = set_up(&f.conn, &result.workspace_id).await;
    assert!(path.join("lance-a").exists());

    std::fs::write(f.repo.join("orca.yaml"), yaml("touch lance-b")).unwrap();
    common::git(&f.repo, &["commit", "-q", "-a", "-m", "b"]);
    let result = created(&f.conn, req("b")).await;
    assert_eq!(result.setup_skipped, "");
    let path = set_up(&f.conn, &result.workspace_id).await;
    assert!(path.join("lance-b").exists());
}

/// Démon arrêté pendant `git worktree add` : création annulée, nettoyée, arrêt sous 10 s ; rien au
/// redémarrage.
#[tokio::test]
async fn shutdown_cancels_running_creation() {
    let mut home = Home::new().await;
    let bin = home.root().join("bin");
    home.path = Some(common::test_git::stuck_worktree_add(&bin));
    let f = home.with_worktree("wt", "").await;
    let req = v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: "x".into(),
        ..Default::default()
    };
    f.conn.workspace_create(req).await.unwrap();
    let deadline = Instant::now() + common::GUARD;
    while !bin.join("pid").exists() {
        assert!(Instant::now() < deadline, "git jamais lancé");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let target = home.root().join("workspaces/repo/x");
    assert!(target.join("moitie").exists());
    let started = Instant::now();
    home.stop(f.conn).await;
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert!(!target.exists());
    let left = std::fs::read_dir(f.repo.join(".git/worktrees")).unwrap();
    assert_eq!(left.count(), 1, "seul `wt` reste inscrit");
    assert!(!f.repo.join(".git/refs/heads/x").exists());
    let conn = home.connect().await;
    let s = snapshot(&conn).await;
    assert_eq!((s.workspaces.len(), s.operations.len()), (2, 0));
}

/// Dossier partagé ignoré : lié dans le nouvel espace ; `.env` de `.worktreeinclude` : copié ; dossier
/// partagé suivi par git : un avertissement, pas de lien.
#[tokio::test]
async fn create_links_and_copies() {
    let mut home = Home::new().await;
    let yaml = "worktree:\n  sharedDirectories:\n    - node_modules\n    - src\n";
    let f = home.with_worktree("wt", yaml).await;
    std::fs::write(f.repo.join(".gitignore"), "node_modules/\n.env\n").unwrap();
    std::fs::write(f.repo.join(".worktreeinclude"), ".env\n").unwrap();
    std::fs::create_dir(f.repo.join("src")).unwrap();
    std::fs::write(f.repo.join("src/main.rs"), "").unwrap();
    common::git(&f.repo, &["add", "."]);
    common::git(&f.repo, &["commit", "-q", "-m", "partage"]);
    std::fs::create_dir(f.repo.join("node_modules")).unwrap();
    std::fs::write(f.repo.join("node_modules/a"), "A").unwrap();
    std::fs::write(f.repo.join(".env"), "SECRET=1").unwrap();
    let req = v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: "x".into(),
        ..Default::default()
    };
    let result = created(&f.conn, req).await;
    assert_eq!(result.warnings, ["shared_dir_not_ignored"]);
    let path = home.root().join("workspaces/repo/x");
    let link = path.join("node_modules").symlink_metadata().unwrap();
    assert!(link.file_type().is_symlink());
    assert_eq!(
        std::fs::read_link(path.join("node_modules")).unwrap(),
        f.repo.join("node_modules")
    );
    assert_eq!(
        std::fs::read_to_string(path.join(".env")).unwrap(),
        "SECRET=1"
    );
    let src = path.join("src").symlink_metadata().unwrap();
    assert!(src.is_dir() && path.join("src/main.rs").exists());
}

/// Archive `script` dans un `orca.yaml`.
fn archive_yaml(script: &str) -> String {
    format!(
        "scripts:\n  archive: |\n    {}\n",
        script.replace('\n', "\n    ")
    )
}

/// Supprime l'espace de `f` et attend la fin de l'opération.
async fn delete(f: &Fixture, req: v1::WorkspaceDelete) -> v1::operation_done::Outcome {
    let mut events = f.conn.events();
    let req = v1::WorkspaceDelete {
        workspace_id: f.ws.clone(),
        ..req
    };
    let op = f.conn.workspace_delete(req).await.unwrap();
    let done = timeout(WAIT, async {
        loop {
            match events.recv().await.unwrap().kind {
                Some(v1::event::Kind::OperationDone(d)) if d.op_id == op => return d.outcome,
                _ => {}
            }
        }
    });
    done.await.expect("suppression jamais finie").unwrap()
}

fn removed(outcome: v1::operation_done::Outcome) -> v1::OperationResult {
    match outcome {
        v1::operation_done::Outcome::Result(r) => r,
        other => panic!("suppression attendue : {other:?}"),
    }
}

/// Archive en échec : la suppression s'arrête aussitôt (C3), sortie dans l'erreur, worktree présent ;
/// « Supprimer quand même » : supprimé, l'archive a tourné de nouveau.
#[tokio::test]
async fn archive_failure_blocks() {
    let mut home = Home::new().await;
    let script = "echo boum >> \"$ORCA_ROOT_PATH/../trace\"\necho boum\nexit 1";
    let f = home.with_worktree("wt", &archive_yaml(script)).await;
    let check = f.conn.workspace_delete_check(&f.ws).await.unwrap();
    assert_eq!(
        (check.archive_source.as_str(), check.archive_trusted),
        ("file", false)
    );
    assert_eq!(check.archive_script, script);
    let approve = v1::WorkspaceDelete {
        approved_archive_hash: check.archive_hash.clone(),
        ..Default::default()
    };
    let started = Instant::now();
    match delete(&f, approve.clone()).await {
        v1::operation_done::Outcome::Error(e) => {
            assert_eq!(e.code, "archive_hook_failed");
            assert!(e.message.contains("boum"), "{}", e.message);
        }
        other => panic!("échec attendu : {other:?}"),
    }
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(f.path.join(".git").exists());
    assert!(
        f.conn
            .workspace_delete_check(&f.ws)
            .await
            .unwrap()
            .archive_trusted
    );

    let anyway = v1::WorkspaceDelete {
        ignore_archive_failure: true,
        ..approve
    };
    let result = removed(delete(&f, anyway).await);
    assert_eq!(result.archive_hash, check.archive_hash);
    assert!(!f.path.exists());
    assert_eq!(lines(&home.root().join("trace")), ["boum", "boum"]);
}

/// Script du fichier jamais approuvé : pas lancé, averti, worktree supprimé quand même.
#[tokio::test]
async fn untrusted_archive_skipped() {
    let mut home = Home::new().await;
    let f = home
        .with_worktree("wt", &archive_yaml("touch \"$ORCA_ROOT_PATH/lance\""))
        .await;
    let result = removed(delete(&f, Default::default()).await);
    assert_eq!(result.warnings, ["archive_untrusted"]);
    assert_eq!(result.archive_hash, "");
    assert!(!f.repo.join("lance").exists());
    assert!(!f.path.exists());
}

/// Empreinte approuvée dans la demande : le script tourne dans le worktree, terminal « Archive » de
/// l'espace ; l'empreinte est rendue et retenue.
#[tokio::test]
async fn approved_archive_runs() {
    let mut home = Home::new().await;
    let script = "pwd > \"$ORCA_ROOT_PATH/lance\"";
    let f = home.with_worktree("wt", &archive_yaml(script)).await;
    let hash = f
        .conn
        .workspace_delete_check(&f.ws)
        .await
        .unwrap()
        .archive_hash;
    let approve = v1::WorkspaceDelete {
        approved_archive_hash: hash.clone(),
        ..Default::default()
    };
    let result = removed(delete(&f, approve).await);
    assert_eq!((result.archive_hash, result.warnings.len()), (hash, 0));
    assert_eq!(lines(&f.repo.join("lance")), [f.path.to_str().unwrap()]);
    assert!(!f.path.exists());
}

/// Après la suppression, une relecture des worktrees ne fait reparaître aucune carte « disparu ».
#[tokio::test]
async fn delete_leaves_no_gone_card() {
    let mut home = Home::new().await;
    let f = home.with_worktree("wt", "").await;
    removed(delete(&f, Default::default()).await);
    f.conn.project_refresh(&f.project).await.unwrap();
    let s = snapshot(&f.conn).await;
    let path = f.path.to_str().unwrap();
    assert!(
        s.workspaces.iter().all(|w| w.id != f.ws && w.path != path),
        "{:?}",
        s.workspaces
    );
    assert!(s.operations.is_empty(), "{:?}", s.operations);
}

/// Terminal vivant de l'espace : fermé par la suppression.
#[tokio::test]
async fn terminals_closed_on_delete() {
    let mut home = Home::new().await;
    let f = home.with_worktree("wt", "").await;
    let mut events = f.conn.events();
    let create = v1::TerminalCreate {
        workspace_id: f.ws.clone(),
        cwd: f.path.to_str().unwrap().into(),
        ..Default::default()
    };
    let terminal = f.conn.terminal_create(create).await.unwrap();
    assert_eq!(
        f.conn
            .workspace_delete_check(&f.ws)
            .await
            .unwrap()
            .live_terminals,
        1
    );
    removed(delete(&f, Default::default()).await);
    let exited = timeout(WAIT, async {
        loop {
            if let Some(v1::event::Kind::TerminalExited(e)) = events.recv().await.unwrap().kind
                && e.terminal_id == terminal
            {
                return;
            }
        }
    });
    exited.await.expect("TerminalExited attendu");
    assert!(!f.path.exists());
}

/// L'archive détache HEAD et commite : relu après elle, le commit est sauvé sur une branche, la branche
/// d'avant reste.
#[tokio::test]
async fn archive_commit_on_detached_head_saved() {
    let mut home = Home::new().await;
    let script = "git checkout -q --detach\n\
                  git -c user.name=t -c user.email=t@t commit -q --allow-empty -m archive\n\
                  git rev-parse HEAD > \"$ORCA_ROOT_PATH/../sha\"";
    let f = home.with_worktree("wt", &archive_yaml(script)).await;
    let hash = f
        .conn
        .workspace_delete_check(&f.ws)
        .await
        .unwrap()
        .archive_hash;
    let approve = v1::WorkspaceDelete {
        approved_archive_hash: hash,
        ..Default::default()
    };
    let result = removed(delete(&f, approve).await);
    assert_eq!(result.saved_branch, "nyris/sauvegarde-wt");
    let sha = lines(&home.root().join("sha")).remove(0);
    // Chacun ancêtre de l'autre : le même commit.
    let saved = "refs/heads/nyris/sauvegarde-wt";
    common::git(&f.repo, &["merge-base", "--is-ancestor", saved, &sha]);
    common::git(&f.repo, &["merge-base", "--is-ancestor", &sha, saved]);
    common::git(&f.repo, &["rev-parse", "--verify", "-q", "refs/heads/lie"]);
    assert!(!f.path.exists());
}

/// Onglets par défaut : la commande de « Dev » affiche `nyris-ok` ; « Tests » n'en a pas.
const TABS: &str = "defaultTabs:\n  - title: Dev\n    command: \"printf 'nyris-%s\\\\n' ok\"\n    \
                    color: \"#22c55e\"\n  - title: Tests\n";

/// Terminaux d'onglet par défaut de l'espace `ws` (titrés), dans l'ordre de création.
async fn tab_terminals(conn: &Connection, ws: &str) -> Vec<v1::TerminalInfo> {
    let list = conn.terminal_list().await.unwrap();
    let ours = |t: &v1::TerminalInfo| t.workspace_id == ws && !t.tab_title.is_empty();
    list.into_iter().filter(ours).collect()
}

/// Historique et écran du terminal `id`, d'un instantané.
async fn screen(conn: &Connection, id: &str) -> String {
    let mut stream = conn.terminal_attach(id, 0, 0).await.unwrap();
    let Some(TerminalUpdate::Snapshot(s)) = timeout(WAIT, stream.next()).await.unwrap() else {
        panic!("instantané attendu");
    };
    let grid = s.primary.unwrap_or_default();
    let rows = grid.scrollback.iter().rev().chain(&grid.rows);
    let text = |r: &v1::Row| r.runs.iter().map(|r| r.text.as_str()).collect::<String>();
    rows.map(text).collect::<Vec<_>>().join("\n")
}

/// Relu à chaque événement (repères OSC 133 compris) jusqu'à ce que `ok` le dise.
async fn until<T>(conn: &Connection, what: &str, read: impl AsyncFn() -> Option<T>) -> T {
    let mut events = conn.events();
    let found = timeout(WAIT, async {
        loop {
            if let Some(found) = read().await {
                return found;
            }
            // `Lagged` réveille aussi.
            let _ = events.recv().await;
        }
    });
    found
        .await
        .unwrap_or_else(|_| panic!("{what} : pas vu en {WAIT:?}"))
}

/// Écran du terminal `id` une fois qu'il montre `text`.
async fn showing(conn: &Connection, id: &str, text: &str) -> String {
    let read = async || Some(screen(conn, id).await).filter(|s| s.contains(text));
    until(conn, text, read).await
}

/// Une fois le shell de `id` prêt, un repère tapé par le test s'affiche ; rend l'écran d'alors.
async fn typed_marker(conn: &Connection, id: &str) -> String {
    let ready = async || {
        let list = conn.terminal_list().await.unwrap();
        list.iter()
            .any(|t| t.terminal_id == id && t.shell_ready)
            .then_some(())
    };
    until(conn, "shell prêt", ready).await;
    conn.terminal_input(id, b"printf 'fin-%s\\n' test\r")
        .await
        .unwrap();
    showing(conn, id, "fin-test").await
}

/// Setup approuvé : « Dev » puis « Tests », titre et couleur en indices, le terminal « Setup » à part ;
/// la commande de « Dev » part une fois, à la première invite.
#[tokio::test]
async fn default_tabs_open_in_order_with_hints() {
    let mut home = Home::new().await;
    let f = home
        .with_worktree("wt", &format!("{}{TABS}", yaml("true")))
        .await;
    let req = v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: "a".into(),
        setup: "run".into(),
        approved_setup_hash: f.hash().await,
        ..Default::default()
    };
    let result = created(&f.conn, req).await;
    assert!(result.warnings.is_empty(), "{result:?}");
    let tabs = tab_terminals(&f.conn, &result.workspace_id).await;
    let hints: Vec<_> = tabs
        .iter()
        .map(|t| (t.tab_title.as_str(), t.tab_color.as_str(), t.background))
        .collect();
    assert_eq!(hints, [("Dev", "green", true), ("Tests", "", true)]);
    set_up(&f.conn, &result.workspace_id).await;
    let dev = &tabs[0].terminal_id;
    showing(&f.conn, dev, "nyris-ok").await;
    let screen = typed_marker(&f.conn, dev).await;
    assert_eq!(screen.matches("nyris-ok").count(), 1, "{screen}");
}

/// Rien d'approuvé, setup sauté : les onglets s'ouvrent, sans leur commande.
#[tokio::test]
async fn untrusted_default_tabs_open_without_command() {
    let mut home = Home::new().await;
    let f = home
        .with_worktree("wt", &format!("{}{TABS}", yaml("true")))
        .await;
    let req = v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: "a".into(),
        setup: "skip".into(),
        ..Default::default()
    };
    let result = created(&f.conn, req).await;
    assert_eq!(result.warnings, ["default_tabs_not_run"], "{result:?}");
    assert_eq!(result.setup_skipped, "");
    let tabs = tab_terminals(&f.conn, &result.workspace_id).await;
    assert_eq!(tabs.len(), 2, "{tabs:?}");
    let screen = typed_marker(&f.conn, &tabs[0].terminal_id).await;
    assert!(!screen.contains("nyris-ok"), "{screen}");
}

/// Commande approuvée sur la branche principale, changée dans la branche : pas lancée.
#[tokio::test]
async fn changed_default_tabs_in_branch_not_run() {
    let mut home = Home::new().await;
    let f = home.with_worktree("wt", TABS).await;
    let trust = v1::HookTrust {
        project_id: f.project.clone(),
        file: "orca.yaml".into(),
        kind: "setup".into(),
        hash: f.hash().await,
        always: false,
    };
    f.conn.hook_trust(trust).await.unwrap();
    common::git(&f.path, &["checkout", "-q", "-b", "autre"]);
    let changed = TABS.replace(" ok\"", " ok; true\"");
    std::fs::write(f.path.join("orca.yaml"), changed).unwrap();
    common::git(&f.path, &["commit", "-q", "-a", "-m", "autre"]);
    common::git(&f.path, &["checkout", "-q", "lie"]);
    let req = v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: "a".into(),
        branch: "autre".into(),
        existing_branch: true,
        ..Default::default()
    };
    let result = created(&f.conn, req).await;
    assert_eq!(result.warnings, ["default_tabs_not_run"], "{result:?}");
    // Aucun script de setup : rien de sauté à dire, l'app parle des onglets.
    assert_eq!(result.setup_skipped, "");
    let tabs = tab_terminals(&f.conn, &result.workspace_id).await;
    assert_eq!(tabs.len(), 2, "{tabs:?}");
    let screen = typed_marker(&f.conn, &tabs[0].terminal_id).await;
    assert!(!screen.contains("nyris-ok"), "{screen}");
}

/// Fichier aux seules commandes d'onglet : une décision demandée comme pour un setup ; approuvé, la
/// commande part, sans terminal ni état de setup.
#[tokio::test]
async fn tabs_only_file_needs_decision() {
    let mut home = Home::new().await;
    let f = home.with_worktree("wt", TABS).await;
    let req = v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: "a".into(),
        ..Default::default()
    };
    let refused = f.conn.workspace_create(req.clone()).await.map(drop);
    assert_eq!(code(refused), "setup_decision_required");
    let preview = v1::WorkspaceCreatePreview {
        project_id: f.project.clone(),
        name: "a".into(),
        ..Default::default()
    };
    let setup = f.conn.workspace_create_preview(preview).await.unwrap();
    let setup = setup.setup.unwrap();
    let content = "# defaultTabs[1] Dev\nprintf 'nyris-%s\\n' ok";
    assert_eq!(
        (
            setup.source.as_str(),
            setup.file.as_str(),
            setup.script.as_str()
        ),
        ("file", "orca.yaml", content)
    );
    assert_eq!(setup.hash.len(), 64);
    let approved = v1::WorkspaceCreate {
        setup: "run".into(),
        approved_setup_hash: setup.hash,
        ..req
    };
    let result = created(&f.conn, approved).await;
    assert!(
        result.warnings.is_empty() && result.setup_skipped.is_empty(),
        "{result:?}"
    );
    let tabs = tab_terminals(&f.conn, &result.workspace_id).await;
    showing(&f.conn, &tabs[0].terminal_id, "nyris-ok").await;
    let list = f.conn.terminal_list().await.unwrap();
    let all = list
        .iter()
        .filter(|t| t.workspace_id == result.workspace_id);
    assert_eq!(all.count(), 2, "aucun terminal « Setup »");
    let s = snapshot(&f.conn).await;
    let ws = s.workspaces.iter().find(|w| w.id == result.workspace_id);
    assert_eq!(ws.unwrap().setup_state, "");
}

/// Contenu approuvé une première fois ; second espace en `skip` : les commandes partent, pas le setup.
#[tokio::test]
async fn skip_with_trusted_tabs_runs_commands() {
    let mut home = Home::new().await;
    let f = home
        .with_worktree("wt", &format!("{}{TABS}", yaml("touch setup-lance")))
        .await;
    let req = |name: &str| v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: name.into(),
        ..Default::default()
    };
    let first = v1::WorkspaceCreate {
        setup: "run".into(),
        approved_setup_hash: f.hash().await,
        ..req("a")
    };
    created(&f.conn, first).await;
    let skipped = v1::WorkspaceCreate {
        setup: "skip".into(),
        ..req("b")
    };
    let result = created(&f.conn, skipped).await;
    assert!(result.warnings.is_empty(), "{result:?}");
    let tabs = tab_terminals(&f.conn, &result.workspace_id).await;
    showing(&f.conn, &tabs[0].terminal_id, "nyris-ok").await;
    let s = snapshot(&f.conn).await;
    let ws = s.workspaces.iter().find(|w| w.id == result.workspace_id);
    let ws = ws.unwrap();
    assert_eq!(ws.setup_state, "");
    assert!(!Path::new(&ws.path).join("setup-lance").exists());
}

/// Empreinte du contenu de l'espace `ws`, telle que « Revoir » la montre.
async fn hash_of(f: &Fixture, ws: &str) -> String {
    let req = v1::WorkspaceCreatePreview {
        project_id: f.project.clone(),
        workspace_id: ws.into(),
        ..Default::default()
    };
    let preview = f.conn.workspace_create_preview(req).await.unwrap();
    preview.setup.unwrap().hash
}

/// « Revoir » après un `skip` (`trust_only`) : la confiance est retenue, rien ne part ; « Relancer le
/// setup » lance ensuite le setup sans redemander. Un ancien client (`setup_run` avec l'empreinte)
/// garde le comportement d'avant : le setup part.
#[tokio::test]
async fn revoir_after_skip_runs_nothing() {
    let mut home = Home::new().await;
    let f = home
        .with_worktree("wt", &format!("{}{TABS}", yaml("touch setup-lance")))
        .await;
    let skipped = |name: &str| v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: name.into(),
        setup: "skip".into(),
        ..Default::default()
    };
    let result = created(&f.conn, skipped("a")).await;
    assert_eq!(result.warnings, ["default_tabs_not_run"], "{result:?}");
    let ws = result.workspace_id;
    let hash = hash_of(&f, &ws).await;
    assert_eq!(
        code(f.conn.setup_trust(&ws, "faux").await),
        "setup_trust_mismatch"
    );
    f.conn.setup_trust(&ws, &hash).await.unwrap();
    let s = snapshot(&f.conn).await;
    let row = s.workspaces.iter().find(|w| w.id == ws).unwrap();
    assert_eq!(row.setup_state, "", "aucun setup lancé");
    assert!(!Path::new(&row.path).join("setup-lance").exists());
    let list = f.conn.terminal_list().await.unwrap();
    let setup = list
        .iter()
        .filter(|t| t.workspace_id == ws && t.tab_title.is_empty());
    assert_eq!(setup.count(), 0, "aucun terminal « Setup »");
    // « Relancer le setup » : la confiance retenue suffit.
    f.conn.setup_run(&ws, "").await.unwrap();
    let path = set_up(&f.conn, &ws).await;
    assert!(path.join("setup-lance").exists());

    // Ancien client : l'empreinte passée à `setup_run` lance aussi le setup.
    std::fs::write(
        f.repo.join("orca.yaml"),
        format!("{}{TABS}", yaml("touch autre")),
    )
    .unwrap();
    common::git(&f.repo, &["commit", "-q", "-a", "-m", "autre"]);
    let result = created(&f.conn, skipped("b")).await;
    let ws = result.workspace_id;
    f.conn
        .setup_run(&ws, &hash_of(&f, &ws).await)
        .await
        .unwrap();
    let path = set_up(&f.conn, &ws).await;
    assert!(path.join("autre").exists());
}

/// 256 onglets à titre seul (rien à approuver) : 10 ouverts, pas un de plus, et un avertissement.
#[tokio::test]
async fn default_tabs_are_capped() {
    let mut home = Home::new().await;
    let yaml = format!("defaultTabs:\n{}", "  - title: X\n".repeat(256));
    let f = home.with_worktree("wt", &yaml).await;
    let req = v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: "a".into(),
        ..Default::default()
    };
    let result = created(&f.conn, req).await;
    assert_eq!(result.warnings, ["default_tabs_capped"], "{result:?}");
    let tabs = tab_terminals(&f.conn, &result.workspace_id).await;
    assert_eq!(tabs.len(), 10);
}

/// Script local et commandes d'onglet du dépôt non approuvées : le setup local part comme en J3c
/// (création sans décision, « Relancer »), les commandes attendent ; approuvées, elles partent.
#[tokio::test]
async fn local_setup_runs_while_repo_tabs_wait() {
    let mut home = Home::new().await;
    let f = home.with_worktree("wt", TABS).await;
    let settings = v1::ProjectSettingsSet {
        project_id: f.project.clone(),
        local_setup: Some("touch local-lance".into()),
        ..Default::default()
    };
    f.conn.project_settings_set(settings).await.unwrap();
    f.conn.setup_run(&f.ws, "").await.unwrap();
    f.setup("succeeded").await;
    assert!(f.path.join("local-lance").exists());

    let req = |name: &str| v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: name.into(),
        ..Default::default()
    };
    let result = created(&f.conn, req("a")).await;
    assert_eq!(result.warnings, ["default_tabs_not_run"], "{result:?}");
    assert_eq!(result.setup_skipped, "");
    let path = set_up(&f.conn, &result.workspace_id).await;
    assert!(path.join("local-lance").exists());

    let ws = result.workspace_id;
    let hash = hash_of(&f, &ws).await;
    assert_eq!(
        code(f.conn.setup_trust(&ws, "faux").await),
        "setup_trust_mismatch"
    );
    f.conn.setup_trust(&ws, &hash).await.unwrap();
    let result = created(&f.conn, req("b")).await;
    assert!(result.warnings.is_empty(), "{result:?}");
    let tabs = tab_terminals(&f.conn, &result.workspace_id).await;
    showing(&f.conn, &tabs[0].terminal_id, "nyris-ok").await;
}

/// Script local décoché (`skip`), onglets du dépôt approuvés à la création : la confiance est
/// retenue et les commandes partent, le script local non (J3c).
#[tokio::test]
async fn approved_tabs_with_local_setup_skipped() {
    let mut home = Home::new().await;
    let f = home.with_worktree("wt", TABS).await;
    let settings = v1::ProjectSettingsSet {
        project_id: f.project.clone(),
        local_setup: Some("touch local-lance".into()),
        ..Default::default()
    };
    f.conn.project_settings_set(settings).await.unwrap();
    let req = v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: "a".into(),
        setup: "skip".into(),
        approved_setup_hash: hash_of(&f, &f.ws).await,
        ..Default::default()
    };
    let result = created(&f.conn, req).await;
    assert!(
        result.warnings.is_empty() && result.setup_skipped.is_empty(),
        "{result:?}"
    );
    let tabs = tab_terminals(&f.conn, &result.workspace_id).await;
    showing(&f.conn, &tabs[0].terminal_id, "nyris-ok").await;
    let s = snapshot(&f.conn).await;
    let ws = s.workspaces.iter().find(|w| w.id == result.workspace_id);
    let ws = ws.unwrap();
    assert_eq!(ws.setup_state, "");
    assert!(!Path::new(&ws.path).join("local-lance").exists());
}

/// Même chemin (`skip` avec une empreinte), empreinte fausse et « toujours » : rien n'est retenu,
/// ni pour ce contenu ni pour le projet ; les commandes attendent, à cette création comme à la
/// suivante.
#[tokio::test]
async fn wrong_hash_on_skip_records_nothing() {
    let mut home = Home::new().await;
    let f = home.with_worktree("wt", TABS).await;
    let settings = v1::ProjectSettingsSet {
        project_id: f.project.clone(),
        local_setup: Some("touch local-lance".into()),
        ..Default::default()
    };
    f.conn.project_settings_set(settings).await.unwrap();
    let req = |name: &str, hash: &str| v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: name.into(),
        setup: "skip".into(),
        approved_setup_hash: hash.into(),
        always_trust: true,
        ..Default::default()
    };
    let result = created(&f.conn, req("a", "faux")).await;
    assert_eq!(result.warnings, ["default_tabs_not_run"], "{result:?}");
    let result = created(&f.conn, req("b", "")).await;
    assert_eq!(result.warnings, ["default_tabs_not_run"], "{result:?}");
}

// J6b, tâche 8 : agent d'un nouvel espace, `wait-for-setup`.

impl Home {
    /// `PATH` fermé du démon (faux `claude` dans `<racine>/bin`, liens vers les seuls outils nécessaires
    /// pris dans `/usr/bin` et `/bin`, jamais le `PATH` du test), environnement de connexion coupé, faux
    /// `claude` en surcharge absolue : aucun vrai agent n'est détecté ni lancé. Le faux note ses
    /// arguments dans le fichier rendu.
    fn fake_claude(&mut self) -> PathBuf {
        const TOOLS: [&str; 16] = [
            "sh", "bash", "zsh", "env", "git", "touch", "rm", "mkdir", "cat", "sleep", "ps",
            "lsof", "uname", "sed", "awk", "ls",
        ];
        let root = self.root();
        let (bin, tools) = (root.join("bin"), root.join("tools"));
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&tools).unwrap();
        for name in TOOLS {
            let found = ["/usr/bin", "/bin"]
                .into_iter()
                .map(|d| Path::new(d).join(name))
                .find(|p| p.is_file());
            if let Some(found) = found {
                std::os::unix::fs::symlink(found, tools.join(name)).unwrap();
            }
        }
        let launched = root.join("launched");
        let claude = bin.join("claude");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n",
            launched.display()
        );
        std::fs::write(&claude, script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
        self.path = Some(format!("{}:{}", bin.display(), tools.display()));
        self.no_login_env = true;
        // Chemin absolu (`agents.claude.command`) : le shell du terminal, qui peut refaire son `PATH`
        // (`/etc/profile`), ne trouve jamais un vrai `claude` à sa place.
        let settings = self.paths.settings_path();
        let mut v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        v["agents"] = serde_json::json!({ "claude": { "command": [claude] } });
        std::fs::write(&settings, v.to_string()).unwrap();
        launched
    }
}

/// `typed_marker`, puis attend que le shell ait fini la commande du repère et redessiné son invite
/// (OSC 133 C, puis B) : la frappe du repère ne compte plus comme saisie en cours, et une frappe
/// suivante arrive bien après l'invite (le démon oublie la saisie à chaque repère A ou B). Sans cette
/// attente, sous un shell lent (zsh de macOS), l'invite du repère pouvait suivre la frappe et l'effacer,
/// ou la frappe du repère retenir le lancement.
async fn marker_then_prompt(conn: &Connection, id: &str) {
    let mut events = conn.events();
    typed_marker(conn, id).await;
    let back = async {
        let mut ran = false;
        loop {
            let event = match events.recv().await {
                Ok(event) => event,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(e) => panic!("événements : {e}"),
            };
            if let Some(v1::event::Kind::TerminalCommand(c)) = event.kind
                && c.terminal_id == id
            {
                match c.phase() {
                    v1::CommandPhase::Running => ran = true,
                    v1::CommandPhase::Input if ran => return,
                    _ => {}
                }
            }
        }
    };
    timeout(WAIT, back)
        .await
        .expect("invite jamais revenue après le repère");
}

/// Fichier `path` une fois écrit, `WAIT` au plus.
async fn written(path: &Path) -> String {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Ok(text) = std::fs::read_to_string(path) {
            return text;
        }
        assert!(
            Instant::now() < deadline,
            "{} : jamais écrit",
            path.display()
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

/// Terminal d'agent de l'espace `ws` (une commande en attente), une fois créé.
async fn pending_agent(conn: &Connection, ws: &str) -> String {
    let read = async || {
        let list = conn.terminal_list().await.unwrap();
        list.into_iter()
            .find(|t| t.workspace_id == ws && t.pending_launch)
            .map(|t| t.terminal_id)
    };
    until(conn, "agent en attente", read).await
}

/// `orca.yaml` : setup `script`, `wait-for-setup`, un onglet « Dev » qui crée `tab`.
fn waiting_yaml(script: &str, tab: &Path) -> String {
    format!(
        "{}setupAgentStartupPolicy: wait-for-setup\ndefaultTabs:\n  - title: Dev\n    command: \"touch {}\"\n",
        yaml(script),
        tab.display()
    )
}

fn with_agent(f: &Fixture, hash: String, prompt: &str) -> v1::WorkspaceCreate {
    v1::WorkspaceCreate {
        project_id: f.project.clone(),
        name: "a".into(),
        setup: "run".into(),
        approved_setup_hash: hash,
        agent: Some(v1::AgentLaunch {
            agent: "claude".into(),
            prompt: prompt.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `wait-for-setup` : setup qui attend un fichier témoin → ni l'agent ni la commande de l'onglet ne
/// partent, même le shell prêt ; témoin posé, setup réussi → les deux partent, l'agent avec son
/// identifiant de session et son invite.
#[tokio::test]
async fn wait_for_setup_holds_agent_and_tabs() {
    let mut home = Home::new().await;
    let launched = home.fake_claude();
    let root = home.root();
    let (go, tab) = (root.join("go"), root.join("tab-ran"));
    let script = format!("while [ ! -e '{}' ]; do sleep 0.05; done", go.display());
    let f = home.with_worktree("wt", &waiting_yaml(&script, &tab)).await;
    let result = created(&f.conn, with_agent(&f, f.hash().await, "go")).await;
    assert!(result.warnings.is_empty(), "{result:?}");
    let ws = result.workspace_id;
    let agent = pending_agent(&f.conn, &ws).await;
    // Shell prêt et entrée lue : une commande écrite serait passée avant le repère.
    marker_then_prompt(&f.conn, &agent).await;
    assert!(!launched.exists() && !tab.exists());
    assert!(f.terminal(&agent).await.unwrap().pending_launch);
    std::fs::write(&go, "").unwrap();
    set_up(&f.conn, &ws).await;
    let args = written(&launched).await;
    let words: Vec<&str> = args.split_whitespace().collect();
    assert_eq!(
        (words.len(), words[0], &words[2..]),
        (4, "--session-id", &["--", "go"][..])
    );
    written(&tab).await;
    assert!(!f.terminal(&agent).await.unwrap().pending_launch);
}

/// Setup en échec : bandeau « Setup en échec : agent non lancé », rien ne part, la commande reste en
/// attente ; « Lancer quand même » (`AgentLaunchNow`) la lance, une fois ; l'onglet ne part pas.
#[tokio::test]
async fn setup_failure_keeps_pending() {
    let mut home = Home::new().await;
    let launched = home.fake_claude();
    let tab = home.root().join("tab-ran");
    let f = home
        .with_worktree("wt", &waiting_yaml("exit 3", &tab))
        .await;
    let result = created(&f.conn, with_agent(&f, f.hash().await, "")).await;
    let ws = result.workspace_id;
    let agent = pending_agent(&f.conn, &ws).await;
    let failed = async || {
        let t = f.terminal(&agent).await?;
        t.banner
            .filter(|b| b.kind == v1::BannerKind::SetupFailed as i32)
    };
    let banner = until(&f.conn, "bandeau du setup", failed).await;
    assert_eq!(banner.text, "Setup en échec : agent non lancé");
    typed_marker(&f.conn, &agent).await;
    assert!(!launched.exists() && !tab.exists());
    assert!(f.terminal(&agent).await.unwrap().pending_launch);
    let now = |id: &str| {
        Method::AgentLaunchNow(v1::AgentLaunchNow {
            terminal_id: id.into(),
        })
    };
    f.conn.request(now(&agent)).await.unwrap();
    let args = written(&launched).await;
    assert!(args.starts_with("--session-id "), "{args}");
    let t = f.terminal(&agent).await.unwrap();
    assert!(!t.pending_launch && t.banner.is_none(), "{t:?}");
    let again = f.conn.request(now(&agent)).await.map(drop);
    assert_eq!(code(again), "not_found");
    assert!(!tab.exists());
}

/// Saisie en cours à l'invite quand la commande partirait : jamais collée à elle ; bandeau « Saisie en
/// cours : agent non lancé », toujours en attente ; « Lancer quand même » la lance.
#[tokio::test]
async fn typing_holds_launch() {
    let mut home = Home::new().await;
    let launched = home.fake_claude();
    let root = home.root();
    let (go, tab) = (root.join("go"), root.join("tab-ran"));
    let script = format!("while [ ! -e '{}' ]; do sleep 0.05; done", go.display());
    let f = home.with_worktree("wt", &waiting_yaml(&script, &tab)).await;
    let result = created(&f.conn, with_agent(&f, f.hash().await, "go")).await;
    let agent = pending_agent(&f.conn, &result.workspace_id).await;
    marker_then_prompt(&f.conn, &agent).await;
    // Une ligne commencée, sans Entrée.
    f.conn
        .terminal_input(&agent, b"echo commenc")
        .await
        .unwrap();
    // Rien de l'écran n'est attendu : zsh (macOS) peut ne redessiner la ligne que plus tard. La frappe
    // acceptée par le démon après l'invite (OSC 133 B) suffit à la compter comme saisie en cours.
    std::fs::write(&go, "").unwrap();
    let held = async || {
        let t = f.terminal(&agent).await?;
        t.banner
            .filter(|b| b.text == "Saisie en cours : agent non lancé")
            .map(|b| (b.kind, t.pending_launch))
    };
    let (kind, pending) = until(&f.conn, "bandeau de saisie", held).await;
    assert_eq!(kind, v1::BannerKind::SetupFailed as i32);
    assert!(pending && !launched.exists());
    // La ligne effacée (Ctrl-U), puis « Lancer quand même ».
    f.conn.terminal_input(&agent, b"\x15").await.unwrap();
    let now = Method::AgentLaunchNow(v1::AgentLaunchNow {
        terminal_id: agent.clone(),
    });
    f.conn.request(now).await.unwrap();
    let args = written(&launched).await;
    assert!(
        args.starts_with("--session-id ") && args.trim_end().ends_with("-- go"),
        "{args}"
    );
    let t = f.terminal(&agent).await.unwrap();
    assert!(!t.pending_launch && t.banner.is_none(), "{t:?}");
}
