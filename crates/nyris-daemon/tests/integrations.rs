//! Intégrations des agents (J6b), de bout en bout : vrai démon lancé par le test avec
//! `NYRIS_AGENT_INTEGRATIONS=1`, `HOME`, `NYRIS_HOME`, `CLAUDE_CONFIG_DIR` et `CODEX_HOME` dans un dossier
//! temporaire, sans `XDG_CONFIG_HOME`. Les vrais `~/.claude` et `~/.codex` ne sont jamais lus ni écrits ; le
//! faux `claude` n'est jamais lancé (sa version se lit dans le chemin de son lien) ; le faux `codex`
//! (`fixtures/fake-codex.sh`, `sh` et `awk`) n'a que son serveur d'app, qui garde les approbations dans un
//! dossier du test.
//!
//! Unix seulement : la commande du `statusLine` et le faux `codex` sont lancés par `sh`.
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

/// Démon de test et son `HOME` ; Claude installé (lien vers `versions/2.1.300`), Codex aussi avec
/// `with_codex`.
struct Setup {
    home: common::Home,
    conn: Connection,
}

/// Outils dont le démon et les faux ont besoin, chacun lié depuis `/usr/bin` ou `/bin` (jamais le `PATH` du
/// test, qui peut porter des enveloppes) dans `<dir>/tools` : le `PATH` du démon n'a que `bin` (faux agents)
/// et ce dossier, il ne peut donc jamais détecter un vrai `claude` ni un vrai `codex` (ni un autre agent du
/// catalogue). Un outil absent de la machine est omis.
fn tools(dir: &Path) -> PathBuf {
    const TOOLS: [&str; 18] = [
        "sh", "awk", "sed", "cat", "git", "touch", "rm", "mkdir", "tr", "wc", "env", "dirname",
        "ls", "ps", "lsof", "sleep", "head", "uname",
    ];
    let tools = dir.join("tools");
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
    tools
}

/// Faux `codex` dans `bin`, son état dans `state`.
fn install_fake_codex(bin: &Path, state: &Path) {
    std::fs::create_dir_all(state).unwrap();
    let quoted = format!("'{}'", state.display().to_string().replace('\'', r"'\''"));
    let script = include_str!("fixtures/fake-codex.sh").replace("@STATE@", &quoted);
    std::fs::write(bin.join("codex"), script).unwrap();
    std::fs::set_permissions(bin.join("codex"), std::fs::Permissions::from_mode(0o755)).unwrap();
}

impl Setup {
    /// `prepare` pose les fichiers de Claude avant le démarrage du démon.
    async fn start(prepare: impl FnOnce(&Path)) -> Setup {
        Setup::start_with(false, prepare).await
    }

    /// `start`, avec le faux `codex` installé avant `prepare`.
    async fn with_codex(prepare: impl FnOnce(&Path)) -> Setup {
        Setup::start_with(true, prepare).await
    }

    async fn start_with(codex: bool, prepare: impl FnOnce(&Path)) -> Setup {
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
        if codex {
            std::fs::create_dir_all(dir.join(".codex")).unwrap();
            install_fake_codex(&bin, &dir.join("fake-codex"));
        }
        prepare(&dir);
        let path = format!("{}:{}", bin.display(), tools(&dir).display());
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

    async fn enable_codex(&self, on: bool) -> v1::AgentIntegration {
        let items = self
            .conn
            .agent_integration_set("codex", "", on)
            .await
            .unwrap();
        items.into_iter().find(|i| i.agent == "codex").unwrap()
    }

    async fn codex_item(&self) -> v1::AgentIntegration {
        let items = self.conn.agent_integrations().await.unwrap();
        items.into_iter().find(|i| i.agent == "codex").unwrap()
    }

    fn hooks_json(&self) -> PathBuf {
        self.dir().join(".codex/hooks.json")
    }

    fn read_hooks(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.hooks_json()).unwrap()).unwrap()
    }

    fn fake_state(&self) -> PathBuf {
        self.dir().join("fake-codex")
    }

    /// Requêtes reçues par le faux serveur d'app (celles de `fake_rpc` exceptées).
    fn requests(&self) -> Vec<Value> {
        std::fs::read_to_string(self.fake_state().join("requests"))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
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

// --- Codex ---

/// Appels au faux serveur d'app, comme la TUI de Codex de l'utilisateur (jamais notés dans `requests`) :
/// résultat de chaque appel, `Err(code)` pour une erreur.
fn fake_rpc(dir: &Path, calls: &[(&str, Value)]) -> Vec<Result<Value, i64>> {
    let mut child = Command::new(dir.join("bin/codex"))
        .args(["app-server", "--listen", "stdio://"])
        .env("CODEX_HOME", dir.join(".codex"))
        .env("FAKE_CODEX_NO_LOG", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = String::new();
    for (i, (method, params)) in calls.iter().enumerate() {
        input.push_str(&json!({ "id": i + 1, "method": method, "params": params }).to_string());
        input.push('\n');
    }
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let lines: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), calls.len(), "{lines:?}");
    lines
        .into_iter()
        .map(|l| match l.get("error") {
            Some(e) => Err(e["code"].as_i64().unwrap()),
            None => Ok(l["result"].clone()),
        })
        .collect()
}

