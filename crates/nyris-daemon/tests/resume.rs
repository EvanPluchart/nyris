//! Sessions d'agents (J6b), de bout en bout : vrai pty-host et vrai démon lancés par le test (tués par
//! leur PID), environnement du démon vidé, `HOME` temporaire, git isolé, intégrations coupées. Le vrai
//! dossier personnel, les vrais `~/.claude` et `~/.codex` ne sont jamais lus ni écrits ; aucun vrai agent
//! n'est lancé.
//!
//! Unix seulement : les faux agents sont des scripts `sh`.
#![cfg(unix)]

mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nyris_protocol::v1::{self, ClientKind, request::Method, response};
use nyris_runtime::Paths;
use nyris_runtime::client::{Connection, connect};
use tokio::time::sleep;

const WAIT: Duration = Duration::from_secs(20);

/// Dossier temporaire : données de Nyris, `HOME`, configuration git, dépôts ; pty-host et démon.
struct Home {
    paths: Paths,
    home: PathBuf,
    root: PathBuf,
    _daemon: common::Proc,
    _host: common::Proc,
    _dir: tempfile::TempDir,
}

impl Home {
    async fn start() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let paths = Paths::from_home(root.join("data")).unwrap();
        std::fs::create_dir_all(&paths.data_dir).unwrap();
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        // Shell nu, sans intégration ; jamais le vrai `~/nyris/workspaces`.
        let settings = serde_json::json!({
            "terminal": { "shell_integration": false },
            "workspaces": { "dir": root.join("workspaces") },
        });
        std::fs::write(paths.settings_path(), settings.to_string()).unwrap();
        let host = common::launch_host(&paths).await;
        let mut cmd = Command::new(common::daemon_bin());
        let daemon = cmd
            .env_clear()
            .envs(common::test_git::isolated_env(&root))
            .env("NYRIS_LOGIN_ENV", "0")
            .env("NYRIS_AGENT_INTEGRATIONS", "0")
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", &home)
            .env("USER", "nyris-test")
            .env("SHELL", "/bin/sh")
            .env("NYRIS_HOME", &paths.data_dir)
            .env("NYRIS_PTY_HOST_BIN", common::host_bin())
            .env("NYRIS_PTY_HOST_IDLE_MS", common::HOST_IDLE_MS)
            .current_dir(&paths.data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let daemon = common::Proc(daemon);
        let deadline = Instant::now() + WAIT;
        while connect(&paths, ClientKind::Cli).await.is_err() {
            assert!(Instant::now() < deadline, "démon pas prêt");
            sleep(Duration::from_millis(50)).await;
        }
        Home {
            paths,
            home,
            root,
            _daemon: daemon,
            _host: host,
            _dir: dir,
        }
    }

    async fn conn(&self) -> Connection {
        connect(&self.paths, ClientKind::Desktop).await.unwrap()
    }

    /// Terminal du shell par défaut (`/bin/sh`) dans `cwd`, de l'espace `workspace_id` s'il est donné.
    async fn terminal(&self, conn: &Connection, cwd: &Path, workspace_id: &str) -> String {
        let create = v1::TerminalCreate {
            cwd: cwd.to_string_lossy().into_owned(),
            workspace_id: workspace_id.into(),
            cols: 100,
            rows: 30,
            ..Default::default()
        };
        conn.terminal_create(create).await.unwrap()
    }

