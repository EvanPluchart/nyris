//! Shell de connexion et intégration au shell, de bout en bout : vrai pty-host et vrai démon lancés par
//! le test (tués par leur PID), environnement du démon vidé, `HOME` temporaire garni de faux fichiers
//! de configuration. Le vrai dossier personnel n'est jamais lu ni écrit.
//!
//! Unix seulement : sous Windows, le `bash` de Git passerait par ConPTY avec des chemins msys.
#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nyris_protocol::v1::{self, ClientKind, CommandPhase, event};
use nyris_runtime::Paths;
use nyris_runtime::client::{Connection, connect};
use tokio::sync::broadcast;
use tokio::time::{sleep, timeout};

const WAIT: Duration = Duration::from_secs(20);

/// Faux `.zshrc` : du bruit, une commande absente, puis une erreur de syntaxe qui arrête sa lecture :
/// l'intégration doit tenir quand même.
const ZSHRC: &str = "echo bruit-zshrc\nexport NYRIS_TEST_RC=zshrc\nPS1='%# '\nnyris_commande_absente 2>/dev/null\nif then fi\n";
const ZSHENV: &str = "export NYRIS_TEST_ENV=zshenv\n";
const ZPROFILE: &str = "export NYRIS_TEST_PROFILE=zprofile\n";
const BASHRC: &str = "echo bruit-bashrc\nexport NYRIS_TEST_RC=bashrc\nPS1='$ '\nnyris_commande_absente 2>/dev/null\nreturn 1\n";
const BASH_PROFILE: &str = "export NYRIS_TEST_PROFILE=profile\ntrap 'echo piege $? >> \"$HOME/sortie.txt\"' EXIT\n. \"$HOME/.bashrc\"\n";
const BASH_LOGOUT: &str = "echo logout >> \"$HOME/sortie.txt\"\n";

/// Ce que le test écrit depuis le shell : les variables posées par les fichiers de l'utilisateur,
/// `ZDOTDIR` tel que le voient les programmes lancés, et le fichier d'historique.
const REPORT: &str = "printf '%s\\n' \"${NYRIS_TEST_ENV-}/${NYRIS_TEST_PROFILE-}/${NYRIS_TEST_RC-}/${ZDOTDIR-unset}/${NYRIS_USER_ZDOTDIR-unset}|${HISTFILE-}\" > \"$HOME/rapport.txt\"\n";

/// Vers `sous dossier é`, tapé en ASCII : sans `LANG` (environnement vidé), la ligne de commande de bash
/// 3.2 déformerait l'octet non ASCII.
const CD_SUB: &str = r#"cd "$(printf 'sous dossier \303\251')""#;