/// Hooks de `hooks/list`.
fn listed(dir: &Path) -> Vec<Value> {
    let r = fake_rpc(dir, &[("hooks/list", json!({ "cwds": [] }))]);
    r[0].as_ref().unwrap()["data"][0]["hooks"]
        .as_array()
        .unwrap()
        .clone()
}

/// L'utilisateur approuve dans Codex chaque hook dont la commande est `command`.
fn user_approves(dir: &Path, command: &str) {
    let read = fake_rpc(dir, &[("config/read", json!({ "includeLayers": true }))]);
    let version = read[0].as_ref().unwrap()["layers"][0]["version"].clone();
    let mut value = serde_json::Map::new();
    for hook in listed(dir) {
        if hook["command"] == command {
            value.insert(
                hook["key"].as_str().unwrap().to_owned(),
                json!({ "trusted_hash": hook["currentHash"] }),
            );
        }
    }
    assert!(!value.is_empty(), "{command} absent de hooks/list");
    let edit = json!({ "keyPath": "hooks.state", "value": value, "mergeStrategy": "upsert" });
    let params = json!({ "edits": [edit], "expectedVersion": version });
    fake_rpc(dir, &[("config/batchWrite", params)])[0]
        .as_ref()
        .unwrap();
}

/// Statut de chaque hook de `hooks/list` dont la commande est `command`.
fn status_of(dir: &Path, command: &str) -> Vec<String> {
    listed(dir)
        .iter()
        .filter(|h| h["command"] == command)
        .map(|h| h["trustStatus"].as_str().unwrap().to_owned())
        .collect()
}

fn nyris_command() -> String {
    r#"[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook codex >/dev/null 2>&1 || : # nyris-agent-hook"#
        .into()
}

fn user_group(command: &str) -> Value {
    json!({ "hooks": [{ "type": "command", "command": command, "timeout": 30 }] })
}

/// Requêtes reçues de `method`.
fn of_method<'a>(requests: &'a [Value], method: &str) -> Vec<&'a Value> {
    requests.iter().filter(|r| r["method"] == method).collect()
}

/// Commande étrangère qui porte la marque de Nyris sans être la sienne.
const FOREIGN_MARK: &str = "echo étranger # nyris-agent-hook";

