//! Hébergeurs : faux `gh` et `glab` (`nyris-fake-forge`, à construire avant : `cargo build -p
//! nyris-fake-forge`). Les tâches suivantes y lancent le démon, ce dossier en tête de son `PATH`
//! (`NYRIS_LOGIN_ENV=0` : il garde ce `PATH`). L'exécuteur lui-même (« jamais tué », environnement,
//! secrets) est testé dans `forge/exec.rs`, où l'horloge de test tient les 30 s.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// `nyris-fake-forge`, à côté du binaire du démon (`target/<profil>/`).
fn fake_bin() -> PathBuf {
    let bin = common::daemon_bin()
        .with_file_name(format!("nyris-fake-forge{}", std::env::consts::EXE_SUFFIX));
    assert!(
        bin.is_file(),
        "{} absent : cargo build -p nyris-fake-forge",
        bin.display()
    );
    bin
}

/// Faux `gh` et `glab` copiés dans `<dir>/bin` (le dossier à mettre en tête du `PATH` du démon), leur
/// état dans `<dir>/state` (`FAKE_FORGE_DIR`) avec le scénario `rules`.
fn fake_forge(dir: &Path, rules: Value) -> (PathBuf, PathBuf) {
    let (bin, state) = (dir.join("bin"), dir.join("state"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    for cli in ["gh", "glab"] {
        std::fs::copy(
            fake_bin(),
            bin.join(format!("{cli}{}", std::env::consts::EXE_SUFFIX)),
        )
        .unwrap();
    }
    std::fs::write(
        state.join("scenario.json"),
        json!({ "rules": rules }).to_string(),
    )
    .unwrap();
    (bin, state)
}

fn calls(state: &Path) -> Vec<Value> {
    std::fs::read_to_string(state.join("calls.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// Le faux répond par motif d'argv, sous le nom qui l'a lancé, et note chaque appel.
#[test]
fn fake_forge_answers_by_argv() {
    let tmp = tempfile::tempdir().unwrap();
    let (bin, state) = fake_forge(
        tmp.path(),
        json!([
            { "cli": "glab", "args": ["mr"], "stdout": "glab-mr" },
            { "args": ["api", "pulls"], "status": 200, "reason": "OK",
              "headers": [["Etag", "\"e\""]], "stdout": "[]", "stderr": "note", "exit": 3 },
        ]),
    );
    let run = |cli: &str, args: &[&str], stdin: &str| {
        let mut child = Command::new(bin.join(format!("{cli}{}", std::env::consts::EXE_SUFFIX)))
            .args(args)
            .current_dir(tmp.path())
            .env("FAKE_FORGE_DIR", &state)
            .env("GH_PROMPT_DISABLED", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let out = run("gh", &["api", "repos/o/r/pulls"], "corps");
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "HTTP/2.0 200 OK\r\nEtag: \"e\"\r\n\r\n[]"
    );
    assert_eq!(out.stderr, b"note");
    assert_eq!(run("glab", &["mr", "list"], "").stdout, b"glab-mr");
    assert_eq!(
        run("gh", &["mr", "list"], "").status.code(),
        Some(1),
        "règle de glab"
    );
    let calls = calls(&state);
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0]["cli"], "gh");
    assert_eq!(calls[0]["args"], json!(["api", "repos/o/r/pulls"]));
    assert_eq!(calls[0]["stdin"], "corps");
    assert_eq!(calls[0]["env"]["GH_PROMPT_DISABLED"], "1");
    let cwd = std::fs::canonicalize(tmp.path()).unwrap();
    assert_eq!(
        std::fs::canonicalize(calls[0]["cwd"].as_str().unwrap()).unwrap(),
        cwd
    );
    assert_eq!(calls[1]["cli"], "glab");
}
