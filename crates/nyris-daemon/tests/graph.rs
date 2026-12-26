//! Graphe des commits (J5c) de bout en bout : vrai démon lancé par le test (git isolé, `HOME` au dossier du
//! test), vrai pty-host tué par son PID.
#![cfg(unix)]

mod common;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::Home;
use common::test_git::{fast_import, linear_commits};
use nyris_protocol::v1::{self, request::Method, response};
use nyris_runtime::client::Connection;
use tokio::sync::broadcast;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(15);

/// Projet, emplacement et espace principal d'un dépôt déclaré.
struct Added {
    project: String,
    checkout: String,
    ws: String,
}

async fn snapshot(conn: &Connection) -> v1::ProjectSnapshot {
    match conn.request(Method::ProjectList(v1::ProjectList {})).await {
        Ok(response::Result::ProjectSnapshot(s)) => s,
        other => panic!("ProjectSnapshot attendu : {other:?}"),
    }
}

/// Déclare le dépôt `repo` ; attend son espace principal.
async fn added(conn: &Connection, repo: &Path) -> Added {
    let project = conn
        .project_add(repo.to_str().unwrap(), false)
        .await
        .unwrap()
        .id;
    let deadline = Instant::now() + WAIT;
    loop {
        let s = snapshot(conn).await;
        let p = s.projects.iter().find(|p| p.id == project).unwrap();
        let checkout = p.checkouts[0].id.clone();
        let main = s
            .workspaces
            .iter()
            .find(|w| w.checkout_id == checkout && w.kind == "main");
        if let Some(w) = main {
            return Added {
                project,
                checkout,
                ws: w.id.clone(),
            };
        }
        assert!(Instant::now() < deadline, "espace principal jamais vu");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Espace dont le dossier est `path`, une fois découvert.
async fn ws_at(conn: &Connection, path: &Path) -> String {
    let path = path.to_str().unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        let s = snapshot(conn).await;
        if let Some(w) = s.workspaces.iter().find(|w| w.path == path) {
            return w.id.clone();
        }
        assert!(Instant::now() < deadline, "espace {path} jamais vu");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Approuve l'emplacement de `a` tel que son dernier relevé le montre.
async fn approve(conn: &Connection, a: &Added) {
    let s = snapshot(conn).await;
    let p = s.projects.iter().find(|p| p.id == a.project).unwrap();
    let trust = p.checkouts[0].git_trust.clone().expect("relevé fait");
    let req = v1::HookTrust {
        project_id: a.project.clone(),
        file: a.checkout.clone(),
        kind: "git-checkout".into(),
        hash: trust.hash,
        always: false,
    };
    conn.hook_trust(req).await.unwrap();
}

/// Premier `GitChanged` de genre `kind` pour l'emplacement `checkout`, avant `WAIT`.
async fn git_changed(events: &mut broadcast::Receiver<v1::Event>, kind: &str, checkout: &str) {
    let wait = async {
        loop {
            if let Some(v1::event::Kind::GitChanged(c)) = events.recv().await.unwrap().kind
                && c.kinds.iter().any(|k| k == kind)
                && c.checkout_id == checkout
            {
                return;
            }
        }
    };
    timeout(WAIT, wait)
        .await
        .unwrap_or_else(|_| panic!("GitChanged{{{kind}}} jamais reçu"));
}

/// `git <args>` dans `dir` (configuration du test), sortie coupée ; échec = panique.
fn out(dir: &Path, args: &[&str]) -> String {
    let config = dir
        .ancestors()
        .map(|a| a.join("gitconfig"))
        .find(|c| c.is_file())
        .unwrap();
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("HOME", config.parent().unwrap())
        .env_remove("XDG_CONFIG_HOME")
        .env("GIT_CONFIG_GLOBAL", &config)
        .env_remove("GIT_AUTHOR_DATE")
        .env_remove("GIT_COMMITTER_DATE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} : {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Commit vide `message` dans `dir` ; son sha.
fn commit(dir: &Path, message: &str) -> String {
    common::git(
        dir,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "--no-verify",
            "-m",
            message,
        ],
    );
    out(dir, &["rev-parse", "HEAD"])
}

fn hex(sha: &[u8]) -> String {
    sha.iter().map(|b| format!("{b:02x}")).collect()
}

fn open_req(ws: &str, filter: v1::GraphFilter) -> v1::GitGraphOpen {
    v1::GitGraphOpen {
        workspace_id: ws.into(),
        filter: Some(filter),
    }
}

/// Attend la fin du flux du graphe `id` ; sa dernière page d'une ligne.
async fn complete(conn: &Connection, id: &str) -> v1::GraphRows {
    let deadline = Instant::now() + WAIT;
    loop {
        let page = conn.git_graph_rows(id, 0, 1).await.unwrap();
        if page.complete {
            return page;
        }
        assert!(Instant::now() < deadline, "flux jamais fini");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Graphe de `ws` ouvert et lu jusqu'au bout : ses infos, puis le sha de chaque ligne, page de 300 par page.
async fn read_all(
    conn: &Connection,
    ws: &str,
    filter: v1::GraphFilter,
) -> (v1::GraphInfo, Vec<String>) {
    let info = conn.git_graph_open(open_req(ws, filter)).await.unwrap();
    complete(conn, &info.graph_id).await;
    let mut shas = Vec::new();
    loop {
        let page = conn
            .git_graph_rows(&info.graph_id, shas.len() as u32, 300)
            .await
            .unwrap();
        assert!(page.rows.len() <= 300);
        if page.rows.is_empty() {
            assert_eq!(shas.len(), page.ready as usize);
            break;
        }
        shas.extend(page.rows.iter().map(|r| hex(&r.sha)));
    }
    (info, shas)
}

/// Dépôt de 1 000 commits sur 5 branches : les pages de 300 mises bout à bout sont la sortie de la commande
/// du flux lancée à part ; le flux finit.
#[tokio::test]
async fn pages_concat_to_full_stream() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let head = out(&repo, &["rev-parse", "HEAD"]);
    let mut stream = linear_commits("main", 200, Some(&head), 0);
    for (i, from) in [":50", ":100", ":150", ":200"].iter().enumerate() {
        stream.push_str(&linear_commits(
            &format!("b{i}"),
            200,
            Some(from),
            200 * (i + 1),
        ));
    }
    fast_import(&repo, &stream);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let (info, shas) = read_all(&conn, &a.ws, Default::default()).await;
    assert_eq!(info.object_format, "sha1");
    assert!(info.error.is_none());
    let tip = out(&repo, &["rev-parse", "HEAD"]);
    let wanted = out(
        &repo,
        &["log", "--format=%H", "--branches", "--topo-order", &tip],
    );
    let wanted: Vec<&str> = wanted.lines().collect();
    assert_eq!(wanted.len(), 1001);
    assert_eq!(shas, wanted);
}

/// Portée par défaut : branches locales, l'amont de `main`, la base `origin/dev` et le HEAD détaché d'un
/// espace lié ; ni la branche distante non suivie ni les tags hors des branches. « Distants » coché : la
/// branche distante y est. Le distant (`file://`) a trois branches, sans `origin/HEAD`.
#[tokio::test]
async fn default_scope_starting_points() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    common::git(
        &root,
        &["init", "-q", "--bare", "-b", "main", "distant.git"],
    );
    let url = format!("file://{}", root.join("distant.git").display());
    common::git(&repo, &["remote", "add", "origin", &url]);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    common::git(&root, &["clone", "-q", &url, "autre"]);
    let other = root.join("autre");
    let upstream = commit(&other, "amont");
    common::git(&other, &["push", "-q", "origin", "main"]);
    common::git(&other, &["switch", "-q", "-c", "dev"]);
    let dev = commit(&other, "dev");
    common::git(&other, &["switch", "-q", "--orphan", "x"]);
    let x = commit(&other, "x");
    common::git(&other, &["push", "-q", "origin", "dev", "x"]);
    common::git(&repo, &["fetch", "-q", "origin"]);
    let tree = out(&repo, &["rev-parse", "HEAD^{tree}"]);
    let mut tags = Vec::new();
    for t in ["t1", "t2"] {
        let sha = out(&repo, &["commit-tree", "-m", t, &tree]);
        common::git(&repo, &["tag", t, &sha]);
        tags.push(sha);
    }
    let linked = root.join("lie");
    common::git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            linked.to_str().unwrap(),
        ],
    );
    let detached = commit(&linked, "détaché");
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    ws_at(&conn, &linked).await;
    let base = v1::WorkspaceUpdate {
        workspace_id: a.ws.clone(),
        base_ref: Some("origin/dev".into()),
        ..Default::default()
    };
    conn.workspace_update(base).await.unwrap();
    let (info, shas) = read_all(&conn, &a.ws, Default::default()).await;
    for (name, sha) in [
        ("détaché", &detached),
        ("origin/dev", &dev),
        ("amont", &upstream),
    ] {
        assert!(shas.contains(sha), "{name} absent de la portée par défaut");
    }
    assert!(!shas.contains(&x), "branche distante non suivie lue");
    assert!(
        tags.iter().all(|t| !shas.contains(t)),
        "tag hors des branches lu"
    );
    assert_eq!((info.remote_refs, info.tags), (3, 2));
    assert!(!info.slow);
    let remotes = v1::GraphFilter {
        remotes: true,
        ..Default::default()
    };
    let (_, shas) = read_all(&conn, &a.ws, remotes).await;
    assert!(
        shas.contains(&x),
        "« Distants » coché : branche distante absente"
    );
    assert!(tags.iter().all(|t| !shas.contains(t)));
}

/// Dépôt SHA-256 : `object_format` et sha de 32 octets.
#[tokio::test]
async fn sha256_repo() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    common::test_git::isolated_env(&root);
    let repo = root.join("long");
    std::fs::create_dir(&repo).unwrap();
    common::git(
        &repo,
        &["init", "-q", "--object-format=sha256", "-b", "main"],
    );
    let sha = commit(&repo, "un");
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let (info, shas) = read_all(&conn, &a.ws, Default::default()).await;
    assert_eq!(info.object_format, "sha256");
    assert_eq!(shas, [sha]);
    let page = conn.git_graph_rows(&info.graph_id, 0, 1).await.unwrap();
    assert_eq!(page.rows[0].sha.len(), 32);
}

/// Attend que le graphe `id` passe à la génération `g` (chaque `GitChanged{graph}` relu) ; sa première page.
async fn generation(
    conn: &Connection,
    events: &mut broadcast::Receiver<v1::Event>,
    checkout: &str,
    id: &str,
    g: u64,
) -> v1::GraphRows {
    loop {
        let page = conn.git_graph_rows(id, 0, 300).await.unwrap();
        if page.generation >= g {
            return page;
        }
        git_changed(events, "graph", checkout).await;
    }
}

/// Un commit fait au terminal : `GitChanged{graph}`, génération + 1 dont la première ligne est ce commit.
#[tokio::test]
async fn stale_generation_pages_marked() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    commit(&repo, "deux");
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    let before = complete(&conn, &info.graph_id).await;
    assert_eq!(before.generation, 1);
    let new = commit(&repo, "nouveau");
    let after = generation(&conn, &mut events, &a.checkout, &info.graph_id, 2).await;
    assert_eq!(after.generation, 2);
    assert_eq!(hex(&after.rows[0].sha), new);
    assert_eq!(after.rows.len(), 3);
    // Le même graphe, rouvert : la génération nouvelle.
    let reopened = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    assert_eq!((reopened.graph_id, reopened.generation), (info.graph_id, 2));
}