/// Codex installé : ses hooks posés (en fin de tableau) puis approuvés par son serveur d'app, entrées de
/// Nyris seulement (jamais une commande étrangère qui finit par la marque), `expectedVersion` toujours
/// passé.
#[tokio::test]
async fn codex_trust_via_app_server() {
    let setup = Setup::with_codex(|dir| {
        let mixed = json!({ "hooks": [
            { "type": "command", "command": "echo voisin" },
            { "type": "command", "command": FOREIGN_MARK },
        ]});
        let v = json!({ "hooks": { "Stop": [user_group("echo user"), mixed] } });
        std::fs::write(dir.join(".codex/hooks.json"), v.to_string()).unwrap();
    })
    .await;
    let item = setup.enable_codex(true).await;
    assert!(item.enabled);
    assert_eq!(item.hooks(), IntegrationState::Posed, "{}", item.detail);
    assert_eq!(item.statusline(), IntegrationState::Unspecified);
    assert_eq!(item.path, setup.hooks_json().to_string_lossy());
    let hooks = setup.read_hooks();
    assert_eq!(hooks["hooks"]["Stop"][0], user_group("echo user"));
    assert_eq!(
        hooks["hooks"]["Stop"][2]["hooks"][0]["command"],
        nyris_command()
    );
    let ours = status_of(setup.dir(), &nyris_command());
    assert_eq!(ours.len(), 11, "un hook par événement");
    assert!(ours.iter().all(|s| s == "trusted"), "{ours:?}");
    assert_eq!(status_of(setup.dir(), "echo user"), ["untrusted"]);
    assert_eq!(status_of(setup.dir(), FOREIGN_MARK), ["untrusted"]);

    let requests = setup.requests();
    let init = of_method(&requests, "initialize");
    assert_eq!(init[0]["params"]["clientInfo"]["name"], "nyris");
    let writes = of_method(&requests, "config/batchWrite");
    assert_eq!(writes.len(), 1, "{writes:?}");
    assert!(writes[0]["params"]["expectedVersion"].is_string());
    let edits = writes[0]["params"]["edits"].as_array().unwrap();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0]["keyPath"], "hooks.state");
    assert_eq!(edits[0]["mergeStrategy"], "upsert");
    assert_eq!(edits[0]["value"].as_object().unwrap().len(), 11);

    // Rien à refaire : ni écriture ni serveur d'app.
    setup.conn.agent_detect(false).await.unwrap();
    assert_eq!(setup.requests().len(), requests.len());
    assert_eq!(setup.codex_item().await.hooks(), IntegrationState::Posed);
}

/// Review Focus 3 : les hooks approuvés de l'utilisateur, avant et après ceux de Nyris, restent `Trusted`
/// après la pose puis le retrait des entrées de Nyris (approbation décalée déplacée).
#[tokio::test]
async fn third_party_approval_survives() {
    let setup = Setup::with_codex(|dir| {
        let v = json!({ "hooks": { "Stop": [user_group("echo avant")] } });
        std::fs::write(dir.join(".codex/hooks.json"), v.to_string()).unwrap();
        user_approves(dir, "echo avant");
    })
    .await;
    assert_eq!(
        setup.enable_codex(true).await.hooks(),
        IntegrationState::Posed
    );
    assert_eq!(status_of(setup.dir(), "echo avant"), ["trusted"]);
    // Un hook ajouté par l'utilisateur après celui de Nyris, approuvé dans Codex.
    let mut v = setup.read_hooks();
    v["hooks"]["Stop"]
        .as_array_mut()
        .unwrap()
        .push(user_group("echo après"));
    std::fs::write(
        setup.hooks_json(),
        serde_json::to_string_pretty(&v).unwrap(),
    )
    .unwrap();
    user_approves(setup.dir(), "echo après");
    assert_eq!(status_of(setup.dir(), "echo après"), ["trusted"]);

    let item = setup.enable_codex(false).await;
    assert_eq!(item.hooks(), IntegrationState::Absent);
    assert_eq!(
        setup.read_hooks()["hooks"]["Stop"],
        json!([user_group("echo avant"), user_group("echo après")])
    );
    assert_eq!(status_of(setup.dir(), "echo avant"), ["trusted"]);
    assert_eq!(status_of(setup.dir(), "echo après"), ["trusted"]);
    assert!(status_of(setup.dir(), &nyris_command()).is_empty());
    // Déplacement d'abord, en un seul `config/batchWrite` (`replace` de `hooks.state`).
    let requests = setup.requests();
    let last = of_method(&requests, "config/batchWrite")
        .pop()
        .unwrap()
        .clone();
    let edits = last["params"]["edits"].as_array().unwrap();
    assert_eq!(edits.len(), 1, "{edits:?}");
    assert_eq!(edits[0]["mergeStrategy"], "replace");
    assert!(last["params"]["expectedVersion"].is_string());
}

/// `config.toml` changé par un autre entre la lecture et l'écriture : relu, réécrit une fois.
#[tokio::test]
async fn version_conflict_retried_once() {
    let setup = Setup::with_codex(|dir| {
        std::fs::write(dir.join("fake-codex/bump-once"), "").unwrap();
    })
    .await;
    let item = setup.enable_codex(true).await;
    assert_eq!(item.hooks(), IntegrationState::Posed, "{}", item.detail);
    let requests = setup.requests();
    let writes = of_method(&requests, "config/batchWrite");
    assert_eq!(writes.len(), 2, "{writes:?}");
    assert_ne!(
        writes[0]["params"]["expectedVersion"],
        writes[1]["params"]["expectedVersion"]
    );
    assert_eq!(of_method(&requests, "config/read").len(), 2);
    assert!(!setup.fake_state().join("bump-once").exists());
    let ours = status_of(setup.dir(), &nyris_command());
    assert!(
        !ours.is_empty() && ours.iter().all(|s| s == "trusted"),
        "{ours:?}"
    );
}

