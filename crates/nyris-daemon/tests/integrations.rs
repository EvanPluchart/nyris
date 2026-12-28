//! Intégrations des agents (J6b), de bout en bout : vrai démon lancé par le test avec
//! `NYRIS_AGENT_INTEGRATIONS=1`, `HOME`, `NYRIS_HOME` et `CLAUDE_CONFIG_DIR` dans un dossier temporaire, sans
//! `XDG_CONFIG_HOME`. Le vrai `~/.claude` n'est jamais lu ni écrit ; le faux `claude` n'est jamais lancé
//! (sa version se lit dans le chemin de son lien).
//!
//! Unix seulement : la commande du `statusLine` est lancée par `sh`.
#![cfg(unix)]

mod common;

use std::ffi::OsStr;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nyris_protocol::v1::{self, IntegrationState};
use nyris_runtime::client::Connection;
use serde_json::{Value, json};

/// Démon de test et son `HOME` ; Claude installé (lien vers `versions/2.1.300`).
struct Setup {
    home: common::Home,
    conn: Connection,
}

impl Setup {
    /// `prepare` pose les fichiers de Claude avant le démarrage du démon.
    async fn start(prepare: impl FnOnce(&Path)) -> Setup {
        let mut home = common::Home::new().await;
        let dir = home.dir.path().to_path_buf();
        let versions = dir.join("claude-dist/versions");
        std::fs::create_dir_all(&versions).unwrap();
        let real = versions.join("2.1.300");
        std::fs::write(&real, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o755)).unwrap();
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink(&real, bin.join("claude")).unwrap();
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        prepare(&dir);
        let path = format!("{}:/usr/bin:/bin", bin.display());
        let claude_dir = dir.join(".claude");
        let codex_dir = dir.join(".codex");
        let conn = home
            .desktop_git_with(&[
                ("NYRIS_AGENT_INTEGRATIONS", OsStr::new("1")),
                ("CLAUDE_CONFIG_DIR", claude_dir.as_os_str()),
                ("CODEX_HOME", codex_dir.as_os_str()),
                ("PATH", OsStr::new(&path)),
            ])
            .await;
        Setup { home, conn }
    }

    fn dir(&self) -> &Path {
        self.home.dir.path()
    }

    fn settings(&self) -> PathBuf {
        self.dir().join(".claude/settings.json")
    }

    fn read(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.settings()).unwrap()).unwrap()
    }

    fn script(&self) -> PathBuf {
        self.home
            .paths
            .data_dir
            .join("agents/nyris-claude-statusline.sh")
    }

    async fn enable(&self, on: bool) -> v1::AgentIntegration {
        let items = self
            .conn
            .agent_integration_set("claude", "", on)
            .await
            .unwrap();
        items.into_iter().find(|i| i.agent == "claude").unwrap()
    }

    /// Commande du `statusLine` posée.
    fn statusline_command(&self) -> String {
        self.read()["statusLine"]["command"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

/// `command` lancée par `sh -c` avec `input` sur l'entrée ; `hook` : valeur de `NYRIS_HOOK`.
fn run_statusline(command: &str, input: &str, hook: Option<&Path>) -> (Option<i32>, String) {
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(command)
        .env_remove("NYRIS_HOOK")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(hook) = hook {
        cmd.env("NYRIS_HOOK", hook);
    }
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code(), String::from_utf8(out.stdout).unwrap())
}

/// Faux `nyris` : chaque appel note ses arguments dans `<faux>.calls` et son entrée dans `<faux>.in.<pid>`.
fn fake_nyris(dir: &Path) -> PathBuf {
    let path = dir.join("fake-nyris");
    std::fs::write(
        &path,
        "#!/bin/sh\ncat > \"$0.in.$$\"\necho \"$*\" >> \"$0.calls\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// Lignes de `path` une fois qu'il en a `n` (attendu `common::GUARD` au plus : le faux est lancé en
/// arrière-plan).
async fn lines_when(path: &Path, n: usize) -> Vec<String> {
    let deadline = Instant::now() + common::GUARD;
    loop {
        let lines: Vec<String> = std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        if lines.len() >= n {
            return lines;
        }
        assert!(Instant::now() < deadline, "{n} appels attendus : {lines:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

const USER_LINE: &str = "printf 'user-line %s' \"$(cat | wc -c | tr -d ' ')\"";
const INPUT: &str = r#"{"session_id":"s","version":"2.1.300"}"#;

fn user_settings() -> Value {
    json!({
        "model": "opus",
        "env": { "ANTHROPIC_API_KEY": "sk-test", "A": "1" },
        "hooks": {
            "Stop": [{ "hooks": [{
                "type": "command",
                "command": "/bin/sh \"$HOME/.orca/agent-hooks/claude-hook.sh\"",
                "timeout": 10
            }]}]
        },
        "statusLine": { "type": "command", "command": USER_LINE, "padding": 0 },
        "theme": "dark"
    })
}

/// Review Focus 1 : `settings.json` lien de dotfiles en 0644, entrée d'Orca, `env` et `statusLine` ; après
/// activation puis retrait, le lien reste un lien, le mode est gardé, le fichier revient égal en JSON (ordre
/// des clés compris) et la sauvegarde est en 0600.
#[tokio::test]
async fn claude_roundtrip_preserves_user_file() {
    let original = user_settings();
    let text = serde_json::to_string_pretty(&original).unwrap();
    let setup = Setup::start(|dir| {
        let dot = dir.join("dotfiles");
        std::fs::create_dir_all(&dot).unwrap();
        std::fs::write(dot.join("settings.json"), &text).unwrap();
        std::fs::set_permissions(
            dot.join("settings.json"),
            std::fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        std::os::unix::fs::symlink(
            "../dotfiles/settings.json",
            dir.join(".claude/settings.json"),
        )
        .unwrap();
    })
    .await;
    let target = setup.dir().join("dotfiles/settings.json");
    let item = setup.enable(true).await;
    assert!(item.enabled);
    assert_eq!(item.hooks(), IntegrationState::Posed, "{}", item.detail);
    assert_eq!(
        item.statusline(),
        IntegrationState::Posed,
        "{}",
        item.detail
    );
    assert_eq!(item.path, setup.settings().to_string_lossy());
    let posed = setup.read();
    assert_eq!(posed["env"], original["env"]);
    assert_eq!(posed["hooks"]["Stop"][0], original["hooks"]["Stop"][0]);
    assert!(
        posed["hooks"]["Stop"][1]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with("# nyris-agent-hook")
    );
    assert!(posed["hooks"]["SessionEnd"].is_array(), "2.1.300");
    assert_eq!(posed["statusLine"]["padding"], 0);
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let check_file = || {
        let link = std::fs::symlink_metadata(setup.settings()).unwrap();
        assert!(link.file_type().is_symlink(), "le lien reste un lien");
        assert_eq!(mode(&target), 0o644);
        let bak = setup.dir().join("dotfiles/settings.json.nyris-bak");
        assert_eq!(mode(&bak), 0o600);
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), text);
    };
    check_file();

    let item = setup.enable(false).await;
    assert!(!item.enabled);
    assert_eq!(item.hooks(), IntegrationState::Absent);
    assert_eq!(item.statusline(), IntegrationState::Absent);
    check_file();
    let back = setup.read();
    assert_eq!(back, original);
    let keys = |v: &Value| -> Vec<String> { v.as_object().unwrap().keys().cloned().collect() };
    assert_eq!(keys(&back), keys(&original));
    assert_eq!(keys(&back["env"]), keys(&original["env"]));
}

/// Review Focus 2 : la commande du `statusLine` lancée seule rend la sortie de l'original, avec ou sans
/// `NYRIS_HOOK`, script présent ou effacé (`NYRIS_HOME` effacé, Nyris supprimé).
#[tokio::test]
async fn statusline_survives_missing_script() {
    let setup = Setup::start(|dir| {
        let s = json!({ "statusLine": { "type": "command", "command": USER_LINE } });
        std::fs::write(dir.join(".claude/settings.json"), s.to_string()).unwrap();
    })
    .await;
    setup.enable(true).await;
    let command = setup.statusline_command();
    assert_ne!(command, USER_LINE);
    let expected = format!("user-line {}", INPUT.len());
    let hook = fake_nyris(setup.dir());
    assert!(setup.script().exists(), "script écrit au démarrage");
    assert_eq!(
        run_statusline(&command, INPUT, None),
        (Some(0), expected.clone())
    );
    assert_eq!(
        run_statusline(&command, INPUT, Some(&hook)),
        (Some(0), expected.clone())
    );
    std::fs::remove_file(setup.script()).unwrap();
    assert_eq!(
        run_statusline(&command, INPUT, Some(&hook)),
        (Some(0), expected.clone())
    );
    assert_eq!(run_statusline(&command, INPUT, None), (Some(0), expected));
    // Un `NYRIS_HOOK` qui n'existe plus ne change rien non plus.
    let gone = setup.dir().join("gone/nyris");
    assert_eq!(run_statusline(&command, INPUT, Some(&gone)).0, Some(0));
}

/// Chaque rafraîchissement du `statusLine` passe une copie de l'entrée à `"$NYRIS_HOOK" hook claude
/// statusline`, en arrière-plan, sans changer la sortie. Le plafond d'un envoi par 15 s et par terminal
/// est celui de la CLI (`nyris-cli`, `hook::tests::statusline_throttled`) : le vrai `nyris` n'est pas
/// construit pour les tests de ce crate.
#[tokio::test]
async fn statusline_forwards_each_refresh() {
    let setup = Setup::start(|dir| {
        let s = json!({ "statusLine": { "type": "command", "command": USER_LINE } });
        std::fs::write(dir.join(".claude/settings.json"), s.to_string()).unwrap();
    })
    .await;
    setup.enable(true).await;
    let command = setup.statusline_command();
    let hook = fake_nyris(setup.dir());
    let expected = format!("user-line {}", INPUT.len());
    for _ in 0..2 {
        assert_eq!(
            run_statusline(&command, INPUT, Some(&hook)),
            (Some(0), expected.clone())
        );
    }
    let calls = lines_when(&setup.dir().join("fake-nyris.calls"), 2).await;
    assert_eq!(calls, ["hook claude statusline", "hook claude statusline"]);
    let inputs: Vec<String> = std::fs::read_dir(setup.dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("fake-nyris.in."))
        .collect();
    assert_eq!(inputs.len(), 2);
    for name in inputs {
        assert_eq!(
            std::fs::read_to_string(setup.dir().join(name)).unwrap(),
            INPUT
        );
    }
    // Sans `NYRIS_HOOK` : aucun appel.
    run_statusline(&command, INPUT, None);
    assert_eq!(
        lines_when(&setup.dir().join("fake-nyris.calls"), 2)
            .await
            .len(),
        2
    );
}

/// Une entrée de Nyris retirée par l'utilisateur alors que l'intégration est active est remise au
/// `AgentDetect` suivant.
#[tokio::test]
async fn removed_entry_restored_on_detect() {
    let setup = Setup::start(|_| {}).await;
    let item = setup.enable(true).await;
    assert_eq!(item.hooks(), IntegrationState::Posed);
    let mut v = setup.read();
    let posed_stop = v["hooks"]["Stop"].clone();
    v["hooks"].as_object_mut().unwrap().shift_remove("Stop");
    std::fs::write(setup.settings(), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let items = setup.conn.agent_integrations().await.unwrap();
    assert_eq!(items[0].hooks(), IntegrationState::Absent);
    setup.conn.agent_detect(false).await.unwrap();
    assert_eq!(setup.read()["hooks"]["Stop"], posed_stop);
    let items = setup.conn.agent_integrations().await.unwrap();
    assert_eq!(items[0].hooks(), IntegrationState::Posed);
}
