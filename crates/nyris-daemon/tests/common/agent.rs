//! Aides des tests d'agents (J6a, J6c) : vrai pty-host et vrai démon lancés par le test (tués par leur
//! PID), environnement du démon vidé, `HOME` temporaire, sans `XDG_CONFIG_HOME` ; faux agent `claude` qui
//! lance ses hooks par la commande figée. Jamais le vrai dossier personnel, ni `~/.claude`, ni `~/.codex`.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nyris_protocol::v1::{self, ClientKind};
use nyris_runtime::Paths;
use nyris_runtime::client::{Connection, connect};
use tokio::time::sleep;

pub const WAIT: Duration = Duration::from_secs(20);

/// Démon de test : dossier temporaire, `HOME`, pty-host et démon.
pub struct Home {
    pub paths: Paths,
    pub home: PathBuf,
    pub daemon: Option<super::Proc>,
    pub host: Option<super::Proc>,
    pub extra: Vec<(String, OsString)>,
    pub _dir: tempfile::TempDir,
}

impl Home {
    /// `extra` : environnement du démon en plus.
    pub async fn start(extra: &[(&str, &str)]) -> Home {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("data")).unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        // Shell nu, sans intégration : rien du propriétaire ne s'en mêle.
        std::fs::write(
            paths.settings_path(),
            r#"{"terminal":{"shell_integration":false}}"#,
        )
        .unwrap();
        let extra: Vec<(String, OsString)> = extra
            .iter()
            .map(|(k, v)| ((*k).to_owned(), OsString::from(v)))
            .collect();
        let host = super::launch_host(&paths).await;
        let daemon = spawn_daemon(&paths, &home, &extra).await;
        Home {
            paths,
            home,
            daemon: Some(daemon),
            host: Some(host),
            extra,
            _dir: dir,
        }
    }

    pub async fn conn(&self) -> Connection {
        connect(&self.paths, ClientKind::Desktop).await.unwrap()
    }

    /// Terminal du shell par défaut (`/bin/sh`) dans le `HOME`.
    pub async fn terminal(&self, conn: &Connection) -> String {
        let create = v1::TerminalCreate {
            cwd: self.home.to_string_lossy().into_owned(),
            cols: 100,
            rows: 30,
            ..Default::default()
        };
        conn.terminal_create(create).await.unwrap()
    }

    /// Environnement du shell de `id` (`env` écrit dans un fichier), attendu jusqu'à `WAIT`.
    pub async fn env_of(&self, conn: &Connection, id: &str) -> HashMap<String, String> {
        let file = self.home.join(format!("env-{id}.txt"));
        let _ = std::fs::remove_file(&file);
        let line = format!("env > '{0}.tmp' && mv '{0}.tmp' '{0}'\n", file.display());
        let deadline = Instant::now() + WAIT;
        // Refusé (`busy`) tant qu'une relance est en cours.
        while let Err(e) = conn.terminal_input(id, line.as_bytes()).await {
            assert!(Instant::now() < deadline, "saisie refusée : {e}");
            sleep(Duration::from_millis(50)).await;
        }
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

    /// Empreinte du jeton d'agent rangée pour `id`.
    pub fn token_hash(&self, id: &str) -> Option<Vec<u8>> {
        let db = rusqlite::Connection::open(&self.paths.db_path).unwrap();
        db.query_row(
            "SELECT agent_token_hash FROM terminals WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        super::stop_daemons(&self.paths);
        drop(self.daemon.take());
        drop(self.host.take());
    }
}

/// Démon de `paths`, environnement vidé puis `HOME`, `SHELL=/bin/sh` et `extra`, attendu prêt.
pub async fn spawn_daemon(paths: &Paths, home: &Path, extra: &[(String, OsString)]) -> super::Proc {
    let daemon = Command::new(super::daemon_bin())
        .env_clear()
        .env("NYRIS_LOGIN_ENV", "0")
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", home)
        .env("USER", "nyris-test")
        .env("SHELL", "/bin/sh")
        .env("NYRIS_HOME", &paths.data_dir)
        .env("NYRIS_PTY_HOST_BIN", super::host_bin())
        .env("NYRIS_PTY_HOST_IDLE_MS", super::HOST_IDLE_MS)
        .envs(extra.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let daemon = super::Proc(daemon);
    let deadline = Instant::now() + WAIT;
    while connect(paths, ClientKind::Cli).await.is_err() {
        assert!(Instant::now() < deadline, "démon pas prêt");
        sleep(Duration::from_millis(50)).await;
    }
    daemon
}

/// Octets d'un jeton hexadécimal.
pub fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// Commande figée des hooks (spec §5.5), telle qu'un agent la lance.
pub const FROZEN: &str =
    r#"[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook claude >/dev/null 2>&1 || : # nyris-agent-hook"#;

/// Faux agent : une copie de `bash` (à défaut `sh`) nommée `claude` (le pty-host la lit au premier plan sous ce nom)
/// qui joue `script`. `hook EV [SESSION]` y lance la commande figée avec l'événement EV sur stdin, comme
/// un vrai agent ; `gate N` attend que le test crée `$HOME/gate-N`.
pub fn fake_agent(home: &Path, script: &str) -> String {
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let claude = bin.join("claude");
    if !claude.exists() {
        // `bash` plutôt que `sh` : sous macOS, `/bin/sh` relance `bash` ou `zsh`, et le processus au
        // premier plan ne s'appellerait plus `claude`.
        let shell = ["/bin/bash", "/bin/sh"]
            .into_iter()
            .find(|s| Path::new(s).is_file())
            .unwrap();
        std::fs::copy(shell, &claude).unwrap();
        // macOS 27 tue au lancement la copie d'un binaire système (SIGKILL) : signature ad hoc.
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("/usr/bin/codesign")
            .args(["-f", "-s", "-"])
            .arg(&claude)
            .output();
    }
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

/// État de l'agent de `id` jusqu'à ce que `want` le satisfasse, `WAIT` au plus.
pub async fn state_until(
    conn: &Connection,
    id: &str,
    what: &str,
    want: impl Fn(Option<&v1::AgentState>) -> bool,
) -> Option<v1::AgentState> {
    let deadline = Instant::now() + WAIT;
    loop {
        let states = conn.agent_states().await.unwrap();
        let state = states
            .iter()
            .find(|t| t.terminal_id == id)
            .and_then(|t| t.state.clone());
        if want(state.as_ref()) {
            return state;
        }
        assert!(Instant::now() < deadline, "{what} : jamais vu ; {state:?}");
        sleep(Duration::from_millis(30)).await;
    }
}

pub fn is(
    status: v1::AgentStatus,
    kind: v1::BlockKind,
) -> impl Fn(Option<&v1::AgentState>) -> bool {
    move |s| s.is_some_and(|s| s.status() == status && s.kind() == kind)
}

pub fn gate(home: &Path, n: u32) {
    std::fs::write(home.join(format!("gate-{n}")), "").unwrap();
}