/// Codex sans `hooks/list` (`-32601`) : hooks posés, état « à approuver » avec le détail exact, `Set` en
/// erreur `integration_needs_approval`.
#[tokio::test]
async fn old_codex_needs_approval() {
    let setup = Setup::with_codex(|dir| {
        std::fs::write(dir.join("fake-codex/old"), "").unwrap();
    })
    .await;
    let e = match setup.conn.agent_integration_set("codex", "", true).await {
        Err(nyris_runtime::client::ClientError::Daemon(e)) => e,
        other => panic!("erreur attendue : {other:?}"),
    };
    assert_eq!(e.code, "integration_needs_approval");
    let item = setup.codex_item().await;
    assert!(item.enabled);
    assert_eq!(item.hooks(), IntegrationState::NeedsApproval);
    assert_eq!(
        item.detail,
        "Ouvrez Codex : il proposera d'approuver les hooks de Nyris"
    );
    assert!(
        setup.read_hooks()["hooks"]["Stop"].is_array(),
        "hooks posés"
    );
}

/// Bout en bout (J6b tâche 12) : Claude et Codex posés puis retirés dans le même `HOME` temporaire.
/// `settings.json` revient égal en JSON (ordre des clés compris) à sa sauvegarde `.nyris-bak`, qui est
/// l'original ; `hooks.json` revient égal à l'original et à sa sauvegarde ; l'approbation tierce de Codex
/// reste `trusted`, aucun hook de Nyris ne reste listé.
#[tokio::test]
async fn enable_then_disable_restores_files() {
    let claude = user_settings();
    let codex = json!({ "hooks": {
        "Stop": [user_group("echo stop")],
        "SessionStart": [user_group("echo départ")]
    }});
    let setup = Setup::with_codex(|dir| {
        std::fs::write(
            dir.join(".claude/settings.json"),
            serde_json::to_string_pretty(&claude).unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.join(".codex/hooks.json"),
            serde_json::to_string_pretty(&codex).unwrap(),
        )
        .unwrap();
        user_approves(dir, "echo stop");
    })
    .await;
    let item = setup.enable(true).await;
    assert_eq!(item.hooks(), IntegrationState::Posed, "{}", item.detail);
    assert_eq!(
        item.statusline(),
        IntegrationState::Posed,
        "{}",
        item.detail
    );
    let item = setup.enable_codex(true).await;
    assert_eq!(item.hooks(), IntegrationState::Posed, "{}", item.detail);
    assert_ne!(setup.read(), claude, "Claude posé");
    assert_ne!(setup.read_hooks(), codex, "Codex posé");
    assert_eq!(status_of(setup.dir(), "echo stop"), ["trusted"]);

    assert_eq!(setup.enable(false).await.hooks(), IntegrationState::Absent);
    assert_eq!(
        setup.enable_codex(false).await.hooks(),
        IntegrationState::Absent
    );
    let read =
        |p: PathBuf| -> Value { serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap() };
    let keys = |v: &Value| -> Vec<String> { v.as_object().unwrap().keys().cloned().collect() };
    let backup = read(setup.dir().join(".claude/settings.json.nyris-bak"));
    assert_eq!(backup, claude);
    assert_eq!(setup.read(), backup);
    assert_eq!(keys(&setup.read()), keys(&claude));
    let backup = read(setup.dir().join(".codex/hooks.json.nyris-bak"));
    assert_eq!(backup, codex);
    assert_eq!(setup.read_hooks(), codex);
    assert_eq!(keys(&setup.read_hooks()["hooks"]), keys(&codex["hooks"]));
    assert_eq!(status_of(setup.dir(), "echo stop"), ["trusted"]);
    assert_eq!(status_of(setup.dir(), "echo départ"), ["untrusted"]);
    assert!(status_of(setup.dir(), &nyris_command()).is_empty());
}

#[path = "fixtures/orca_profile.rs"]
mod orca_profile;

