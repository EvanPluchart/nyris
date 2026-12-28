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

/// `<root>/sysbin` : un lien vers chaque programme de `/usr/bin` puis de `/bin` (le premier trouvé, comme
/// le `PATH`), sauf `gh` et `glab`. Un runner peut avoir le vrai `gh` dans `/usr/bin` (Ubuntu de GitHub) :
/// ni un faux CLI absent ne le devient, ni un test ne le lance.
#[cfg(unix)]
fn system_bin(root: &Path) -> PathBuf {
    let sysbin = root.join("sysbin");
    std::fs::create_dir(&sysbin).unwrap();
    for dir in ["/usr/bin", "/bin"] {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name();
            let link = sysbin.join(&name);
            if name == "gh" || name == "glab" || link.symlink_metadata().is_ok() {
                continue;
            }
            std::os::unix::fs::symlink(e.path(), link).unwrap();
        }
    }
    sysbin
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

    /// Démon lancé avec les faux `clis` en tête du `PATH`, puis git (lien vers le vrai) et les programmes
    /// de `/usr/bin` et `/bin` sans `gh` ni `glab` (`system_bin`) : jamais le vrai `gh` ni le vrai `glab`.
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
        let path = std::env::join_paths([bin, gitbin, system_bin(&root)]).unwrap();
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
    pub(super) fn calls_with(state: &Path, cli: &str, needle: &str) -> Vec<Value> {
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

/// Cadence des hébergeurs (tâche 4), bout à bout. Les tests d'horloge (intervalles, plafond, recul hors
/// ligne, disjoncteur) sont dans `forge/cadence/tests.rs`, sur l'horloge du test.
#[cfg(unix)]
mod cadence {
    use std::ffi::OsString;
    use std::time::{Duration, Instant};

    use nyris_protocol::v1::{self, request::Method, response};
    use nyris_runtime::client::{Connection, connect};

    use super::*;
    use crate::common::{self, Home};

    const WAIT: Duration = Duration::from_secs(15);

    struct Forged {
        home: Home,
        conn: Connection,
        root: PathBuf,
        state: PathBuf,
        path: OsString,
    }

    impl Forged {
        async fn launch(&mut self) {
            self.launch_with(&[]).await;
        }

        /// `launch`, avec les variables `extra` de plus dans l'environnement du démon.
        async fn launch_with(&mut self, extra: &[(&str, &std::ffi::OsStr)]) {
            let ssh = self.root.join("fake-ssh.sh");
            let mut env = vec![
                ("PATH", self.path.as_os_str()),
                ("FAKE_FORGE_DIR", self.state.as_os_str()),
                ("GIT_SSH", ssh.as_os_str()),
            ];
            env.extend_from_slice(extra);
            self.conn = self.home.desktop_git_with(&env).await;
        }

        async fn stop(&mut self) {
            let other = connect(&self.home.paths, v1::ClientKind::Desktop);
            other.await.unwrap().shutdown().await.unwrap();
            let at = Instant::now();
            let daemon = self.home.daemon.as_mut().unwrap();
            while daemon.0.try_wait().unwrap().is_none() {
                assert!(at.elapsed() < Duration::from_secs(5), "démon retenu");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }

        fn rules(&self, rules: Value) {
            let scenario = json!({ "rules": rules }).to_string();
            std::fs::write(self.state.join("scenario.json"), scenario).unwrap();
        }

        /// Appels de `gh` ou `glab` dont un argument contient `needle`, et leur nombre.
        fn forge_calls(&self, needle: &str) -> usize {
            calls(&self.state)
                .into_iter()
                .filter(|c| c["args"].to_string().contains(needle))
                .count()
        }

        async fn until_call(&self, needle: &str) -> Instant {
            let deadline = Instant::now() + WAIT;
            while self.forge_calls(needle) == 0 {
                assert!(
                    Instant::now() < deadline,
                    "{needle} jamais lu : {}",
                    log(&self.home)
                );
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Instant::now()
        }
    }

    fn gh_rules(prs: Value) -> Value {
        let auth = json!({ "hosts": { "github.com": [{
            "state": "success", "active": true, "host": "github.com", "login": "octo" }] } });
        let gql = json!({ "data": { "repository": { "p7": { "reviewDecision": "APPROVED",
            "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "state": "SUCCESS" } } }] } } } } });
        json!([
            { "cli": "gh", "args": ["auth", "status"], "stdout": auth.to_string() },
            { "cli": "gh", "args": ["--version"], "stdout": "gh version 2.83.0 (2025-01-01)\n" },
            { "cli": "gh", "args": ["graphql"], "status": 200, "stdout": gql.to_string() },
            { "cli": "gh", "args": ["pulls?state=closed"], "status": 200, "stdout": "[]" },
            { "cli": "gh", "args": ["pulls?state=open"], "status": 200, "stdout": prs.to_string() },
        ])
    }

    fn pull(n: u64, branch: &str) -> Value {
        json!({ "number": n, "title": format!("PR {n}"), "state": "open",
                "html_url": format!("https://github.com/o/r/pull/{n}"),
                "head": { "ref": branch, "sha": "a".repeat(40), "repo": { "full_name": "o/r" } } })
    }

    async fn forged(rules: Value) -> Forged {
        forged_with(&["gh"], rules).await
    }

    async fn forged_with(clis: &[&str], rules: Value) -> Forged {
        let home = Home::new().await;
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
        let path = std::env::join_paths([bin, gitbin, system_bin(&root)]).unwrap();
        // Faux `ssh` (`GIT_SSH`, que git lit faute de `GIT_SSH_COMMAND`) : sert (envoi et récupération) le
        // dépôt nu nommé dans `ssh-target` (`ssh_push`), jamais le réseau ; sans cible, échoue.
        let ssh = root.join("fake-ssh.sh");
        let target = root.join("ssh-target");
        let before = root.join("ssh-before");
        std::fs::write(
            &ssh,
            format!(
                "#!/bin/sh\n[ -f '{b}' ] && sh '{b}'\n[ -f '{t}' ] || exit 1\ncase \"$*\" in *upload-pack*) exec git upload-pack \"$(cat '{t}')\";; esac\nexec git receive-pack \"$(cat '{t}')\"\n",
                b = before.display(),
                t = target.display()
            ),
        )
        .unwrap();
        Command::new("chmod")
            .args(["+x", ssh.to_str().unwrap()])
            .status()
            .unwrap();
        let mut home = home;
        let conn = home
            .desktop_git_with(&[
                ("PATH", path.as_os_str()),
                ("FAKE_FORGE_DIR", state.as_os_str()),
                ("GIT_SSH", ssh.as_os_str()),
            ])
            .await;
        Forged {
            home,
            conn,
            root,
            state,
            path,
        }
    }

    async fn snapshot(conn: &Connection) -> v1::ProjectSnapshot {
        match conn.request(Method::ProjectList(v1::ProjectList {})).await {
            Ok(response::Result::ProjectSnapshot(s)) => s,
            other => panic!("ProjectSnapshot attendu : {other:?}"),
        }
    }

    /// Projet du dépôt `<root>/app`, `origin` = `https://github.com/o/r` (envoi vers `pushurl` s'il est
    /// donné), approuvé, hébergeur détecté : (projet, espace principal).
    async fn project(f: &Forged, pushurl: Option<&str>) -> (String, String) {
        match pushurl {
            Some(url) => project_with(f, &[("remote.origin.pushurl", url)]).await,
            None => project_with(f, &[]).await,
        }
    }

    /// `project`, avec la configuration locale `config` posée avant l'approbation.
    async fn project_with(f: &Forged, config: &[(&str, &str)]) -> (String, String) {
        project_at(f, "https://github.com/o/r", config).await
    }

    /// `project_with`, `origin` = `url`.
    async fn project_at(f: &Forged, url: &str, config: &[(&str, &str)]) -> (String, String) {
        let dir = f.root.join("app");
        std::fs::create_dir(&dir).unwrap();
        let repo = common::git_repo(&dir);
        common::git(&repo, &["config", "remote.origin.url", url]);
        for (k, v) in config {
            common::git(&repo, &["config", k, v]);
        }
        let id = f
            .conn
            .project_add(repo.to_str().unwrap(), false)
            .await
            .unwrap()
            .id;
        let deadline = Instant::now() + WAIT;
        let (checkout, ws) = loop {
            let s = snapshot(&f.conn).await;
            let c = s.projects.iter().find(|p| p.id == id).unwrap().checkouts[0]
                .id
                .clone();
            let main = s
                .workspaces
                .iter()
                .find(|w| w.checkout_id == c && w.kind == "main");
            if let Some(w) = main {
                break (c, w.id.clone());
            }
            assert!(Instant::now() < deadline, "espace principal jamais vu");
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        approve_location(f, &id, &checkout, &ws).await;
        f.conn.forge_status(&id).await.unwrap();
        (id, ws)
    }

    /// Emplacement `checkout` du projet `id` (espace principal `ws`) relevé puis approuvé.
    async fn approve_location(f: &Forged, id: &str, checkout: &str, ws: &str) {
        f.conn.git_status_get(ws).await.unwrap();
        let s = snapshot(&f.conn).await;
        let p = s.projects.iter().find(|p| p.id == id).unwrap();
        let trust = p.checkouts[0].git_trust.clone().expect("relevé fait");
        let req = v1::HookTrust {
            project_id: id.to_owned(),
            file: checkout.to_owned(),
            kind: "git-checkout".into(),
            hash: trust.hash,
            always: false,
        };
        f.conn.hook_trust(req).await.unwrap();
    }

    async fn select(conn: &Connection, ws: &str) {
        let watch = v1::GitWatch {
            selected: ws.into(),
            ..Default::default()
        };
        conn.request(Method::GitWatch(watch)).await.unwrap();
    }

    async fn review_of(conn: &Connection, ws: &str) -> Option<v1::ReviewSummary> {
        let s = snapshot(conn).await;
        s.workspaces.into_iter().find(|w| w.id == ws)?.review
    }

    /// Journal du démon (diagnostic d'un échec).
    fn log(home: &Home) -> String {
        std::fs::read_dir(&home.paths.logs_dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| std::fs::read_to_string(e.path()).unwrap_or_default())
            .collect()
    }

    async fn until_review(f: &Forged, ws: &str) -> v1::ReviewSummary {
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(r) = review_of(&f.conn, ws).await {
                return r;
            }
            assert!(
                Instant::now() < deadline,
                "Workspace.review jamais rempli : {:?} {}",
                calls(&f.state),
                log(&f.home)
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Branche `main` suivie de `origin/main`.
    fn tracked(f: &Forged) {
        let repo = f.root.join("app").join("repo");
        let fetch = "+refs/heads/*:refs/remotes/origin/*";
        common::git(&repo, &["config", "remote.origin.fetch", fetch]);
        common::git(&repo, &["config", "branch.main.remote", "origin"]);
        common::git(&repo, &["config", "branch.main.merge", "refs/heads/main"]);
        common::git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    }

    /// `ForgeRefresh` rend `Empty` aussitôt, pendant que la lecture qu'il demande attend (`gh` bloqué).
    #[tokio::test]
    async fn refresh_project_returns_at_once() {
        let mut rules = gh_rules(json!([]));
        rules[4]["wait_for"] = json!("suite");
        let f = forged(rules).await;
        let (p, _) = project(&f, None).await;
        let req = v1::ForgeRefresh {
            project_id: p,
            ..Default::default()
        };
        let at = Instant::now();
        let reply = f.conn.request(Method::ForgeRefresh(req)).await;
        assert!(matches!(reply, Ok(response::Result::Ok(_))), "{reply:?}");
        assert!(at.elapsed() < Duration::from_secs(2));
        f.until_call("pulls?state=open").await;
        std::fs::write(f.state.join("suite"), "").unwrap();
    }

    /// Une poussée réussie fait relire le dépôt 2,5 s plus tard (pas avant), sans sélection.
    #[tokio::test]
    async fn push_triggers_review_read() {
        let f = forged(gh_rules(json!([]))).await;
        common::git(
            &f.root,
            &["init", "-q", "--bare", "-b", "main", "distant.git"],
        );
        let bare = format!("file://{}", f.root.join("distant.git").display());
        let (_, ws) = project(&f, Some(&bare)).await;
        let mut events = f.conn.events();
        let req = v1::GitRemoteOp {
            workspace_id: ws,
            kind: v1::GitRemoteKind::Push.into(),
            ..Default::default()
        };
        let op = f.conn.git_remote_op(req).await.unwrap();
        let done = tokio::time::timeout(WAIT, async {
            loop {
                if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                    && d.op_id == op
                {
                    return d.outcome;
                }
            }
        })
        .await
        .expect("poussée jamais finie");
        assert!(
            matches!(done, Some(v1::operation_done::Outcome::Result(_))),
            "{done:?}"
        );
        let at = Instant::now();
        let read = f.until_call("pulls?state=open").await;
        assert!(read - at >= Duration::from_secs(2), "{:?} après", read - at);
    }

    // Tâche 10 : créer la PR ou la MR.

    /// PR créée par le faux `gh` (`POST …/pulls`) : n° 9 de `o/r`, tête `head_repo` au commit `sha`.
    fn created(head_repo: &str, sha: &str) -> Value {
        json!({ "number": 9, "title": "Ma PR", "state": "open", "draft": true,
                "html_url": "https://github.com/o/r/pull/9",
                "head": { "ref": "main", "sha": sha, "repo": { "full_name": head_repo } },
                "base": { "ref": "dev", "repo": { "full_name": "o/r" } } })
    }

    /// Dépôt nu `<root>/<name>`, servi par le faux `ssh` du démon, et la configuration qui y envoie tout en
    /// disant `ssh://git@<host>/<repo>` (`pushurl`, la seule URL d'envoi, celle que Nyris lie) ; `before`
    /// (shell) lancé à chaque connexion s'il n'est pas vide. Rend (dossier du dépôt nu, configuration).
    fn ssh_push(
        f: &Forged,
        name: &str,
        host_repo: &str,
        before: &str,
    ) -> (PathBuf, Vec<(String, String)>) {
        let bare = f.root.join(name);
        common::git(&f.root, &["init", "-q", "--bare", "-b", "main", name]);
        std::fs::write(f.root.join("ssh-target"), bare.display().to_string()).unwrap();
        if !before.is_empty() {
            std::fs::write(f.root.join("ssh-before"), before).unwrap();
        }
        let config = vec![(
            "remote.origin.pushurl".to_owned(),
            format!("ssh://git@{host_repo}"),
        )];
        (bare, config)
    }

    fn pairs(config: &[(String, String)]) -> Vec<(&str, &str)> {
        config
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect()
    }

    /// HEAD du dépôt du projet.
    fn head_sha(f: &Forged) -> String {
        common::git_out(&f.root.join("app").join("repo"), &["rev-parse", "HEAD"])
    }

    fn outcome_code(done: Option<v1::operation_done::Outcome>) -> String {
        match done {
            Some(v1::operation_done::Outcome::Error(e)) => e.code,
            other => panic!("échec attendu : {other:?}"),
        }
    }

    /// `gh_rules` et la création (`--method=POST` sur `repos/o/r/pulls`) répondue par `post`.
    fn create_rules(post: Value) -> Value {
        let mut rules = gh_rules(json!([]));
        let mut post = post;
        post["cli"] = json!("gh");
        post["args"] = json!(["repos/o/r/pulls", "--method=POST"]);
        rules.as_array_mut().unwrap().insert(0, post);
        rules
    }

    /// Brouillon de `ws` (`dry_run`).
    async fn draft_of(f: &Forged, ws: &str) -> v1::ReviewDraft {
        let req = v1::ReviewCreate {
            workspace_id: ws.into(),
            dry_run: true,
            ..Default::default()
        };
        match f.conn.review_create(req).await.unwrap() {
            nyris_runtime::client::ReviewCreated::Draft(d) => d,
            other => panic!("brouillon attendu : {other:?}"),
        }
    }

    /// La création confirmée sur `draft` : ce que la confirmation a montré revient en `expected_*`.
    fn create_req(ws: &str, draft: &v1::ReviewDraft) -> v1::ReviewCreate {
        v1::ReviewCreate {
            workspace_id: ws.into(),
            title: "Ma PR".into(),
            body: "Corps\nligne 2".into(),
            base: "dev".into(),
            draft: true,
            dry_run: false,
            expected_head: draft.head.clone(),
            expected_head_sha: draft.head_sha.clone(),
            expected_repo: draft.repo.clone(),
            expected_base: "dev".into(),
            expected_head_repo: draft.head_repo.clone(),
        }
    }

    /// Création lancée, attendue : son issue et les opérations vues entre-temps (identifiants).
    async fn create_until_done(
        f: &Forged,
        req: v1::ReviewCreate,
    ) -> (Option<v1::operation_done::Outcome>, Vec<String>) {
        let mut events = f.conn.events();
        let op = match f.conn.review_create(req).await.unwrap() {
            nyris_runtime::client::ReviewCreated::Started(op) => op,
            other => panic!("opération attendue : {other:?}"),
        };
        let mut seen = vec![op.clone()];
        let done = tokio::time::timeout(WAIT, async {
            loop {
                let kind = events.recv().await.unwrap().kind;
                let id = match &kind {
                    Some(v1::event::Kind::OperationProgress(p)) => p.op_id.clone(),
                    Some(v1::event::Kind::OperationDone(d)) => d.op_id.clone(),
                    _ => continue,
                };
                if !seen.contains(&id) {
                    seen.push(id.clone());
                }
                if let Some(v1::event::Kind::OperationDone(d)) = kind
                    && d.op_id == op
                {
                    return d.outcome;
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("création jamais finie : {}", log(&f.home)));
        (done, seen)
    }

    fn linked_review(s: &v1::ProjectSnapshot, ws: &str) -> String {
        s.workspaces
            .iter()
            .find(|w| w.id == ws)
            .unwrap()
            .linked_review
            .clone()
    }

    /// Branche sans amont : brouillon `needs_push` ; création : PR ouverte cherchée d'abord (lecture), branche
    /// publiée dans le dépôt nu (`file://`), puis `POST repos/o/r/pulls` une fois, JSON sur stdin (titre,
    /// tête, base, corps, brouillon), jamais sur l'argv ; l'espace est lié à la PR créée.
    #[tokio::test]
    async fn create_pushes_then_creates() {
        let f = forged(gh_rules(json!([]))).await;
        let (f0, config) = ssh_push(&f, "distant.git", "github.com/o/r", "");
        let (_, ws) = project_with(&f, &pairs(&config)).await;
        f.rules(create_rules(json!({ "status": 201, "stdout": created("o/r", &head_sha(&f)).to_string(),
            "git": ["--git-dir", f0.to_str().unwrap(), "rev-parse", "--verify", "-q", "refs/heads/main"] })));
        let draft = draft_of(&f, &ws).await;
        assert!(draft.needs_push, "{draft:?}");
        assert_eq!(draft.title, "main");
        let repo = f.root.join("app").join("repo");
        assert_eq!(
            (
                draft.head.as_str(),
                draft.repo.as_str(),
                draft.head_repo.as_str()
            ),
            ("main", "github.com/o/r", "github.com/o/r")
        );
        assert_eq!(
            draft.head_sha,
            common::git_out(&repo, &["rev-parse", "HEAD"])
        );
        assert_eq!(
            f.forge_calls("--method=POST"),
            0,
            "un brouillon n'écrit rien"
        );
        let (done, _) = create_until_done(&f, create_req(&ws, &draft)).await;
        assert!(
            matches!(done, Some(v1::operation_done::Outcome::Result(_))),
            "{done:?}"
        );
        // Le sha confirmé, sur la branche confirmée ; l'amont posé (publication).
        assert_eq!(
            common::git_out(&f0, &["rev-parse", "refs/heads/main"]),
            draft.head_sha
        );
        assert_eq!(
            (
                common::git_out(&repo, &["config", "branch.main.remote"]),
                common::git_out(&repo, &["config", "branch.main.merge"])
            ),
            ("origin".to_owned(), "refs/heads/main".to_owned())
        );
        let all = calls(&f.state);
        let lookup = all
            .iter()
            .position(|c| c["args"].to_string().contains("state=open&head=o%3Amain"));
        let posts: Vec<usize> = (0..all.len())
            .filter(|&i| all[i]["args"].to_string().contains("--method=POST"))
            .collect();
        assert_eq!(posts.len(), 1, "jamais réessayée : {all:?}");
        assert!(lookup.is_some_and(|l| l < posts[0]), "{all:?}");
        let post = &all[posts[0]];
        assert_eq!(post["git_status"], 0, "branche poussée avant la création");
        let body: Value = serde_json::from_str(post["stdin"].as_str().unwrap()).unwrap();
        assert_eq!(
            body,
            json!({ "title": "Ma PR", "head": "main", "base": "dev", "body": "Corps\nligne 2", "draft": true })
        );
        assert!(
            !post["args"].to_string().contains("Ma PR"),
            "rien sur l'argv"
        );
        assert_eq!(linked_review(&snapshot(&f.conn).await, &ws), "github:9");
    }

    /// Distant d'envoi qui ne diffère du dépôt du projet que par la casse (`O/R`) : le même dépôt, jamais lu
    /// comme un fork ; la PR se crée.
    #[tokio::test]
    async fn head_repo_case_is_the_target() {
        let f = forged(gh_rules(json!([]))).await;
        let (f0, config) = ssh_push(&f, "distant.git", "github.com/O/R", "");
        let (_, ws) = project_with(&f, &pairs(&config)).await;
        f.rules(create_rules(json!({ "status": 201, "stdout": created("o/r", &head_sha(&f)).to_string(),
            "git": ["--git-dir", f0.to_str().unwrap(), "rev-parse", "--verify", "-q", "refs/heads/main"] })));
        let draft = draft_of(&f, &ws).await;
        assert_eq!(draft.head_repo, "github.com/o/r");
        let (done, _) = create_until_done(&f, create_req(&ws, &draft)).await;
        assert!(
            matches!(done, Some(v1::operation_done::Outcome::Result(_))),
            "{done:?}"
        );
        assert_eq!(f.forge_calls("repos/O/R"), 0, "jamais lu comme un fork");
    }

    /// Brouillon d'une branche à 52 commits d'avance sur `main` : 50 sujets listés puis « … et 2 autres » ;
    /// titre = nom de branche ; un sujet à caractère caché passe tel quel (l'app l'échappe et le signale).
    #[tokio::test]
    async fn draft_bounded_and_warns_hidden() {
        let f = forged(gh_rules(json!([]))).await;
        let (_, ws) = project(&f, None).await;
        let repo = f.root.join("app").join("repo");
        common::git(&repo, &["checkout", "-q", "-b", "feat"]);
        for i in 0..52 {
            let subject = format!("c{i}\u{202e}");
            common::git(&repo, &["commit", "-q", "--allow-empty", "-m", &subject]);
        }
        let req = v1::ReviewCreate {
            workspace_id: ws,
            base: "main".into(),
            dry_run: true,
            ..Default::default()
        };
        let draft = match f.conn.review_create(req).await.unwrap() {
            nyris_runtime::client::ReviewCreated::Draft(d) => d,
            other => panic!("brouillon attendu : {other:?}"),
        };
        assert_eq!(
            (draft.title.as_str(), draft.base.as_str()),
            ("feat", "main")
        );
        let lines: Vec<&str> = draft.body.lines().collect();
        assert_eq!(lines.len(), 51, "{}", draft.body);
        assert_eq!(lines[0], "- c51\u{202e}");
        assert_eq!(lines[50], "… et 2 autres");
    }

    /// La confirmation lie la création : sans `expected_*`, refus ; nouveau commit, autre branche ou autre
    /// dépôt entre l'aperçu et la confirmation : `forge_moved`, rien poussé ni créé.
    #[tokio::test]
    async fn create_bound_to_confirmed_state() {
        let f = forged(gh_rules(json!([]))).await;
        let (f0, config) = ssh_push(&f, "distant.git", "github.com/o/r", "");
        let (_, ws) = project_with(&f, &pairs(&config)).await;
        f.rules(create_rules(
            json!({ "status": 201, "stdout": created("o/r", &head_sha(&f)).to_string() }),
        ));
        let repo = f.root.join("app").join("repo");
        let draft = draft_of(&f, &ws).await;
        let refused = |r: Result<nyris_runtime::client::ReviewCreated, _>| match r {
            Err(nyris_runtime::client::ClientError::Daemon(e)) => e.code,
            other => panic!("refus attendu : {other:?}"),
        };
        for clear in 0..5 {
            let mut req = create_req(&ws, &draft);
            match clear {
                0 => req.expected_head.clear(),
                1 => req.expected_head_sha.clear(),
                2 => req.expected_repo.clear(),
                3 => req.expected_head_repo.clear(),
                _ => req.expected_base.clear(),
            }
            let code = refused(f.conn.review_create(req).await);
            assert_eq!(code, "invalid_argument", "champ {clear}");
        }
        // Nouveau commit après l'aperçu.
        common::git(&repo, &["commit", "-q", "--allow-empty", "-m", "après"]);
        let code = refused(f.conn.review_create(create_req(&ws, &draft)).await);
        assert_eq!(code, "forge_moved");
        // Autre branche.
        let fresh = draft_of(&f, &ws).await;
        common::git(&repo, &["checkout", "-q", "-b", "autre"]);
        let code = refused(f.conn.review_create(create_req(&ws, &fresh)).await);
        assert_eq!(code, "forge_moved");
        common::git(&repo, &["checkout", "-q", "main"]);
        // Autre dépôt d'envoi (`remote set-url --push`).
        common::git(
            &repo,
            &[
                "remote",
                "set-url",
                "--push",
                "origin",
                "ssh://git@github.com/x/y",
            ],
        );
        let code = refused(f.conn.review_create(create_req(&ws, &fresh)).await);
        assert_eq!(code, "forge_moved");
        assert_eq!(f.forge_calls("--method=POST"), 0, "rien créé");
        let pushed = Command::new("git")
            .args([
                "--git-dir",
                f0.to_str().unwrap(),
                "rev-parse",
                "--verify",
                "-q",
                "refs/heads/main",
            ])
            .output()
            .unwrap();
        assert!(!pushed.status.success(), "rien poussé");
    }

    /// Branche déjà poussée (suivie, à jour) d'un dépôt approuvé à `core.fsmonitor` et `credential.helper`
    /// témoins (qui notent leur dossier) : aucun envoi, l'appel au faux part de `<données>/forge/cwd`, aucun
    /// témoin lancé hors de l'arbre du dépôt (le relevé de l'emplacement approuvé lance son fsmonitor, comme
    /// git le ferait ; la création, jamais).
    #[tokio::test]
    async fn create_review_neutral() {
        let f = forged(gh_rules(json!([]))).await;
        let witness = f.root.join("temoin");
        let script = f.root.join("temoin.sh");
        std::fs::write(
            &script,
            format!("#!/bin/sh\npwd >> {}\n", witness.display()),
        )
        .unwrap();
        Command::new("chmod")
            .args(["+x", script.to_str().unwrap()])
            .status()
            .unwrap();
        let helper = format!("!{}", script.display());
        let (_, ws) = project_with(
            &f,
            &[
                ("core.fsmonitor", script.to_str().unwrap()),
                ("credential.helper", &helper),
            ],
        )
        .await;
        tracked(&f);
        let sha = head_sha(&f);
        let mut rules =
            create_rules(json!({ "status": 201, "stdout": created("o/r", &sha).to_string() }));
        rules.as_array_mut().unwrap().insert(
            0,
            json!({ "cli": "gh", "args": ["repos/o/r/branches/main"],
            "status": 200, "stdout": json!({ "commit": { "sha": sha } }).to_string() }),
        );
        f.rules(rules);
        let (done, _) = create_until_done(&f, create_req(&ws, &draft_of(&f, &ws).await)).await;
        assert!(
            matches!(done, Some(v1::operation_done::Outcome::Result(_))),
            "{done:?}"
        );
        let all = calls(&f.state);
        let post = all
            .iter()
            .find(|c| c["args"].to_string().contains("--method=POST"))
            .expect("création appelée");
        assert!(
            post["cwd"].as_str().unwrap().ends_with("forge/cwd"),
            "{}",
            post["cwd"]
        );
        let repo = std::fs::canonicalize(f.root.join("app").join("repo")).unwrap();
        let ran = std::fs::read_to_string(&witness).unwrap_or_default();
        for dir in ran.lines() {
            let dir = std::fs::canonicalize(dir).unwrap();
            assert!(
                dir.starts_with(&repo),
                "témoin lancé depuis {}",
                dir.display()
            );
        }
    }

    /// Branche sans amont, création refusée par le faux : une seule opération (`git-forge-create`, sa
    /// poussée dedans), aucun `conflict` ; échec après l'envoi : `forge_pushed_not_created`, et l'opération
    /// n'est pas gardée.
    #[tokio::test]
    async fn create_does_not_conflict_with_its_own_push() {
        let rules = create_rules(json!({ "exit": 1, "stderr": "HTTP 422: Validation Failed" }));
        let f = forged(rules).await;
        let (f0, config) = ssh_push(&f, "distant.git", "github.com/o/r", "");
        let (_, ws) = project_with(&f, &pairs(&config)).await;
        let (done, seen) = create_until_done(&f, create_req(&ws, &draft_of(&f, &ws).await)).await;
        match done {
            Some(v1::operation_done::Outcome::Error(e)) => {
                assert_eq!(e.code, "forge_pushed_not_created", "{e:?}")
            }
            other => panic!("échec attendu : {other:?}"),
        }
        assert_eq!(seen.len(), 1, "une seule opération : {seen:?}");
        assert!(common::git_out(&f0, &["rev-parse", "refs/heads/main"]).len() == 40);
        let ops = snapshot(&f.conn).await.operations;
        assert!(ops.iter().all(|o| o.kind != "git-forge-create"), "{ops:?}");
        assert_eq!(linked_review(&snapshot(&f.conn).await, &ws), "");
    }

    /// Fork : l'hébergeur du projet est `upstream` (réglage `forge.remote`), la branche part vers `origin`
    /// (`me/r`, sa seule URL d'envoi) : `me/r` vérifié fork de `o/r` avant l'envoi, tête `me:main`, PR créée
    /// dans `o/r`, dépôt de tête de la réponse vérifié.
    #[tokio::test]
    async fn create_from_fork_sends_owner_head() {
        let f = forged(gh_rules(json!([]))).await;
        let (_, mut config) = ssh_push(&f, "distant.git", "github.com/me/r", "");
        config.push((
            "remote.upstream.url".into(),
            "https://github.com/o/r".into(),
        ));
        let (p, ws) = project_at(&f, "https://github.com/me/r", &pairs(&config)).await;
        let mut rules = create_rules(
            json!({ "status": 201, "stdout": created("me/r", &head_sha(&f)).to_string() }),
        );
        rules.as_array_mut().unwrap().insert(0, json!({ "cli": "gh", "args": ["repos/me/r"],
            "status": 200, "stdout": json!({ "fork": true, "parent": { "full_name": "o/r" } }).to_string() }));
        f.rules(rules);
        let set = v1::ProjectSettingsSet {
            project_id: p.clone(),
            forge_remote: Some("upstream".into()),
            ..Default::default()
        };
        f.conn
            .request(Method::ProjectSettingsSet(set))
            .await
            .unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            f.conn.forge_status(&p).await.unwrap();
            let s = snapshot(&f.conn).await;
            let forge = s.projects.iter().find(|x| x.id == p).unwrap().forge.clone();
            if forge.is_some_and(|g| g.repo == "o/r") {
                break;
            }
            assert!(Instant::now() < deadline, "forge.remote jamais suivi");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let draft = draft_of(&f, &ws).await;
        assert_eq!(
            (draft.head.as_str(), draft.head_repo.as_str()),
            ("me:main", "github.com/me/r")
        );
        let (done, _) = create_until_done(&f, create_req(&ws, &draft)).await;
        assert!(
            matches!(done, Some(v1::operation_done::Outcome::Result(_))),
            "{done:?}"
        );
        let all = calls(&f.state);
        assert!(
            all.iter()
                .any(|c| c["args"].to_string().contains("head=me%3Amain")),
            "{all:?}"
        );
        let fork_read = all
            .iter()
            .position(|c| c["args"].to_string().contains("\"repos/me/r\""));
        let post_at = all
            .iter()
            .position(|c| c["args"].to_string().contains("--method=POST"));
        assert!(fork_read.is_some() && fork_read < post_at, "{all:?}");
        let post = all
            .iter()
            .find(|c| c["args"].to_string().contains("--method=POST"))
            .unwrap();
        let body: Value = serde_json::from_str(post["stdin"].as_str().unwrap()).unwrap();
        assert_eq!(body["head"], "me:main");
    }

    /// Branche suivie à jour, rien à pousser : la branche chez l'hébergeur est lue juste avant la création ;
    /// un autre commit (suivi périmé, branche forcée ailleurs) : `forge_moved`, rien créé.
    #[tokio::test]
    async fn create_no_push_checks_remote_head() {
        let f = forged(gh_rules(json!([]))).await;
        let (_, ws) = project(&f, None).await;
        tracked(&f);
        let draft = draft_of(&f, &ws).await;
        assert!(!draft.needs_push, "{draft:?}");
        let mut rules = create_rules(
            json!({ "status": 201, "stdout": created("o/r", &head_sha(&f)).to_string() }),
        );
        rules.as_array_mut().unwrap().insert(
            0,
            json!({ "cli": "gh", "args": ["repos/o/r/branches/main"],
            "status": 200, "stdout": json!({ "commit": { "sha": "b".repeat(40) } }).to_string() }),
        );
        f.rules(rules);
        let (done, _) = create_until_done(&f, create_req(&ws, &draft)).await;
        assert_eq!(outcome_code(done), "forge_moved");
        assert_eq!(f.forge_calls("--method=POST"), 0, "rien créé");
    }

    /// HEAD en retard sur sa branche suivie : jamais « rien à pousser » (le suivi n'est pas le commit
    /// confirmé).
    #[tokio::test]
    async fn create_behind_tracking_needs_push() {
        let f = forged(gh_rules(json!([]))).await;
        let (_, ws) = project(&f, None).await;
        tracked(&f);
        let repo = f.root.join("app").join("repo");
        common::git(&repo, &["commit", "-q", "--allow-empty", "-m", "distant"]);
        common::git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        common::git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
        assert!(draft_of(&f, &ws).await.needs_push);
    }

    /// La réponse de création ne porte pas le commit confirmé : jamais un succès (`forge_uncertain`, lien de
    /// la PR dans le message), l'espace n'est pas lié.
    #[tokio::test]
    async fn create_response_head_checked() {
        let f = forged(gh_rules(json!([]))).await;
        let (_, config) = ssh_push(&f, "distant.git", "github.com/o/r", "");
        let (_, ws) = project_with(&f, &pairs(&config)).await;
        f.rules(create_rules(
            json!({ "status": 201, "stdout": created("o/r", &"a".repeat(40)).to_string() }),
        ));
        let (done, _) = create_until_done(&f, create_req(&ws, &draft_of(&f, &ws).await)).await;
        match done {
            Some(v1::operation_done::Outcome::Error(e)) => {
                assert_eq!(e.code, "forge_uncertain");
                assert!(e.message.contains("https://github.com/o/r/pull/9"), "{e:?}");
            }
            other => panic!("échec attendu : {other:?}"),
        }
        assert_eq!(linked_review(&snapshot(&f.conn).await, &ws), "");
    }

    /// Réponse de création au bon commit mais d'un autre dépôt de tête ou de base : `forge_uncertain`, jamais
    /// un succès (chaque clause de la vérification compte).
    #[tokio::test]
    async fn create_response_repos_checked() {
        for (field, value) in [("head", "autre/r"), ("base", "autre/r")] {
            let f = forged(gh_rules(json!([]))).await;
            let (_, config) = ssh_push(&f, "distant.git", "github.com/o/r", "");
            let (_, ws) = project_with(&f, &pairs(&config)).await;
            let mut answer = created("o/r", &head_sha(&f));
            answer[field]["repo"]["full_name"] = json!(value);
            f.rules(create_rules(
                json!({ "status": 201, "stdout": answer.to_string() }),
            ));
            let draft = draft_of(&f, &ws).await;
            let (done, _) = create_until_done(&f, create_req(&ws, &draft)).await;
            assert_eq!(outcome_code(done), "forge_uncertain", "{field}");
            assert_eq!(linked_review(&snapshot(&f.conn).await, &ws), "", "{field}");
        }
    }

    /// Destination d'envoi : plusieurs URL d'envoi, ou un dépôt du même propriétaire sous un autre nom
    /// (`o:main` désignerait `o/r`) : `forge_head_elsewhere` dès le brouillon. Un dépôt qui n'est pas un
    /// fork de la cible : refusé avant tout envoi.
    #[tokio::test]
    async fn push_destination_bound() {
        let f = forged(gh_rules(json!([]))).await;
        let (bare, config) = ssh_push(&f, "distant.git", "github.com/o/r", "");
        let (_, ws) = project_with(&f, &pairs(&config)).await;
        let repo = f.root.join("app").join("repo");
        let dry = |ws: String| v1::ReviewCreate {
            workspace_id: ws,
            dry_run: true,
            ..Default::default()
        };
        let code = |r: Result<nyris_runtime::client::ReviewCreated, _>| match r {
            Err(nyris_runtime::client::ClientError::Daemon(e)) => e.code,
            other => panic!("refus attendu : {other:?}"),
        };
        common::git(
            &repo,
            &[
                "config",
                "--add",
                "remote.origin.pushurl",
                "ssh://git@github.com/me/r",
            ],
        );
        assert_eq!(
            code(f.conn.review_create(dry(ws.clone())).await),
            "forge_head_elsewhere"
        );
        common::git(&repo, &["config", "--unset-all", "remote.origin.pushurl"]);
        common::git(
            &repo,
            &[
                "config",
                "remote.origin.pushurl",
                "ssh://git@github.com/o/autre",
            ],
        );
        assert_eq!(
            code(f.conn.review_create(dry(ws.clone())).await),
            "forge_head_elsewhere"
        );
        // Un dépôt d'un autre propriétaire qui n'est pas un fork de `o/r`.
        common::git(
            &repo,
            &[
                "config",
                "remote.origin.pushurl",
                "ssh://git@github.com/x/r",
            ],
        );
        let mut rules = create_rules(
            json!({ "status": 201, "stdout": created("x/r", &head_sha(&f)).to_string() }),
        );
        rules.as_array_mut().unwrap().insert(
            0,
            json!({ "cli": "gh", "args": ["repos/x/r"],
            "status": 200, "stdout": json!({ "fork": false }).to_string() }),
        );
        f.rules(rules);
        let (done, _) = create_until_done(&f, create_req(&ws, &draft_of(&f, &ws).await)).await;
        assert_eq!(outcome_code(done), "forge_head_elsewhere");
        assert_eq!(f.forge_calls("--method=POST"), 0, "rien créé");
        let pushed = Command::new("git")
            .args([
                "--git-dir",
                bare.to_str().unwrap(),
                "rev-parse",
                "--verify",
                "-q",
                "refs/heads/main",
            ])
            .output()
            .unwrap();
        assert!(!pushed.status.success(), "rien poussé");
    }

    /// URL d'envoi changée après la confirmation, pendant la recherche d'une PR ouverte : relue sous le
    /// verrou juste avant l'envoi, `forge_moved`, rien poussé ni créé.
    #[tokio::test]
    async fn push_url_rechecked_under_lock() {
        let f = forged(gh_rules(json!([]))).await;
        let (bare, config) = ssh_push(&f, "distant.git", "github.com/o/r", "");
        let (_, ws) = project_with(&f, &pairs(&config)).await;
        let mut rules = create_rules(
            json!({ "status": 201, "stdout": created("o/r", &head_sha(&f)).to_string() }),
        );
        rules.as_array_mut().unwrap().insert(
            0,
            json!({ "cli": "gh", "args": ["state=open&head="],
            "wait_for": "suite", "status": 200, "stdout": "[]" }),
        );
        f.rules(rules);
        let draft = draft_of(&f, &ws).await;
        let waiting = tokio::spawn({
            let req = create_req(&ws, &draft);
            let conn = connect(&f.home.paths, v1::ClientKind::Desktop)
                .await
                .unwrap();
            async move { conn.review_create(req).await }
        });
        f.until_call("state=open&head=").await;
        // Configuration globale du démon (`GIT_CONFIG_GLOBAL`) : l'approbation de l'emplacement ne la couvre pas.
        let global = f.root.join("gitconfig");
        let mut text = std::fs::read_to_string(&global).unwrap();
        text.push_str("[url \"ssh://git@github.com/x/\"]\n\tinsteadOf = ssh://git@github.com/o/\n");
        std::fs::write(&global, text).unwrap();
        std::fs::write(f.state.join("suite"), "").unwrap();
        let _ = waiting.await.unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            let ops = snapshot(&f.conn).await.operations;
            if ops.iter().all(|o| o.kind != "git-forge-create") {
                break;
            }
            assert!(Instant::now() < deadline, "création jamais finie");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(f.forge_calls("--method=POST"), 0, "rien créé");
        let pushed = Command::new("git")
            .args([
                "--git-dir",
                bare.to_str().unwrap(),
                "rev-parse",
                "--verify",
                "-q",
                "refs/heads/main",
            ])
            .output()
            .unwrap();
        assert!(!pushed.status.success(), "rien poussé");
    }

    /// Envoi fait, amont impossible à écrire (`.git/config.lock` posé pendant l'envoi) : la création suit
    /// quand même (l'envoi a eu lieu), jamais une erreur brute de git.
    #[tokio::test]
    async fn upstream_write_failure_after_push_still_creates() {
        let f = forged(gh_rules(json!([]))).await;
        let lock = f
            .root
            .join("app")
            .join("repo")
            .join(".git")
            .join("config.lock");
        let (_, config) = ssh_push(
            &f,
            "distant.git",
            "github.com/o/r",
            &format!("touch '{}'", lock.display()),
        );
        let (_, ws) = project_with(&f, &pairs(&config)).await;
        f.rules(create_rules(
            json!({ "status": 201, "stdout": created("o/r", &head_sha(&f)).to_string() }),
        ));
        let (done, _) = create_until_done(&f, create_req(&ws, &draft_of(&f, &ws).await)).await;
        let _ = std::fs::remove_file(&lock);
        assert!(
            matches!(done, Some(v1::operation_done::Outcome::Result(_))),
            "{done:?}"
        );
        assert_eq!(linked_review(&snapshot(&f.conn).await, &ws), "github:9");
    }

    /// `WorkspaceCreate` mené à sa fin : son issue.
    async fn ws_until_done(f: &Forged, req: v1::WorkspaceCreate) -> v1::operation_done::Outcome {
        let mut events = f.conn.events();
        let op = f.conn.workspace_create(req).await.unwrap();
        tokio::time::timeout(WAIT, async {
            loop {
                if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                    && d.op_id == op
                {
                    return d.outcome.expect("issue");
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("création d'espace jamais finie : {}", log(&f.home)))
    }

    fn ws_result(done: v1::operation_done::Outcome) -> v1::OperationResult {
        match done {
            v1::operation_done::Outcome::Result(r) => r,
            other => panic!("espace attendu : {other:?}"),
        }
    }

    fn workspace(s: &v1::ProjectSnapshot, ws: &str) -> v1::Workspace {
        s.workspaces.iter().find(|w| w.id == ws).unwrap().clone()
    }

    /// Projet dont `origin` est `ssh://git@github.com/o/r`, servi par le faux `ssh` depuis un dépôt nu qui
    /// porte `main`, la branche `feat` (un commit de plus, absent du dépôt local) et `refs/pull/7/head` (le
    /// même commit) : (projet, commit de la PR).
    /// `yaml` : (`orca.yaml` de `main`, celui de la PR), suivis.
    async fn review_project(f: &Forged, yaml: Option<(&str, &str)>) -> (String, String) {
        review_project_with(f, yaml, "+refs/heads/*:refs/remotes/origin/*", &[], &[]).await
    }

    /// `review_project`, la règle `fetch` d'`origin` donnée, d'autres réglages (approuvés avec le dépôt)
    /// et des fichiers exécutables de plus dans le commit de la PR.
    async fn review_project_with(
        f: &Forged,
        yaml: Option<(&str, &str)>,
        fetch: &str,
        config: &[(&str, &str)],
        pr_files: &[(&str, &str)],
    ) -> (String, String) {
        use std::os::unix::fs::PermissionsExt as _;
        let (bare, _) = ssh_push(f, "distant.git", "github.com/o/r", "");
        let mut all = vec![("remote.origin.fetch", fetch)];
        all.extend_from_slice(config);
        let (p, _) = project_at(f, "ssh://git@github.com/o/r", &all).await;
        let repo = f.root.join("app").join("repo");
        let commit = |file: Option<&str>, files: &[(&str, &str)]| {
            if let Some(text) = file {
                std::fs::write(repo.join("orca.yaml"), text).unwrap();
                common::git(&repo, &["add", "orca.yaml"]);
            }
            for (name, text) in files {
                let path = repo.join(name);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, text).unwrap();
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
                common::git(&repo, &["add", name]);
            }
            // Les crochets de la PR ne sont pas ceux du test.
            common::git(
                &repo,
                &["commit", "-q", "--no-verify", "--allow-empty", "-m", "c"],
            );
        };
        if let Some((main, _)) = yaml {
            commit(Some(main), &[]);
        }
        commit(yaml.map(|(_, pr)| pr), pr_files);
        let sha = head_sha(f);
        let to = bare.to_str().unwrap();
        let refs = [
            "HEAD~1:refs/heads/main",
            "HEAD:refs/heads/feat",
            "HEAD:refs/pull/7/head",
        ];
        common::git(
            &repo,
            &[&["push", "-q", "--no-verify", to][..], &refs[..]].concat(),
        );
        common::git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
        (p, sha)
    }

    /// PR 7 de `o/r`, tête `feat` à `sha` dans `head_repo`.
    fn pull7(head_repo: &str, sha: &str) -> Value {
        json!({ "cli": "gh", "args": ["repos/o/r/pulls/7"], "status": 200, "stdout": json!({
            "number": 7, "title": "Ajoute la page\u{202e}", "state": "open", "draft": false,
            "html_url": "https://github.com/o/r/pull/7", "body": "", "user": { "login": "octo" },
            "base": { "ref": "main", "sha": "c".repeat(40), "repo": { "full_name": "o/r" } },
            "head": { "ref": "feat", "sha": sha, "repo": { "full_name": head_repo } } }).to_string() })
    }

    fn with_first(first: Value) -> Value {
        let mut rules = gh_rules(json!([]));
        rules.as_array_mut().unwrap().insert(0, first);
        rules
    }

    fn from(p: &str, review: &str, issue: &str) -> v1::WorkspaceCreate {
        v1::WorkspaceCreate {
            project_id: p.into(),
            from_review: review.into(),
            from_issue: issue.into(),
            ..Default::default()
        }
    }

    fn in_ws(w: &v1::Workspace, args: &[&str]) -> Option<String> {
        let out = Command::new("git")
            .args(args)
            .current_dir(&w.path)
            .output()
            .unwrap();
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    /// PR du même dépôt : tête récupérée (`origin/feat`, commit vérifié), espace sur `feat` qui la suit
    /// (pousser met la PR à jour), nommé d'après le titre (caractère caché retiré), lié à `github:7`.
    #[tokio::test]
    async fn workspace_from_same_repo_review() {
        let f = forged(gh_rules(json!([]))).await;
        let (p, sha) = review_project(&f, None).await;
        f.rules(with_first(pull7("o/r", &sha)));
        let r = ws_result(ws_until_done(&f, from(&p, "github:7", "")).await);
        let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
        assert_eq!(w.linked_review, "github:7");
        assert_eq!(
            in_ws(&w, &["rev-parse", "HEAD"]).as_deref(),
            Some(sha.as_str())
        );
        assert_eq!(
            in_ws(&w, &["branch", "--show-current"]).as_deref(),
            Some("feat")
        );
        assert_eq!(
            in_ws(&w, &["rev-parse", "--abbrev-ref", "@{u}"]).as_deref(),
            Some("origin/feat")
        );
        assert_eq!(w.display_name, "Ajoute la page");
    }

    /// PR d'un fork : `refs/pull/7/head` récupérée sous `refs/nyris/`, jamais l'URL du fork en distant ;
    /// branche `pr-7` au commit vérifié, sans amont, et la note. Un `pr-7` déjà pris : `pr-7-2`.
    #[tokio::test]
    async fn workspace_from_fork_review() {
        let f = forged(gh_rules(json!([]))).await;
        let (p, sha) = review_project(&f, None).await;
        f.rules(with_first(pull7("pirate/r", &sha)));
        let r = ws_result(ws_until_done(&f, from(&p, "github:7", "")).await);
        let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
        assert_eq!(w.linked_review, "github:7");
        assert_eq!(
            in_ws(&w, &["rev-parse", "HEAD"]).as_deref(),
            Some(sha.as_str())
        );
        assert_eq!(
            in_ws(&w, &["branch", "--show-current"]).as_deref(),
            Some("pr-7")
        );
        assert_eq!(
            in_ws(&w, &["rev-parse", "--abbrev-ref", "@{u}"]),
            None,
            "aucun amont"
        );
        assert!(
            w.comment
                .contains("PR d'un fork : pousser demande les droits du fork"),
            "{w:?}"
        );
        assert_eq!(in_ws(&w, &["remote"]).as_deref(), Some("origin"));
        assert_eq!(
            in_ws(&w, &["rev-parse", "refs/nyris/pull/origin/7/head"]).as_deref(),
            Some(sha.as_str())
        );
        let again = ws_result(ws_until_done(&f, from(&p, "github:7", "")).await);
        let w2 = workspace(&snapshot(&f.conn).await, &again.workspace_id);
        assert_eq!(
            in_ws(&w2, &["branch", "--show-current"]).as_deref(),
            Some("pr-7-2")
        );
    }

    /// Tête de l'hébergeur ≠ commit récupéré : `forge_moved`, aucun espace.
    #[tokio::test]
    async fn review_workspace_head_verified() {
        let f = forged(gh_rules(json!([]))).await;
        let (p, _) = review_project(&f, None).await;
        f.rules(with_first(pull7("pirate/r", &"b".repeat(40))));
        match ws_until_done(&f, from(&p, "github:7", "")).await {
            v1::operation_done::Outcome::Error(e) => assert_eq!(e.code, "forge_moved"),
            other => panic!("échec attendu : {other:?}"),
        }
        let s = snapshot(&f.conn).await;
        assert_eq!(s.workspaces.iter().filter(|w| w.kind != "main").count(), 0);
    }

    /// Espace d'une PR : son `orca.yaml` (de la branche de la PR) ne part pas sur « toujours pour ce
    /// projet » ni sur une approbation d'un autre contenu ; `setup_trust_mismatch`, rien lancé.
    #[tokio::test]
    async fn review_workspace_setup_needs_exact_approval() {
        let f = forged(gh_rules(json!([]))).await;
        let marker = f.root.join("lance");
        let pr_yaml = format!("scripts:\n  setup: |\n    touch '{}'\n", marker.display());
        let main_yaml = "scripts:\n  setup: |\n    true\n";
        let (p, sha) = review_project(&f, Some((main_yaml, &pr_yaml))).await;
        f.rules(with_first(pull7("pirate/r", &sha)));
        let preview = f
            .conn
            .workspace_create_preview(v1::WorkspaceCreatePreview {
                project_id: p.clone(),
                name: "x".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        // « Toujours pour ce projet », retenu par une création ordinaire.
        let always = v1::WorkspaceCreate {
            project_id: p.clone(),
            name: "x".into(),
            setup: "run".into(),
            approved_setup_hash: preview.setup.unwrap().hash,
            always_trust: true,
            ..Default::default()
        };
        ws_result(ws_until_done(&f, always).await);
        let r = ws_result(ws_until_done(&f, from(&p, "github:7", "")).await);
        assert_eq!(r.setup_skipped, "setup_trust_mismatch", "{r:?}");
        // Lancé, il serait `running` avant la fin de l'opération.
        let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
        assert_eq!(w.setup_state, "", "setup de la PR lancé");
        // « Revoir » : « toujours » ne vaut pas pour un espace créé depuis une PR, ni dans l'aperçu ni au
        // lancement ; seule l'empreinte exacte de son contenu le lance.
        let shown = f
            .conn
            .workspace_create_preview(v1::WorkspaceCreatePreview {
                workspace_id: r.workspace_id.clone(),
                ..Default::default()
            })
            .await
            .unwrap()
            .setup
            .unwrap();
        assert!(!shown.trusted, "{shown:?}");
        match f.conn.setup_run(&r.workspace_id, "").await {
            Err(nyris_runtime::client::ClientError::Daemon(e)) => {
                assert_eq!(e.code, "setup_trust_mismatch")
            }
            other => panic!("refus attendu : {other:?}"),
        }
        assert_eq!(
            workspace(&snapshot(&f.conn).await, &r.workspace_id).setup_state,
            ""
        );
        f.conn
            .setup_run(&r.workspace_id, &shown.hash)
            .await
            .unwrap();
        let deadline = Instant::now() + WAIT;
        while !marker.exists() {
            assert!(Instant::now() < deadline, "setup approuvé jamais lancé");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Espace d'une PR : un setup local seul (écrit dans Nyris) attend lui aussi une approbation
    /// explicite, il tournerait sur le contenu de la PR : `setup_trust_mismatch`, rien lancé.
    #[tokio::test]
    async fn review_workspace_local_setup_waits() {
        let f = forged(gh_rules(json!([]))).await;
        let (p, sha) = review_project(&f, None).await;
        let marker = f.root.join("lance");
        let set = v1::ProjectSettingsSet {
            project_id: p.clone(),
            local_setup: Some(format!("touch '{}'", marker.display())),
            ..Default::default()
        };
        f.conn.project_settings_set(set).await.unwrap();
        f.rules(with_first(pull7("o/r", &sha)));
        let r = ws_result(ws_until_done(&f, from(&p, "github:7", "")).await);
        assert_eq!(r.setup_skipped, "setup_trust_mismatch", "{r:?}");
        let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
        assert_eq!(w.setup_state, "", "setup local lancé");
        assert!(!marker.exists());
    }

    /// La tête vérifiée est le commit de l'espace : aucune seconde récupération ne la remplace (le
    /// distant avance `feat` après la première, celle de la vérification).
    #[tokio::test]
    async fn review_workspace_starts_at_verified_head() {
        let f = forged(gh_rules(json!([]))).await;
        let (p, sha) = review_project(&f, None).await;
        let bare = f.root.join("distant.git");
        let repo = f.root.join("app").join("repo");
        common::git(&repo, &["commit", "-q", "--allow-empty", "-m", "autre"]);
        let to = bare.to_str().unwrap();
        common::git(&repo, &["push", "-q", to, "HEAD:refs/heads/autre"]);
        common::git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
        // Le distant avance `feat` dès que le dépôt local a récupéré la tête vérifiée : toute
        // récupération d'après la verrait.
        let hook = format!(
            "[ \"$(git --git-dir='{r}/.git' rev-parse -q --verify refs/remotes/origin/feat)\" = '{sha}' ] && git --git-dir='{b}' update-ref refs/heads/feat refs/heads/autre\n",
            r = repo.display(),
            b = bare.display()
        );
        std::fs::write(f.root.join("ssh-before"), hook).unwrap();
        f.rules(with_first(pull7("o/r", &sha)));
        match ws_until_done(&f, from(&p, "github:7", "")).await {
            v1::operation_done::Outcome::Result(r) => {
                let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
                assert_eq!(
                    in_ws(&w, &["rev-parse", "HEAD"]).as_deref(),
                    Some(sha.as_str())
                );
            }
            v1::operation_done::Outcome::Error(e) => assert_eq!(e.code, "forge_moved"),
        }
    }

    /// Clone à branche unique (`fetch` d'`origin` sur `main` seule) : l'espace part quand même de la
    /// tête vérifiée, sur `feat` qui suit `origin/feat`.
    #[tokio::test]
    async fn review_workspace_in_single_branch_clone() {
        let f = forged(gh_rules(json!([]))).await;
        let fetch = "+refs/heads/main:refs/remotes/origin/main";
        let (p, sha) = review_project_with(&f, None, fetch, &[], &[]).await;
        f.rules(with_first(pull7("o/r", &sha)));
        let r = ws_result(ws_until_done(&f, from(&p, "github:7", "")).await);
        let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
        assert_eq!(
            in_ws(&w, &["rev-parse", "HEAD"]).as_deref(),
            Some(sha.as_str())
        );
        assert_eq!(
            in_ws(&w, &["branch", "--show-current"]).as_deref(),
            Some("feat")
        );
        assert_eq!(
            in_ws(&w, &["rev-parse", "--abbrev-ref", "@{u}"]).as_deref(),
            Some("origin/feat")
        );
        // T11 tour 3 (N1) : la règle ajoutée est un motif ; la branche de la PR supprimée chez l'hébergeur
        // (fin normale d'une PR), `git fetch` du dépôt passe toujours.
        let repo = f.root.join("app").join("repo");
        let fetch_ok = || {
            Command::new("git")
                .args(["fetch", "-q", "origin"])
                .current_dir(&repo)
                .env("GIT_SSH", f.root.join("fake-ssh.sh"))
                .status()
                .unwrap()
                .success()
        };
        assert!(fetch_ok(), "fetch avant suppression");
        common::git(&f.root.join("distant.git"), &["branch", "-q", "-D", "feat"]);
        assert!(fetch_ok(), "fetch après suppression de la branche de la PR");
    }

    /// Une branche locale `feat` déjà là : reprise à la tête vérifiée (amont posé), avancée si elle est
    /// en retard ; divergente, refus `branch_diverged`, aucun espace, la branche intacte.
    #[tokio::test]
    async fn review_workspace_reuses_local_branch_only_on_the_head() {
        for case in ["same", "behind", "diverged"] {
            let f = forged(gh_rules(json!([]))).await;
            let (p, sha) = review_project(&f, None).await;
            let repo = f.root.join("app").join("repo");
            let start = match case {
                "same" => sha.clone(),
                "behind" => head_sha(&f),
                _ => {
                    common::git(&repo, &["commit", "-q", "--allow-empty", "-m", "à part"]);
                    let d = head_sha(&f);
                    common::git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
                    d
                }
            };
            common::git(&repo, &["branch", "feat", &start]);
            f.rules(with_first(pull7("o/r", &sha)));
            let done = ws_until_done(&f, from(&p, "github:7", "")).await;
            let feat = common::git_out(&repo, &["rev-parse", "refs/heads/feat"]);
            if case == "diverged" {
                match done {
                    v1::operation_done::Outcome::Error(e) => assert_eq!(e.code, "branch_diverged"),
                    other => panic!("refus attendu : {other:?}"),
                }
                assert_eq!(feat, start, "branche touchée");
                let s = snapshot(&f.conn).await;
                assert_eq!(s.workspaces.iter().filter(|w| w.kind != "main").count(), 0);
                continue;
            }
            let w = workspace(&snapshot(&f.conn).await, &ws_result(done).workspace_id);
            assert_eq!(feat, sha, "{case}");
            assert_eq!(
                in_ws(&w, &["rev-parse", "HEAD"]).as_deref(),
                Some(sha.as_str()),
                "{case}"
            );
            assert_eq!(
                in_ws(&w, &["rev-parse", "--abbrev-ref", "@{u}"]).as_deref(),
                Some("origin/feat"),
                "{case}"
            );
        }
    }

    /// `issueCommand` part aussi à la création depuis une PR : URL de la PR et son numéro, dans
    /// l'onglet `#7`, approuvée dans le dialogue.
    #[tokio::test]
    async fn issue_command_runs_for_a_review() {
        let f = forged(gh_rules(json!([]))).await;
        let (p, sha) = review_project(&f, None).await;
        let repo = f.root.join("app").join("repo");
        std::fs::create_dir(repo.join(".orca")).unwrap();
        std::fs::write(
            repo.join(".orca/issue-command"),
            "printf 'nyris-%s\\n' {{issue}} {{artifact_url}}\n",
        )
        .unwrap();
        f.rules(with_first(pull7("o/r", &sha)));
        let preview = f
            .conn
            .workspace_create_preview(v1::WorkspaceCreatePreview {
                project_id: p.clone(),
                ..Default::default()
            })
            .await
            .unwrap();
        let mut req = from(&p, "github:7", "");
        req.approved_issue_hash = preview.issue_command.expect("issueCommand").hash;
        let r = ws_result(ws_until_done(&f, req).await);
        let id = issue_terminal(&f.conn, &r.workspace_id).await;
        let deadline = Instant::now() + WAIT;
        loop {
            let text = screen(&f.conn, &id).await;
            if text.contains("nyris-https://github.com/o/r/pull/7") && text.contains("nyris-7") {
                break;
            }
            assert!(Instant::now() < deadline, "commande jamais écrite : {text}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// `issueCommand` approuvée avant (création depuis une issue) : un espace de PR ne la lance pas sans
    /// l'approbation de cette création-ci (`issue_command_not_run`), elle tournerait sur le contenu de la PR.
    #[tokio::test]
    async fn issue_command_in_review_needs_this_approval() {
        let f = forged(gh_rules(json!([]))).await;
        let (p, sha) = review_project(&f, None).await;
        let repo = f.root.join("app").join("repo");
        std::fs::create_dir(repo.join(".orca")).unwrap();
        std::fs::write(repo.join(".orca/issue-command"), "echo nyris-{{issue}}\n").unwrap();
        let mut rules = with_first(pull7("o/r", &sha));
        let list = rules.as_array_mut().unwrap();
        list.insert(0, issue_rule(5, "https://github.com/o/r/issues/5"));
        f.rules(rules);
        let preview = f
            .conn
            .workspace_create_preview(v1::WorkspaceCreatePreview {
                project_id: p.clone(),
                ..Default::default()
            })
            .await
            .unwrap();
        let mut req = from(&p, "", "github:5");
        req.approved_issue_hash = preview.issue_command.expect("issueCommand").hash;
        let r = ws_result(ws_until_done(&f, req).await);
        assert!(r.warnings.is_empty(), "{r:?}");
        // Retenue pour ce projet ; l'espace de la PR la redemande.
        let r = ws_result(ws_until_done(&f, from(&p, "github:7", "")).await);
        assert!(
            r.warnings.contains(&"issue_command_not_run".to_owned()),
            "{r:?}"
        );
    }

    /// Commit de Nyris dans l'espace `w` (un fichier de plus, indexé) : son issue.
    async fn nyris_commit(
        f: &Forged,
        w: &v1::Workspace,
        name: &str,
    ) -> v1::operation_done::Outcome {
        std::fs::write(Path::new(&w.path).join(name), name).unwrap();
        in_ws(w, &["add", name]).expect("indexé");
        let mut events = f.conn.events();
        let req = v1::GitCommit {
            workspace_id: w.id.clone(),
            message: name.into(),
            ..Default::default()
        };
        let op = f.conn.git_commit(req).await.unwrap();
        tokio::time::timeout(WAIT, async {
            loop {
                if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                    && d.op_id == op
                {
                    return d.outcome.expect("issue");
                }
            }
        })
        .await
        .expect("commit jamais fini")
    }

    /// Espace d'une PR (`fork` : d'un fork) dont les crochets (`husky` : `core.hooksPath=.husky` de la PR ;
    /// sinon `.git/hooks` du dépôt, approuvé) posent un témoin ; un commit puis une poussée de Nyris : les
    /// témoins (pre-commit, pre-push) posés.
    async fn hooks_ran(fork: bool, husky: bool) -> (bool, bool) {
        use std::os::unix::fs::PermissionsExt as _;
        let f = forged(gh_rules(json!([]))).await;
        let (on_commit, on_push) = (
            f.root.join("pre-commit-lance"),
            f.root.join("pre-push-lance"),
        );
        let hook = |m: &Path| format!("#!/bin/sh\ntouch '{}'\n", m.display());
        let (hc, hp) = (hook(&on_commit), hook(&on_push));
        let fetch = "+refs/heads/*:refs/remotes/origin/*";
        let tracked = [
            (".husky/pre-commit", hc.as_str()),
            (".husky/pre-push", hp.as_str()),
        ];
        let config: &[(&str, &str)] = if husky {
            &[("core.hooksPath", ".husky")]
        } else {
            &[]
        };
        let files: &[(&str, &str)] = if husky { &tracked } else { &[] };
        let (p, sha) = review_project_with(&f, None, fetch, config, files).await;
        if !husky {
            let dir = f.root.join("app").join("repo").join(".git").join("hooks");
            for (name, text) in [("pre-commit", &hc), ("pre-push", &hp)] {
                std::fs::write(dir.join(name), text).unwrap();
                std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(0o755))
                    .unwrap();
            }
            let s = snapshot(&f.conn).await;
            let main = (s.workspaces.iter())
                .find(|w| w.project_id == p && w.kind == "main")
                .unwrap();
            approve_location(&f, &p, &main.checkout_id, &main.id).await;
        }
        f.rules(with_first(pull7(
            if fork { "pirate/r" } else { "o/r" },
            &sha,
        )));
        let r = ws_result(ws_until_done(&f, from(&p, "github:7", "")).await);
        let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
        assert_eq!(w.review_hooks_off, fork);
        let done = nyris_commit(&f, &w, "un").await;
        assert!(
            matches!(done, v1::operation_done::Outcome::Result(_)),
            "{done:?}"
        );
        let mut events = f.conn.events();
        let kind = match fork {
            true => v1::GitRemoteKind::Publish,
            false => v1::GitRemoteKind::Push,
        };
        let req = v1::GitRemoteOp {
            workspace_id: w.id.clone(),
            kind: kind.into(),
            ..Default::default()
        };
        let op = f.conn.git_remote_op(req).await.unwrap();
        let done = op_done(&mut events, &op).await;
        assert!(
            matches!(done, v1::operation_done::Outcome::Result(_)),
            "{done:?}"
        );
        (on_commit.exists(), on_push.exists())
    }

    /// Espace créé depuis la PR d'un fork, dépôt approuvé : ni les crochets de la PR (husky) ni ceux du
    /// dépôt (`.git/hooks`) ne tournent sur un commit ni une poussée de Nyris, toujours.
    #[tokio::test]
    async fn fork_review_workspace_runs_no_hooks() {
        assert_eq!(hooks_ran(true, true).await, (false, false), "husky");
        assert_eq!(hooks_ran(true, false).await, (false, false), ".git/hooks");
    }

    /// Espace créé depuis une PR du même dépôt : les crochets du dépôt approuvé tournent comme ailleurs.
    #[tokio::test]
    async fn same_repo_review_runs_repo_hooks() {
        assert_eq!(hooks_ran(false, true).await, (true, true), "husky");
        assert_eq!(hooks_ran(false, false).await, (true, true), ".git/hooks");
    }

    /// Fin d'une opération `op` de `f` : son issue.
    async fn op_done(
        events: &mut tokio::sync::broadcast::Receiver<v1::Event>,
        op: &str,
    ) -> v1::operation_done::Outcome {
        tokio::time::timeout(WAIT, async {
            loop {
                if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                    && d.op_id == op
                {
                    return d.outcome.expect("issue");
                }
            }
        })
        .await
        .expect("jamais fini")
    }

    /// Espace d'un fork : une récupération (hors verrou d'écriture) ne lance aucun crochet
    /// (`reference-transaction` à la mise à jour des références distantes).
    #[tokio::test]
    async fn fork_review_fetch_runs_no_hooks() {
        let f = forged(gh_rules(json!([]))).await;
        let marker = f.root.join("transaction");
        let hook = format!("#!/bin/sh\ntouch '{}'\n", marker.display());
        let hooks = [(".hooks/reference-transaction", hook.as_str())];
        let fetch = "+refs/heads/*:refs/remotes/origin/*";
        let config = [("core.hooksPath", ".hooks")];
        let (p, sha) = review_project_with(&f, None, fetch, &config, &hooks).await;
        f.rules(with_first(pull7("pirate/r", &sha)));
        let r = ws_result(ws_until_done(&f, from(&p, "github:7", "")).await);
        let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
        let _ = std::fs::remove_file(&marker);
        // Une branche de plus au distant : la récupération écrit une référence.
        let bare = f.root.join("distant.git");
        common::git(&bare, &["branch", "nouvelle", &sha]);
        let mut events = f.conn.events();
        let req = v1::GitRemoteOp {
            workspace_id: w.id.clone(),
            kind: v1::GitRemoteKind::Fetch.into(),
            ..Default::default()
        };
        let op = f.conn.git_remote_op(req).await.unwrap();
        let done = op_done(&mut events, &op).await;
        assert!(
            matches!(done, v1::operation_done::Outcome::Result(_)),
            "{done:?}"
        );
        assert!(
            in_ws(
                &w,
                &[
                    "rev-parse",
                    "--verify",
                    "-q",
                    "refs/remotes/origin/nouvelle"
                ]
            )
            .is_some(),
            "récupérée"
        );
        assert!(
            !marker.exists(),
            "crochet du fork lancé par la récupération"
        );
    }

    /// Espace d'un fork : un geste qui change l'arbre (passer sur une branche) ne lance aucun crochet
    /// (`post-checkout`, lancé après l'arbre changé).
    #[tokio::test]
    async fn fork_review_tree_moves_run_no_hooks() {
        let f = forged(gh_rules(json!([]))).await;
        let marker = f.root.join("apres-extraction");
        let hook = format!("#!/bin/sh\ntouch '{}'\n", marker.display());
        let hooks = [(".hooks/post-checkout", hook.as_str())];
        let fetch = "+refs/heads/*:refs/remotes/origin/*";
        let config = [("core.hooksPath", ".hooks")];
        let (p, sha) = review_project_with(&f, None, fetch, &config, &hooks).await;
        f.rules(with_first(pull7("pirate/r", &sha)));
        let r = ws_result(ws_until_done(&f, from(&p, "github:7", "")).await);
        let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
        let _ = std::fs::remove_file(&marker);
        let mut events = f.conn.events();
        let req = v1::GitRefOp {
            workspace_id: w.id.clone(),
            kind: v1::GitRefKind::BranchCreate.into(),
            name: "autre".into(),
            checkout: true,
            ..Default::default()
        };
        let op = f.conn.git_ref_op(req).await.unwrap();
        let done = tokio::time::timeout(WAIT, async {
            loop {
                if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                    && d.op_id == op
                {
                    return d.outcome.expect("issue");
                }
            }
        })
        .await
        .expect("jamais fini");
        assert!(
            matches!(done, v1::operation_done::Outcome::Result(_)),
            "{done:?}"
        );
        assert_eq!(
            in_ws(&w, &["symbolic-ref", "HEAD"]).unwrap(),
            "refs/heads/autre"
        );
        assert!(!marker.exists(), "post-checkout du fork lancé");
    }

    fn issue_rule(n: u32, url: &str) -> Value {
        json!({ "cli": "gh", "args": [format!("repos/o/r/issues/{n}")], "status": 200, "stdout": json!({
            "number": n, "title": "Corrige la page", "state": "open", "html_url": url,
            "user": { "login": "octo" } }).to_string() })
    }

    /// Issue : nom tiré du titre, branche par les règles de J3c, lien `github:5`.
    #[tokio::test]
    async fn workspace_from_issue() {
        let f = forged(gh_rules(json!([]))).await;
        let (p, _) = project(&f, None).await;
        f.rules(with_first(issue_rule(5, "https://github.com/o/r/issues/5")));
        let r = ws_result(ws_until_done(&f, from(&p, "", "github:5")).await);
        let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
        assert_eq!(w.linked_issue, "github:5");
        assert_eq!(w.linked_review, "");
        assert!(w.path.ends_with("Corrige-la-page"), "{w:?}");
        assert!(
            in_ws(&w, &["branch", "--show-current"])
                .unwrap()
                .ends_with("Corrige-la-page"),
            "{w:?}"
        );
    }

    /// Historique et écran du terminal `id`.
    async fn screen(conn: &Connection, id: &str) -> String {
        use nyris_runtime::client::TerminalUpdate;
        let mut stream = conn.terminal_attach(id, 0, 0).await.unwrap();
        let Some(TerminalUpdate::Snapshot(s)) =
            tokio::time::timeout(WAIT, stream.next()).await.unwrap()
        else {
            panic!("instantané attendu");
        };
        let grid = s.primary.unwrap_or_default();
        let rows = grid.scrollback.iter().rev().chain(&grid.rows);
        let text = |r: &v1::Row| r.runs.iter().map(|r| r.text.as_str()).collect::<String>();
        rows.map(text).collect::<Vec<_>>().join("\n")
    }

    /// Onglet `#n` de l'espace `ws`.
    async fn issue_terminal(conn: &Connection, ws: &str) -> String {
        let list = conn.terminal_list().await.unwrap();
        list.into_iter()
            .find(|t| t.workspace_id == ws && t.tab_title.starts_with('#'))
            .expect("onglet de l'issue")
            .terminal_id
    }

    /// `issueCommand` (`.orca/issue-command`, qui passe avant `orca.yaml`) : non approuvée, l'onglet `#5`
    /// s'ouvre sans commande ; approuvée dans le dialogue (empreinte de l'aperçu), la commande part à
    /// l'invite, numéro et URL cités ; une URL avec `'` est refusée (validateur), jamais citée.
    #[tokio::test]
    async fn issue_command_quoted_at_prompt() {
        let f = forged(gh_rules(json!([]))).await;
        let (p, _) = project(&f, None).await;
        let repo = f.root.join("app").join("repo");
        std::fs::create_dir(repo.join(".orca")).unwrap();
        std::fs::write(repo.join("orca.yaml"), "issueCommand: echo perdu\n").unwrap();
        std::fs::write(
            repo.join(".orca/issue-command"),
            "printf 'nyris-%s\\n' {{issue}} {{artifact_url}}\n",
        )
        .unwrap();
        let mut rules = gh_rules(json!([]));
        let list = rules.as_array_mut().unwrap();
        list.insert(0, issue_rule(5, "https://github.com/o/r/issues/5"));
        list.insert(0, issue_rule(6, "https://github.com/o/r/issues/6'x"));
        f.rules(rules);
        let preview = f
            .conn
            .workspace_create_preview(v1::WorkspaceCreatePreview {
                project_id: p.clone(),
                ..Default::default()
            })
            .await
            .unwrap();
        let info = preview.issue_command.expect("issueCommand montrée");
        assert_eq!(
            (info.file.as_str(), info.script.as_str(), info.trusted),
            (
                ".orca/issue-command",
                "printf 'nyris-%s\\n' {{issue}} {{artifact_url}}",
                false
            )
        );
        // Non approuvée : onglet sans commande.
        let r = ws_result(ws_until_done(&f, from(&p, "", "github:5")).await);
        assert!(
            r.warnings.contains(&"issue_command_not_run".to_owned()),
            "{r:?}"
        );
        // Approuvée dans le dialogue : écrite à l'invite.
        let mut req = from(&p, "", "github:5");
        req.approved_issue_hash = info.hash.clone();
        let r = ws_result(ws_until_done(&f, req).await);
        assert!(r.warnings.is_empty(), "{r:?}");
        let id = issue_terminal(&f.conn, &r.workspace_id).await;
        let deadline = Instant::now() + WAIT;
        let text = loop {
            let text = screen(&f.conn, &id).await;
            if text.contains("nyris-https://github.com/o/r/issues/5") {
                break text;
            }
            assert!(Instant::now() < deadline, "commande jamais écrite : {text}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        assert!(text.contains("nyris-5"), "{text}");
        // URL avec `'` : refusée, l'onglet s'ouvre sans commande.
        let r = ws_result(ws_until_done(&f, from(&p, "", "github:6")).await);
        assert!(
            r.warnings.contains(&"issue_command_refused".to_owned()),
            "{r:?}"
        );
    }

    /// J6b : un agent demandé avec l'issue remplace `issueCommand` (même approuvée) ; invite vide → l'URL de
    /// l'issue, validée. Faux `claude` en surcharge absolue (`agents.claude.command`) : aucun vrai agent.
    #[tokio::test]
    async fn issue_agent_replaces_issue_command() {
        let f = forged(gh_rules(json!([]))).await;
        let (p, _) = project(&f, None).await;
        let repo = f.root.join("app").join("repo");
        let ran = f.root.join("issue-ran");
        std::fs::write(
            repo.join("orca.yaml"),
            format!("issueCommand: touch {}\n", ran.display()),
        )
        .unwrap();
        let launched = f.root.join("launched");
        let claude = f.root.join("faux-claude");
        std::fs::write(
            &claude,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n",
                launched.display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
        let settings = json!({ "agents": { "claude": { "command": [claude] } } });
        std::fs::write(f.home.paths.settings_path(), settings.to_string()).unwrap();
        f.rules(with_first(issue_rule(5, "https://github.com/o/r/issues/5")));
        let preview = f
            .conn
            .workspace_create_preview(v1::WorkspaceCreatePreview {
                project_id: p.clone(),
                ..Default::default()
            })
            .await
            .unwrap();
        let mut req = from(&p, "", "github:5");
        req.approved_issue_hash = preview.issue_command.expect("issueCommand").hash;
        req.agent = Some(v1::AgentLaunch {
            agent: "claude".into(),
            ..Default::default()
        });
        let r = ws_result(ws_until_done(&f, req).await);
        assert!(r.warnings.is_empty(), "{r:?}");
        let deadline = Instant::now() + WAIT;
        let args = loop {
            if let Ok(text) = std::fs::read_to_string(&launched) {
                break text;
            }
            assert!(Instant::now() < deadline, "agent jamais lancé");
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let words: Vec<&str> = args.split_whitespace().collect();
        assert_eq!(
            (words.len(), words[0], &words[2..]),
            (
                4,
                "--session-id",
                &["--", "https://github.com/o/r/issues/5"][..]
            )
        );
        // Un seul onglet `#5` : celui de l'agent ; la commande du dépôt n'a jamais tourné.
        let list = f.conn.terminal_list().await.unwrap();
        let tabs: Vec<_> = list
            .iter()
            .filter(|t| t.workspace_id == r.workspace_id && t.tab_title == "#5")
            .collect();
        assert_eq!(tabs.len(), 1, "{list:?}");
        assert!(!ran.exists());
    }

    /// `Shutdown` pendant la lecture de la PR (faux `gh` qui attend) : le démon sort dans le budget.
    #[tokio::test]
    async fn shutdown_during_review_workspace_returns_within_budget() {
        let mut f = forged(gh_rules(json!([]))).await;
        let (p, sha) = review_project(&f, None).await;
        let mut rule = pull7("o/r", &sha);
        rule["wait_for"] = json!("suite");
        f.rules(with_first(rule));
        let _op = f
            .conn
            .workspace_create(from(&p, "github:7", ""))
            .await
            .unwrap();
        f.until_call("repos/o/r/pulls/7").await;
        let started = Instant::now();
        f.stop().await;
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "{:?}",
            started.elapsed()
        );
        std::fs::write(f.state.join("suite"), "").unwrap();
    }

    /// `Shutdown` pendant la création (`gh` bloqué sur le `POST`, après la poussée) : le démon sort dans le
    /// budget ; le faux `gh` finit seul (jamais signalé).
    #[tokio::test]
    async fn shutdown_during_forge_create_returns_within_budget() {
        let mut f = forged(gh_rules(json!([]))).await;
        let (_, config) = ssh_push(&f, "distant.git", "github.com/o/r", "");
        let (_, ws) = project_with(&f, &pairs(&config)).await;
        f.rules(create_rules(json!({ "wait_for": "suite", "status": 201,
            "stdout": created("o/r", &head_sha(&f)).to_string() })));
        match f
            .conn
            .review_create(create_req(&ws, &draft_of(&f, &ws).await))
            .await
            .unwrap()
        {
            nyris_runtime::client::ReviewCreated::Started(_) => {}
            other => panic!("opération attendue : {other:?}"),
        }
        f.until_call("--method=POST").await;
        f.stop().await;
        let ended = || std::fs::read_to_string(f.state.join("ended.jsonl")).unwrap_or_default();
        let before = ended().lines().count();
        std::fs::write(f.state.join("suite"), "").unwrap();
        let deadline = Instant::now() + WAIT;
        while ended().lines().count() == before {
            assert!(Instant::now() < deadline, "faux gh tué : jamais fini");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// La PR de la branche passe par `review_cache` : après un redémarrage, elle est là (`stale`, datée)
    /// avant toute lecture.
    #[tokio::test]
    async fn review_survives_restart() {
        let mut f = forged(gh_rules(json!([pull(7, "main"), pull(8, "autre")]))).await;
        let (_, ws) = project(&f, None).await;
        tracked(&f);
        f.conn.git_status_get(&ws).await.unwrap();
        select(&f.conn, &ws).await;
        let r = until_review(&f, &ws).await;
        assert_eq!(
            (r.number, r.checks.as_str(), r.stale),
            (7, "success", false)
        );
        f.stop().await;
        // Plus rien ne répond : le cache seul.
        f.rules(json!([]));
        f.launch().await;
        f.conn.git_status_get(&ws).await.unwrap();
        let again = until_review(&f, &ws).await;
        assert_eq!((again.number, again.fetched_at), (7, r.fetched_at));
        assert!(again.stale);
    }

    /// `ForgeStatus { cached }` (étiquettes du graphe, hors d'un geste) : les PR ouvertes du cache, sans
    /// hôtes ; ni sonde (`auth status`) ni version lancées.
    #[tokio::test]
    async fn open_reviews_cached_without_probe() {
        let f = forged(gh_rules(json!([pull(7, "main"), pull(8, "autre")]))).await;
        let (p, ws) = project(&f, None).await;
        tracked(&f);
        f.conn.git_status_get(&ws).await.unwrap();
        select(&f.conn, &ws).await;
        until_review(&f, &ws).await;
        let probes = |f: &Forged| {
            let calls = |n| crate::detection::calls_with(&f.state, "gh", n).len();
            calls("auth") + calls("--version")
        };
        let before = probes(&f);
        let open = f.conn.open_reviews(&p).await.unwrap();
        assert!(open.iter().any(|r| r.number == 7), "{open:?}");
        assert!(open.iter().all(|r| r.state == "open"), "{open:?}");
        assert_eq!(probes(&f), before, "aucune sonde");
        let cached = v1::ForgeStatus {
            project_id: p.clone(),
            cached: true,
        };
        match f.conn.request(Method::ForgeStatus(cached)).await.unwrap() {
            response::Result::ForgeState(s) => assert!(s.hosts.is_empty(), "sans hôtes : {s:?}"),
            other => panic!("{other:?}"),
        }
        // La forme pleine (geste) rend aussi les hôtes.
        assert!(!f.conn.forge_status(&p).await.unwrap().hosts.is_empty());
    }

    /// `ReviewAction COMMENT` en vol (`gh` bloqué sur le `POST`), puis `Shutdown` : le démon sort dans le
    /// budget de 5 s, l'action rend `forge_uncertain` (l'écriture lancée a pu aboutir, jamais « rien
    /// d'écrit »), le faux `gh` finit seul (témoin de fin écrit).
    #[tokio::test]
    async fn shutdown_during_review_action_returns_within_budget() {
        let mut rules = gh_rules(json!([pull(7, "main")]));
        let r = rules.as_array_mut().unwrap();
        r.insert(
            0,
            json!({ "cli": "gh", "args": ["issues/7/comments", "--method=POST"],
                            "wait_for": "suite", "status": 201, "stdout": "{}" }),
        );
        r.insert(
            1,
            json!({ "cli": "gh", "args": ["repos/o/r/pulls/7"], "status": 200,
                            "stdout": pull(7, "main").to_string() }),
        );
        let mut f = forged(rules).await;
        let (p, ws) = project(&f, None).await;
        tracked(&f);
        f.conn.git_status_get(&ws).await.unwrap();
        select(&f.conn, &ws).await;
        until_review(&f, &ws).await;
        let other = connect(&f.home.paths, v1::ClientKind::Desktop)
            .await
            .unwrap();
        let req = v1::ReviewAction {
            project_id: p,
            number: 7,
            kind: v1::ReviewActionKind::Comment.into(),
            body: "Bonjour".into(),
            ..Default::default()
        };
        let pending = tokio::spawn(async move { other.review_action(req).await });
        f.until_call("--method=POST").await;
        f.stop().await;
        match pending.await.unwrap() {
            Err(nyris_runtime::client::ClientError::Daemon(e)) => {
                assert_eq!(e.code, "forge_uncertain")
            }
            other => panic!("état incertain attendu : {other:?}"),
        }
        let ended = || std::fs::read_to_string(f.state.join("ended.jsonl")).unwrap_or_default();
        let before = ended().lines().count();
        std::fs::write(f.state.join("suite"), "").unwrap();
        let deadline = Instant::now() + WAIT;
        while ended().lines().count() == before {
            assert!(Instant::now() < deadline, "faux gh tué : jamais fini");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// `ReviewGet` d'une PR : tête et base récupérées sous `refs/nyris/pull/origin/7/` depuis un dépôt nu
    /// (`file://`, par `url.<…>.insteadOf` approuvé), aucune branche de l'utilisateur touchée ; la réponse
    /// suivante les nomme.
    #[tokio::test]
    async fn review_refs_fetched_under_nyris_ns() {
        let f = forged(json!([])).await;
        let bare = f.root.join("distant.git");
        common::git(
            &f.root,
            &["init", "-q", "--bare", "-b", "main", "distant.git"],
        );
        let work = f.root.join("travail");
        std::fs::create_dir(&work).unwrap();
        let src = common::git_repo(&work);
        let url = format!("file://{}", bare.display());
        common::git(&src, &["push", "-q", &url, "HEAD:refs/heads/main"]);
        common::git(&src, &["commit", "-q", "--allow-empty", "-m", "pr"]);
        common::git(&src, &["push", "-q", &url, "HEAD:refs/pull/7/head"]);
        let head = common::git_out(&src, &["rev-parse", "HEAD"]);
        let base = common::git_out(&src, &["rev-parse", "HEAD~1"]);
        let mut pr = pull(7, "feat");
        pr["base"] = json!({ "ref": "main", "sha": base });
        pr["head"]["sha"] = json!(head);
        f.rules(json!([
            { "cli": "gh", "args": ["repos/o/r/pulls/7"], "status": 200, "stdout": pr.to_string() },
            { "cli": "gh", "args": ["reviewThreads"], "status": 200, "stdout": "{}" },
            { "cli": "gh", "args": ["issues/7/comments"], "status": 200, "stdout": "[]" },
            { "cli": "gh", "args": ["auth", "status"], "stdout": "{\"hosts\":{}}" },
            { "cli": "gh", "args": ["--version"], "stdout": "gh version 2.83.0 (2025-01-01)\n" },
            { "cli": "gh", "args": ["pulls?state"], "status": 200, "stdout": "[]" },
        ]));
        let insteadof = format!("url.{url}.insteadOf");
        let (p, _) = project_with(&f, &[(&insteadof, "https://github.com/o/r")]).await;
        let repo = f.root.join("app").join("repo");
        let mine = || {
            common::git_out(
                &repo,
                &["for-each-ref", "refs/heads", "refs/remotes", "refs/tags"],
            )
        };
        let before = mine();
        let req = v1::ReviewGet {
            project_id: p.clone(),
            number: 7,
            ..Default::default()
        };
        let first = f.conn.review_get(req.clone()).await.unwrap();
        assert_eq!(first.head_sha, head);
        let nyris = || {
            common::git_out(
                &repo,
                &[
                    "for-each-ref",
                    "--format=%(refname) %(objectname)",
                    "refs/nyris",
                ],
            )
        };
        let deadline = Instant::now() + WAIT;
        while !nyris().contains("/head") {
            assert!(
                Instant::now() < deadline,
                "références jamais récupérées : {}",
                log(&f.home)
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(
            nyris(),
            format!("refs/nyris/pull/origin/7/base {base}\nrefs/nyris/pull/origin/7/head {head}")
        );
        assert_eq!(mine(), before, "branches de l'utilisateur touchées");
        let again = f.conn.review_get(req.clone()).await.unwrap();
        assert_eq!(
            (again.head_ref.as_str(), again.base_ref.as_str()),
            (
                "refs/nyris/pull/origin/7/head",
                "refs/nyris/pull/origin/7/base"
            )
        );
        // Diff de l'app par shas immuables : la base de l'hébergeur, vérifiée sur la base récupérée.
        assert_eq!(again.base_ref_sha, base);
        assert!(
            !first.base_unverified && !again.base_unverified,
            "récupérée, puis vérifiée"
        );
        // Base de l'hébergeur absente de la branche de base récupérée (PR reciblée, base usurpée) : rien
        // de vérifié, aucune base rendue ; une récupération repart.
        let mut stale = pr.clone();
        stale["base"] = json!({ "ref": "main", "sha": "d".repeat(40) });
        f.rules(json!([
            { "cli": "gh", "args": ["repos/o/r/pulls/7"], "status": 200, "stdout": stale.to_string() },
            { "cli": "gh", "args": ["reviewThreads"], "status": 200, "stdout": "{}" },
            { "cli": "gh", "args": ["issues/7/comments"], "status": 200, "stdout": "[]" },
            { "cli": "gh", "args": ["auth", "status"], "stdout": "{\"hosts\":{}}" },
            { "cli": "gh", "args": ["pulls?state"], "status": 200, "stdout": "[]" },
        ]));
        let unverified = f.conn.review_get(req).await.unwrap();
        assert_eq!(
            (
                unverified.base_ref_sha.as_str(),
                unverified.base_ref.as_str()
            ),
            ("", "")
        );
        assert!(
            unverified.base_unverified,
            "l'app le dit au lieu d'attendre"
        );
    }

    /// MR GitLab `7` (branche `branch`, sous-groupes `g/sub/p` sur gitlab.com), tête `head`, base `main` à
    /// `base`.
    fn mr(branch: &str, head: &str, base: &str) -> Value {
        json!({ "iid": 7, "title": "MR 7", "state": "opened", "draft": false,
                "source_branch": branch, "target_branch": "main",
                "source_project_id": 1, "target_project_id": 1, "sha": head,
                "web_url": "https://gitlab.com/g/sub/p/-/merge_requests/7",
                "description": "Description", "author": { "id": 1, "username": "ana" },
                "diff_refs": { "base_sha": base, "start_sha": base, "head_sha": head },
                "user": { "can_merge": true } })
    }

    /// Règles de `glab` : écritures d'abord, puis la page (discussions, approbations, MR) et la cadence.
    fn glab_rules(mr: &Value) -> Value {
        let auth = json!([{ "host": "gitlab.com", "state": "success", "user": "moi" }]);
        json!([
            { "cli": "glab", "args": ["auth", "status"], "stdout": auth.to_string() },
            { "cli": "glab", "args": ["--version"], "stdout": "glab 1.140.0 (abc)\n" },
            { "cli": "glab", "args": ["--method="], "status": 201, "stdout": "{}" },
            { "cli": "glab", "args": ["--sha="], "stdout": "" },
            { "cli": "glab", "args": ["/discussions"], "status": 200, "stdout": "[]" },
            { "cli": "glab", "args": ["/approvals"], "status": 200,
              "stdout": "{\"approved\":false,\"approvals_left\":1}" },
            { "cli": "glab", "args": ["merge_requests/7"], "status": 200, "stdout": mr.to_string() },
            { "cli": "glab", "args": ["merge_requests?state=opened"], "status": 200,
              "stdout": json!([mr]).to_string() },
            { "cli": "glab", "args": ["merge_requests?state=all"], "status": 200, "stdout": "[]" },
        ])
    }

    /// Règles de `glab` pour créer une MR : aucune MR ouverte de la branche, création répondue par `created`.
    fn glab_create_rules(created: &Value) -> Value {
        let auth = json!([{ "host": "gitlab.com", "state": "success", "user": "moi" }]);
        json!([
            { "cli": "glab", "args": ["auth", "status"], "stdout": auth.to_string() },
            { "cli": "glab", "args": ["--version"], "stdout": "glab 1.140.0 (abc)\n" },
            { "cli": "glab", "args": ["projects/g%2Fp/merge_requests", "--method=POST"], "status": 201,
              "stdout": created.to_string() },
            { "cli": "glab", "args": ["merge_requests?state=opened"], "status": 200, "stdout": "[]" },
            { "cli": "glab", "args": ["merge_requests?state=all"], "status": 200, "stdout": "[]" },
        ])
    }

    /// GitLab, même projet : branche envoyée, puis une seule `glab api --method=POST
    /// projects/g%2Fp/merge_requests`, JSON sur stdin (« Draft: » devant le titre d'un brouillon, une fois,
    /// `target_branch`, jamais `target_project_id`) ; réponse au commit confirmé : espace lié à `gitlab:3`.
    #[tokio::test]
    async fn gitlab_create_same_project_draft() {
        let f = forged_with(&["glab"], json!([])).await;
        let (bare, config) = ssh_push(&f, "distant.git", "gitlab.com/g/p", "");
        let (_, ws) = project_at(&f, "https://gitlab.com/g/p", &pairs(&config)).await;
        let mr = json!({ "iid": 3, "title": "Draft: Ma PR", "state": "opened", "draft": true,
            "web_url": "https://gitlab.com/g/p/-/merge_requests/3", "source_branch": "main",
            "source_project_id": 1, "target_project_id": 1, "sha": head_sha(&f) });
        f.rules(glab_create_rules(&mr));
        let draft = draft_of(&f, &ws).await;
        assert_eq!(
            (draft.repo.as_str(), draft.head_repo.as_str()),
            ("gitlab.com/g/p", "gitlab.com/g/p")
        );
        let refused = |r: Result<nyris_runtime::client::ReviewCreated, _>| match r {
            Err(nyris_runtime::client::ClientError::Daemon(e)) => e.code,
            other => panic!("refus attendu : {other:?}"),
        };
        // Base = branche de tête : refusé avant tout envoi.
        let mut req = create_req(&ws, &draft);
        req.base = "main".into();
        req.expected_base = "main".into();
        assert_eq!(refused(f.conn.review_create(req).await), "invalid_argument");
        // Titre de plus de 255 caractères une fois « Draft: » ajouté : refusé avant tout envoi.
        let mut req = create_req(&ws, &draft);
        req.title = "t".repeat(252);
        assert_eq!(refused(f.conn.review_create(req).await), "invalid_argument");
        assert!(glab_args(&f, "--method=POST").is_empty());
        let mut req = create_req(&ws, &draft);
        req.title = "Draft: Ma PR".into();
        let (done, _) = create_until_done(&f, req).await;
        assert!(
            matches!(done, Some(v1::operation_done::Outcome::Result(_))),
            "{done:?}"
        );
        assert_eq!(
            common::git_out(&bare, &["rev-parse", "refs/heads/main"]),
            draft.head_sha
        );
        let posts = glab_args(&f, "--method=POST");
        assert_eq!(posts.len(), 1, "{posts:?}");
        let post = calls(&f.state)
            .into_iter()
            .find(|c| c["args"].to_string().contains("--method=POST"))
            .unwrap();
        let body: Value = serde_json::from_str(post["stdin"].as_str().unwrap()).unwrap();
        assert_eq!(
            body,
            json!({ "source_branch": "main", "target_branch": "dev", "title": "Draft: Ma PR",
                    "description": "Corps\nligne 2" })
        );
        assert_eq!(linked_review(&snapshot(&f.conn).await, &ws), "gitlab:3");
    }

    /// GitLab : réponse de création sur un autre commit que celui confirmé : `forge_uncertain`, espace non
    /// lié.
    #[tokio::test]
    async fn gitlab_create_response_sha_checked() {
        let f = forged_with(&["glab"], json!([])).await;
        let (_, config) = ssh_push(&f, "distant.git", "gitlab.com/g/p", "");
        let (_, ws) = project_at(&f, "https://gitlab.com/g/p", &pairs(&config)).await;
        let mr = json!({ "iid": 3, "title": "Ma PR", "state": "opened", "draft": false,
            "web_url": "https://gitlab.com/g/p/-/merge_requests/3", "source_branch": "main",
            "source_project_id": 1, "target_project_id": 1, "sha": "a".repeat(40) });
        f.rules(glab_create_rules(&mr));
        let draft = draft_of(&f, &ws).await;
        let (done, _) = create_until_done(&f, create_req(&ws, &draft)).await;
        assert_eq!(outcome_code(done), "forge_uncertain");
        assert_eq!(linked_review(&snapshot(&f.conn).await, &ws), "");
    }

    /// GitLab : une branche qui part vers un autre projet (fork) est refusée dès le brouillon
    /// (`forge_head_elsewhere`) : aucun envoi, aucune écriture.
    #[tokio::test]
    async fn gitlab_fork_refused_before_push() {
        let f = forged_with(&["glab"], glab_create_rules(&json!({}))).await;
        let (bare, config) = ssh_push(&f, "distant.git", "gitlab.com/me/p", "");
        let (_, ws) = project_at(&f, "https://gitlab.com/g/p", &pairs(&config)).await;
        let req = v1::ReviewCreate {
            workspace_id: ws,
            dry_run: true,
            ..Default::default()
        };
        match f.conn.review_create(req).await {
            Err(nyris_runtime::client::ClientError::Daemon(e)) => {
                assert_eq!(e.code, "forge_head_elsewhere")
            }
            other => panic!("refus attendu : {other:?}"),
        }
        assert_eq!(glab_args(&f, "--method=POST").len(), 0);
        let pushed = Command::new("git")
            .args([
                "--git-dir",
                bare.to_str().unwrap(),
                "rev-parse",
                "--verify",
                "-q",
                "refs/heads/main",
            ])
            .output()
            .unwrap();
        assert!(!pushed.status.success(), "rien poussé");
    }

    const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    /// Projet GitLab `g/sub/p` sur gitlab.com, branche `main` suivie, MR 7 retenue : (projet, espace).
    async fn gitlab_ready(f: &Forged) -> (String, String) {
        let (p, ws) = project_at(f, "https://gitlab.com/g/sub/p", &[]).await;
        tracked(f);
        f.conn.git_status_get(&ws).await.unwrap();
        select(&f.conn, &ws).await;
        let r = until_review(f, &ws).await;
        assert_eq!((r.provider.as_str(), r.number), ("gitlab", 7));
        (p, ws)
    }

    fn glab_args(f: &Forged, needle: &str) -> Vec<Vec<String>> {
        calls(&f.state)
            .into_iter()
            .filter(|c| c["cli"] == "glab" && c["args"].to_string().contains(needle))
            .map(|c| serde_json::from_value(c["args"].clone()).unwrap())
            .collect()
    }

    /// « Fusionner » et « Fusion automatique » (pipeline de tête en cours) : une seule requête `glab api
    /// --method=PUT …/merge_requests/7/merge`, `sha` = tête vue sur stdin, `--hostname=` ; jamais `glab mr
    /// merge` (rebase sans sha, relance sur 406).
    #[tokio::test]
    async fn gitlab_merge_argv() {
        let mut m = mr("main", HEAD, HEAD);
        m["head_pipeline"] = json!({ "id": 55, "status": "running", "sha": HEAD });
        let f = forged_with(&["glab"], glab_rules(&m)).await;
        let (p, _) = gitlab_ready(&f).await;
        for (kind, method) in [
            (v1::ReviewActionKind::Merge, "merge"),
            (v1::ReviewActionKind::AutoMerge, "squash"),
        ] {
            let req = v1::ReviewAction {
                project_id: p.clone(),
                number: 7,
                kind: kind.into(),
                merge_method: method.into(),
                expected_head: HEAD.into(),
                expected_base: "main".into(),
                ..Default::default()
            };
            f.conn.review_action(req).await.unwrap();
        }
        let merges: Vec<Value> = calls(&f.state)
            .into_iter()
            .filter(|c| c["args"].to_string().contains("merge_requests/7/merge"))
            .collect();
        assert_eq!(merges.len(), 2, "{merges:?}");
        let stdin: Vec<Value> = merges
            .iter()
            .map(|c| serde_json::from_str(c["stdin"].as_str().unwrap()).unwrap())
            .collect();
        assert_eq!(
            stdin,
            [
                json!({ "sha": HEAD, "squash": false }),
                json!({ "sha": HEAD, "squash": true, "merge_when_pipeline_succeeds": true,
                        "auto_merge": true })
            ]
        );
        for c in &merges {
            let a: Vec<String> = serde_json::from_value(c["args"].clone()).unwrap();
            assert_eq!(
                &a[..2],
                ["api", "projects/g%2Fsub%2Fp/merge_requests/7/merge"]
            );
            for want in ["--method=PUT", "--hostname=gitlab.com", "--include"] {
                assert!(a.iter().any(|x| x == want), "{a:?}");
            }
        }
        assert!(
            glab_args(&f, "")
                .iter()
                .all(|a| a[0] != "mr" || a[1] != "merge")
        );
    }

    /// Chaque `glab api` de la page et d'une action porte `--hostname=<hôte du dépôt>` ; les autres
    /// sous-commandes, `--repo=https://<hôte>/<chemin>`.
    #[tokio::test]
    async fn hostname_on_every_api_call() {
        let f = forged_with(&["glab"], glab_rules(&mr("main", HEAD, HEAD))).await;
        let (p, ws) = gitlab_ready(&f).await;
        let page = f
            .conn
            .review_get(v1::ReviewGet {
                workspace_id: ws,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(page.head_sha, HEAD);
        let req = v1::ReviewAction {
            project_id: p,
            number: 7,
            kind: v1::ReviewActionKind::Approve.into(),
            expected_head: HEAD.into(),
            expected_base: "main".into(),
            ..Default::default()
        };
        f.conn.review_action(req).await.unwrap();
        let all = glab_args(&f, "");
        let api: Vec<_> = all.iter().filter(|a| a[0] == "api").collect();
        assert!(api.len() >= 4, "{all:?}");
        assert!(
            api.iter().any(|a| a
                .iter()
                .any(|x| x.contains("projects/g%2Fsub%2Fp/merge_requests/7"))),
            "{api:?}"
        );
        for a in &all {
            let want = match a[0].as_str() {
                "api" => "--hostname=gitlab.com",
                "auth" | "--version" => continue,
                _ => "--repo=https://gitlab.com/g/sub/p",
            };
            assert!(a.iter().any(|x| x == want), "{a:?}");
        }
        assert!(
            all.iter()
                .any(|a| a.starts_with(&["mr".into(), "approve".into()])),
            "{all:?}"
        );
    }

    /// `ReviewGet` d'une MR : tête et base récupérées sous `refs/nyris/merge-requests/origin/7/` depuis un
    /// dépôt nu (`refs/merge-requests/7/head`), aucune branche de l'utilisateur touchée.
    #[tokio::test]
    async fn gitlab_refs_under_nyris_ns() {
        let f = forged_with(&["glab"], json!([])).await;
        let bare = f.root.join("distant.git");
        common::git(
            &f.root,
            &["init", "-q", "--bare", "-b", "main", "distant.git"],
        );
        let work = f.root.join("travail");
        std::fs::create_dir(&work).unwrap();
        let src = common::git_repo(&work);
        let url = format!("file://{}", bare.display());
        common::git(&src, &["push", "-q", &url, "HEAD:refs/heads/main"]);
        common::git(&src, &["commit", "-q", "--allow-empty", "-m", "mr"]);
        common::git(
            &src,
            &["push", "-q", &url, "HEAD:refs/merge-requests/7/head"],
        );
        let head = common::git_out(&src, &["rev-parse", "HEAD"]);
        let base = common::git_out(&src, &["rev-parse", "HEAD~1"]);
        f.rules(glab_rules(&mr("feat", &head, &base)));
        let insteadof = format!("url.{url}.insteadOf");
        let (p, _) = project_at(
            &f,
            "https://gitlab.com/g/sub/p",
            &[(&insteadof, "https://gitlab.com/g/sub/p")],
        )
        .await;
        let repo = f.root.join("app").join("repo");
        let mine = || {
            common::git_out(
                &repo,
                &["for-each-ref", "refs/heads", "refs/remotes", "refs/tags"],
            )
        };
        let before = mine();
        let req = v1::ReviewGet {
            project_id: p,
            number: 7,
            ..Default::default()
        };
        let first = f.conn.review_get(req.clone()).await.unwrap();
        assert_eq!(
            (first.head_sha.as_str(), first.base.as_str()),
            (head.as_str(), "main")
        );
        let nyris = || {
            common::git_out(
                &repo,
                &[
                    "for-each-ref",
                    "--format=%(refname) %(objectname)",
                    "refs/nyris",
                ],
            )
        };
        let deadline = Instant::now() + WAIT;
        while !nyris().contains("/head") {
            assert!(
                Instant::now() < deadline,
                "références jamais récupérées : {}",
                log(&f.home)
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(
            nyris(),
            format!(
                "refs/nyris/merge-requests/origin/7/base {base}\nrefs/nyris/merge-requests/origin/7/head {head}"
            )
        );
        assert_eq!(mine(), before, "branches de l'utilisateur touchées");
        let again = f.conn.review_get(req).await.unwrap();
        assert_eq!(again.head_ref, "refs/nyris/merge-requests/origin/7/head");
    }

    /// Projet GitLab `g/sub/p` servi (`insteadOf`) par un dépôt nu qui porte `main`, et la MR 7 (un commit
    /// de plus) en branche `feat` et en `refs/merge-requests/7/head` : (projet, tête, base).
    async fn gitlab_review_project(f: &Forged) -> (String, String, String) {
        let bare = f.root.join("distant.git");
        common::git(
            &f.root,
            &["init", "-q", "--bare", "-b", "main", "distant.git"],
        );
        let work = f.root.join("travail");
        std::fs::create_dir(&work).unwrap();
        let src = common::git_repo(&work);
        let url = format!("file://{}", bare.display());
        common::git(&src, &["push", "-q", &url, "HEAD:refs/heads/main"]);
        common::git(&src, &["commit", "-q", "--allow-empty", "-m", "mr"]);
        let refs = ["HEAD:refs/heads/feat", "HEAD:refs/merge-requests/7/head"];
        common::git(&src, &[&["push", "-q", &url][..], &refs[..]].concat());
        let head = common::git_out(&src, &["rev-parse", "HEAD"]);
        let base = common::git_out(&src, &["rev-parse", "HEAD~1"]);
        let insteadof = format!("url.{url}.insteadOf");
        let config = [
            (insteadof.as_str(), "https://gitlab.com/g/sub/p"),
            ("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*"),
        ];
        let (p, _) = project_at(f, "https://gitlab.com/g/sub/p", &config).await;
        (p, head, base)
    }

    /// MR du même projet (`source_project_id` = `target_project_id`) : espace sur `feat` à la tête vérifiée,
    /// qui suit `origin/feat`, lié à `gitlab:7`, crochets du dépôt.
    #[tokio::test]
    async fn workspace_from_gitlab_same_project_mr() {
        let f = forged_with(&["glab"], json!([])).await;
        let (p, head, base) = gitlab_review_project(&f).await;
        f.rules(glab_rules(&mr("feat", &head, &base)));
        let r = ws_result(ws_until_done(&f, from(&p, "gitlab:7", "")).await);
        let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
        assert_eq!(
            (w.linked_review.as_str(), w.review_hooks_off),
            ("gitlab:7", false)
        );
        assert_eq!(
            in_ws(&w, &["rev-parse", "HEAD"]).as_deref(),
            Some(head.as_str())
        );
        assert_eq!(
            in_ws(&w, &["branch", "--show-current"]).as_deref(),
            Some("feat")
        );
        assert_eq!(
            in_ws(&w, &["rev-parse", "--abbrev-ref", "@{u}"]).as_deref(),
            Some("origin/feat")
        );
    }

    /// MR d'un fork : `refs/merge-requests/7/head` récupérée sous
    /// `refs/nyris/merge-requests/origin/7/head`, branche `pr-7` à la tête vérifiée, sans amont, crochets
    /// coupés ; jamais de distant ajouté.
    #[tokio::test]
    async fn workspace_from_gitlab_fork_mr() {
        let f = forged_with(&["glab"], json!([])).await;
        let (p, head, base) = gitlab_review_project(&f).await;
        let mut fork = mr("feat", &head, &base);
        fork["source_project_id"] = json!(2);
        f.rules(glab_rules(&fork));
        let r = ws_result(ws_until_done(&f, from(&p, "gitlab:7", "")).await);
        let w = workspace(&snapshot(&f.conn).await, &r.workspace_id);
        assert_eq!(
            (w.linked_review.as_str(), w.review_hooks_off),
            ("gitlab:7", true)
        );
        assert_eq!(
            in_ws(&w, &["rev-parse", "HEAD"]).as_deref(),
            Some(head.as_str())
        );
        assert_eq!(
            in_ws(&w, &["branch", "--show-current"]).as_deref(),
            Some("pr-7")
        );
        assert_eq!(in_ws(&w, &["rev-parse", "--abbrev-ref", "@{u}"]), None);
        assert_eq!(
            in_ws(
                &w,
                &["rev-parse", "refs/nyris/merge-requests/origin/7/head"]
            )
            .as_deref(),
            Some(head.as_str())
        );
        assert_eq!(in_ws(&w, &["remote"]).as_deref(), Some("origin"));
    }

    /// Jeton semé dans le journal de CI.
    const LOG_TOKEN: &str = "ghp_a1B2a1B2a1B2a1B2a1B2a1B2a1B2a1B2a1B2";

    /// Journal de plus de 256 Kio : lignes datées et colorées, un jeton, un marqueur, puis la dernière ligne.
    fn big_log() -> String {
        let mut log = String::new();
        let mut i = 0;
        while log.len() < 300 * 1024 {
            log.push_str(&format!(
                "2026-01-01T00:00:00Z ligne {i} \u{1b}[31mrouge\u{1b}[0m\n"
            ));
            i += 1;
        }
        log.push_str(&format!(
            "echo {LOG_TOKEN}\nMARQUEUR-JOURNAL-7f3\nfin du journal\n"
        ));
        log
    }

    async fn job_log(f: &Forged, p: &str, id: &str) -> Result<v1::CheckLog, String> {
        let req = v1::CheckLogGet {
            project_id: p.into(),
            check_id: id.into(),
            tail_lines: 0,
        };
        f.conn
            .check_log_get(req)
            .await
            .map_err(|e| format!("{e:?}"))
    }

    /// `CheckLogGet` (job 4242, `actions/jobs/4242/logs`) : les 150 dernières lignes, couleurs retirées, jeton
    /// masqué, `truncated` ; un `check_id` hors chiffres (chemin REST) refusé sans appel.
    #[tokio::test]
    async fn log_redacted() {
        let mut rules = gh_rules(json!([]));
        rules.as_array_mut().unwrap().insert(
            0,
            json!({ "cli": "gh", "args": ["repos/o/r/actions/jobs/4242/logs"], "stdout": big_log() }),
        );
        let f = forged(rules).await;
        let (p, _) = project(&f, None).await;
        let log = job_log(&f, &p, "4242").await.unwrap();
        assert!(log.truncated);
        assert_eq!(log.text.lines().count(), 150);
        assert!(
            log.text.ends_with("MARQUEUR-JOURNAL-7f3\nfin du journal"),
            "{}",
            log.text
        );
        assert!(!log.text.contains(LOG_TOKEN) && log.text.contains("echo ***"));
        assert!(!log.text.contains('\u{1b}') && log.text.contains(" rouge\n"));
        let before = calls(&f.state).len();
        for bad in ["../../user/keys", "12a", "", "123456789012345678901"] {
            let got = job_log(&f, &p, bad).await.unwrap_err();
            assert!(got.contains("invalid_argument"), "{bad} : {got}");
        }
        assert_eq!(calls(&f.state).len(), before, "rien d'appelé");
    }

    /// Après `CheckLogGet`, aucune ligne du journal sur le disque du démon : ni en base (WAL compris), ni
    /// dans un fichier de sortie oublié.
    #[tokio::test]
    async fn log_never_in_db() {
        let mut rules = gh_rules(json!([]));
        rules.as_array_mut().unwrap().insert(
            0,
            json!({ "cli": "gh", "args": ["repos/o/r/actions/jobs/4242/logs"], "stdout": big_log() }),
        );
        let f = forged(rules).await;
        let (p, _) = project(&f, None).await;
        let log = job_log(&f, &p, "4242").await.unwrap();
        assert!(log.text.contains("MARQUEUR-JOURNAL-7f3"));
        fn files(dir: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = e.path();
                match path.is_dir() {
                    true if path.ends_with("faux") => {}
                    true => files(&path, out),
                    false => out.push(path),
                }
            }
        }
        let mut all = Vec::new();
        files(&f.root, &mut all);
        assert!(all.iter().any(|p| p.ends_with("nyris.db")), "{all:?}");
        for path in all {
            let bytes = std::fs::read(&path).unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains("MARQUEUR-JOURNAL-7f3"), "{}", path.display());
        }
    }

    /// Arrêt pendant `CheckLogGet` (`gh` bloqué sur le journal) : le démon sort dans le budget, le faux `gh`
    /// finit seul (jamais signalé).
    #[tokio::test]
    async fn shutdown_during_check_log_returns_within_budget() {
        let mut rules = gh_rules(json!([]));
        rules.as_array_mut().unwrap().insert(
            0,
            json!({ "cli": "gh", "args": ["actions/jobs/4242/logs"], "wait_for": "suite",
                    "stdout": "journal\n" }),
        );
        let mut f = forged(rules).await;
        let (p, _) = project(&f, None).await;
        let other = connect(&f.home.paths, v1::ClientKind::Desktop)
            .await
            .unwrap();
        let req = v1::CheckLogGet {
            project_id: p,
            check_id: "4242".into(),
            tail_lines: 0,
        };
        let pending = tokio::spawn(async move { other.check_log_get(req).await });
        f.until_call("actions/jobs/4242/logs").await;
        f.stop().await;
        assert!(pending.await.unwrap().is_err());
        let ended = || std::fs::read_to_string(f.state.join("ended.jsonl")).unwrap_or_default();
        let before = ended().lines().count();
        std::fs::write(f.state.join("suite"), "").unwrap();
        let deadline = Instant::now() + WAIT;
        while ended().lines().count() == before {
            assert!(Instant::now() < deadline, "faux gh tué : jamais fini");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// RERUN_FAILED, GitHub : vérifications de la tête vue relues ; parmi celles que l'utilisateur a vues, les
    /// jobs GitHub Actions encore en échec, relus un à un (`actions/jobs/<id>` : même tête, leur `run_id`),
    /// font relancer leur run, une fois chacun (`gh run rerun <run> --failed`) ; ni un job réussi, ni le
    /// check-run d'une autre app. GitLab : `POST …/jobs/<id>/retry` pour chaque
    /// job encore en échec du pipeline de tête. Écritures jamais réessayées.
    #[tokio::test]
    async fn rerun_failed_argv() {
        let run = |id: u64, name: &str, conclusion: &str, run: u64| {
            json!({ "id": id, "name": name, "status": "completed", "conclusion": conclusion,
                    "app": { "id": 15368, "slug": "github-actions" }, "check_suite": { "id": run },
                    "html_url": format!("https://github.com/o/r/actions/runs/{run}/job/{id}"),
                    "details_url": format!("https://github.com/o/r/actions/runs/{run}/job/{id}") })
        };
        // Une autre app, URL d'un job Actions : jamais relancée.
        let mut other = run(5, "externe", "failure", 900);
        other["app"] = json!({ "id": 666, "slug": "externe" });
        let runs = json!({ "total_count": 5, "check_runs": [
            run(1, "test", "failure", 900), run(2, "lint", "timed_out", 900),
            run(3, "build", "cancelled", 901), run(4, "doc", "success", 902), other ] });
        let mut rules = gh_rules(json!([pull(7, "main")]));
        let r = rules.as_array_mut().unwrap();
        let job = |id: u64, run: u64| {
            json!({ "cli": "gh", "args": [format!("repos/o/r/actions/jobs/{id}")], "status": 200,
                    "stdout": json!({ "id": id, "run_id": run, "head_sha": "a".repeat(40),
                                      "conclusion": "failure" }).to_string() })
        };
        for (i, rule) in [
            json!({ "cli": "gh", "args": ["run", "rerun"], "stdout": "" }),
            job(1, 900),
            job(2, 900),
            job(3, 901),
            json!({ "cli": "gh", "args": ["/check-runs"], "status": 200, "stdout": runs.to_string() }),
            json!({ "cli": "gh", "args": ["/statuses?"], "status": 200, "stdout": "[]" }),
            json!({ "cli": "gh", "args": ["repos/o/r/pulls/7"], "status": 200,
                    "stdout": pull(7, "main").to_string() }),
        ]
        .into_iter()
        .enumerate()
        {
            r.insert(i, rule);
        }
        let f = forged(rules).await;
        let (p, ws) = project(&f, None).await;
        tracked(&f);
        f.conn.git_status_get(&ws).await.unwrap();
        select(&f.conn, &ws).await;
        until_review(&f, &ws).await;
        let head = "a".repeat(40);
        let req = v1::ReviewAction {
            project_id: p,
            number: 7,
            kind: v1::ReviewActionKind::RerunFailed.into(),
            expected_head: head.clone(),
            check_ids: ["1", "2", "3", "4", "5"].map(String::from).to_vec(),
            ..Default::default()
        };
        f.conn.review_action(req).await.unwrap();
        let reruns: Vec<Vec<String>> = calls(&f.state)
            .into_iter()
            .filter(|c| c["args"][0] == "run")
            .map(|c| serde_json::from_value(c["args"].clone()).unwrap())
            .collect();
        let want = |run: &str| {
            ["run", "rerun", run, "--failed", "--repo=github.com/o/r"]
                .map(String::from)
                .to_vec()
        };
        assert_eq!(reruns, [want("900"), want("901")]);
        assert_eq!(f.forge_calls(&format!("commits/{head}/check-runs")), 1);

        let mut m = mr("main", HEAD, HEAD);
        m["head_pipeline"] = json!({ "id": 55, "sha": HEAD, "status": "failed" });
        let jobs = json!([
            { "id": 11, "name": "test", "stage": "test", "status": "failed" },
            { "id": 12, "name": "lint", "stage": "test", "status": "success" },
            { "id": 13, "name": "deploy", "stage": "deploy", "status": "canceled" } ]);
        let mut rules = glab_rules(&m);
        rules.as_array_mut().unwrap().insert(
            0,
            json!({ "cli": "glab", "args": ["pipelines/55/jobs"], "status": 200, "stdout": jobs.to_string() }),
        );
        let f = forged_with(&["glab"], rules).await;
        let (p, _) = gitlab_ready(&f).await;
        let checks = f
            .conn
            .checks_get(v1::ChecksGet {
                project_id: p.clone(),
                number: 7,
                ..Default::default()
            })
            .await
            .unwrap();
        let seen: Vec<(&str, &str, &str)> = checks
            .checks
            .iter()
            .map(|c| (c.id.as_str(), c.state.as_str(), c.stage.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                ("11", "failure", "test"),
                ("12", "success", "test"),
                ("13", "cancelled", "deploy")
            ]
        );
        let req = v1::ReviewAction {
            project_id: p,
            number: 7,
            kind: v1::ReviewActionKind::RerunFailed.into(),
            expected_head: HEAD.into(),
            check_ids: ["11", "12", "13"].map(String::from).to_vec(),
            ..Default::default()
        };
        f.conn.review_action(req).await.unwrap();
        let retries = glab_args(&f, "/retry");
        assert_eq!(retries.len(), 2, "{retries:?}");
        for (a, id) in retries.iter().zip(["11", "13"]) {
            assert_eq!(
                &a[..2],
                ["api", &format!("projects/g%2Fsub%2Fp/jobs/{id}/retry")]
            );
            assert!(a.iter().any(|x| x == "--method=POST"), "{a:?}");
        }
    }

    /// Arrêt pendant une lecture de la cadence dont `gh` ne finit pas : le démon sort sous 5 s ; le faux
    /// `gh` n'est pas tué.
    #[tokio::test]
    async fn shutdown_during_review_read_returns() {
        let mut rules = gh_rules(json!([]));
        rules[4]["wait_for"] = json!("suite");
        let mut f = forged(rules).await;
        let (_, ws) = project(&f, None).await;
        select(&f.conn, &ws).await;
        f.until_call("pulls?state=open").await;
        f.stop().await;
        let ended = || {
            let log = std::fs::read_to_string(f.state.join("ended.jsonl")).unwrap_or_default();
            log.lines().count()
        };
        let before = ended();
        std::fs::write(f.state.join("suite"), "").unwrap();
        let deadline = Instant::now() + WAIT;
        while ended() == before {
            assert!(Instant::now() < deadline, "faux gh tué : jamais fini");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    // Tâche 13 : bout en bout (démon réel, faux CLI, dépôt nu).

    /// `Workspace.review` de `ws` jusqu'à ce que `done` le dise.
    async fn until_ws(
        f: &Forged,
        ws: &str,
        what: &str,
        done: impl Fn(&v1::ReviewSummary) -> bool,
    ) -> v1::ReviewSummary {
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(r) = review_of(&f.conn, ws).await.filter(|r| done(r)) {
                return r;
            }
            assert!(
                Instant::now() < deadline,
                "{what} : {:?} {}",
                review_of(&f.conn, ws).await,
                log(&f.home)
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// `ForgeRefresh` de l'espace : un tour aussitôt (intervalle et recul passés).
    async fn refresh(f: &Forged, ws: &str) {
        let req = v1::ForgeRefresh {
            workspace_id: ws.into(),
            ..Default::default()
        };
        f.conn.request(Method::ForgeRefresh(req)).await.unwrap();
    }

    /// PR `n` de `o/r` (tête `head` à `sha`, base `dev`), état GitHub `state` (`merged_at` si fusionnée).
    fn pull_at(n: u32, head: &str, sha: &str, state: &str, merged: bool) -> Value {
        json!({ "number": n, "title": "Ma PR", "state": state, "draft": false,
                "merged_at": if merged { json!("2026-12-27T10:00:00Z") } else { Value::Null },
                "html_url": format!("https://github.com/o/r/pull/{n}"), "body": "",
                "user": { "login": "octo" },
                "base": { "ref": "dev", "sha": "c".repeat(40), "repo": { "full_name": "o/r" } },
                "head": { "ref": head, "sha": sha, "repo": { "full_name": "o/r" } } })
    }

    /// Règles du cycle de la PR `n` (tête `head`) : fusion d'abord, la PR, les listes ouverte et fermée,
    /// vérifications `checks` (GraphQL), puis la détection.
    fn cycle_rules_of(n: u32, head: &str, sha: &str, checks: &str, merged: bool) -> Value {
        let state = if merged { "closed" } else { "open" };
        let pr = pull_at(n, head, sha, state, merged);
        let (open, closed) = match merged {
            true => (json!([]), json!([pr])),
            false => (json!([pr]), json!([])),
        };
        let key = format!("p{n}");
        let gql = json!({ "data": { "repository": { key: { "reviewDecision": "",
            "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "state": checks } } }] } } } } });
        let auth = json!({ "hosts": { "github.com": [{
            "state": "success", "active": true, "host": "github.com", "login": "octo" }] } });
        json!([
            { "cli": "gh", "args": [format!("repos/o/r/pulls/{n}/merge"), "--method=PUT"], "status": 200,
              "stdout": json!({ "merged": true, "sha": sha }).to_string() },
            { "cli": "gh", "args": [format!("repos/o/r/pulls/{n}")], "status": 200, "stdout": pr.to_string() },
            { "cli": "gh", "args": ["auth", "status"], "stdout": auth.to_string() },
            { "cli": "gh", "args": ["--version"], "stdout": "gh version 2.83.0 (2025-01-01)\n" },
            { "cli": "gh", "args": ["graphql"], "status": 200, "stdout": gql.to_string() },
            { "cli": "gh", "args": ["pulls?state=closed"], "status": 200, "stdout": closed.to_string() },
            { "cli": "gh", "args": ["pulls?state=open"], "status": 200, "stdout": open.to_string() },
        ])
    }

    fn cycle_rules(sha: &str, checks: &str, merged: bool) -> Value {
        cycle_rules_of(9, "main", sha, checks, merged)
    }

    /// Une branche jusqu'à sa PR fusionnée : espace, poussée vers le dépôt nu et PR créée, vérifications en
    /// cours puis réussies, fusion (liée à la tête vue) → `ReviewSummary.state = merged`.
    #[tokio::test]
    async fn branch_to_merged_review() {
        let f = forged(gh_rules(json!([]))).await;
        let (bare, config) = ssh_push(&f, "distant.git", "github.com/o/r", "");
        let (p, ws) = project_with(&f, &pairs(&config)).await;
        let sha = head_sha(&f);
        f.rules(create_rules(
            json!({ "status": 201, "stdout": created("o/r", &sha).to_string() }),
        ));
        let draft = draft_of(&f, &ws).await;
        let (done, _) = create_until_done(&f, create_req(&ws, &draft)).await;
        assert!(
            matches!(done, Some(v1::operation_done::Outcome::Result(_))),
            "{done:?}"
        );
        assert_eq!(
            common::git_out(&bare, &["rev-parse", "refs/heads/main"]),
            sha
        );
        assert_eq!(linked_review(&snapshot(&f.conn).await, &ws), "github:9");

        f.rules(cycle_rules(&sha, "PENDING", false));
        refresh(&f, &ws).await;
        let r = until_ws(&f, &ws, "vérifications en cours", |r| {
            r.checks == "pending"
        })
        .await;
        assert_eq!((r.number, r.state.as_str()), (9, "open"));

        f.rules(cycle_rules(&sha, "SUCCESS", false));
        refresh(&f, &ws).await;
        until_ws(&f, &ws, "vérifications réussies", |r| {
            r.checks == "success"
        })
        .await;

        let merge = v1::ReviewAction {
            project_id: p.clone(),
            number: 9,
            kind: v1::ReviewActionKind::Merge.into(),
            merge_method: "squash".into(),
            expected_head: sha.clone(),
            expected_base: "dev".into(),
            ..Default::default()
        };
        f.conn.request(Method::ReviewAction(merge)).await.unwrap();
        let put = calls(&f.state)
            .into_iter()
            .find(|c| c["args"].to_string().contains("pulls/9/merge"))
            .expect("fusion envoyée");
        assert!(put["stdin"].as_str().unwrap().contains(&sha), "{put}");

        f.rules(cycle_rules(&sha, "SUCCESS", true));
        refresh(&f, &ws).await;
        let r = until_ws(&f, &ws, "fusionnée", |r| r.state == "merged").await;
        assert_eq!(r.number, 9);
        assert!(!r.stale);
    }

    /// GitLab : `glab auth status` noté (hôte gitlab.com détecté par lui), dépôt en sous-groupes
    /// (`g/sub/p`), MR `!7` de la branche liée à l'espace.
    #[tokio::test]
    async fn gitlab_detection_and_mr() {
        let zero = "0".repeat(40);
        let f = forged_with(&["glab"], glab_rules(&mr("main", &zero, &zero))).await;
        let (p, ws) = project_at(&f, "https://gitlab.com/g/sub/p.git", &[]).await;
        let sha = head_sha(&f);
        f.rules(glab_rules(&mr("main", &sha, &sha)));
        tracked(&f);
        f.conn.git_status_get(&ws).await.unwrap();
        let auth = crate::detection::calls_with(&f.state, "glab", "auth");
        assert_eq!(
            auth[0]["args"],
            json!(["auth", "status", "--all", "-F", "json"])
        );
        let s = snapshot(&f.conn).await;
        let forge = s.projects.iter().find(|x| x.id == p).unwrap().forge.clone();
        let forge = forge.expect("Project.forge");
        assert_eq!(
            (
                forge.provider.as_str(),
                forge.host.as_str(),
                forge.repo.as_str()
            ),
            ("gitlab", "gitlab.com", "g/sub/p")
        );
        select(&f.conn, &ws).await;
        refresh(&f, &ws).await;
        let r = until_ws(&f, &ws, "MR liée", |r| r.number == 7).await;
        assert_eq!((r.provider.as_str(), r.state.as_str()), ("gitlab", "open"));
        assert_eq!(r.url, "https://gitlab.com/g/sub/p/-/merge_requests/7");
        let listed = crate::detection::calls_with(&f.state, "glab", "merge_requests?state=opened");
        assert!(
            listed[0]["args"]
                .to_string()
                .contains("projects/g%2Fsub%2Fp/merge_requests"),
            "{listed:?}"
        );
    }

    /// Hors ligne puis de retour : la PR gardée, `stale` et datée d'avant, `Project.forge.state = offline` ;
    /// au retour, fraîche et `ok`.
    #[tokio::test]
    async fn offline_then_back() {
        let f = forged(gh_rules(json!([pull(7, "main")]))).await;
        let (p, ws) = project(&f, None).await;
        tracked(&f);
        f.conn.git_status_get(&ws).await.unwrap();
        select(&f.conn, &ws).await;
        let first = until_review(&f, &ws).await;
        assert!(!first.stale);
        f.rules(json!([{ "cli": "gh", "args": ["api"], "exit": 1,
                         "stderr": "dial tcp: lookup api.github.com: no such host" }]));
        refresh(&f, &ws).await;
        let stale = until_ws(&f, &ws, "hors ligne", |r| r.stale).await;
        assert_eq!((stale.number, stale.fetched_at), (7, first.fetched_at));
        let state = |s: v1::ProjectSnapshot| {
            let p = s.projects.into_iter().find(|x| x.id == p).unwrap();
            p.forge.unwrap().state
        };
        assert_eq!(state(snapshot(&f.conn).await), "offline");
        f.rules(gh_rules(json!([pull(7, "main")])));
        refresh(&f, &ws).await;
        let fresh = until_ws(&f, &ws, "de retour", |r| !r.stale).await;
        assert!(fresh.fetched_at > first.fetched_at);
        assert_eq!(state(snapshot(&f.conn).await), "ok");
    }

    /// Aucun argv du faux ne porte un corps ni un jeton : création (titre, corps), commentaire, avec
    /// `GH_TOKEN` hérité ; le jeton n'arrive que par l'environnement, les corps que par stdin.
    #[tokio::test]
    async fn token_never_on_argv() {
        const TOKEN: &str = "ghp_SECRETtokenNEVERonARGV0123456789";
        let mut f = forged(gh_rules(json!([]))).await;
        f.stop().await;
        f.launch_with(&[("GH_TOKEN", std::ffi::OsStr::new(TOKEN))])
            .await;
        let (_, config) = ssh_push(&f, "distant.git", "github.com/o/r", "");
        let (p, ws) = project_with(&f, &pairs(&config)).await;
        let sha = head_sha(&f);
        f.rules(create_rules(
            json!({ "status": 201, "stdout": created("o/r", &sha).to_string() }),
        ));
        let draft = draft_of(&f, &ws).await;
        let mut req = create_req(&ws, &draft);
        req.title = "TITRE-SECRET".into();
        req.body = "CORPS-SECRET".into();
        let (done, _) = create_until_done(&f, req).await;
        assert!(
            matches!(done, Some(v1::operation_done::Outcome::Result(_))),
            "{done:?}"
        );
        let mut rules = cycle_rules(&sha, "SUCCESS", false);
        let comment = json!({ "cli": "gh", "args": ["issues/9/comments", "--method=POST"], "status": 201,
                              "stdout": "{}" });
        rules.as_array_mut().unwrap().insert(0, comment);
        f.rules(rules);
        refresh(&f, &ws).await;
        until_ws(&f, &ws, "PR liée", |r| r.number == 9).await;
        let comment = v1::ReviewAction {
            project_id: p,
            number: 9,
            kind: v1::ReviewActionKind::Comment.into(),
            body: "COMMENTAIRE-SECRET".into(),
            ..Default::default()
        };
        f.conn.request(Method::ReviewAction(comment)).await.unwrap();
        let all = calls(&f.state);
        let stdin: String = all.iter().map(|c| c["stdin"].to_string()).collect();
        for body in ["TITRE-SECRET", "CORPS-SECRET", "COMMENTAIRE-SECRET"] {
            assert!(stdin.contains(body), "{body} jamais envoyé : {all:?}");
        }
        for c in &all {
            let argv = c["args"].to_string();
            assert!(
                !argv.contains("SECRET"),
                "corps ou jeton sur l'argv : {argv}"
            );
        }
        assert!(
            all.iter().any(|c| c["env"]["GH_TOKEN"] == TOKEN),
            "le jeton passe par l'environnement"
        );
    }

    /// Ligne de l'espace `ws` dans un aperçu frais du nettoyage.
    async fn cleanup_item(f: &Forged, ws: &str) -> v1::CleanupCandidate {
        let plan = f.conn.cleanup_preview(true).await.unwrap();
        let c = plan.items.into_iter().find(|c| c.workspace_id == ws);
        c.expect("espace évalué")
    }

    /// J5d × J5e : un espace dont la PR est ouverte (résumé du cache, ré-amorcé après un redémarrage) est
    /// gardé par le nettoyage (`open-pr`), ses preuves git le proposant pourtant ; la PR fusionnée à sa tête,
    /// il est proposé comme « fusionné » (la règle « fusionnées » active), plus comme « inchangé ».
    #[tokio::test]
    async fn cleanup_keeps_open_review() {
        keeps_open_review(false).await;
    }

    /// La même, espace sans lien : sa PR retrouvée par branche (`cache_by_branch`), ré-amorcée ou lue dans
    /// le cache après le redémarrage.
    #[tokio::test]
    async fn cleanup_keeps_open_review_unlinked() {
        keeps_open_review(true).await;
    }

    async fn keeps_open_review(unlink: bool) {
        let mut f = forged(gh_rules(json!([]))).await;
        let (p, sha) = review_project(&f, None).await;
        f.rules(cycle_rules_of(7, "feat", &sha, "SUCCESS", false));
        let ws = match unlink {
            false => ws_result(ws_until_done(&f, from(&p, "github:7", "")).await).workspace_id,
            // Espace ordinaire sur `feat`, suivant `origin/feat` : sa PR retrouvée par la branche.
            true => {
                let repo = f.root.join("app").join("repo");
                common::git(&repo, &["update-ref", "refs/remotes/origin/feat", &sha]);
                common::git(&repo, &["branch", "feat", &sha]);
                let req = v1::WorkspaceCreate {
                    project_id: p.clone(),
                    branch: "feat".into(),
                    existing_branch: true,
                    ..Default::default()
                };
                let ws = ws_result(ws_until_done(&f, req).await).workspace_id;
                let w = workspace(&snapshot(&f.conn).await, &ws);
                in_ws(&w, &["branch", "--set-upstream-to=origin/feat"]).expect("amont posé");
                assert_eq!(w.linked_review, "");
                ws
            }
        };
        select(&f.conn, &ws).await;
        refresh(&f, &ws).await;
        // Sans lien, le résumé vient de la liste (dit périmé tant qu'aucune lecture de l'espace lié) :
        // seule sa présence compte ici.
        until_ws(&f, &ws, "PR ouverte", |r| {
            r.state == "open" && (unlink || !r.stale)
        })
        .await;
        select(&f.conn, "").await;
        // Base de l'espace avancée jusqu'à sa tête (avance rapide), espace vieux de deux jours : « inchangé ».
        f.stop().await;
        let repo = f.root.join("app").join("repo");
        common::git(&repo, &["update-ref", "refs/remotes/origin/main", &sha]);
        {
            let db = nyris_daemon::db::open(&f.home.paths.db_path).unwrap();
            let mut row = db.workspace(&ws).unwrap().unwrap();
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            let two_days_ago = now.unwrap().as_millis() as i64 - 2 * 24 * 3600 * 1000;
            (row.created_at, row.last_activity_at) = (two_days_ago, two_days_ago);
            row.base_ref = Some("origin/main".into());
            db.workspace_upsert(&row).unwrap();
        }
        f.launch().await;
        let mut policy = f.conn.cleanup_preview(false).await.unwrap().policy.unwrap();
        policy.unchanged = Some(v1::CleanupTimeRule {
            enabled: true,
            after_days: 1,
        });
        policy.merged = true;
        f.conn.cleanup_policy_set(policy).await.unwrap();
        // Premier aperçu après le redémarrage, avant ou après l'amorçage de la cadence : la ligne ouverte
        // du cache (lien ou branche, `cached_open`) garde déjà l'espace.
        let kept = cleanup_item(&f, &ws).await;
        assert_eq!(
            (
                kept.action.as_str(),
                kept.keep_cause.as_str(),
                kept.reason.as_str()
            ),
            ("keep", "open-pr", "unchanged"),
            "{kept:?}"
        );
        f.rules(cycle_rules_of(7, "feat", &sha, "SUCCESS", true));
        select(&f.conn, &ws).await;
        refresh(&f, &ws).await;
        until_ws(&f, &ws, "PR fusionnée", |r| r.state == "merged").await;
        select(&f.conn, "").await;
        let c = cleanup_item(&f, &ws).await;
        assert_eq!(
            (c.action.as_str(), c.reason.as_str()),
            ("delete", "merged"),
            "{c:?}"
        );
    }
}
