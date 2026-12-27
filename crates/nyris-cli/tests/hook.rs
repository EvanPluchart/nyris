//! `nyris hook` (J6a), binaire réel : jamais d'échec, rien sur stdout ni stderr, inerte hors de Nyris, et
//! dossier d'attente sûr quand aucun démon ne répond. Aucun démon n'est lancé : un hook n'en démarre
//! jamais. `HOME` et `NYRIS_HOME` temporaires, sans `XDG_CONFIG_HOME`.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Commande figée posée dans les réglages des agents (spec §5.5).
const FROZEN: &str =
    r#"[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook claude >/dev/null 2>&1 || : # nyris-agent-hook"#;
const TERMINAL: &str = "01890a5d-ac96-774b-bcce-b302099a8057";
const TOKEN: &str = "000102030405060708090a0b0c0d0e0f";
const EVENT: &str = r#"{"session_id":"s","hook_event_name":"Stop","cwd":"/r"}"#;

/// Un appel : arguments, environnement, stdin.
type Case<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)], &'a str);

fn nyris() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_nyris"))
}

/// `program args`, environnement vidé puis `HOME`, `PATH`, `NYRIS_HOME` de `dir` et `env`, `stdin`
/// donné : (code, stdout, stderr).
fn run(
    dir: &Path,
    program: &Path,
    args: &[&str],
    env: &[(&str, &str)],
    stdin: &str,
) -> (i32, Vec<u8>, Vec<u8>) {
    use std::io::Write;
    let mut child = Command::new(program)
        .args(args)
        .env_clear()
        .env("HOME", dir)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("NYRIS_HOME", dir.join("data"))
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Le hook peut sortir sans lire stdin : une écriture refusée (`EPIPE`) n'est pas une erreur.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    let out = child.wait_with_output().unwrap();
    (out.status.code().unwrap_or(-1), out.stdout, out.stderr)
}

fn spool_file(dir: &Path) -> PathBuf {
    dir.join("data/agents/spool")
        .join(format!("{TERMINAL}.jsonl"))
}

/// Commande figée lancée par `sh -c` sans `NYRIS_HOOK` (agent hors de Nyris) : code 0, rien sur stdout,
/// et rien n'est lancé (le script témoin vers lequel `NYRIS_HOOK` pointerait n'écrit rien).
#[test]
fn hook_inert_outside_nyris() {
    let dir = tempfile::tempdir().unwrap();
    let witness = dir.path().join("lancé");
    let script = dir.path().join("temoin");
    std::fs::write(
        &script,
        format!("#!/bin/sh\ntouch '{}'\n", witness.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (code, out, _) = run(
        dir.path(),
        Path::new("/bin/sh"),
        &["-c", FROZEN],
        &[],
        EVENT,
    );
    assert_eq!(code, 0);
    assert!(out.is_empty());
    assert!(!witness.exists(), "binaire lancé hors de Nyris");
    // Avec la variable, la même commande lance bien le binaire (le témoin prouve le test).
    let hook = script.to_string_lossy();
    let (code, _, _) = run(
        dir.path(),
        Path::new("/bin/sh"),
        &["-c", FROZEN],
        &[("NYRIS_HOOK", &hook)],
        EVENT,
    );
    assert_eq!(code, 0);
    assert!(witness.exists());
}

/// Arguments vides ou inconnus, agent inconnu, stdin vide, JSON invalide, terminal sans démon : code 0,
/// stdout et stderr vides.
#[test]
fn hook_never_fails() {
    let dir = tempfile::tempdir().unwrap();
    let ours = [
        ("NYRIS_TERMINAL_ID", TERMINAL),
        ("NYRIS_AGENT_TOKEN", TOKEN),
    ];
    let cases: [Case; 8] = [
        (&["hook"], &[], ""),
        (&["hook", "claude", "--inconnu", "x"], &[], EVENT),
        (&["hook", "inconnu"], &ours, EVENT),
        (&["hook", "claude"], &ours, ""),
        (&["hook", "claude"], &ours, "{pas du json"),
        (&["hook", "claude", "--inconnu", "x"], &ours, EVENT),
        (&["hook", "codex", "statusline", "en", "trop"], &ours, EVENT),
        (
            &["hook", "claude"],
            &[("NYRIS_TERMINAL_ID", "pas-un-uuid")],
            EVENT,
        ),
    ];
    for (args, env, stdin) in cases {
        let (code, out, err) = run(dir.path(), &nyris(), args, env, stdin);
        assert_eq!(code, 0, "{args:?}");
        assert!(
            out.is_empty(),
            "{args:?} : {}",
            String::from_utf8_lossy(&out)
        );
        assert!(
            err.is_empty(),
            "{args:?} : {}",
            String::from_utf8_lossy(&err)
        );
    }
}

/// Aucun démon : l'événement va au dossier d'attente, une ligne, fichier 0600, dossier 0700.
#[test]
fn spool_when_no_daemon() {
    let dir = tempfile::tempdir().unwrap();
    let env = [
        ("NYRIS_TERMINAL_ID", TERMINAL),
        ("NYRIS_AGENT_TOKEN", TOKEN),
    ];
    let (code, out, _) = run(dir.path(), &nyris(), &["hook", "claude"], &env, EVENT);
    assert_eq!(code, 0);
    assert!(out.is_empty());
    let file = spool_file(dir.path());
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.lines().count(), 1);
    let ev = nyris_runtime::agents::parse_spool_line(text.trim_end()).unwrap();
    assert_eq!(
        (ev.event.as_str(), ev.terminal_id.as_str()),
        ("Stop", TERMINAL)
    );
    assert_eq!(ev.token, nyris_runtime::agents::unhex(TOKEN).unwrap());
    assert!(ev.stamp_ms > 0);
    let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let mode = std::fs::metadata(file.parent().unwrap())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700);
}