/// Projet `pre-trust` importé d'Orca, dans un dossier dont le chemin a un `.` : à la création d'un espace,
/// une seule écriture `projects`, valeur objet, clé = racine du checkout principal ; rien pour le worktree.
#[tokio::test]
async fn project_trust_is_object_value() {
    let setup = Setup::with_codex(|_| {}).await;
    let parent = setup.dir().join("code.d");
    std::fs::create_dir_all(&parent).unwrap();
    let repo = common::git_repo(&parent);
    let orca = setup.dir().join("orca");
    let profile = orca_profile::orca_profile(&orca, "p");
    let repos = json!([{
        "id": "ra", "path": repo, "displayName": "ra", "badgeColor": "#123456", "kind": "git",
        "agentWorkspaceTrust": "pre-trust"
    }]);
    profile.put_document("repos", &repos, 1);
    drop(profile.close());
    let import = v1::ImportOrca {
        user_data: orca.to_str().unwrap().into(),
        ..Default::default()
    };
    setup
        .conn
        .request(v1::request::Method::ImportOrca(import))
        .await
        .unwrap();
    let snapshot = setup.conn.project_list().await.unwrap();
    let project = &snapshot.projects[0];
    assert_eq!(project.agent_trust, "pre-trust");
    let root = project.checkouts[0].path.clone();
    assert!(root.contains('.'), "{root}");

    let mut events = setup.conn.events();
    let op = setup
        .conn
        .workspace_create(v1::WorkspaceCreate {
            project_id: project.id.clone(),
            name: "a".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    let done = tokio::time::timeout(common::GUARD, async {
        loop {
            if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                && d.op_id == op
            {
                return d.outcome;
            }
        }
    })
    .await
    .expect("création jamais finie");
    let Some(v1::operation_done::Outcome::Result(result)) = done else {
        panic!("espace attendu : {done:?}")
    };
    // La confiance est posée dans sa propre tâche, après la création.
    let trusted = setup.fake_state().join("projects");
    let deadline = Instant::now() + common::GUARD;
    while std::fs::read_to_string(&trusted)
        .unwrap_or_default()
        .is_empty()
    {
        assert!(Instant::now() < deadline, "confiance jamais écrite");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        std::fs::read_to_string(&trusted).unwrap(),
        format!("{root}\ttrusted\n")
    );
    let requests = setup.requests();
    let writes: Vec<&Value> = of_method(&requests, "config/batchWrite")
        .into_iter()
        .filter(|r| r["params"]["edits"][0]["keyPath"] == "projects")
        .collect();
    assert_eq!(writes.len(), 1, "{writes:?}");
    let write = writes[0];
    let edits = write["params"]["edits"].as_array().unwrap();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0]["mergeStrategy"], "upsert");
    assert!(write["params"]["expectedVersion"].is_string());
    assert_eq!(
        edits[0]["value"],
        json!({ root.clone(): { "trust_level": "trusted" } })
    );
    let workspace = setup
        .conn
        .project_list()
        .await
        .unwrap()
        .workspaces
        .into_iter()
        .find(|w| w.id == result.workspace_id)
        .unwrap();
    assert_ne!(workspace.path, root);
}

// Fonction `codex` des scripts d'intégration au shell (J6b tâche 5). Chaque shell présent est lancé
// directement (`-i -c`), comme le démon l'enveloppe (`ZDOTDIR`, `--rcfile`, `XDG_DATA_DIRS`), environnement
// vidé, `HOME` et `CODEX_HOME` temporaires : un démon de test n'a pas le binaire `nyris` à côté de lui, et
// ses terminaux recevraient `NYRIS_HOOK` vide.

/// Faux `codex` de la fonction du shell : `--help` (noté dans `$HOME/help.log`) avec `--no-daemon`, sauf
/// `FAKE_CODEX_HELP=old` ; sinon note ses arguments dans `$HOME/args.log` et sort avec 3 sur `fail`.
const SHELL_FAKE_CODEX: &str = r#"#!/bin/sh
if [ "$1" = --help ]; then
  echo help >> "$HOME/help.log"
  printf 'Codex CLI\n\nUsage: codex [OPTIONS] [PROMPT]\n\nCommands:\n'
  printf '  exec        Run Codex non-interactively [aliases: e]\n'
  printf '  app-server  [experimental] Run the app server\n'
  printf '  resume      Resume a previous interactive session (picker by default; use --last to\n'
  printf '              continue the most recent)\n'
  printf '  fork        Fork a previous interactive session\n'
  printf '  agents      Manage agents\n'
  printf '  queue       Manage the queue\n'
  printf '  sandbox     Run commands within a sandbox [aliases: debug, sb]\n'
  printf '  help        Print this message\n\nArguments:\n  [PROMPT]\n\nOptions:\n'
  printf '  -m, --model <MODEL>  Model\n'
  [ "${FAKE_CODEX_HELP-}" = old ] || printf '      --no-daemon      Do not use the shared app server\n'
  exit 0