/// `name` dans le `PATH` du test.
fn find_shell(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

struct Home {
    paths: Paths,
    home: PathBuf,
    shell: PathBuf,
    daemon: Option<common::Proc>,
    host: Option<common::Proc>,
    _dir: tempfile::TempDir,
}

impl Home {
    /// `shell` comme `$SHELL` du démon, `files` dans son `HOME` temporaire, `settings` dans son
    /// `settings.json`. Sans résolution de l'environnement de connexion : il porterait les variables
    /// des faux fichiers à tous les terminaux, et le test ne prouverait plus que le shell les a lus.
    async fn start(shell: &Path, files: &[(&str, &str)], settings: Option<&str>) -> Home {
        Home::launch(shell, files, settings, false).await
    }

    async fn launch(
        shell: &Path,
        files: &[(&str, &str)],
        settings: Option<&str>,
        login_env: bool,
    ) -> Home {
        let dir = tempfile::tempdir().unwrap();
        Home::launch_in(dir, shell, files, settings, login_env, &[]).await
    }

    /// `files` relatifs au `HOME` (sous-dossiers créés) ; `extra` : environnement du démon en plus.
    async fn launch_in(
        dir: tempfile::TempDir,
        shell: &Path,
        files: &[(&str, &str)],
        settings: Option<&str>,
        login_env: bool,
        extra: &[(&str, &Path)],
    ) -> Home {
        let paths = Paths::from_home(dir.path().join("data")).unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        for (name, content) in files {
            let path = home.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        if let Some(settings) = settings {
            std::fs::write(paths.settings_path(), settings).unwrap();
        }
        let host = common::launch_host(&paths).await;
        let daemon = Home::spawn_daemon(&paths, &home, shell, login_env, extra).await;
        Home {
            paths,
            home,
            shell: shell.to_path_buf(),
            daemon: Some(daemon),
            host: Some(host),
            _dir: dir,
        }
    }

    /// Démon de `paths`, environnement vidé puis `HOME`, `SHELL` et `extra`, attendu prêt.
    async fn spawn_daemon(
        paths: &Paths,
        home: &Path,
        shell: &Path,
        login_env: bool,
        extra: &[(&str, &Path)],
    ) -> common::Proc {
        let mut daemon = Command::new(common::daemon_bin());
        daemon.env_clear();
        if !login_env {
            daemon.env("NYRIS_LOGIN_ENV", "0");
        }
        let daemon = daemon
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", home)
            .env("USER", "nyris-test")
            .env("SHELL", shell)
            .env("NYRIS_HOME", &paths.data_dir)
            .env("NYRIS_PTY_HOST_BIN", common::host_bin())
            .env("NYRIS_PTY_HOST_IDLE_MS", common::HOST_IDLE_MS)
            // Propre au démon (venv, conda, `TMUX`… du premier client) : jamais transmis aux
            // terminaux une fois l'environnement de connexion résolu.
            .env("NYRIS_TEST_LEAK", "1")
            .envs(extra.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let daemon = common::Proc(daemon);
        let deadline = Instant::now() + WAIT;
        while connect(paths, ClientKind::Cli).await.is_err() {
            assert!(Instant::now() < deadline, "démon pas prêt");
            sleep(Duration::from_millis(50)).await;
        }
        daemon
    }

    /// Redémarrage simulé : démon et pty-host tués par leur PID, puis relancés.
    async fn reboot(&mut self) {
        drop(self.daemon.take());
        drop(self.host.take());
        self.host = Some(common::launch_host(&self.paths).await);
        let daemon = Home::spawn_daemon(&self.paths, &self.home, &self.shell, false, &[]).await;
        self.daemon = Some(daemon);
    }

    /// Espace d'un projet dossier `espace` (créé dans le `HOME`) : son identifiant.
    async fn workspace(&self, conn: &Connection) -> String {
        let dir = self.home.join("espace");
        std::fs::create_dir_all(&dir).unwrap();
        conn.project_add(&dir.to_string_lossy(), true)
            .await
            .unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            let snapshot = conn.project_list().await.unwrap();
            if let Some(w) = snapshot.workspaces.first() {
                return w.id.clone();
            }
            assert!(Instant::now() < deadline, "pas d'espace : {snapshot:?}");
            sleep(Duration::from_millis(50)).await;
        }
    }

    /// Terminal du shell par défaut dans l'espace `workspace_id` (dans son dossier).
    async fn workspace_terminal(&self, conn: &Connection, workspace_id: &str) -> String {
        let create = v1::TerminalCreate {
            workspace_id: workspace_id.into(),
            cols: 100,
            rows: 30,
            ..Default::default()
        };
        conn.terminal_create(create).await.unwrap()
    }

    /// Historique de l'espace `workspace_id` pour `shell` (`zsh`, `bash`).
    fn history(&self, workspace_id: &str, shell: &str) -> PathBuf {
        let file = format!("{shell}_history");
        self.paths
            .data_dir
            .join("history")
            .join(workspace_id)
            .join(file)
    }

    /// `REPORT` lancé dans `id`, rapport précédent effacé.
    async fn report_of(&self, conn: &Connection, id: &str) -> String {
        let _ = std::fs::remove_file(self.home.join("rapport.txt"));
        conn.terminal_input(id, REPORT.as_bytes()).await.unwrap();
        self.report().await
    }

    async fn conn(&self) -> Connection {
        connect(&self.paths, ClientKind::Desktop).await.unwrap()
    }

    /// Dossier de travail `travail`, avec un sous-dossier dont le nom demande l'encodage d'OSC 7.
    fn workdirs(&self) -> (PathBuf, PathBuf) {
        let work = self.home.join("travail");
        let sub = work.join("sous dossier é");
        std::fs::create_dir_all(&sub).unwrap();
        (work, sub)
    }

    /// Terminal du shell par défaut dans `cwd`.
    async fn terminal(&self, conn: &Connection, cwd: &Path) -> String {
        let create = v1::TerminalCreate {
            cwd: cwd.to_string_lossy().into_owned(),
            cols: 100,
            rows: 30,
            ..Default::default()
        };
        conn.terminal_create(create).await.unwrap()
    }

    /// Rapport écrit par `REPORT`, attendu jusqu'à `WAIT`.
    async fn report(&self) -> String {
        let path = self.home.join("rapport.txt");
        let deadline = Instant::now() + WAIT;
        loop {
            if let Ok(text) = std::fs::read_to_string(&path)
                && text.ends_with('\n')
            {
                return text.trim_end().to_owned();
            }
            assert!(Instant::now() < deadline, "pas de rapport du shell");
            sleep(Duration::from_millis(50)).await;
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        common::stop_daemons(&self.paths);
    }
}

/// Événements de `id` (repères et dossier) jusqu'à celui qui satisfait `done`, inclus.
async fn events_until(
    events: &mut broadcast::Receiver<v1::Event>,
    id: &str,
    what: &str,
    mut done: impl FnMut(&event::Kind) -> bool,
) -> Vec<event::Kind> {
    let mut seen = Vec::new();
    let found = timeout(WAIT, async {
        loop {
            let Some(kind) = events.recv().await.unwrap().kind else {
                continue;
            };
            let mine = match &kind {
                event::Kind::TerminalCommand(c) => c.terminal_id == id,
                event::Kind::TerminalCwd(c) => c.terminal_id == id,
                _ => false,
            };
            if mine {
                let last = done(&kind);
                seen.push(kind);
                if last {
                    return;
                }
            }
        }
    })
    .await;
    assert!(
        found.is_ok(),
        "{what} : pas vu en {WAIT:?} ; vus : {seen:?}"
    );
    seen
}

fn is_phase(kind: &event::Kind, phase: CommandPhase) -> bool {
    matches!(kind, event::Kind::TerminalCommand(c) if c.phase() == phase)
}

fn same_dir(a: &str, b: &Path) -> bool {
    std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok()
}

/// Première invite (shell prêt), puis une commande qui change de dossier et échoue : C, D avec son
/// code, OSC 7 du nouveau dossier, A.
async fn integration_round_trip(home: &Home) {
    let conn = home.conn().await;
    let mut events = conn.events();
    let (work, sub) = home.workdirs();
    let id = home.terminal(&conn, &work).await;
    events_until(&mut events, &id, "première invite", |k| {
        is_phase(k, CommandPhase::Prompt)
    })
    .await;
    let listed = conn.terminal_list().await.unwrap();
    let info = listed.iter().find(|t| t.terminal_id == id).unwrap();
    assert!(info.shell_ready, "{info:?}");

    conn.terminal_input(&id, format!("{CD_SUB} && false\n").as_bytes())
        .await
        .unwrap();
    let mut finished = false;
    let seen = events_until(&mut events, &id, "invite après la commande", |k| {
        if is_phase(k, CommandPhase::Finished) {
            finished = true;
        }
        finished && is_phase(k, CommandPhase::Prompt)
    })
    .await;
    let position = |pred: &dyn Fn(&event::Kind) -> bool| seen.iter().position(pred);
    let running = position(&|k| is_phase(k, CommandPhase::Running));
    let done = position(&|k| {
        matches!(k, event::Kind::TerminalCommand(c)
            if c.phase() == CommandPhase::Finished && c.exit_code == Some(1))
    });
    let cwd = position(&|k| matches!(k, event::Kind::TerminalCwd(c) if same_dir(&c.cwd, &sub)));
    assert!(
        running.is_some() && running < done && done.is_some() && cwd.is_some(),
        "{seen:#?}"
    );
    let listed = conn.terminal_list().await.unwrap();
    let info = listed.iter().find(|t| t.terminal_id == id).unwrap();
    assert!(same_dir(&info.cwd, &sub), "{info:?}");
}

#[tokio::test]
async fn zsh_integration_emits_osc133_and_cwd() {
    let Some(zsh) = find_shell("zsh") else {
        eprintln!("zsh absent du PATH : test ignoré");
        return;
    };
    let files = [
        (".zshrc", ZSHRC),
        (".zshenv", ZSHENV),
        (".zprofile", ZPROFILE),
    ];
    let home = Home::start(&zsh, &files, None).await;
    integration_round_trip(&home).await;
}

#[tokio::test]
async fn bash_integration_emits_osc133_and_cwd() {
    let Some(bash) = find_shell("bash") else {
        eprintln!("bash absent du PATH : test ignoré");
        return;
    };
    let files = [
        (".bashrc", BASHRC),
        (".bash_profile", BASH_PROFILE),
        (".bash_logout", BASH_LOGOUT),
    ];
    let home = Home::start(&bash, &files, None).await;
    integration_round_trip(&home).await;
    // Shell de connexion : le profil de l'utilisateur, qui charge son `.bashrc`.
    let conn = home.conn().await;
    let id = home.terminal(&conn, &home.home).await;
    conn.terminal_input(&id, REPORT.as_bytes()).await.unwrap();
    let expected = format!(
        "/profile/bashrc/unset/unset|{}/.bash_history",
        home.home.display()
    );
    assert_eq!(home.report().await, expected);
    // En sortant, `~/.bash_logout` comme un vrai bash de connexion, puis le piège EXIT de son profil,
    // qui voit le vrai code de sortie.
    conn.terminal_input(&id, b"exit 3\n").await.unwrap();
    let path = home.home.join("sortie.txt");
    let deadline = Instant::now() + WAIT;
    while std::fs::read_to_string(&path).map_or(true, |t| t.lines().count() < 2) {
        assert!(
            Instant::now() < deadline,
            "sortie du shell de connexion jamais vue"
        );
        sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "logout\npiege 3\n");
}

/// Profil en `set -e` : la sortie d'un shell de connexion lit quand même `~/.bash_logout`, puis le
/// piège EXIT de l'utilisateur, qui voit le vrai code de sortie.
#[tokio::test]
async fn bash_logout_under_errexit() {
    let Some(bash) = find_shell("bash") else {
        eprintln!("bash absent du PATH : test ignoré");
        return;
    };
    let profile = "set -e\ntrap 'echo piege $? >> \"$HOME/sortie.txt\"' EXIT\nPS1='$ '\n";
    let files = [(".bash_profile", profile), (".bash_logout", BASH_LOGOUT)];
    let home = Home::start(&bash, &files, None).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn, &home.home).await;
    conn.terminal_input(&id, b"exit 3\n").await.unwrap();
    let path = home.home.join("sortie.txt");
    let deadline = Instant::now() + WAIT;
    while std::fs::read_to_string(&path).map_or(true, |t| t.lines().count() < 2) {
        assert!(
            Instant::now() < deadline,
            "sortie du shell jamais vue : {:?}",
            std::fs::read_to_string(&path)
        );
        sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "logout\npiege 3\n");
}

/// Les fichiers de l'utilisateur sont tous lus (`.zshenv`, `.zprofile`, `.zshrc`, malgré son erreur),
/// et les programmes lancés retrouvent son `ZDOTDIR` (ici aucun), pas celui de l'intégration. Son
/// historique reste chez lui : `/etc/zshrc` de macOS, lu pendant que `ZDOTDIR` est le nôtre, pose
/// `HISTFILE=${ZDOTDIR:-$HOME}/.zsh_history` (simulé ici par son `.zprofile`, lu juste avant).
#[tokio::test]
async fn user_rc_still_loaded() {
    let Some(zsh) = find_shell("zsh") else {
        eprintln!("zsh absent du PATH : test ignoré");
        return;
    };
    // Chemin des scripts sous `NYRIS_HOME` (`data`), connu avant le lancement.
    let dir = tempfile::tempdir().unwrap();
    let ours = dir.path().join("data/shell-integration/zsh");
    let etc_zshrc = format!("HISTFILE={}/.zsh_history\n", ours.display());
    let zprofile = format!("{ZPROFILE}{etc_zshrc}");
    let files = [
        (".zshrc", ZSHRC),
        (".zshenv", ZSHENV),
        (".zprofile", zprofile.as_str()),
    ];
    let home = Home::launch_in(dir, &zsh, &files, None, false, &[]).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn, &home.home).await;
    conn.terminal_input(&id, REPORT.as_bytes()).await.unwrap();
    let expected = format!(
        "zshenv/zprofile/zshrc/unset/unset|{}/.zsh_history",
        home.home.display()
    );
    assert_eq!(home.report().await, expected);

    // `ZDOTDIR` de l'utilisateur : ses fichiers y sont lus, et il le retrouve, historique compris.
    let config = home.home.join("config-zsh");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join(".zshrc"), "export NYRIS_TEST_RC=xdg\n").unwrap();
    std::fs::write(config.join(".zprofile"), &etc_zshrc).unwrap();
    std::fs::remove_file(home.home.join("rapport.txt")).unwrap();
    let create = v1::TerminalCreate {
        cwd: home.home.to_string_lossy().into_owned(),
        env: vec![format!("ZDOTDIR={}", config.display())],
        ..Default::default()
    };
    let id = conn.terminal_create(create).await.unwrap();
    conn.terminal_input(&id, REPORT.as_bytes()).await.unwrap();
    let expected = format!(
        "//xdg/{}/unset|{}/.zsh_history",
        config.display(),
        config.display()
    );
    assert_eq!(home.report().await, expected);

    // Terminal d'un espace : l'historique de l'espace, que `/etc/zshrc` (simulé) n'emporte pas ; hors
    // projet, celui de l'utilisateur, comme avant.
    let ws = home.workspace(&conn).await;
    let id = home.workspace_terminal(&conn, &ws).await;
    let expected = format!(
        "zshenv/zprofile/zshrc/unset/unset|{}",
        home.history(&ws, "zsh").display()
    );
    assert_eq!(home.report_of(&conn, &id).await, expected);
    let id = home.terminal(&conn, &home.home).await;
    let expected = format!(
        "zshenv/zprofile/zshrc/unset/unset|{}/.zsh_history",
        home.home.display()
    );
    assert_eq!(home.report_of(&conn, &id).await, expected);
}

