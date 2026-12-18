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

    /// Sortie de `nyris <args>` une fois `ready` vraie (le démon s'attache au
    /// pty-host en arrière-plan), 5 s au plus.
    fn stdout_when(&self, args: &[&str], ready: impl Fn(&str) -> bool) -> String {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let out = self.nyris().args(args).assert().success();
            let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
            if ready(&stdout) || std::time::Instant::now() >= deadline {
                return stdout;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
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
    let stdout = home.stdout_when(&["status", "--json"], |s| {
        s.contains("\"pty_host_alive\":true")
    });
    let json: serde_json::Value = serde_json::from_str(&stdout).unwrap();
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
        ]
    );
    assert_eq!(object["client_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(object["protocol_version"], 1);
    assert_eq!(object["pty_host_alive"], true);
    assert!(object["pid"].as_u64().unwrap() > 0);
    assert!(!object["host_id"].as_str().unwrap().is_empty());
    assert!(!object["daemon_version"].as_str().unwrap().is_empty());
}

#[test]
fn status_text_is_human() {
    let home = Home::new();
    let stdout = home.stdout_when(&["status"], |s| s.contains("terminaux : prêt"));
    assert!(stdout.contains("démon"), "{stdout}");
    assert!(stdout.contains("protocole 1"), "{stdout}");
    assert!(stdout.contains("pid"), "{stdout}");
    assert!(stdout.contains("terminaux : prêt"), "{stdout}");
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