fi
echo "$*" >> "$HOME/args.log"
for a in "$@"; do [ "$a" != fail ] || exit 3; done
exit 0
"#;

/// Scripts d'intégration posés comme le démon les écrit (`terminals::shell::FILES`).
const SHELL_FILES: &[(&str, &str)] = &[
    (
        "zsh/.zshenv",
        include_str!("../shell-integration/zsh/.zshenv"),
    ),
    (
        "zsh/.zprofile",
        include_str!("../shell-integration/zsh/.zprofile"),
    ),
    (
        "zsh/.zshrc",
        include_str!("../shell-integration/zsh/.zshrc"),
    ),
    (
        "bash/rcfile.bash",
        include_str!("../shell-integration/bash/rcfile.bash"),
    ),
    (
        "fish/fish/vendor_conf.d/nyris.fish",
        include_str!("../shell-integration/fish/nyris.fish"),
    ),
];

/// Shells présents dans le `PATH` du test ; chaque absent est dit puis ignoré. Sous macOS, `/bin/bash`
/// (3.2) aussi, s'il n'est pas déjà le `bash` trouvé.
fn shells() -> Vec<(&'static str, PathBuf)> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut shells: Vec<(&'static str, PathBuf)> = ["zsh", "bash", "fish"]
        .into_iter()
        .filter_map(|name| {
            let found = std::env::split_paths(&path)
                .map(|dir| dir.join(name))
                .find(|p| p.is_file());
            if found.is_none() {
                eprintln!("{name} absent de la machine : ignoré");
            }
            found.map(|p| (name, p))
        })
        .collect();
    let system_bash = Path::new("/bin/bash");
    if cfg!(target_os = "macos")
        && system_bash.is_file()
        && !shells
            .iter()
            .any(|(n, p)| *n == "bash" && p.as_path() == system_bash)
    {
        shells.push(("bash", system_bash.to_path_buf()));
    }
    shells
}

/// Ce qu'un shell a lancé : arguments reçus par le faux `codex` (un appel par ligne), nombre de `--help`,
/// sortie de la commande redirigée vers `$HOME/out`, code de sortie du shell, sortie d'erreur du shell.
struct ShellRun {
    calls: Vec<String>,
    helps: usize,
    out: String,
    status: Option<i32>,
    stderr: String,
}

/// `script` lancé par `shell` (`name`) dans un terminal de Nyris simulé : `NYRIS_HOOK` vaut `hook`,
/// `files` (relatifs au `HOME`) posés d'abord, `env` en plus.
fn run_shell(
    name: &str,
    shell: &Path,
    hook: &str,
    files: &[(&str, &str)],
    env: &[(&str, &str)],
    script: &str,
) -> ShellRun {
    run_shell_raw(name, shell, hook, files, env, script).checked(name)
}