/// `NYRIS_TERMINAL_ID=../../x` : rien d'écrit nulle part ; un lien posé à la place du fichier d'attente
/// n'est pas suivi (le fichier témoin reste inchangé).
#[test]
fn spool_rejects_traversal_and_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let env = [
        ("NYRIS_TERMINAL_ID", "../../x"),
        ("NYRIS_AGENT_TOKEN", TOKEN),
    ];
    let (code, _, _) = run(dir.path(), &nyris(), &["hook", "claude"], &env, EVENT);
    assert_eq!(code, 0);
    assert!(!dir.path().join("data").exists());
    assert!(!dir.path().join("x.jsonl").exists());
    let spool = dir.path().join("data/agents/spool");
    std::fs::create_dir_all(&spool).unwrap();
    let witness = dir.path().join("temoin.txt");
    std::fs::write(&witness, "intact").unwrap();
    std::os::unix::fs::symlink(&witness, spool_file(dir.path())).unwrap();
    let env = [
        ("NYRIS_TERMINAL_ID", TERMINAL),
        ("NYRIS_AGENT_TOKEN", TOKEN),
    ];
    let (code, _, _) = run(dir.path(), &nyris(), &["hook", "claude"], &env, EVENT);
    assert_eq!(code, 0);
    assert_eq!(std::fs::read_to_string(&witness).unwrap(), "intact");
}

/// Fichier d'attente plein (le hook garde une marge sous le 1 Mio du démon) : la ligne est refusée.
#[test]
fn spool_capped() {
    let dir = tempfile::tempdir().unwrap();
    let spool = dir.path().join("data/agents/spool");
    std::fs::create_dir_all(&spool).unwrap();
    let file = spool_file(dir.path());
    std::fs::write(&file, vec![b'x'; 1 << 20]).unwrap();
    let env = [
        ("NYRIS_TERMINAL_ID", TERMINAL),
        ("NYRIS_AGENT_TOKEN", TOKEN),
    ];
    let (code, _, _) = run(dir.path(), &nyris(), &["hook", "claude"], &env, EVENT);
    assert_eq!(code, 0);
    assert_eq!(std::fs::metadata(&file).unwrap().len(), 1 << 20);
}

/// stdin laissé ouvert par l'agent : le hook n'attend pas plus d'une seconde, et sort avec 0.
#[test]
fn hook_never_waits_on_open_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(nyris())
        .args(["hook", "claude"])
        .env_clear()
        .env("HOME", dir.path())
        .env("NYRIS_HOME", dir.path().join("data"))
        .env("NYRIS_TERMINAL_ID", TERMINAL)
        .env("NYRIS_AGENT_TOKEN", TOKEN)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _stdin = child.stdin.take();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "hook bloqué sur stdin"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!(status.code(), Some(0));
    assert!(!spool_file(dir.path()).exists(), "rien lu, rien envoyé");
}
