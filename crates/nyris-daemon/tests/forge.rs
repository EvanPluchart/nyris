//! Hébergeurs : faux `gh`, `glab` et `ssh` (`nyris-fake-forge`, à construire avant : `cargo build -p
//! nyris-fake-forge`), démon lancé ce dossier en tête de son `PATH` (`NYRIS_LOGIN_ENV=0` : il garde ce
//! `PATH`), sans le vrai `gh` : le reste du `PATH` n'a que git, `/usr/bin` et `/bin`. Les tests de 30 s de
//! l'exécuteur (« jamais tué », créneaux) restent dans `forge/exec.rs`, où l'horloge de test les tient
//! sans attendre 30 s de temps réel.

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

/// Faux `clis` (`gh`, `glab`, `ssh`) copiés dans `<dir>/bin` (le dossier à mettre en tête du `PATH` du
/// démon), leur état dans `<dir>/state` (`FAKE_FORGE_DIR`) avec le scénario `rules`.
fn fake_forge(dir: &Path, clis: &[&str], rules: Value) -> (PathBuf, PathBuf) {
    let (bin, state) = (dir.join("bin"), dir.join("state"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    for cli in clis {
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
        &["gh", "glab"],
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

// Tâche 3 : détection des hôtes, `Project.forge`, `ForgeStatus`.

#[cfg(unix)]
mod detection {
    use std::time::{Duration, Instant};

    use nyris_protocol::v1::{self, request::Method, response};
    use nyris_runtime::client::{Connection, connect};

    use super::*;
    use crate::common::{self, Home};

    const WAIT: Duration = Duration::from_secs(15);

    /// Démon lancé avec les faux `clis` en tête du `PATH`, puis git (lien vers le vrai), `/usr/bin` et
    /// `/bin` : jamais le vrai `gh` ni le vrai `glab`.
    struct Forged {
        home: Home,
        conn: Connection,
        root: PathBuf,
        state: PathBuf,
    }

    async fn forged(clis: &[&str], rules: Value) -> Forged {
        let mut home = Home::new().await;
        let root = std::fs::canonicalize(home.dir.path()).unwrap();
        let (bin, state) = fake_forge(&root.join("faux"), clis, rules);
        let git = Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap();
        let git = String::from_utf8(git.stdout).unwrap();
        let gitbin = root.join("gitbin");
        std::fs::create_dir(&gitbin).unwrap();
        std::os::unix::fs::symlink(git.trim(), gitbin.join("git")).unwrap();
        let path = std::env::join_paths([bin, gitbin, "/usr/bin".into(), "/bin".into()]).unwrap();
        let conn = home
            .desktop_git_with(&[
                ("PATH", path.as_os_str()),
                ("FAKE_FORGE_DIR", state.as_os_str()),
            ])
            .await;
        Forged {
            home,
            conn,
            root,
            state,
        }
    }

    /// Projet du dépôt `<root>/<name>` (un commit), distant `origin` = `url` ; son id et son emplacement.
    async fn project(f: &Forged, name: &str, url: &str) -> (String, String) {
        let dir = f.root.join(name);
        std::fs::create_dir(&dir).unwrap();
        let repo = common::git_repo(&dir);
        common::git(&repo, &["config", "remote.origin.url", url]);
        let id = f
            .conn
            .project_add(repo.to_str().unwrap(), false)
            .await
            .unwrap()
            .id;
        let checkout = snapshot(&f.conn)
            .await
            .projects
            .into_iter()
            .find(|p| p.id == id)
            .unwrap()
            .checkouts[0]
            .id
            .clone();
        (id, checkout)
    }

    /// Relevé fait, puis emplacement approuvé.
    async fn approve(f: &Forged, project: &str, checkout: &str) {
        let deadline = Instant::now() + WAIT;
        let ws = loop {
            let s = snapshot(&f.conn).await;
            let main = s
                .workspaces
                .iter()
                .find(|w| w.checkout_id == checkout && w.kind == "main");
            if let Some(w) = main {
                break w.id.clone();
            }
            assert!(Instant::now() < deadline, "espace principal jamais vu");
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        f.conn.git_status_get(&ws).await.unwrap();
        let s = snapshot(&f.conn).await;
        let p = s.projects.iter().find(|p| p.id == project).unwrap();
        let trust = p.checkouts[0].git_trust.clone().expect("relevé fait");
        let req = v1::HookTrust {
            project_id: project.into(),
            file: checkout.into(),
            kind: "git-checkout".into(),
            hash: trust.hash,
            always: false,
        };
        f.conn.hook_trust(req).await.unwrap();
    }

    async fn snapshot(conn: &Connection) -> v1::ProjectSnapshot {
        match conn.request(Method::ProjectList(v1::ProjectList {})).await {
            Ok(response::Result::ProjectSnapshot(s)) => s,
            other => panic!("ProjectSnapshot attendu : {other:?}"),
        }
    }

    async fn forge_of(conn: &Connection, project: &str) -> Option<v1::ForgeRef> {
        let s = snapshot(conn).await;
        s.projects.into_iter().find(|p| p.id == project)?.forge
    }

    /// Appels du faux `cli` dont l'argv contient `needle`.
    fn calls_with(state: &Path, cli: &str, needle: &str) -> Vec<Value> {
        calls(state)
            .into_iter()
            .filter(|c| c["cli"] == cli && c["args"].to_string().contains(needle))
            .collect()
    }

    /// Le journal du démon, tous fichiers réunis.
    fn daemon_log(home: &Home) -> String {
        std::fs::read_dir(&home.paths.logs_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("daemon.log"))
            .map(|e| std::fs::read_to_string(e.path()).unwrap_or_default())
            .collect()
    }

    const GH_SECRET: &str = "gho_SECRETabcdefghijklmnopqrstuvwxyz0123";
    const GLAB_SECRET: &str = "glpat-SECRETabcdefghijklmnop";

    /// Un hôte connu des deux CLI est GitLab ; la détection ne rafraîchit jamais un jeton (`--no-refresh`
    /// pour `gh`, `--all -F json` pour `glab`) ; seuls hôte, compte et état sont gardés : aucun jeton dans
    /// la réponse, l'instantané ni le journal.
    #[tokio::test]
    async fn detection_never_refreshes() {
        let gh = json!({ "hosts": { "git.corp.example": [{
            "state": "success", "active": true, "host": "git.corp.example", "login": "octo",
            "token": GH_SECRET, "scopes": "repo", "tokenSource": "keyring" }] } });
        let glab = json!([{ "host": "git.corp.example", "state": "success", "user": "moi",
            "token": GLAB_SECRET, "api_endpoint": "https://git.corp.example/api/v4" }]);
        let f = forged(
            &["gh", "glab"],
            json!([
                { "cli": "gh", "args": ["auth", "status"], "stdout": gh.to_string() },
                { "cli": "glab", "args": ["auth", "status"], "stdout": glab.to_string() },
                { "cli": "gh", "args": ["--version"], "stdout": "gh version 2.83.0 (2025-01-01)\n" },
                { "cli": "glab", "args": ["--version"], "stdout": "glab 1.55.0 (abc)\n" },
            ]),
        )
        .await;
        let (p, c) = project(&f, "app", "https://git.corp.example/team/sub/app.git").await;
        approve(&f, &p, &c).await;
        let state = f.conn.forge_status(&p).await.unwrap();
        assert_eq!(
            calls_with(&f.state, "gh", "auth")[0]["args"],
            json!(["auth", "status", "--no-refresh", "--json", "hosts"])
        );
        assert_eq!(
            calls_with(&f.state, "glab", "auth")[0]["args"],
            json!(["auth", "status", "--all", "-F", "json"])
        );
        assert_eq!(state.hosts.len(), 1, "{state:?}");
        let h = &state.hosts[0];
        assert_eq!(
            (
                h.provider.as_str(),
                h.host.as_str(),
                h.state.as_str(),
                h.account.as_str()
            ),
            ("gitlab", "git.corp.example", "ok", "moi")
        );
        assert!(h.cli_present);
        assert_eq!(h.cli_version, "1.55.0");
        let forge = forge_of(&f.conn, &p).await.expect("Project.forge");
        assert_eq!(
            (
                forge.provider.as_str(),
                forge.host.as_str(),
                forge.repo.as_str()
            ),
            ("gitlab", "git.corp.example", "team/sub/app")
        );
        assert_eq!(
            (forge.remote.as_str(), forge.state.as_str()),
            ("origin", "ok")
        );
        assert_eq!(forge.budget, "ok");
        let seen = format!(
            "{state:?} {:?} {}",
            snapshot(&f.conn).await,
            daemon_log(&f.home)
        );
        assert!(!seen.contains("SECRET"), "jeton gardé ou journalisé");
    }

    /// Alias SSH (`git@work-gh:o/r`) : non approuvé, jamais de `ssh` (ni de sonde) ; approuvé, résolu par
    /// `ssh -G -o BatchMode=yes -- work-gh`, gardé 60 s.
    #[tokio::test]
    async fn ssh_alias_resolved() {
        let gh = json!({ "hosts": { "github.com": [{
            "state": "success", "active": true, "host": "github.com", "login": "octo" }] } });
        let f = forged(
            &["gh", "ssh"],
            json!([
                { "cli": "ssh", "args": ["-G"], "stdout": "user git\nhostname github.com\nport 22\n" },
                { "cli": "gh", "args": ["auth", "status"], "stdout": gh.to_string() },
                { "cli": "gh", "args": ["--version"], "stdout": "gh version 2.83.0\n" },
            ]),
        )
        .await;
        let (p, c) = project(&f, "app", "git@work-gh:o/r.git").await;
        let state = f.conn.forge_status(&p).await.unwrap();
        assert!(state.hosts.is_empty(), "{state:?}");
        assert!(
            calls(&f.state).is_empty(),
            "non approuvé : {:?}",
            calls(&f.state)
        );
        assert_eq!(forge_of(&f.conn, &p).await, None);
        approve(&f, &p, &c).await;
        let state = f.conn.forge_status(&p).await.unwrap();
        let resolved = calls_with(&f.state, "ssh", "-G");
        assert_eq!(resolved.len(), 1);
        assert_eq!(
            resolved[0]["args"],
            json!(["-G", "-o", "BatchMode=yes", "--", "work-gh"])
        );
        assert_eq!(state.hosts.len(), 1, "{state:?}");
        assert_eq!(
            (
                state.hosts[0].provider.as_str(),
                state.hosts[0].host.as_str()
            ),
            ("github", "github.com")
        );
        assert_eq!(state.hosts[0].state, "ok");
        let forge = forge_of(&f.conn, &p).await.expect("Project.forge");
        assert_eq!(
            (forge.host.as_str(), forge.repo.as_str()),
            ("github.com", "o/r")
        );
        f.conn.forge_status(&p).await.unwrap();
        assert_eq!(
            calls_with(&f.state, "ssh", "-G").len(),
            1,
            "alias gardé 60 s"
        );
    }

    /// Un distant en forme d'option (`ssh://-Fevil/o/r`, `-oProxyCommand=…:o/r`) n'atteint jamais `ssh`,
    /// même approuvé : aucun hébergeur.
    #[tokio::test]
    async fn ssh_alias_option_refused() {
        let f = forged(
            &["gh", "ssh"],
            json!([{ "cli": "ssh", "args": [], "stdout": "hostname github.com\n" }]),
        )
        .await;
        let (p, c) = project(&f, "app", "ssh://-Fevil/o/r").await;
        approve(&f, &p, &c).await;
        let repo = f.root.join("app").join("repo");
        for url in [
            "ssh://-Fevil/o/r",
            "-oProxyCommand=touch:o/r",
            "git@-Fx:o/r",
        ] {
            common::git(&repo, &["config", "remote.origin.url", url]);
            let state = f.conn.forge_status(&p).await.unwrap();
            assert!(state.hosts.is_empty(), "{url} : {state:?}");
            assert_eq!(forge_of(&f.conn, &p).await, None, "{url}");
        }
        assert!(
            calls_with(&f.state, "ssh", "").is_empty(),
            "ssh lancé : {:?}",
            calls(&f.state)
        );
    }

    /// États d'un hôte : CLI absent ; non connecté ; ok (compte, version). `ForgeStatus` sans projet lit
    /// les listes ; un emplacement non approuvé s'en sert sans rien lancer.
    #[tokio::test]
    async fn forge_status_states() {
        let missing = forged(&[], json!([])).await;
        let (p, _) = project(&missing, "app", "https://github.com/o/r").await;
        let state = missing.conn.forge_status(&p).await.unwrap();
        assert_eq!(state.hosts.len(), 1, "{state:?}");
        let h = &state.hosts[0];
        assert_eq!(
            (h.provider.as_str(), h.state.as_str()),
            ("github", "cli_missing")
        );
        assert!(!h.cli_present);
        let forge = forge_of(&missing.conn, &p).await.expect("Project.forge");
        assert_eq!(forge.state, "cli_missing");
        drop(missing);

        let gh = json!({ "hosts": { "github.com": [{
            "state": "success", "active": true, "host": "github.com", "login": "octo" }] } });
        let f = forged(
            &["gh"],
            json!([
                { "cli": "gh", "args": ["auth", "status"], "stdout": gh.to_string() },
                { "cli": "gh", "args": ["--version"], "stdout": "gh version 2.83.0 (2025-01-01)\n" },
            ]),
        )
        .await;
        let (ok, _) = project(&f, "ok", "https://github.com/o/r").await;
        let (out, _) = project(&f, "out", "https://acme.ghe.com/o/r").await;
        let all = f.conn.forge_status("").await.unwrap();
        let row = |provider: &str| {
            all.hosts
                .iter()
                .find(|h| h.provider == provider)
                .unwrap_or_else(|| panic!("{provider} : {all:?}"))
                .clone()
        };
        let gh_row = row("github");
        assert_eq!(
            (
                gh_row.host.as_str(),
                gh_row.state.as_str(),
                gh_row.account.as_str()
            ),
            ("github.com", "ok", "octo")
        );
        assert_eq!(gh_row.cli_version, "2.83.0");
        assert_eq!(row("gitlab").state, "cli_missing");
        let calls_before = calls(&f.state).len();
        let state = f.conn.forge_status(&ok).await.unwrap();
        assert_eq!(
            (
                state.hosts[0].state.as_str(),
                state.hosts[0].account.as_str()
            ),
            ("ok", "octo")
        );
        let state = f.conn.forge_status(&out).await.unwrap();
        assert_eq!(state.hosts[0].host, "acme.ghe.com");
        assert_eq!(state.hosts[0].state, "unauthenticated");
        assert_eq!(
            calls(&f.state).len(),
            calls_before,
            "non approuvés : rien lancé"
        );
        assert_eq!(forge_of(&f.conn, &ok).await.unwrap().state, "ok");
        assert_eq!(
            forge_of(&f.conn, &out).await.unwrap().state,
            "unauthenticated"
        );
    }

    /// Arrêt pendant un `ForgeStatus` dont `gh auth status` ne finit pas : le démon sort sous 5 s ; le faux
    /// `gh` n'est pas tué, il finit seul une fois libéré.
    #[tokio::test]
    async fn shutdown_during_forge_status_returns() {
        let mut f = forged(
            &["gh"],
            json!([{ "cli": "gh", "args": ["auth", "status"], "wait_for": "suite",
                     "stdout": "{\"hosts\":{}}" }]),
        )
        .await;
        let other = connect(&f.home.paths, v1::ClientKind::Desktop)
            .await
            .unwrap();
        let pending = tokio::spawn(async move { other.forge_status("").await });
        let deadline = Instant::now() + WAIT;
        while calls_with(&f.state, "gh", "auth").is_empty() {
            assert!(Instant::now() < deadline, "gh auth status jamais lancé");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let at = Instant::now();
        f.conn.shutdown().await.unwrap();
        let daemon = f.home.daemon.as_mut().unwrap();
        while daemon.0.try_wait().unwrap().is_none() {
            assert!(at.elapsed() < Duration::from_secs(5), "démon retenu par gh");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(pending.await.unwrap().is_err());
        std::fs::write(f.state.join("suite"), "").unwrap();
        let deadline = Instant::now() + WAIT;
        while !f.state.join("ended.jsonl").exists() {
            assert!(Instant::now() < deadline, "faux gh tué : jamais fini");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}