/// `run_shell` sans contrôle de la sortie d'erreur (l'appelant en attend une).
fn run_shell_raw(
    name: &str,
    shell: &Path,
    hook: &str,
    files: &[(&str, &str)],
    env: &[(&str, &str)],
    script: &str,
) -> ShellRun {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let bin = dir.path().join("bin");
    let ours = dir.path().join("shell-integration");
    for (rel, content) in SHELL_FILES {
        let path = ours.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    for (rel, content) in files {
        let path = home.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("codex"), SHELL_FAKE_CODEX).unwrap();
    std::fs::set_permissions(bin.join("codex"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut cmd = Command::new(shell);
    cmd.env_clear()
        .env("HOME", &home)
        .env("CODEX_HOME", home.join(".codex"))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("TERM", "dumb")
        .env("USER", "nyris-test")
        .env("NYRIS_HOOK", hook)
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    match name {
        "zsh" => {
            cmd.env("ZDOTDIR", ours.join("zsh"))
                .env("NYRIS_USER_ZDOTDIR", "");
        }
        "bash" => {
            cmd.env("NYRIS_BASH_LOGIN", "")
                .arg("--rcfile")
                .arg(ours.join("bash/rcfile.bash"));
        }
        _ => {
            let data = format!(
                "{}:/usr/local/share:/usr/share",
                ours.join("fish").display()
            );
            cmd.env("XDG_DATA_DIRS", &data)
                .env("NYRIS_FISH_XDG_PREFIX", &data);
        }
    }
    let output = cmd.arg("-i").arg("-c").arg(script).output().unwrap();
    let read = |file: &str| std::fs::read_to_string(home.join(file)).unwrap_or_default();
    ShellRun {
        calls: read("args.log").lines().map(str::to_owned).collect(),
        helps: read("help.log").lines().count(),
        out: read("out"),
        status: output.status.code(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

impl ShellRun {
    /// Rien d'écrit par la fonction : ni sortie, ni erreur du shell sur nos fichiers.
    fn checked(self, name: &str) -> ShellRun {
        let stderr = &self.stderr;
        assert!(
            self.out.is_empty(),
            "{name} : sortie parasite {:?}",
            self.out
        );
        assert!(
            !stderr.contains("nyris") && !stderr.contains("codex"),
            "{name} : {stderr}"
        );
        self
    }
}

/// Appels de `commands` (un par commande, séparés par `;`).
fn script_of(commands: &[&str]) -> String {
    commands.join("; ")
}

/// `--no-daemon` en tête pour la TUI ; `--help` lu une fois ; code de sortie rendu ; aucune sortie ; options
/// strictes de l'utilisateur (`set -eu`, `ksh_arrays`…) tenues.
#[test]
fn codex_function_adds_no_daemon() {
    let strict: &[(&str, &[(&str, &str)])] = &[
        (
            "zsh",
            &[(
                ".zshrc",
                "setopt no_unset err_exit ksh_arrays sh_word_split warn_create_global\n",
            )],
        ),
        ("bash", &[(".bashrc", "set -eu\n")]),
        ("fish", &[]),
    ];
    for (name, shell) in shells() {
        let files = strict.iter().find(|(n, _)| *n == name).unwrap().1;
        let run = run_shell(
            name,
            &shell,
            "/opt/nyris/nyris",
            files,
            &[],
            &script_of(&[
                r#"codex fix >"$HOME/out" 2>&1"#,
                "codex",
                "codex fix",
                "codex fail",
            ]),
        );
        assert_eq!(
            run.calls,
            [
                "--no-daemon fix",
                "--no-daemon",
                "--no-daemon fix",
                "--no-daemon fail"
            ],
            "{name}"
        );
        assert_eq!(run.helps, 1, "{name} : --help lu une fois par shell");
        assert_eq!(run.status, Some(3), "{name} : code de sortie de codex");
    }
}

/// Jamais devant une autre sous-commande (alias compris) ni avec `--remote` ou `--no-daemon` ; `resume`
/// et `fork` le reçoivent ; la sous-commande est le premier argument listé, même après des options.
#[test]
fn codex_function_exceptions() {
    let cases = [
        ("codex agents", "agents"),
        ("codex queue x", "queue x"),
        (
            "codex app-server --listen stdio://",
            "app-server --listen stdio://",
        ),
        ("codex exec x", "exec x"),
        ("codex e x", "e x"),
        ("codex sb ls", "sb ls"),
        ("codex --remote h", "--remote h"),
        ("codex --remote=h x", "--remote=h x"),
        ("codex --no-daemon x", "--no-daemon x"),
        ("codex resume --remote h", "resume --remote h"),
        ("codex resume abc", "--no-daemon resume abc"),
        ("codex fork abc", "--no-daemon fork abc"),
        ("codex -m o3 resume abc", "--no-daemon -m o3 resume abc"),
        ("codex -m o3 exec y", "-m o3 exec y"),
        ("codex -- exec", "--no-daemon -- exec"),
        ("codex 'agents queue'", "--no-daemon agents queue"),
    ];
    let commands: Vec<&str> = cases.iter().map(|c| c.0).collect();
    let want: Vec<&str> = cases.iter().map(|c| c.1).collect();
    for (name, shell) in shells() {
        let run = run_shell(
            name,
            &shell,
            "/opt/nyris/nyris",
            &[],
            &[],
            &script_of(&commands),
        );
        assert_eq!(run.calls, want, "{name}");
        assert_eq!(run.helps, 1, "{name}");
    }
}

/// Codex 0.155 et plus ancien (pas de `--no-daemon` dans `--help`) : arguments inchangés.
/// `codex` absent du `PATH` au premier appel (« command not found », rien de retenu), puis installé : le
/// `--help` est lu à l'appel suivant et `--no-daemon` ajouté.
#[test]
fn codex_installed_later() {
    for (name, shell) in shells() {
        // Le dossier du faux `codex` (`$HOME/../bin`) est retiré du `PATH`, puis remis. Le premier appel
        // échoue (« command not found » : fish l'écrit même redirigé), seule erreur permise.
        let script = if name == "fish" {
            "set -l __p $PATH; set -l __b (string replace -r '/home$' /bin $HOME); \
             set PATH (string match -v -- $__b $PATH); codex avant; set PATH $__p; codex après"
        } else {
            r#"__p=$PATH; __b=${HOME%/home}/bin; PATH=${PATH//"$__b:"/}; codex avant; PATH=$__p; codex après"#
        };
        let run = run_shell_raw(name, &shell, "/opt/nyris/nyris", &[], &[], script);
        // Seule erreur : `codex` introuvable au premier appel (chaque shell a son libellé).
        let errors = run.stderr.to_lowercase();
        assert!(
            errors.contains("not found") || errors.contains("unknown command"),
            "{name} : {}",
            run.stderr
        );
        for word in ["syntax", "parse error", "unbound", "bad substitution"] {
            assert!(!errors.contains(word), "{name} : {}", run.stderr);
        }
        assert!(run.out.is_empty(), "{name} : {}", run.out);
        assert_eq!(run.calls, ["--no-daemon après"], "{name} : {}", run.stderr);
        assert_eq!(run.helps, 1, "{name}");
    }
}

#[test]
fn codex_function_old_cli() {
    for (name, shell) in shells() {
        let run = run_shell(
            name,
            &shell,
            "/opt/nyris/nyris",
            &[],
            &[("FAKE_CODEX_HELP", "old")],
            &script_of(&["codex fix", "codex", "codex resume abc"]),
        );
        assert_eq!(run.calls, ["fix", "", "resume abc"], "{name}");
        assert_eq!(run.helps, 1, "{name}");
    }
}

/// Une fonction `codex` de l'utilisateur gagne (fish : chargée depuis `functions/`) ; un alias `codex`
/// reste le sien (zsh, bash : il appelle notre fonction ; fish : un alias est une fonction, qui gagne).
#[test]
fn user_function_wins() {
    for (name, shell) in shells() {
        let function: (&str, &str) = match name {
            "fish" => (
                ".config/fish/functions/codex.fish",
                "function codex\n    command codex user $argv\nend\n",
            ),
            "zsh" => (".zshrc", "codex() { command codex user \"$@\"; }\n"),
            _ => (".bashrc", "codex() { command codex user \"$@\"; }\n"),
        };
        let run = run_shell(
            name,
            &shell,
            "/opt/nyris/nyris",
            &[function],
            &[],
            "codex fix",
        );
        assert_eq!(run.calls, ["user fix"], "{name}");
        assert_eq!(run.helps, 0, "{name} : notre fonction absente");

        let rc = match name {
            "fish" => ".config/fish/config.fish",
            "zsh" => ".zshrc",
            _ => ".bashrc",
        };
        let alias = (rc, "alias codex='codex -m o3'\n");
        let run = run_shell(name, &shell, "/opt/nyris/nyris", &[alias], &[], "codex fix");
        let want = if name == "fish" {
            "-m o3 fix"
        } else {
            "--no-daemon -m o3 fix"
        };
        assert_eq!(run.calls, [want], "{name} : alias de l'utilisateur");
    }
}

/// Hors d'un terminal de Nyris (`NYRIS_HOOK` vide) : aucune fonction, `--help` jamais lu.
#[test]
fn outside_nyris_absent() {
    for (name, shell) in shells() {
        let run = run_shell(name, &shell, "", &[], &[], "codex fix");
        assert_eq!(run.calls, ["fix"], "{name}");
        assert_eq!(run.helps, 0, "{name}");
    }
}
