//! `nyris project` et `nyris term new --workspace` de bout en bout. Comme `tests/term.rs`, le test
//! lance pty-host et démon sous son dossier temporaire et ne tue que ces PID-là ; la CLI n'en lance
//! jamais. Le démon reçoit l'environnement git isolé du test (aucune configuration du propriétaire).
//! Binaires `nyris-daemon` et `nyris-pty-host` à côté de `nyris` (`cargo test --workspace`).

#[allow(dead_code)]
#[path = "../../nyris-daemon/src/projects/test_git.rs"]
mod test_git;

#[path = "../../nyris-daemon/tests/fixtures/orca_profile.rs"]
mod orca_profile;

use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use assert_cmd::cargo::cargo_bin_cmd;
use nyris_protocol::v1::ClientKind;
use nyris_runtime::client::connect;
use nyris_runtime::endpoint::{Liveness, probe};
use nyris_runtime::{Paths, layout, tabs, token};
use serde_json::{Value, json};

const WAIT: Duration = Duration::from_secs(20);

fn bin(name: &str) -> PathBuf {
    let nyris = PathBuf::from(env!("CARGO_BIN_EXE_nyris"));
    nyris.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

fn block_on<F: Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(f)
}

/// Processus lancé par le test ; tué par son PID à la destruction.
struct Proc(Child);

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Dossier temporaire, pty-host et démon lancés par le test, tués par leur PID à la destruction (démon
/// d'abord). La configuration git isolée est `<dossier>/gitconfig`, celle des dépôts de `repo`.
struct Home {
    daemon: Option<Proc>,
    host: Option<Proc>,
    paths: Paths,
    dir: tempfile::TempDir,
}

impl Home {
    fn start() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let mut home = Home {
            daemon: None,
            host: None,
            paths,
            dir,
        };
        let host = home.spawn("nyris-pty-host");
        let endpoint = home.paths.pty_host_endpoint().unwrap();
        home.until("pty-host pas prêt", || {
            token::read(&home.paths.pty_host_token_path()).is_ok()
                && block_on(probe(&endpoint)) == Liveness::Connected
        });
        home.host = Some(host);
        let daemon = home.spawn("nyris-daemon");
        home.until("démon pas prêt", || {
            block_on(connect(&home.paths, ClientKind::Cli)).is_ok()
        });
        home.daemon = Some(daemon);
        home
    }

    fn until(&self, what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + WAIT;
        while !done() {
            assert!(Instant::now() < deadline, "{what}");
            sleep(Duration::from_millis(50));
        }
    }

    /// Shells en `sh -l`, sans la configuration de l'utilisateur ; git sans identité héritée.
    fn spawn(&self, name: &str) -> Proc {
        let mut cmd = Command::new(bin(name));
        for var in test_git::IDENTITY_VARS {
            cmd.env_remove(var);
        }
        let child = cmd
            .envs(test_git::isolated_env(self.dir.path()))
            .env("NYRIS_HOME", &self.paths.data_dir)
            .env("NYRIS_PTY_HOST_IDLE_MS", "30000")
            .env("SHELL", "/bin/sh")
            .env("HOME", &self.paths.data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Proc(child)
    }

    /// Dépôt `<dossier>/repo` (branche `main`, un commit).
    fn repo(&self) -> PathBuf {
        test_git::repo(self.dir.path())
    }

    /// `nyris <args>` visant ce dossier, lancé dans `cwd` ; il ne peut pas lancer de démon.
    fn nyris(&self, cwd: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
        cargo_bin_cmd!("nyris")
            .env("NYRIS_HOME", &self.paths.data_dir)
            .env("NYRIS_DAEMON_BIN", self.dir.path().join("absent"))
            .current_dir(cwd)
            .args(args)
            .assert()
    }

    /// `nyris <args>` réussi ; sa sortie.
    fn ok(&self, cwd: &Path, args: &[&str]) -> String {
        let out = self.nyris(cwd, args).success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(self.dir.path(), args)).unwrap()
    }

    /// `nyris project list --json`.
    fn projects(&self) -> Value {
        self.json(&["project", "list", "--json"])
    }

    /// Disposition `name` : version et arbre.
    fn layout(&self, name: &str) -> (u64, String) {
        block_on(async {
            let conn = connect(&self.paths, ClientKind::Cli).await.unwrap();
            let layout = conn.layout_get_in(name).await.unwrap();
            (layout.version, layout.tree_json)
        })
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        drop(self.daemon.take());
        drop(self.host.take());
    }
}