/// bash et fish (s'ils sont dans le `PATH`) : un terminal d'espace écrit l'historique de l'espace (fish :
/// sa session `nyris_<id sans tirets>`), un terminal hors projet celui de l'utilisateur.
#[tokio::test]
async fn bash_and_fish_per_workspace() {
    if let Some(bash) = find_shell("bash") {
        let files = [(".bashrc", BASHRC), (".bash_profile", BASH_PROFILE)];
        let home = Home::start(&bash, &files, None).await;
        let conn = home.conn().await;
        let ws = home.workspace(&conn).await;
        let id = home.workspace_terminal(&conn, &ws).await;
        let report = home.report_of(&conn, &id).await;
        let expected = format!(
            "/profile/bashrc/unset/unset|{}",
            home.history(&ws, "bash").display()
        );
        assert_eq!(report, expected);
        let id = home.terminal(&conn, &home.home).await;
        let expected = format!(
            "/profile/bashrc/unset/unset|{}/.bash_history",
            home.home.display()
        );
        assert_eq!(home.report_of(&conn, &id).await, expected);
    } else {
        eprintln!("bash absent du PATH : partie ignorée");
    }
    let Some(fish) = find_shell("fish") else {
        eprintln!("fish absent du PATH : partie ignorée");
        return;
    };
    let home = Home::start(&fish, &[], None).await;
    let conn = home.conn().await;
    let ws = home.workspace(&conn).await;
    let fish_report = "printf '%s\\n' \"$fish_history\" > \"$HOME/rapport.txt\"\n";
    let id = home.workspace_terminal(&conn, &ws).await;
    let _ = std::fs::remove_file(home.home.join("rapport.txt"));
    conn.terminal_input(&id, fish_report.as_bytes())
        .await
        .unwrap();
    assert_eq!(
        home.report().await,
        format!("nyris_{}", ws.replace('-', ""))
    );
    let id = home.terminal(&conn, &home.home).await;
    let _ = std::fs::remove_file(home.home.join("rapport.txt"));
    conn.terminal_input(&id, fish_report.as_bytes())
        .await
        .unwrap();
    assert_eq!(home.report().await, "");
}