/// Script exécutable `path` qui touche `witness` (et rend `body`).
fn script(path: &Path, witness: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let text = format!("#!/bin/sh\ntouch '{}'\n{body}\n", witness.display());
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Dépôt « d'archive » à `core.fsmonitor` local, et dont la configuration demande de vérifier les
/// signatures (`log.showSignature`, `gpg.program` local) sur un commit signé : ouverture et flux complets,
/// non approuvé puis approuvé, sans qu'aucune commande du dépôt tourne.
#[tokio::test]
async fn background_graph_runs_no_local_command() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let witness = root.join("témoin");
    // Signe sans gpg (statut attendu par git), et touche le témoin à toute vérification.
    let signer = root.join("signe");
    let sign = "case \"$*\" in *--verify*) exit 1;; esac\ncat >/dev/null\n\
        echo '[GNUPG:] SIG_CREATED D 1 8 00 1700000000 X' >&2\n\
        printf -- '-----BEGIN PGP SIGNATURE-----\\n\\nx\\n-----END PGP SIGNATURE-----\\n'";
    script(&signer, &root.join("signé"), sign);
    common::git(&repo, &["config", "gpg.program", signer.to_str().unwrap()]);
    common::git(
        &repo,
        &["commit", "-q", "--allow-empty", "-S", "-m", "signé"],
    );
    std::fs::remove_file(root.join("signé")).unwrap();
    let verifier = root.join("vérifie");
    script(&verifier, &witness, "exit 1");
    common::git(
        &repo,
        &["config", "gpg.program", verifier.to_str().unwrap()],
    );
    common::git(&repo, &["config", "log.showSignature", "true"]);
    script(&repo.join("fsm"), &witness, "exit 1");
    common::git(&repo, &["config", "core.fsmonitor", "./fsm"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let (info, shas) = read_all(&conn, &a.ws, Default::default()).await;
    assert!(info.error.is_none(), "{:?}", info.error);
    assert_eq!(shas.len(), 2);
    assert!(!witness.exists(), "commande du dépôt lancée, non approuvé");
    conn.git_status_get(&a.ws).await.unwrap();
    approve(&conn, &a).await;
    let date = v1::GraphFilter {
        date_order: true,
        ..Default::default()
    };
    let (info, shas) = read_all(&conn, &a.ws, date).await;
    assert!(info.error.is_none(), "{:?}", info.error);
    assert_eq!(shas.len(), 2);
    assert!(
        !witness.exists(),
        "signature vérifiée par le graphe, approuvé"
    );
}

/// `base_ref` introuvable : sautée, le graphe s'ouvre sans erreur.
#[tokio::test]
async fn missing_base_ref_is_skipped() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let base = v1::WorkspaceUpdate {
        workspace_id: a.ws.clone(),
        base_ref: Some("origin/disparu".into()),
        ..Default::default()
    };
    conn.workspace_update(base).await.unwrap();
    let (info, shas) = read_all(&conn, &a.ws, Default::default()).await;
    assert!(info.error.is_none(), "{:?}", info.error);
    assert_eq!(shas, [out(&repo, &["rev-parse", "HEAD"])]);
}

/// Un espace sur une branche orpheline sans commit : sauté, le graphe s'ouvre (depuis lui aussi).
#[tokio::test]
async fn unborn_workspace_is_skipped() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let linked = root.join("vide");
    common::git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            linked.to_str().unwrap(),
        ],
    );
    common::git(&linked, &["checkout", "-q", "--orphan", "orpheline"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let unborn = ws_at(&conn, &linked).await;
    for ws in [&a.ws, &unborn] {
        let (info, shas) = read_all(&conn, ws, Default::default()).await;
        assert!(info.error.is_none(), "{:?}", info.error);
        assert_eq!(shas.len(), 1);
    }
}

/// Un dépôt étranger met `\x1f` dans un nom, un courriel et un sujet : les champs restent à leur place.
#[tokio::test]
async fn separator_inside_fields() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let author = "a\x1fb <e\x1f@x>";
    common::git(
        &repo,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "--author",
            author,
            "-m",
            "su\x1fbj",
        ],
    );
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let (info, shas) = read_all(&conn, &a.ws, Default::default()).await;
    assert!(info.error.is_none(), "{:?}", info.error);
    assert_eq!(shas.len(), 2);
    let page = conn.git_graph_rows(&info.graph_id, 0, 1).await.unwrap();
    let row = &page.rows[0];
    assert_eq!(
        (row.author.as_str(), row.subject.as_str()),
        ("a\x1fb", "su\x1fbj")
    );
    assert_eq!(row.parents, [1]);
}