    /// Environnement du shell de `id` (`env` écrit dans un fichier), attendu jusqu'à `WAIT`.
    async fn env_of(&self, conn: &Connection, id: &str) -> HashMap<String, String> {
        let file = self.home.join(format!("env-{id}.txt"));
        let line = format!("env > '{0}.tmp' && mv '{0}.tmp' '{0}'\n", file.display());
        conn.terminal_input(id, line.as_bytes()).await.unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            if let Ok(text) = std::fs::read_to_string(&file) {
                return text
                    .lines()
                    .filter_map(|l| l.split_once('='))
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .collect();
            }
            assert!(Instant::now() < deadline, "pas d'environnement du shell");
            sleep(Duration::from_millis(50)).await;
        }
    }

    /// Sessions du terminal `id` : (identifiant chez l'agent, espace, motif de fin s'il est clos).
    fn sessions(&self, id: &str) -> Vec<(String, Option<String>, Option<String>)> {
        let db = rusqlite::Connection::open(&self.paths.db_path).unwrap();
        let mut stmt = db
            .prepare(
                "SELECT session_id, workspace_id, end_reason FROM agent_sessions \
                 WHERE terminal_id = ?1 ORDER BY started_at, rowid",
            )
            .unwrap();
        stmt.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    /// Sessions du terminal `id` une fois que `want` les accepte, `WAIT` au plus.
    async fn sessions_until(
        &self,
        id: &str,
        what: &str,
        want: impl Fn(&[(String, Option<String>, Option<String>)]) -> bool,
    ) -> Vec<(String, Option<String>, Option<String>)> {
        let deadline = Instant::now() + WAIT;
        loop {
            let rows = self.sessions(id);
            if want(&rows) {
                return rows;
            }
            assert!(Instant::now() < deadline, "{what} : jamais vu ; {rows:?}");
            sleep(Duration::from_millis(30)).await;
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        common::stop_daemons(&self.paths);
    }
}

/// Commande figée des hooks (spec §5.5), telle qu'un agent la lance.
const FROZEN: &str =
    r#"[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook claude >/dev/null 2>&1 || : # nyris-agent-hook"#;

/// Faux agent : une copie de `bash` (à défaut `sh`) nommée `claude` (le pty-host la lit au premier plan
/// sous ce nom) qui joue `script`. `hook EV [SESSION]` y lance la commande figée avec l'événement EV sur
/// stdin ; `gate N` attend que le test crée `$HOME/gate-N`.
fn fake_agent(home: &Path, script: &str) -> String {
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let claude = bin.join("claude");
    // `bash` plutôt que `sh` : sous macOS, `/bin/sh` relance `bash` ou `zsh`, et le processus au premier
    // plan ne s'appellerait plus `claude`.
    let shell = ["/bin/bash", "/bin/sh"]
        .into_iter()
        .find(|s| Path::new(s).is_file())
        .unwrap();
    std::fs::copy(shell, &claude).unwrap();
    let frozen = FROZEN.replace('\'', r"'\''");
    let body = format!(
        "hook() {{ printf '{{\"session_id\":\"%s\",\"hook_event_name\":\"%s\",\"cwd\":\"%s\"}}' \"${{2:-s1}}\" \"$1\" \"$PWD\" | /bin/sh -c '{frozen}'; }}\n\
         gate() {{ while [ ! -e \"$HOME/gate-$1\" ]; do sleep 0.02; done; }}\n\
         {script}\n"
    );
    let file = home.join("agent.sh");
    std::fs::write(&file, body).unwrap();
    format!("'{}' '{}'\n", claude.display(), file.display())
}

/// Repère OSC 133 A (invite du shell), écrit par `printf` (intégré au shell : le processus qui l'écrit
/// est celui qui est au premier plan).
const PROMPT_MARK: &str = r"printf '\033]133;A\007'";

/// OSC 133 A forgé par un faux agent au premier plan : la session reste ouverte ; l'agent sorti, le vrai
/// retour au shell (repère écrit par le shell lui-même) la clôt (`prompt`).
#[tokio::test]
async fn prompt_closes_only_when_idle() {
    let home = Home::start().await;
    let conn = home.conn().await;
    let id = home.terminal(&conn, &home.home, "").await;
    let line = fake_agent(
        &home.home,
        &format!("hook SessionStart; {PROMPT_MARK}; touch \"$HOME/forged\"; gate 1"),
    );
    conn.terminal_input(&id, line.as_bytes()).await.unwrap();
    home.sessions_until(&id, "session ouverte", |rows| rows.len() == 1)
        .await;
    let deadline = Instant::now() + WAIT;
    while !home.home.join("forged").exists() {
        assert!(Instant::now() < deadline, "repère jamais écrit");
        sleep(Duration::from_millis(30)).await;
    }
    // Le repère forgé est jugé dans sa propre tâche (premier plan, sonde) : le temps qu'elle aboutisse.
    sleep(Duration::from_secs(1)).await;
    let rows = home.sessions(&id);
    assert_eq!(
        rows,
        [("s1".to_owned(), None, None)],
        "close par un repère forgé"
    );
    std::fs::write(home.home.join("gate-1"), "").unwrap();
    // Lu par le shell une fois l'agent sorti.
    conn.terminal_input(&id, format!("{PROMPT_MARK}\n").as_bytes())
        .await
        .unwrap();
    let rows = home
        .sessions_until(&id, "close à l'invite", |rows| {
            rows.first().is_some_and(|r| r.2.is_some())
        })
        .await;
    assert_eq!(rows[0].2.as_deref(), Some("prompt"));
}

/// Espace supprimé : sa session d'agent close (`workspace_deleted`), gardée dans l'historique.
#[tokio::test]
async fn workspace_delete_closes() {
    let home = Home::start().await;
    let repo = common::git_repo(&home.root);
    let path = home.root.join("wt");
    common::git(
        &repo,
        &["worktree", "add", "-q", "-b", "lie", path.to_str().unwrap()],
    );
    let conn = home.conn().await;
    let add = v1::ProjectAdd {
        path: repo.to_str().unwrap().into(),
        as_folder: false,
    };
    match conn.request(Method::ProjectAdd(add)).await.unwrap() {
        response::Result::Created(_) => {}
        other => panic!("Created attendu : {other:?}"),
    }
    let deadline = Instant::now() + WAIT;
    let ws = loop {
        let snapshot = conn.project_list().await.unwrap();
        if let Some(w) = snapshot.workspaces.iter().find(|w| w.kind == "worktree") {
            break w.id.clone();
        }
        assert!(Instant::now() < deadline, "worktree jamais vu");
        sleep(Duration::from_millis(50)).await;
    };
    let id = home.terminal(&conn, &path, &ws).await;
    let env = home.env_of(&conn, &id).await;
    let token = env["NYRIS_AGENT_TOKEN"].clone();
    let token: Vec<u8> = (0..token.len() / 2)
        .map(|i| u8::from_str_radix(&token[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let start = v1::AgentHookEvent {
        terminal_id: id.clone(),
        token,
        agent: "claude".into(),
        event: "SessionStart".into(),
        session_id: "s-ws".into(),
        cwd: path.to_string_lossy().into_owned(),
        stamp_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64,
        ..Default::default()
    };
    conn.agent_hook_event(start).await.unwrap();
    assert_eq!(
        home.sessions(&id),
        [("s-ws".to_owned(), Some(ws.clone()), None)]
    );
    let mut events = conn.events();
    let req = v1::WorkspaceDelete {
        workspace_id: ws.clone(),
        ..Default::default()
    };
    let op = conn.workspace_delete(req).await.unwrap();
    let done = tokio::time::timeout(WAIT, async {
        loop {
            match events.recv().await.unwrap().kind {
                Some(v1::event::Kind::OperationDone(d)) if d.op_id == op => return d.outcome,
                _ => {}
            }
        }
    });
    match done.await.expect("suppression jamais finie") {
        Some(v1::operation_done::Outcome::Result(_)) => {}
        other => panic!("suppression attendue : {other:?}"),
    }
    assert_eq!(
        home.sessions(&id),
        [(
            "s-ws".to_owned(),
            Some(ws),
            Some("workspace_deleted".to_owned())
        )]
    );
}