/// Redémarrage simulé (démon et pty-host tués, comme `simulated_reboot_restores_with_separator`) : le
/// shell relancé du terminal d'espace restauré a le même `HISTFILE`.
#[tokio::test]
async fn restored_terminal_keeps_history() {
    let Some(zsh) = find_shell("zsh") else {
        eprintln!("zsh absent du PATH : test ignoré");
        return;
    };
    let mut home = Home::start(&zsh, &[(".zshrc", ZSHRC)], None).await;
    let conn = home.conn().await;
    let ws = home.workspace(&conn).await;
    let id = home.workspace_terminal(&conn, &ws).await;
    let expected = format!("//zshrc/unset/unset|{}", home.history(&ws, "zsh").display());
    assert_eq!(home.report_of(&conn, &id).await, expected);
    drop(conn);
    home.reboot().await;
    let conn = home.conn().await;
    let deadline = Instant::now() + WAIT;
    loop {
        let listed = conn.terminal_list().await.unwrap();
        if listed
            .iter()
            .any(|t| t.terminal_id == id && t.pid != 0 && !t.exited)
        {
            break;
        }
        assert!(Instant::now() < deadline, "{id} pas relancé : {listed:?}");
        sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(home.report_of(&conn, &id).await, expected);
}

/// L'environnement du shell de connexion (ici posé par `.zprofile`, lent à le donner) arrive à tous
/// les terminaux, même à un `sh -c` qui ne lit aucun fichier, et dès le premier, créé juste après le
/// démarrage du démon : la création l'attend. Le bruit des fichiers de l'utilisateur n'y entre pas, ni
/// l'environnement propre au démon (`NYRIS_TEST_LEAK`).
#[tokio::test]
async fn login_env_reaches_terminals() {
    let Some(zsh) = find_shell("zsh") else {
        eprintln!("zsh absent du PATH : test ignoré");
        return;
    };
    let zprofile = format!("sleep 1\n{ZPROFILE}");
    let files = [(".zshrc", ZSHRC), (".zprofile", zprofile.as_str())];
    let home = Home::launch(&zsh, &files, None, true).await;
    let conn = home.conn().await;
    let script = "printf '%s/%s/%s\\n' \"${NYRIS_TEST_PROFILE-}\" \"${NYRIS_TEST_LEAK-absent}\" \"${PWD-}\" > \"$HOME/rapport.txt\"";
    let create = v1::TerminalCreate {
        argv: vec!["sh".into(), "-c".into(), script.into()],
        cwd: home.home.to_string_lossy().into_owned(),
        ..Default::default()
    };
    conn.terminal_create(create).await.unwrap();
    let report = home.report().await;
    let rest = report
        .strip_prefix("zprofile/")
        .unwrap_or_else(|| panic!("environnement de connexion absent : {report}"));
    let (leak, pwd) = rest.split_once('/').unwrap();
    assert_eq!(leak, "absent", "environnement du démon transmis : {report}");
    // `PWD` du shell résolu jamais repris : celui du terminal.
    assert!(same_dir(pwd, &home.home), "{report}");
}

/// Intégration désactivée dans les réglages : aucun repère, et le dossier courant vient de
/// l'inspection du processus par le pty-host.
#[tokio::test]
async fn inspect_reports_cwd_after_cd() {
    let shell = find_shell("bash").unwrap_or_else(|| "/bin/sh".into());
    let settings = r#"{"theme":"dark","terminal":{"shell_integration":false}}"#;
    let home = Home::start(&shell, &[], Some(settings)).await;
    let conn = home.conn().await;
    let mut events = conn.events();
    let (work, sub) = home.workdirs();
    let id = home.terminal(&conn, &work).await;
    conn.terminal_input(&id, format!("{CD_SUB}\n").as_bytes())
        .await
        .unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        let listed = conn.terminal_list().await.unwrap();
        let info = listed.iter().find(|t| t.terminal_id == id).unwrap();
        if same_dir(&info.cwd, &sub) {
            assert!(!info.shell_ready, "{info:?}");
            break;
        }
        assert!(Instant::now() < deadline, "dossier jamais vu : {info:?}");
        sleep(Duration::from_millis(100)).await;
    }
    while let Ok(event) = events.try_recv() {
        assert!(
            !matches!(event.kind, Some(event::Kind::TerminalCommand(_))),
            "repère sans intégration : {event:?}"
        );
    }
}

