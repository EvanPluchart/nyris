//! Faux `gh` / `glab` des tests (jamais livré). Le nom sous lequel il est lancé (`argv[0]` sans `.exe`)
//! dit lequel. Il lit `$FAKE_FORGE_DIR/scenario.json` ; sans la variable (Nyris ne passe aux CLI qu'une
//! liste blanche de l'environnement), `<dossier de l'exécutable>/../state` :
//!
//! ```json
//! { "rules": [ { "cli": "gh", "args": ["api", "pulls"], "exit": 0, "status": 200, "reason": "OK",
//!                "headers": [["Etag", "\"x\""]], "stdout": "[]", "stderr": "", "sleep_ms": 0,
//!                "wait_for": "suite", "git": ["status"] } ] }
//! ```
//!
//! La première règle dont `cli` (facultatif) correspond et dont chaque motif de `args` est contenu dans un
//! argument répond. `status` : sortie `--include` (ligne d'état, en-têtes, ligne vide) avant `stdout`.
//! `wait_for` : attend que `$FAKE_FORGE_DIR/<nom>` existe ; `git` : lance `git <args>` dans le dossier
//! courant et note son code. Chaque appel ajoute à `calls.jsonl` son argv, son dossier courant, son stdin
//! et les variables vues des CLI ; à sa fin normale, son PID à `ended.jsonl` (témoin : jamais signalé).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

/// Variables notées : celles que lisent `gh`, `glab` et git, et celles que Nyris doit retirer.
const NOTED: &[&str] = &[
    "GH_", "GLAB_", "GITLAB_", "GITHUB_", "GL_", "GIT_", "DEBUG", "COLOR", "PAGER", "BROWSER",
    "TOKEN", "CLI_AUTO", "TLS",
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cli = Path::new(&args[0])
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let args = &args[1..];
    let dir = std::env::var_os("FAKE_FORGE_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            let exe = std::env::current_exe().ok()?;
            Some(exe.parent()?.parent()?.join("state"))
        })
        .expect("FAKE_FORGE_DIR");
    let mut stdin = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut stdin);
    let env: serde_json::Map<String, Value> = std::env::vars()
        .filter(|(k, _)| NOTED.iter().any(|n| k.contains(n)))
        .map(|(k, v)| (k, v.into()))
        .collect();
    let cwd = std::env::current_dir().unwrap_or_default();
    let scenario: Value = std::fs::read_to_string(dir.join("scenario.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let rules = scenario["rules"].as_array().cloned().unwrap_or_default();
    let rule = rules.into_iter().find(|r| {
        r["cli"].as_str().is_none_or(|c| c == cli)
            && r["args"].as_array().into_iter().flatten().all(|needle| {
                let needle = needle.as_str().unwrap_or_default();
                args.iter().any(|a| a.contains(needle))
            })
    });
    let git_status = rule.as_ref().and_then(|r| r["git"].as_array()).map(|git| {
        let git: Vec<&str> = git.iter().filter_map(Value::as_str).collect();
        std::process::Command::new("git")
            .args(&git)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok()
            .and_then(|s| s.code())
            .unwrap_or(-1)
    });
    append(
        &dir.join("calls.jsonl"),
        &json!({
            "cli": cli,
            "args": args,
            "cwd": cwd.to_string_lossy(),
            "stdin": String::from_utf8_lossy(&stdin),
            "env": env,
            "git_status": git_status,
        }),
    );
    let Some(rule) = rule else {
        eprintln!("nyris-fake-forge: no rule for {args:?}");
        std::process::exit(1);
    };
    if let Some(name) = rule["wait_for"].as_str() {
        while !dir.join(name).exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    if let Some(ms) = rule["sleep_ms"].as_u64() {
        std::thread::sleep(Duration::from_millis(ms));
    }
    let mut out = Vec::new();
    if let Some(status) = rule["status"].as_u64() {
        let reason = rule["reason"].as_str().unwrap_or("");
        out.extend_from_slice(format!("HTTP/2.0 {status} {reason}\r\n").as_bytes());
        for h in rule["headers"].as_array().into_iter().flatten() {
            let (k, v) = (h[0].as_str().unwrap_or(""), h[1].as_str().unwrap_or(""));
            out.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
        }
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(rule["stdout"].as_str().unwrap_or("").as_bytes());
    let _ = std::io::stdout().write_all(&out);
    let _ = std::io::stderr().write_all(rule["stderr"].as_str().unwrap_or("").as_bytes());
    append(
        &dir.join("ended.jsonl"),
        &json!({ "pid": std::process::id() }),
    );
    std::process::exit(rule["exit"].as_i64().unwrap_or(0) as i32);
}

/// Une ligne JSON ajoutée à `path` d'une seule écriture (appels concurrents).
fn append(path: &Path, value: &Value) {
    let mut line = value.to_string();
    line.push('\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("ouvrir le journal du faux");
    file.write_all(line.as_bytes())
        .expect("écrire le journal du faux");
}