/// `git init` sans commit : un graphe vide, fini, sans erreur.
#[tokio::test]
async fn empty_repo_opens_empty() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    common::test_git::isolated_env(&root);
    let repo = root.join("vide");
    std::fs::create_dir(&repo).unwrap();
    common::git(&repo, &["init", "-q", "-b", "main"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    let page = complete(&conn, &info.graph_id).await;
    assert_eq!((page.ready, page.rows.len()), (0, 0));
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    assert!(info.complete && info.error.is_none(), "{:?}", info.error);
}

/// Une récupération qui ne déplace qu'une branche distante non suivie, « Distants » décoché : aucune
/// génération de plus ; le commit local qui suit en donne exactement une.
#[tokio::test]
async fn fetch_of_unchecked_remotes_does_not_restream() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    common::git(
        &root,
        &["init", "-q", "--bare", "-b", "main", "distant.git"],
    );
    let url = format!("file://{}", root.join("distant.git").display());
    common::git(&repo, &["remote", "add", "origin", &url]);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    common::git(&root, &["clone", "-q", &url, "autre"]);
    let other = root.join("autre");
    common::git(&other, &["switch", "-q", "-c", "x"]);
    commit(&other, "x1");
    common::git(&other, &["push", "-q", "origin", "x"]);
    common::git(&repo, &["fetch", "-q", "origin"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    let g0 = complete(&conn, &info.graph_id).await.generation;
    commit(&other, "x2");
    common::git(&other, &["push", "-q", "origin", "x"]);
    common::git(&repo, &["fetch", "-q", "origin"]);
    git_changed(&mut events, "refs", &a.checkout).await;
    let local = commit(&repo, "local");
    let deadline = Instant::now() + WAIT;
    let page = loop {
        let page = generation(&conn, &mut events, &a.checkout, &info.graph_id, g0 + 1).await;
        if hex(&page.rows[0].sha) == local {
            break page;
        }
        assert!(Instant::now() < deadline, "commit local jamais lu");
        git_changed(&mut events, "graph", &a.checkout).await;
    };
    assert_eq!(page.generation, g0 + 1, "relu pour un distant non coché");
}

/// Arrêt pendant un flux de 100 000 commits : le démon sort dans le budget, son `git log` tué.
#[tokio::test]
async fn shutdown_during_graph_stream() {
    use std::os::unix::fs::PermissionsExt;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let head = out(&repo, &["rev-parse", "HEAD"]);
    fast_import(&repo, &linear_commits("main", 100_000, Some(&head), 0));
    // `git` qui note le PID de chaque `git log -z` avant de devenir le vrai git.
    let bin = root.join("bin");
    std::fs::create_dir(&bin).unwrap();
    let pids = root.join("pids");
    let real = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    let wrapper = format!(
        "#!/bin/sh\ncase \" $* \" in *\" log -z \"*) echo $$ >> '{}';; esac\nexec '{}' \"$@\"\n",
        pids.display(),
        real.trim()
    );
    std::fs::write(bin.join("git"), wrapper).unwrap();
    std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let path: PathBuf = path.into();
    let env = [("PATH", OsStr::new(&path))];
    let conn = home.desktop_git_with(&env).await;
    let a = added(&conn, &repo).await;
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    assert!(!info.complete, "flux déjà fini : rien à interrompre");
    let pid: i32 = std::fs::read_to_string(&pids)
        .unwrap()
        .lines()
        .last()
        .unwrap()
        .parse()
        .unwrap();
    let at = Instant::now();
    conn.shutdown().await.unwrap();
    let daemon = home.daemon.as_mut().unwrap();
    while daemon.0.try_wait().unwrap().is_none() {
        assert!(
            at.elapsed() < Duration::from_secs(4),
            "démon retenu par le flux"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // SAFETY: `kill(2)` sans signal ne fait que tester l'existence du processus.
    let alive = || unsafe { libc::kill(pid, 0) } == 0;
    let deadline = Instant::now() + WAIT;
    while alive() {
        assert!(
            Instant::now() < deadline,
            "git log vit après l'arrêt du démon"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// `git` en tête du `PATH` du démon : `body` (shell) tourne à chaque appel, puis le vrai git. Le dossier
/// `bin` à mettre devant le `PATH`.
fn fake_git(root: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let real = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    let wrapper = format!("#!/bin/sh\n{body}\nexec '{}' \"$@\"\n", real.trim());
    std::fs::write(bin.join("git"), wrapper).unwrap();
    std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    PathBuf::from(path)
}

/// 50 000 tags aux noms de 200 caractères, un par commit : la table des références plafonnée, le graphe
/// s'ouvre (jamais `too_large`) et dit `truncated`.
#[tokio::test]
async fn many_long_tags_open() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let head = out(&repo, &["rev-parse", "HEAD"]);
    let mut stream = linear_commits("main", 50_000, Some(&head), 0);
    let long = "t".repeat(200);
    for mark in 1..=50_000 {
        stream.push_str(&format!("reset refs/tags/{long}{mark}\nfrom :{mark}\n\n"));
    }
    fast_import(&repo, &stream);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    complete(&conn, &info.graph_id).await;
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .expect("GraphInfo sous la trame");
    assert!(info.truncated, "table pleine non signalée");
    assert!(!info.refs.is_empty());
    assert_eq!(info.ready, 50_001);
}

/// Pendant une relance (bloquée 3 s par un faux git), une page sert encore l'ancienne génération ; la
/// nouvelle la remplace à la fin.
#[tokio::test]
async fn old_generation_served_during_restream() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let old = commit(&repo, "deux");
    let (calls, started) = (root.join("appels"), root.join("relance"));
    let body = format!(
        "case \" $* \" in *\" log -z \"*) echo x >> '{c}'\n  if [ $(wc -l < '{c}') -ge 2 ]; then touch '{s}'; sleep 3; fi;; esac",
        c = calls.display(),
        s = started.display()
    );
    let path = fake_git(&root, &body);
    let conn = home.desktop_git_with(&[("PATH", path.as_os_str())]).await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    complete(&conn, &info.graph_id).await;
    let new = commit(&repo, "nouveau");
    let deadline = Instant::now() + WAIT;
    while !started.exists() {
        assert!(Instant::now() < deadline, "relance jamais lancée");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let during = conn.git_graph_rows(&info.graph_id, 0, 300).await.unwrap();
    assert_eq!(during.generation, 1);
    assert_eq!(
        (hex(&during.rows[0].sha), during.rows.len()),
        (old, 2),
        "ancienne génération pendant la relance"
    );
    let after = generation(&conn, &mut events, &a.checkout, &info.graph_id, 2).await;
    assert_eq!((hex(&after.rows[0].sha), after.rows.len()), (new, 3));
}

/// Un premier flux en échec (passager) n'est pas gardé : rouvrir relance un graphe neuf.
#[tokio::test]
async fn failed_first_stream_reopens() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let flag = root.join("échoué");
    let body = format!(
        "case \" $* \" in *\" log -z \"*) if [ ! -e '{f}' ]; then touch '{f}'; echo 'fatal: passager' >&2; exit 128; fi;; esac",
        f = flag.display()
    );
    let path = fake_git(&root, &body);
    let conn = home.desktop_git_with(&[("PATH", path.as_os_str())]).await;
    let a = added(&conn, &repo).await;
    let first = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    complete(&conn, &first.graph_id).await;
    assert!(flag.exists(), "le premier flux n'a pas échoué");
    let (info, shas) = read_all(&conn, &a.ws, Default::default()).await;
    assert!(info.error.is_none(), "échec gardé : {:?}", info.error);
    assert_eq!(shas.len(), 1);
}