#[test]
fn project_add_list_rm() {
    let home = Home::start();
    let repo = home.repo();
    let id = home.ok(&repo, &["project", "add", "."]).trim().to_owned();
    assert!(!id.is_empty() && !id.contains(' '), "{id:?}");

    let list = home.projects();
    let projects = list["projects"].as_array().unwrap();
    assert_eq!(projects.len(), 1, "{list}");
    assert_eq!(projects[0]["id"], json!(id));
    assert_eq!(projects[0]["kind"], json!("git"));
    let path = PathBuf::from(projects[0]["path"].as_str().unwrap());
    assert_eq!(
        path.canonicalize().unwrap(),
        repo.canonicalize().unwrap(),
        "{list}"
    );
    let workspaces = projects[0]["workspaces"].as_array().unwrap();
    assert_eq!(workspaces.len(), 1, "{list}");
    assert_eq!(workspaces[0]["kind"], json!("main"));
    assert_eq!(workspaces[0]["gone"], json!(false));

    let text = home.ok(home.dir.path(), &["project", "list"]);
    assert!(text.lines().next().unwrap().ends_with(&id), "{text}");

    // Déjà déclaré : même identifiant.
    let again = home.ok(&repo, &["project", "add", repo.to_str().unwrap()]);
    assert_eq!(again, format!("{id} (déjà déclaré)\n"));

    assert_eq!(home.ok(home.dir.path(), &["project", "rm", &id]), "");
    assert_eq!(home.projects()["projects"], json!([]));
    assert!(repo.join(".git").is_dir(), "dossier du dépôt touché");

    // Projet inconnu : message en français, code gardé.
    let out = home
        .nyris(home.dir.path(), &["project", "rm", &id])
        .failure();
    let err = String::from_utf8_lossy(&out.get_output().stderr).into_owned();
    assert!(
        err.contains("projet inconnu") && err.contains("unknown_project"),
        "{err}"
    );
}

#[test]
fn term_new_in_workspace() {
    let home = Home::start();
    let repo = home.repo();
    home.ok(&repo, &["project", "add", "."]);
    let list = home.projects();
    let ws = list["projects"][0]["workspaces"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let main = home.layout(layout::MAIN);

    let out = home.ok(home.dir.path(), &["term", "new", "--workspace", &ws]);
    let id = out.trim();
    let terms = home.json(&["term", "list", "--json"]);
    let term = terms
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["terminal_id"] == json!(id))
        .unwrap_or_else(|| panic!("{id} absent : {terms}"));
    assert_eq!(term["workspace_id"], json!(ws));
    assert_eq!(term["background"], json!(true));

    // Un onglet, de ce seul terminal.
    let (_, doc) = home.layout(&layout::workspace_layout(&ws));
    let doc = tabs::parse_doc(&doc).unwrap().unwrap();
    assert_eq!(doc.tabs.len(), 1, "{doc:?}");
    assert_eq!(doc.active_tab().unwrap().tree.panes(), [id]);
    assert_eq!(home.layout(layout::MAIN), main, "principale modifiée");

    // `--background` n'a pas de sens dans un espace.
    home.nyris(
        home.dir.path(),
        &["term", "new", "--workspace", &ws, "--background"],
    )
    .failure();
}

#[test]
fn import_orca_dry_run_writes_nothing() {
    let home = Home::start();
    let user_data = home.dir.path().join("orca");
    let present = home.dir.path().join("projet-a");
    std::fs::create_dir_all(&present).unwrap();
    let absent = home.dir.path().join("parti");
    let repo = |id: &str, path: &Path| json!({ "id": id, "path": path, "displayName": id, "badgeColor": "#123456", "kind": "git" });
    let profile = orca_profile::orca_profile(&user_data, "p");
    profile.put_document(
        "repos",
        &json!([repo("depot-a", &present), repo("depot-parti", &absent)]),
        1,
    );
    profile.close();
    let before = orca_profile::fingerprint(&user_data);

    let out = home.ok(
        home.dir.path(),
        &[
            "project",
            "import-orca",
            "--dry-run",
            "--from",
            user_data.to_str().unwrap(),
        ],
    );
    assert!(out.contains("À importer : 1"), "{out}");
    assert!(out.contains("depot-parti"), "absent non nommé : {out}");
    assert_eq!(home.projects()["projects"], json!([]));
    assert_eq!(orca_profile::fingerprint(&user_data), before);
}
