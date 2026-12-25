//! La CLI lance de vrais démons (binaire `nyris-daemon`, trouvé à côté de
//! `nyris`) sous un dossier temporaire et les arrête à la fin.
//! `nyris-pty-host` doit être construit à côté (`cargo test --workspace`).

use std::path::PathBuf;

use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin_cmd;
use nyris_protocol::v1::ClientKind;
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, connect};

fn daemon_bin() -> PathBuf {
    let nyris = PathBuf::from(env!("CARGO_BIN_EXE_nyris"));
    nyris.with_file_name(format!("nyris-daemon{}", std::env::consts::EXE_SUFFIX))
}

/// Dossier temporaire du test. À la destruction, `nyris daemon stop` arrête
/// le démon qui y tournerait encore (test en échec) : un démon détaché
/// survit à la panique du test.
struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Home {
        Home(tempfile::tempdir().unwrap())
    }

    /// `nyris` visant ce dossier, sans toucher à l'environnement du test.
    /// Le pty-host lancé par le démon hérite d'un délai de retrait court : il
    /// sort peu après l'arrêt du démon au lieu de survivre 60 s.
    fn nyris(&self) -> Command {
        let mut cmd = cargo_bin_cmd!("nyris");
        cmd.env("NYRIS_HOME", self.0.path())
            .env("NYRIS_DAEMON_BIN", daemon_bin())
            .env("NYRIS_PTY_HOST_IDLE_MS", "300");
        cmd
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = self.nyris().args(["daemon", "stop"]).output();
    }
}

#[test]
fn status_json_has_fields() {
    let home = Home::new();
    // Premier appel : il lance le démon, qui lance le pty-host.
    let out = home.nyris().args(["status", "--json"]).assert().success();
    let json: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let object = json.as_object().unwrap();
    let mut keys: Vec<_> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "client_version",
            "daemon_version",
            "host_id",
            "pid",
            "protocol_version",
            "pty_host_alive",
            "resident_bytes",
            "terminals_live",
        ]
    );
    assert_eq!(object["client_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(object["protocol_version"], 1);
    assert_eq!(object["pty_host_alive"], true);
    assert!(object["pid"].as_u64().unwrap() > 0);
    assert!(!object["host_id"].as_str().unwrap().is_empty());
    assert!(!object["daemon_version"].as_str().unwrap().is_empty());
    assert!(object["resident_bytes"].as_u64().unwrap() > 0);
    assert_eq!(object["terminals_live"], 0);
}

#[test]
fn status_text_is_human() {
    let home = Home::new();
    // Premier appel : il lance le démon, qui lance le pty-host.
    let out = home.nyris().arg("status").assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("démon"), "{stdout}");
    assert!(stdout.contains("protocole 1"), "{stdout}");
    assert!(stdout.contains("pid"), "{stdout}");
    assert!(stdout.contains("terminaux : prêt"), "{stdout}");
    assert!(stdout.contains("Terminaux vivants : 0\n"), "{stdout}");
    let memory = stdout
        .lines()
        .find_map(|l| l.strip_prefix("Mémoire du démon : "))
        .unwrap_or_else(|| panic!("{stdout}"));
    assert!(memory.ends_with(" Mo"), "{stdout}");
}

#[test]
fn daemon_stop_stops() {
    let home = Home::new();
    home.nyris().arg("status").assert().success();
    home.nyris()
        .args(["daemon", "stop"])
        .assert()
        .success()
        .stdout("démon arrêté\n");

    let paths = Paths::from_home(home.0.path().to_path_buf()).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let err = rt
        .block_on(connect(&paths, ClientKind::Cli))
        .expect_err("le démon doit être arrêté");
    assert!(matches!(err, ClientError::NotRunning), "{err:?}");
}

#[test]
fn daemon_stop_when_not_running() {
    let home = Home::new();
    home.nyris()
        .args(["daemon", "stop"])
        .assert()
        .success()
        .stdout("démon déjà arrêté\n");
}

#[test]
fn status_names_the_missing_daemon_binary() {
    let home = Home::new();
    let missing = home.0.path().join("absent").join("nyris-daemon");
    let out = home
        .nyris()
        .env("NYRIS_DAEMON_BIN", &missing)
        .arg("status")
        .assert()
        .failure()
        .code(1);
    let stderr = String::from_utf8(out.get_output().stderr.clone()).unwrap();
    assert!(stderr.contains(&missing.display().to_string()), "{stderr}");
}