/// Sonde avant fermeture, intégration désactivée (le groupe au premier plan seul en décide) : `sleep`
/// au premier plan → `BUSY` ; interrompu, de retour à l'invite → `IDLE`.
#[tokio::test]
async fn probe_reports_busy_foreground() {
    use v1::ProbeState::{Busy, Idle};
    let shell = find_shell("bash").unwrap_or_else(|| "/bin/sh".into());
    let settings = r#"{"terminal":{"shell_integration":false}}"#;
    let home = Home::start(&shell, &[], Some(settings)).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn, &home.home).await;
    probe_until(&conn, &id, Idle).await;
    conn.terminal_input(&id, b"sleep 30\n").await.unwrap();
    probe_until(&conn, &id, Busy).await;
    // J6a : le nom du processus au premier plan (Linux, macOS ; Windows n'inspecte pas).
    let probe = conn.terminal_probe_full(&id).await.unwrap();
    assert_eq!(probe.command, "sleep", "{probe:?}");
    conn.terminal_input(&id, b"\x03").await.unwrap();
    probe_until(&conn, &id, Idle).await;
    assert_eq!(conn.terminal_probe_full(&id).await.unwrap().command, "");
}

/// Sonde de `id` jusqu'à `want`, au plus `WAIT`.
async fn probe_until(conn: &Connection, id: &str, want: v1::ProbeState) {
    let deadline = Instant::now() + WAIT;
    loop {
        let got = conn.terminal_probe(id).await.unwrap();
        if got == want {
            return;
        }
        assert!(Instant::now() < deadline, "{want:?} attendu, {got:?} reçu");
        sleep(Duration::from_millis(50)).await;
    }
}

