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

/// `PATH` fermé du démon et de ses shells : `$HOME/bin` (faux agents) et des liens vers les seuls outils
/// nécessaires, pris dans `/usr/bin` et `/bin` (jamais le `PATH` du test) ; un vrai `claude`, `codex` ou
/// `omp` ne peut jamais être détecté ni lancé.
fn closed_path(home: &Path, root: &Path) -> String {
    const TOOLS: [&str; 20] = [
        "sh", "bash", "git", "touch", "mv", "rm", "mkdir", "cat", "env", "sleep", "ps", "lsof",
        "uname", "sed", "awk", "tr", "head", "tail", "dirname", "ls",
    ];
    let tools = root.join("tools");
    if !tools.exists() {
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
    }
    format!("{}:{}", home.join("bin").display(), tools.display())
}

/// Dossier temporaire : données de Nyris, `HOME`, configuration git, dépôts ; pty-host et démon.
struct Home {
    paths: Paths,
    home: PathBuf,
    root: PathBuf,
    daemon: Option<common::Proc>,
    host: Option<common::Proc>,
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
        // Shell nu, sans intégration ; jamais le vrai `~/nyris/workspaces`. Reprise de Claude : le faux
        // agent de reprise (`resume.sh`), lancé par une copie de `bash` (voir `fake_agent`).
        let settings = serde_json::json!({
            "terminal": { "shell_integration": false },
            "workspaces": { "dir": root.join("workspaces") },
            "agents": { "claude": { "command": [
                home.join("bin").join("claude"),
                home.join("resume.sh"),
            ] } },
        });
        std::fs::write(paths.settings_path(), settings.to_string()).unwrap();
        let mut home = Home {
            paths,
            home,
            root,
            daemon: None,
            host: None,
            _dir: dir,
        };
        home.host = Some(common::launch_host(&home.paths).await);
        home.launch_daemon().await;
        home
    }

    /// Lance le démon (le précédent doit être mort) et attend qu'il réponde.
    async fn launch_daemon(&mut self) {
        let (paths, home, root) = (&self.paths, &self.home, &self.root);
        let mut cmd = Command::new(common::daemon_bin());
        let daemon = cmd
            .env_clear()
            .envs(common::test_git::isolated_env(root))
            .env("NYRIS_LOGIN_ENV", "0")
            .env("NYRIS_AGENT_INTEGRATIONS", "0")
            .env("PATH", closed_path(home, root))
            .env("HOME", home)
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
        self.daemon = Some(common::Proc(daemon));
        let deadline = Instant::now() + WAIT;
        while connect(paths, ClientKind::Cli).await.is_err() {
            assert!(Instant::now() < deadline, "démon pas prêt");
            sleep(Duration::from_millis(50)).await;
        }
    }

    /// Redémarrage de la machine : démon puis pty-host (et donc ses shells) tués, puis relancés.
    async fn reboot(&mut self) {
        drop(self.daemon.take());
        drop(self.host.take());
        self.host = Some(common::launch_host(&self.paths).await);
        self.launch_daemon().await;
    }

    /// Démon seul tué puis relancé : le pty-host et ses shells vivent.
    async fn restart_daemon(&mut self) {
        drop(self.daemon.take());
        self.launch_daemon().await;
    }

    /// Le shell de connexion (`sh -l`) écrit un repère OSC 133 A à chaque invite (`PS1`), comme
    /// l'intégration au shell : la reprise attend la première invite d'un shell restauré.
    fn prompt_marks(&self) {
        std::fs::write(
            self.home.join(".profile"),
            "PS1=\"$(printf '\\033]133;A\\007')\\$ \"\n",
        )
        .unwrap();
    }

    /// Faux agent de reprise (`agents.claude.command`) : note son dossier (`$HOME/resumed-pwd`) et ses
    /// arguments (une ligne par lancement dans `$HOME/resumed`), puis joue `script` (`gate N` attend que le
    /// test crée `$HOME/gate-N`).
    fn resume_script(&self, script: &str) {
        let body = format!(
            "gate() {{ while [ ! -e \"$HOME/gate-$1\" ]; do sleep 0.02; done; }}\n\
             printf '%s\\n' \"$PWD\" >> \"$HOME/resumed-pwd\"\n\
             printf '%s\\n' \"$*\" >> \"$HOME/resumed\"\n{script}\n"
        );
        std::fs::write(self.home.join("resume.sh"), body).unwrap();
    }

    /// Lancements du faux agent de reprise.
    fn resumed(&self) -> Vec<String> {
        std::fs::read_to_string(self.home.join("resumed"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Attend `$HOME/<name>`, `WAIT` au plus.
    async fn file(&self, name: &str) {
        let deadline = Instant::now() + WAIT;
        while !self.home.join(name).exists() {
            assert!(Instant::now() < deadline, "{name} : jamais écrit");
            sleep(Duration::from_millis(30)).await;
        }
    }

    /// Lancements du faux agent de reprise une fois qu'il y en a `n`.
    async fn resumed_until(&self, n: usize) -> Vec<String> {
        let deadline = Instant::now() + WAIT;
        loop {
            let runs = self.resumed();
            if runs.len() >= n {
                return runs;
            }
            assert!(
                Instant::now() < deadline,
                "{n} reprise(s) attendue(s) : {runs:?}"
            );
            sleep(Duration::from_millis(30)).await;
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
/// sous ce nom) qui joue `script`. `hook EV [SESSION] [RAISON]` y lance la commande figée avec l'événement EV sur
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
    // Copié une fois : un second faux agent ne réécrit pas le binaire d'un premier qui tourne.
    if !claude.exists() {
        std::fs::copy(shell, &claude).unwrap();
    }
    let frozen = FROZEN.replace('\'', r"'\''");
    let body = format!(
        "hook() {{ printf '{{\"session_id\":\"%s\",\"hook_event_name\":\"%s\",\"cwd\":\"%s\",\"reason\":\"%s\"}}' \"${{2:-s1}}\" \"$1\" \"$PWD\" \"$3\" | /bin/sh -c '{frozen}'; }}\n\
         gate() {{ while [ ! -e \"$HOME/gate-$1\" ]; do sleep 0.02; done; }}\n\
         {script}\n"
    );
    // Un script par agent : `bash` lit le sien au fil de l'eau.
    let file = (0..)
        .map(|n| home.join(format!("agent-{n}.sh")))
        .find(|f| !f.exists())
        .unwrap();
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

/// Identifiant de session de Claude (UUID) des faux agents.
const SID: &str = "3f2b8c1e-9d4a-4c7b-8e2f-1a2b3c4d5e6f";

/// (raison du dernier `SessionEnd`, motif de fin, nombre de reprises) de la session `SID` de `id`.
fn session_state(home: &Home, id: &str) -> (Option<String>, Option<String>, i64) {
    let db = rusqlite::Connection::open(&home.paths.db_path).unwrap();
    db.query_row(
        "SELECT last_session_end_reason, end_reason, resume_count FROM agent_sessions \
         WHERE terminal_id = ?1 AND session_id = ?2",
        [id, SID],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .unwrap()
}

/// Bandeau du terminal `id` une fois que `want` l'accepte, `WAIT` au plus.
async fn banner_until(
    conn: &Connection,
    id: &str,
    what: &str,
    want: impl Fn(Option<&v1::AgentBanner>) -> bool,
) -> Option<v1::AgentBanner> {
    let deadline = Instant::now() + WAIT;
    loop {
        let list = conn.terminal_list().await.unwrap();
        let banner = list
            .into_iter()
            .find(|t| t.terminal_id == id)
            .and_then(|t| t.banner);
        if want(banner.as_ref()) {
            return banner;
        }
        assert!(Instant::now() < deadline, "{what} : jamais vu ; {banner:?}");
        sleep(Duration::from_millis(50)).await;
    }
}

/// Terminal du shell (`sh -l`, repères d'invite) dans `$HOME` où le faux Claude a ouvert la session
/// `SID` puis joue `then` ; rendu une fois la session rangée.
async fn agent_terminal(home: &Home, conn: &Connection, then: &str) -> String {
    let id = home.terminal(conn, &home.home, "").await;
    let line = fake_agent(
        &home.home,
        &format!("echo $$ > \"$HOME/agent.pid\"; hook SessionStart {SID}; {then}"),
    );
    conn.terminal_input(&id, line.as_bytes()).await.unwrap();
    home.sessions_until(&id, "session ouverte", |rows| rows.len() == 1)
        .await;
    id
}

/// Le texte tapé ensuite dans `id` a été lu par le shell : `touch $HOME/<name>`, attendu. Une commande
/// écrite avant lui par le démon a donc déjà tourné.
async fn sentinel(home: &Home, conn: &Connection, id: &str, name: &str) {
    let line = format!("touch \"$HOME/{name}\"\n");
    conn.terminal_input(id, line.as_bytes()).await.unwrap();
    home.file(name).await;
}

/// Review Focus 4 : au SIGTERM (extinction), le faux Claude envoie `SessionEnd{other}` puis meurt avec
/// le PTY ; au redémarrage de la machine, la session restée ouverte est reprise dans le shell neuf :
/// `--resume <id>`, au même dossier (pas de `cd`), comptée.
#[tokio::test]
async fn resume_after_sigterm() {
    let mut home = Home::start().await;
    home.prompt_marks();
    home.resume_script("gate resumed");
    let conn = home.conn().await;
    let id = agent_terminal(
        &home,
        &conn,
        &format!("trap 'hook SessionEnd {SID} other; touch \"$HOME/ended\"; gate 99' TERM; gate 1"),
    )
    .await;
    home.file("agent.pid").await;
    let pid = std::fs::read_to_string(home.home.join("agent.pid")).unwrap();
    let killed = Command::new("kill")
        .args(["-TERM", pid.trim()])
        .status()
        .unwrap();
    assert!(killed.success());
    home.file("ended").await;
    let deadline = Instant::now() + WAIT;
    while session_state(&home, &id).0.is_none() {
        assert!(Instant::now() < deadline, "SessionEnd jamais rangé");
        sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(session_state(&home, &id), (Some("other".into()), None, 0));
    drop(conn);
    home.reboot().await;
    let runs = home.resumed_until(1).await;
    assert_eq!(runs, [format!("--resume {SID}")]);
    // Même dossier que la session : aucun `cd` écrit, l'agent repart là où il était.
    let pwd = std::fs::read_to_string(home.home.join("resumed-pwd")).unwrap();
    assert_eq!(
        pwd.lines().collect::<Vec<_>>(),
        [home.home.to_str().unwrap()]
    );
    let deadline = Instant::now() + WAIT;
    while session_state(&home, &id).2 != 1 {
        assert!(Instant::now() < deadline, "reprise jamais comptée");
        sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(session_state(&home, &id).1, None, "toujours ouverte");
    std::fs::write(home.home.join("gate-resumed"), "").unwrap();
}

/// `/exit` (`SessionEnd{prompt_input_exit}`) avant le redémarrage : la session est close, rien n'est
/// relancé ; témoin : un second terminal dont la session est restée ouverte est, lui, repris.
#[tokio::test]
async fn exited_session_not_resumed() {
    let mut home = Home::start().await;
    home.prompt_marks();
    home.resume_script("");
    let conn = home.conn().await;
    let exited = agent_terminal(
        &home,
        &conn,
        &format!("hook SessionEnd {SID} prompt_input_exit; gate 1"),
    )
    .await;
    let deadline = Instant::now() + WAIT;
    while session_state(&home, &exited).1.is_none() {
        assert!(Instant::now() < deadline, "session jamais close");
        sleep(Duration::from_millis(30)).await;
    }
    let open = agent_terminal(&home, &conn, "gate 1").await;
    drop(conn);
    home.reboot().await;
    home.resumed_until(1).await;
    let conn = home.conn().await;
    sentinel(&home, &conn, &exited, "after").await;
    assert_eq!(home.resumed().len(), 1, "seul le témoin est repris");
    assert_eq!(session_state(&home, &open).2, 1);
    assert_eq!(
        session_state(&home, &exited),
        (
            Some("prompt_input_exit".into()),
            Some("prompt_input_exit".into()),
            0
        )
    );
}

/// Démon seul redémarré, pty-host vivant : l'agent n'a jamais été interrompu, rien n'est écrit au
/// terminal ni relancé.
#[tokio::test]
async fn daemon_only_restart_resumes_nothing() {
    let mut home = Home::start().await;
    home.prompt_marks();
    home.resume_script("");
    let conn = home.conn().await;
    let id = agent_terminal(&home, &conn, "gate 1").await;
    drop(conn);
    home.restart_daemon().await;
    let conn = home.conn().await;
    // Toute commande écrite par le démon attendrait la sortie de l'agent, puis passerait avant la sentinelle.
    std::fs::write(home.home.join("gate-1"), "").unwrap();
    sentinel(&home, &conn, &id, "after").await;
    assert_eq!(home.resumed(), Vec::<String>::new());
    assert_eq!(session_state(&home, &id).2, 0);
}

/// La reprise retombe aussitôt à l'invite : bandeau « Reprise échouée », une seule relance ; `AgentResume`
/// (« Réessayer ») relance une fois de plus, avec le même garde-fou ; « Fermer » efface le bandeau.
#[tokio::test]
async fn failed_resume_not_retried() {
    let mut home = Home::start().await;
    home.prompt_marks();
    home.resume_script("exit 1");
    let conn = home.conn().await;
    let id = agent_terminal(&home, &conn, "gate 1").await;
    drop(conn);
    home.reboot().await;
    let conn = home.conn().await;
    let failed = |b: Option<&v1::AgentBanner>| {
        b.is_some_and(|b| {
            b.kind == v1::BannerKind::ResumeFailed as i32 && b.text == "Reprise échouée"
        })
    };
    banner_until(&conn, &id, "reprise échouée", failed).await;
    sentinel(&home, &conn, &id, "after-1").await;
    assert_eq!(home.resumed().len(), 1, "aucune nouvelle tentative");
    assert_eq!(session_state(&home, &id).1, None, "toujours reprenable");
    match conn
        .request(Method::AgentResume(v1::AgentResume {
            terminal_id: id.clone(),
        }))
        .await
        .unwrap()
    {
        response::Result::Ok(_) => {}
        other => panic!("Ok attendu : {other:?}"),
    }
    assert_eq!(home.resumed_until(2).await.len(), 2);
    banner_until(&conn, &id, "reprise échouée encore", failed).await;
    sentinel(&home, &conn, &id, "after-2").await;
    assert_eq!(home.resumed().len(), 2);
    assert_eq!(session_state(&home, &id).2, 2);
    match conn
        .request(Method::AgentBannerDismiss(v1::AgentBannerDismiss {
            terminal_id: id.clone(),
        }))
        .await
        .unwrap()
    {
        response::Result::Ok(_) => {}
        other => panic!("Ok attendu : {other:?}"),
    }
    banner_until(&conn, &id, "bandeau effacé", |b| b.is_none()).await;
}

/// `TerminalKill` d'un client clôt la session (`terminal_closed`) ; la mort du PTY sans `kill` (shell
/// tué) la laisse reprenable.
#[tokio::test]
async fn kill_closes_pty_death_does_not() {
    let home = Home::start().await;
    let conn = home.conn().await;
    let killed = agent_terminal(&home, &conn, "gate 1").await;
    conn.terminal_kill(&killed).await.unwrap();
    let rows = home
        .sessions_until(&killed, "close à la fermeture", |rows| {
            rows.first().is_some_and(|r| r.2.is_some())
        })
        .await;
    assert_eq!(rows[0].2.as_deref(), Some("terminal_closed"));
    std::fs::remove_file(home.home.join("agent.pid")).unwrap();
    let died = agent_terminal(&home, &conn, "gate 1").await;
    let shell = conn
        .terminal_list()
        .await
        .unwrap()
        .into_iter()
        .find(|t| t.terminal_id == died)
        .unwrap()
        .pid;
    let status = Command::new("kill")
        .args(["-KILL", &shell.to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let deadline = Instant::now() + WAIT;
    loop {
        let list = conn.terminal_list().await.unwrap();
        if list.iter().any(|t| t.terminal_id == died && t.exited) {
            break;
        }
        assert!(Instant::now() < deadline, "PTY jamais sorti");
        sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(home.sessions(&died), [(SID.to_owned(), None, None)]);
}

/// Code d'erreur d'une requête `AgentResume` sur `id` ; `None` : acceptée.
async fn resume_code(conn: &Connection, id: &str) -> Option<String> {
    let req = Method::AgentResume(v1::AgentResume {
        terminal_id: id.into(),
    });
    match conn.request(req).await {
        Ok(response::Result::Ok(_)) => None,
        Err(nyris_runtime::client::ClientError::Daemon(e)) => Some(e.code),
        other => panic!("Ok ou erreur attendu : {other:?}"),
    }
}

/// Deux « Réessayer » ensemble : l'un part, l'autre est refusé (`busy`) ; une seule ligne écrite.
#[tokio::test]
async fn concurrent_resume_requests_write_once() {
    let mut home = Home::start().await;
    home.prompt_marks();
    home.resume_script("exit 1");
    let conn = home.conn().await;
    let id = agent_terminal(&home, &conn, "gate 1").await;
    drop(conn);
    home.reboot().await;
    let conn = home.conn().await;
    let failed = |b: Option<&v1::AgentBanner>| {
        b.is_some_and(|b| b.kind == v1::BannerKind::ResumeFailed as i32)
    };
    banner_until(&conn, &id, "reprise échouée", failed).await;
    sentinel(&home, &conn, &id, "after-1").await;
    // La reprise suivante tient : son garde-fou garde la place pendant l'essai concurrent.
    home.resume_script("gate again");
    let (a, b) = tokio::join!(resume_code(&conn, &id), resume_code(&conn, &id));
    let mut codes = vec![a, b];
    codes.sort();
    assert_eq!(codes, [None, Some("busy".to_owned())]);
    home.resumed_until(2).await;
    std::fs::write(home.home.join("gate-again"), "").unwrap();
    sentinel(&home, &conn, &id, "after-2").await;
    assert_eq!(home.resumed().len(), 2, "une seule ligne écrite");
}

/// `AgentResume` pendant que l'agent tourne : `busy` ; à l'invite, identifiant qui n'est pas un UUID :
/// `resume_invalid` et bandeau « Session non reprise : identifiant invalide ».
#[tokio::test]
async fn resume_request_refusals() {
    let home = Home::start().await;
    let conn = home.conn().await;
    let id = home.terminal(&conn, &home.home, "").await;
    let line = fake_agent(&home.home, "hook SessionStart s1; gate 1");
    conn.terminal_input(&id, line.as_bytes()).await.unwrap();
    home.sessions_until(&id, "session ouverte", |rows| rows.len() == 1)
        .await;
    assert_eq!(resume_code(&conn, &id).await.as_deref(), Some("busy"));
    std::fs::write(home.home.join("gate-1"), "").unwrap();
    sentinel(&home, &conn, &id, "after").await;
    assert_eq!(
        resume_code(&conn, &id).await.as_deref(),
        Some("resume_invalid")
    );
    let banner = banner_until(&conn, &id, "refus", |b| b.is_some())
        .await
        .unwrap();
    assert_eq!(banner.kind, v1::BannerKind::NotResumed as i32);
    assert_eq!(banner.text, "Session non reprise : identifiant invalide");
    assert_eq!(
        resume_code(&conn, "inconnu").await.as_deref(),
        Some("not_found")
    );
}

/// Terminal d'agent (`TerminalCreate.agent`) : la commande part à la première invite du shell, avec
/// l'identifiant de session choisi par Nyris, le modèle, la permission et l'invite ; la session est
/// rangée avec ces choix, l'invite qui précède l'agent ne la clôt pas, celle qui suit sa sortie si.
#[tokio::test]
async fn launch_types_after_prompt() {
    let home = Home::start().await;
    home.prompt_marks();
    home.resume_script("gate launched");
    // Installe le faux `claude` (copie de `bash`) de la surcharge `agents.claude.command`.
    fake_agent(&home.home, "");
    let conn = home.conn().await;
    let create = v1::TerminalCreate {
        cwd: home.home.to_string_lossy().into_owned(),
        cols: 100,
        rows: 30,
        agent: Some(v1::AgentLaunch {
            agent: "claude".into(),
            prompt: "fix it".into(),
            model: "opus".into(),
            permission: v1::Permission::AcceptEdits as i32,
            ..Default::default()
        }),
        ..Default::default()
    };
    let id = conn.terminal_create(create).await.unwrap();
    let runs = home.resumed_until(1).await;
    let rows = home
        .sessions_until(&id, "session lancée", |rows| rows.len() == 1)
        .await;
    let sid = rows[0].0.clone();
    assert!(uuid::Uuid::try_parse(&sid).is_ok(), "{sid}");
    assert_eq!(
        runs,
        [format!(
            "--session-id {sid} --model opus --permission-mode acceptEdits -- fix it"
        )]
    );
    let db = rusqlite::Connection::open(&home.paths.db_path).unwrap();
    let stored: (String, Option<String>, Option<String>) = db
        .query_row(
            "SELECT agent, model, permission_mode FROM agent_sessions WHERE terminal_id = ?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        stored,
        (
            "claude".into(),
            Some("opus".into()),
            Some("acceptEdits".into())
        )
    );
    let list = conn.terminal_list().await.unwrap();
    let info = list.iter().find(|t| t.terminal_id == id).unwrap();
    assert!(!info.pending_launch);
    // Toujours ouverte pendant que l'agent tourne.
    sleep(Duration::from_millis(500)).await;
    assert_eq!(home.sessions(&id)[0].2, None);
    std::fs::write(home.home.join("gate-launched"), "").unwrap();
    let rows = home
        .sessions_until(&id, "close à l'invite", |rows| rows[0].2.is_some())
        .await;
    assert_eq!(rows[0].2.as_deref(), Some("prompt"));
    // Rien n'attend plus : « Lancer quand même » ne trouve rien.
    let now = Method::AgentLaunchNow(v1::AgentLaunchNow {
        terminal_id: id.clone(),
    });
    match conn.request(now).await {
        Err(nyris_runtime::client::ClientError::Daemon(e)) => assert_eq!(e.code, "not_found"),
        other => panic!("not_found attendu : {other:?}"),
    }
}

/// Agent absent du `PATH` fermé, ou dont la surcharge de commande n'existe pas : `agent_not_installed` ;
/// agent inconnu, ou `argv` avec un agent : `invalid_argument` ; aucun terminal créé.
#[tokio::test]
async fn not_installed_refused() {
    let home = Home::start().await;
    let conn = home.conn().await;
    let create = |agent: &str, argv: Vec<String>| v1::TerminalCreate {
        argv,
        agent: Some(v1::AgentLaunch {
            agent: agent.into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let code = async |req: v1::TerminalCreate| match conn.terminal_create(req).await {
        Err(nyris_runtime::client::ClientError::Daemon(e)) => e.code,
        other => panic!("erreur du démon attendue : {other:?}"),
    };
    assert_eq!(code(create("codex", vec![])).await, "agent_not_installed");
    assert_eq!(code(create("claude", vec![])).await, "agent_not_installed");
    assert_eq!(code(create("inconnu", vec![])).await, "invalid_argument");
    fake_agent(&home.home, "");
    assert_eq!(
        code(create("claude", vec!["/bin/sh".into()])).await,
        "invalid_argument"
    );
    assert!(conn.terminal_list().await.unwrap().is_empty());
}

/// Bout en bout (J6b tâche 12) : faux Claude lancé par `TerminalCreate.agent` avec un identifiant choisi
/// par Nyris ; pty-host tué (et le démon avec lui), démon relancé : le shell neuf relance le faux Claude
/// avec `--resume` et cet identifiant, le modèle et la permission du lancement, et la reprise est comptée.
#[tokio::test]
async fn launch_then_restart_resumes() {
    let mut home = Home::start().await;
    home.prompt_marks();
    home.resume_script("gate end");
    // Installe le faux `claude` (copie de `bash`) de la surcharge `agents.claude.command`.
    fake_agent(&home.home, "");
    let conn = home.conn().await;
    let create = v1::TerminalCreate {
        cwd: home.home.to_string_lossy().into_owned(),
        cols: 100,
        rows: 30,
        agent: Some(v1::AgentLaunch {
            agent: "claude".into(),
            model: "opus".into(),
            permission: v1::Permission::AcceptEdits as i32,
            ..Default::default()
        }),
        ..Default::default()
    };
    let id = conn.terminal_create(create).await.unwrap();
    let rows = home
        .sessions_until(&id, "session lancée", |rows| rows.len() == 1)
        .await;
    let sid = rows[0].0.clone();
    assert!(uuid::Uuid::try_parse(&sid).is_ok(), "{sid}");
    assert_eq!(
        home.resumed_until(1).await,
        [format!(
            "--session-id {sid} --model opus --permission-mode acceptEdits"
        )]
    );
    drop(conn);
    home.reboot().await;
    let runs = home.resumed_until(2).await;
    assert_eq!(
        runs[1],
        format!("--model opus --permission-mode acceptEdits --resume {sid}")
    );
    assert_eq!(runs.len(), 2, "{runs:?}");
    let count = || -> (i64, Option<String>) {
        let db = rusqlite::Connection::open(&home.paths.db_path).unwrap();
        db.query_row(
            "SELECT resume_count, end_reason FROM agent_sessions WHERE terminal_id = ?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    };
    let deadline = Instant::now() + WAIT;
    while count().0 != 1 {
        assert!(Instant::now() < deadline, "reprise jamais comptée");
        sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(count(), (1, None), "toujours ouverte");
    assert_eq!(
        home.sessions(&id).len(),
        1,
        "même session, aucune ligne neuve"
    );
    std::fs::write(home.home.join("gate-end"), "").unwrap();
}