/// `ZDOTDIR` de l'utilisateur dans l'environnement du démon : le shell de connexion résolu lit ses
/// fichiers là (pas ceux de `$HOME`), et un terminal zsh retrouve ce `ZDOTDIR`.
#[tokio::test]
async fn login_env_keeps_user_zdotdir() {
    let Some(zsh) = find_shell("zsh") else {
        eprintln!("zsh absent du PATH : test ignoré");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("home/config-zsh");
    let files = [
        (".zprofile", "export NYRIS_TEST_PROFILE=home\n"),
        ("config-zsh/.zprofile", "export NYRIS_TEST_PROFILE=cfg\n"),
        ("config-zsh/.zshrc", "export NYRIS_TEST_RC=cfgrc\n"),
    ];
    let extra = [("ZDOTDIR", config.as_path())];
    let home = Home::launch_in(dir, &zsh, &files, None, true, &extra).await;
    let conn = home.conn().await;
    let script = "printf '%s/%s/%s\\n' \"${NYRIS_TEST_PROFILE-}\" \"${NYRIS_TEST_RC-}\" \"${ZDOTDIR-}\" > \"$HOME/rapport.txt\"";
    let create = v1::TerminalCreate {
        argv: vec!["sh".into(), "-c".into(), script.into()],
        cwd: home.home.to_string_lossy().into_owned(),
        ..Default::default()
    };
    conn.terminal_create(create).await.unwrap();
    let report = home.report().await;
    assert_eq!(report, format!("cfg/cfgrc/{}", config.display()));

    // Terminal zsh intégré : ses fichiers, puis son `ZDOTDIR` rendu.
    let _ = std::fs::remove_file(home.home.join("rapport.txt"));
    let id = home.terminal(&conn, &home.home).await;
    conn.terminal_input(&id, REPORT.as_bytes()).await.unwrap();
    let report = home.report().await;
    let expected = format!("/cfg/cfgrc/{}/unset|", config.display());
    assert!(report.starts_with(&expected), "{report}");
}

// --- Sortie de la dernière commande (repères OSC 133 C et D) ---

/// Repère C (la commande démarre), puis D avec son code.
const C: &str = r"printf '\033]133;C\007'";
const D0: &str = r"printf '\033]133;D;0\007'";

/// Terminal `sh -c script` de 100 × 30 dans le `HOME` du test, gardé vivant après le script.
async fn script_terminal(home: &Home, conn: &Connection, script: &str) -> String {
    let create = v1::TerminalCreate {
        argv: vec![
            "sh".into(),
            "-c".into(),
            format!("{script}; exec sleep 600"),
        ],
        cwd: home.home.to_string_lossy().into_owned(),
        cols: 100,
        rows: 30,
        ..Default::default()
    };
    conn.terminal_create(create).await.unwrap()
}

/// Lance `script` et attend son repère D : sortie de la dernière commande alors.
async fn last_output_of(home: &Home, script: &str) -> v1::LastOutput {
    let conn = home.conn().await;
    let mut events = conn.events();
    let id = script_terminal(home, &conn, script).await;
    events_until(&mut events, &id, "repère D", |k| {
        is_phase(k, CommandPhase::Finished)
    })
    .await;
    conn.terminal_last_output(&id).await.unwrap()
}

/// La sortie d'une commande : les lignes entre ses repères C et D, et son code.
#[tokio::test]
async fn last_output_between_c_and_d() {
    let home = Home::start(Path::new("/bin/sh"), &[], None).await;
    let script = format!("echo avant; {C}; echo un; echo deux; {D0}");
    let last = last_output_of(&home, &script).await;
    assert_eq!(last.text.as_deref(), Some("un\ndeux"), "{last:?}");
    assert_eq!(last.exit_code, Some(0));
    assert!(!last.truncated);
}

/// Repère C coupé entre deux blocs d'octets du PTY : même sortie.
#[tokio::test]
async fn mark_split_across_chunks() {
    let home = Home::start(Path::new("/bin/sh"), &[], None).await;
    let script = format!(
        r"echo avant; printf '\033]13'; sleep 0.3; printf '3;C\007'; echo un; echo deux; {D0}"
    );
    let last = last_output_of(&home, &script).await;
    assert_eq!(last.text.as_deref(), Some("un\ndeux"), "{last:?}");
    assert_eq!(last.exit_code, Some(0));
}

/// Redimensionné entre C et D : les lignes ont changé de place, pas de sortie (le code reste).
#[tokio::test]
async fn resize_between_c_and_d_drops_output() {
    let home = Home::start(Path::new("/bin/sh"), &[], None).await;
    let conn = home.conn().await;
    let mut events = conn.events();
    let go = home.home.join("go");
    let script = format!(
        "{C}; echo un; while [ ! -e go ]; do sleep 0.05; done; echo deux; printf '\\033]133;D;4\\007'"
    );
    let id = script_terminal(&home, &conn, &script).await;
    events_until(&mut events, &id, "repère C", |k| {
        is_phase(k, CommandPhase::Running)
    })
    .await;
    conn.terminal_resize(&id, 90, 30).await.unwrap();
    std::fs::write(&go, "").unwrap();
    events_until(&mut events, &id, "repère D", |k| {
        is_phase(k, CommandPhase::Finished)
    })
    .await;
    let last = conn.terminal_last_output(&id).await.unwrap();
    assert_eq!(last.text, None, "{last:?}");
    assert_eq!(last.exit_code, Some(4));
}

/// Plus de 2 Mio de sortie. Historique par défaut (5000 lignes) : le début en est sorti, la partie
/// gardée revient, marquée tronquée. Historique de 100 000 lignes : tout y tient, le texte est coupé à
/// 1 Mio, gardé en fin.
#[tokio::test]
async fn last_output_capped() {
    // 24 000 lignes de 90 caractères : environ 2,2 Mio.
    let line = "x".repeat(90);
    let script = format!("{C}; yes {line} | head -n 24000; echo fin; {D0}");
    for (settings, whole) in [
        (None, false),
        (Some(r#"{"terminal":{"scrollback":100000}}"#), true),
    ] {
        let home = Home::start(Path::new("/bin/sh"), &[], settings).await;
        let last = last_output_of(&home, &script).await;
        let text = last.text.unwrap_or_default();
        assert!(last.truncated, "{settings:?}");
        assert!(text.len() <= 1 << 20, "{} octets", text.len());
        assert!(text.ends_with(&format!("{line}\nfin")), "{settings:?}");
        if whole {
            // Coupé par la borne, pas par l'historique.
            assert!(text.len() > 1000 << 10, "{} octets", text.len());
        } else {
            assert_eq!(
                text.lines().count(),
                5000 + 30 - 1,
                "{} lignes",
                text.lines().count()
            );
        }
    }
}

/// Shell neuf, `exit` sans argument dès la première invite : code 0. Les fichiers système (ligne
/// `[ -r "/etc/zshrc_$TERM_PROGRAM" ] && …` de macOS, `TERM_PROGRAM` absent) ne laissent pas un `$?`
/// de 1, que `exit` rendrait : l'app garderait alors un bandeau au lieu de fermer le panneau.
async fn bare_exit_is_zero(shell: &Path) {
    let home = Home::start(shell, &[], None).await;
    let conn = home.conn().await;
    let mut events = conn.events();
    let id = home.terminal(&conn, &home.home).await;
    events_until(&mut events, &id, "première invite", |k| {
        is_phase(k, CommandPhase::Prompt)
    })
    .await;
    conn.terminal_input(&id, b"exit\n").await.unwrap();
    let code = timeout(WAIT, async {
        loop {
            if let Some(event::Kind::TerminalExited(e)) = events.recv().await.unwrap().kind
                && e.terminal_id == id
            {
                return e.code;
            }
        }
    })
    .await
    .expect("le shell ne sort pas");
    assert_eq!(code, Some(0), "{}", shell.display());
}

#[tokio::test]
async fn zsh_bare_exit_is_zero() {
    let Some(zsh) = find_shell("zsh") else {
        eprintln!("zsh absent du PATH : test ignoré");
        return;
    };
    bare_exit_is_zero(&zsh).await;
}

#[tokio::test]
async fn bash_bare_exit_is_zero() {
    let Some(bash) = find_shell("bash") else {
        eprintln!("bash absent du PATH : test ignoré");
        return;
    };
    bare_exit_is_zero(&bash).await;
}

#[tokio::test]
async fn fish_bare_exit_is_zero() {
    let Some(fish) = find_shell("fish") else {
        eprintln!("fish absent du PATH : test ignoré");
        return;
    };
    bare_exit_is_zero(&fish).await;
}
