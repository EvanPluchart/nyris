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
    // Comme un vrai dépôt cloné : 50 000 références libres dépassent le délai git sur un runner macOS lent.
    out(&repo, &["pack-refs", "--all"]);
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

/// Sha de chaque ligne de `ws` pour `filter` ; les infos d'une réouverture une fois fini (table complète).
async fn rows_of(
    conn: &Connection,
    ws: &str,
    filter: v1::GraphFilter,
) -> (v1::GraphInfo, Vec<v1::GraphRow>) {
    let (_, shas) = read_all(conn, ws, filter.clone()).await;
    let info = conn.git_graph_open(open_req(ws, filter)).await.unwrap();
    let mut rows = Vec::new();
    while rows.len() < shas.len() {
        let page = conn
            .git_graph_rows(&info.graph_id, rows.len() as u32, 300)
            .await
            .unwrap();
        rows.extend(page.rows);
    }
    (info, rows)
}

/// `main` : c0, m1, puis la fusion de `f` (f1, f2 de Zoé) ; chaque filtre est un flux à part.
#[tokio::test]
async fn filters_open_new_streams() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let c0 = out(&repo, &["rev-parse", "HEAD"]);
    common::git(&repo, &["switch", "-q", "-c", "f"]);
    let mut theirs = Vec::new();
    for m in ["f1", "f2"] {
        let args = [
            "commit",
            "-q",
            "--allow-empty",
            "--no-verify",
            "--author",
            "Zoé [x] <z@x>",
            "-m",
            m,
        ];
        common::git(&repo, &args);
        theirs.push(out(&repo, &["rev-parse", "HEAD"]));
    }
    common::git(&repo, &["switch", "-q", "main"]);
    let m1 = commit(&repo, "m1");
    common::git(&repo, &["merge", "-q", "--no-ff", "-m", "fusion", "f"]);
    let merge = out(&repo, &["rev-parse", "HEAD"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let f = v1::GraphFilter {
        branches: vec!["refs/heads/f".into()],
        ..Default::default()
    };
    let (_, shas) = read_all(&conn, &a.ws, f).await;
    assert_eq!(shas, [theirs[1].clone(), theirs[0].clone(), c0.clone()]);
    // `f` fusionnée puis supprimée : seule la fusion la rattache encore.
    common::git(&repo, &["branch", "-q", "-d", "f"]);
    let first = v1::GraphFilter {
        first_parent: true,
        ..Default::default()
    };
    let (info, shas) = read_all(&conn, &a.ws, first).await;
    assert!(!info.flat);
    assert_eq!(shas, [merge.clone(), m1, c0], "premier parent");
    let (_, shas) = read_all(&conn, &a.ws, Default::default()).await;
    assert_eq!(shas.len(), 5, "sans filtre : la branche fusionnée aussi");
    let zoe = v1::GraphFilter {
        authors: vec!["Zoé [x]".into()],
        ..Default::default()
    };
    let (info, rows) = rows_of(&conn, &a.ws, zoe).await;
    let shas: Vec<String> = rows.iter().map(|r| hex(&r.sha)).collect();
    assert_eq!(shas, [theirs[1].clone(), theirs[0].clone()], "auteur");
    assert!(info.flat, "filtre d'auteurs : liste plate");
    assert!(rows.iter().all(|r| r.segments.is_empty() && r.lane == 0));
    let nul = v1::GraphFilter {
        authors: vec!["a\0b".into()],
        ..Default::default()
    };
    let r = conn.git_graph_open(open_req(&a.ws, nul)).await;
    assert!(
        matches!(r, Err(nyris_runtime::client::ClientError::Daemon(e)) if e.code == "invalid_argument")
    );
}

/// Deux stashes sur la base B, puis un commit : deux lignes juste au-dessus de B, `stash@{0}` en premier,
/// chacune avec sa référence `STASH` ; un stash dont la base est hors du flux n'est pas montré.
#[tokio::test]
async fn stash_row_above_base() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    std::fs::write(repo.join("f"), "un\n").unwrap();
    common::git(&repo, &["add", "f"]);
    let base = commit(&repo, "base");
    let mut stashes = Vec::new();
    for m in ["un", "deux"] {
        std::fs::write(repo.join("f"), format!("{m}\n{m}\n")).unwrap();
        common::git(&repo, &["stash", "push", "-q", "-m", m]);
        stashes.push(out(&repo, &["rev-parse", "refs/stash"]));
    }
    let after = commit(&repo, "après");
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let (info, rows) = rows_of(&conn, &a.ws, Default::default()).await;
    let shas: Vec<String> = rows.iter().map(|r| hex(&r.sha)).collect();
    assert_eq!(
        shas[..4],
        [after, stashes[1].clone(), stashes[0].clone(), base]
    );
    for (row, (n, m)) in rows[1..3].iter().zip([(0, "deux"), (1, "un")]) {
        assert_eq!(row.parents, [3], "relié à sa base seule");
        let r = &info.refs[row.refs[0] as usize];
        assert_eq!(r.kind(), v1::GraphRefKind::Stash);
        assert_eq!(r.name, format!("stash@{{{n}}}"));
        assert_eq!(r.label, format!("stash@{{{n}}}: On main: {m}"));
    }
    // Branche `f` seule, sans B : aucun stash.
    common::git(&repo, &["branch", "seule", "HEAD~2"]);
    let alone = v1::GraphFilter {
        branches: vec!["refs/heads/seule".into()],
        ..Default::default()
    };
    let (_, shas) = read_all(&conn, &a.ws, alone).await;
    assert!(
        stashes.iter().all(|s| !shas.contains(s)),
        "base hors du flux"
    );
}

/// Deux espaces : un badge `WORKSPACE` sur chaque HEAD ; chaque branche extraite porte son espace ; la
/// branche suivie est reliée à sa distante.
#[tokio::test]
async fn workspace_badges() {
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
    let linked = root.join("lie");
    common::git(
        &repo,
        &["worktree", "add", "-q", "-b", "x", linked.to_str().unwrap()],
    );
    let x = commit(&linked, "sur x");
    let main = out(&repo, &["rev-parse", "HEAD"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let lie = ws_at(&conn, &linked).await;
    let (info, rows) = rows_of(&conn, &a.ws, Default::default()).await;
    let row_of = |sha: &str| rows.iter().find(|r| hex(&r.sha) == sha).unwrap();
    let refs_of = |sha: &str| -> Vec<&v1::GraphRef> {
        row_of(sha)
            .refs
            .iter()
            .map(|&i| &info.refs[i as usize])
            .collect()
    };
    for (sha, ws) in [(&main, &a.ws), (&x, &lie)] {
        let refs = refs_of(sha);
        let badge = refs
            .iter()
            .find(|r| r.kind() == v1::GraphRefKind::Workspace)
            .unwrap_or_else(|| panic!("aucun badge sur {sha} : {refs:?}"));
        assert_eq!(&badge.workspace_id, ws);
        assert!(badge.label.starts_with("espace "), "{}", badge.label);
    }
    assert!(refs_of(&x).iter().any(|r| r.label == "espace lie"));
    let local = |name: &str| info.refs.iter().position(|r| r.name == name).unwrap();
    assert_eq!(info.refs[local("refs/heads/x")].workspace_id, lie);
    assert_eq!(info.refs[local("refs/heads/main")].workspace_id, a.ws);
    let remote = local("refs/remotes/origin/main");
    assert_eq!(
        info.refs[local("refs/heads/main")].upstream,
        remote as u32 + 1
    );
    assert_eq!(info.refs[local("refs/heads/x")].upstream, 0);
}

/// Recherche dans le code : `-S` trouve le commit qui ajoute « aiguille », et lui seul.
#[tokio::test]
async fn code_search_finds_and_cancels() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    std::fs::write(repo.join("f"), "foin\naiguille\n").unwrap();
    common::git(&repo, &["add", "f"]);
    let found = commit(&repo, "ajoute");
    commit(&repo, "autre");
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let (info, rows) = rows_of(&conn, &a.ws, Default::default()).await;
    let search = |query: &str, kind| v1::GitGraphSearch {
        graph_id: info.graph_id.clone(),
        query: query.into(),
        kind: kind as i32,
    };
    let code = v1::GraphSearchKind::Code;
    let m = conn
        .git_graph_search(search("aiguille", code))
        .await
        .unwrap();
    let at = rows.iter().position(|r| hex(&r.sha) == found).unwrap() as u32;
    assert_eq!((m.rows, m.truncated), (vec![at], false));
    let m = conn.git_graph_search(search("", code)).await.unwrap();
    assert!(m.rows.is_empty());
    // Texte, sha, auteurs : sur les lignes chargées.
    let text = v1::GraphSearchKind::Text;
    let m = conn.git_graph_search(search("AJOUTE", text)).await.unwrap();
    assert_eq!(m.rows, [at]);
    let m = conn
        .git_graph_search(search(&found[..7], v1::GraphSearchKind::Sha))
        .await
        .unwrap();
    assert_eq!(m.rows, [at]);
    let m = conn
        .git_graph_search(search("nyris", v1::GraphSearchKind::Authors))
        .await
        .unwrap();
    assert_eq!(m.authors, ["Nyris Test"]);
    let gone = v1::GitGraphSearch {
        graph_id: "nul".into(),
        ..Default::default()
    };
    let r = conn.git_graph_search(gone).await;
    assert!(
        matches!(r, Err(nyris_runtime::client::ClientError::Daemon(e)) if e.code == "not_found")
    );
}

/// Une recherche `CODE` bloquée (faux git qui dort sur `-S`) : la suivante la fait répondre `cancelled`,
/// et son processus est tué.
#[tokio::test]
async fn code_search_cancelled_by_next() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let (started, pid) = (root.join("bloqué"), root.join("pid"));
    let body = format!(
        "case \" $* \" in *\" -Saiguille \"*) echo $$ > '{p}'; touch '{s}'; exec sleep 30;; esac",
        p = pid.display(),
        s = started.display()
    );
    let path = fake_git(&root, &body);
    let conn = home.desktop_git_with(&[("PATH", path.as_os_str())]).await;
    let a = added(&conn, &repo).await;
    let (info, _) = read_all(&conn, &a.ws, Default::default()).await;
    let search = |query: &str| v1::GitGraphSearch {
        graph_id: info.graph_id.clone(),
        query: query.into(),
        kind: v1::GraphSearchKind::Code as i32,
    };
    let blocked = conn.git_graph_search(search("aiguille"));
    let next = async {
        let deadline = Instant::now() + WAIT;
        while !started.exists() {
            assert!(Instant::now() < deadline, "recherche jamais lancée");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        conn.git_graph_search(search("autre")).await
    };
    let (blocked, next) = timeout(WAIT, async { tokio::join!(blocked, next) })
        .await
        .expect("recherche bloquée jamais annulée");
    assert!(next.unwrap().rows.is_empty());
    assert!(
        matches!(blocked, Err(nyris_runtime::client::ClientError::Daemon(e)) if e.code == "cancelled")
    );
    let pid: i32 = std::fs::read_to_string(&pid)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    // SAFETY: `kill(2)` sans signal ne fait que tester l'existence du processus.
    let alive = || unsafe { libc::kill(pid, 0) } == 0;
    let deadline = Instant::now() + WAIT;
    while alive() {
        assert!(Instant::now() < deadline, "git -S vit après l'annulation");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// 2 100 branches distantes, « Distants » coché : `slow`, et l'ouverture répond quand même.
#[tokio::test]
async fn slow_flag_over_2000_tips() {
    use std::io::Write;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let head = out(&repo, &["rev-parse", "HEAD"]);
    let input: String = (0..2100)
        .map(|i| format!("create refs/remotes/origin/b{i} {head}\n"))
        .collect();
    let config = root.join("gitconfig");
    let mut child = Command::new("git")
        .args(["update-ref", "--stdin"])
        .current_dir(&repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("HOME", &root)
        .env_remove("XDG_CONFIG_HOME")
        .env("GIT_CONFIG_GLOBAL", &config)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let remotes = v1::GraphFilter {
        remotes: true,
        ..Default::default()
    };
    let info = timeout(WAIT, conn.git_graph_open(open_req(&a.ws, remotes)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(info.remote_refs, 2100);
    assert!(info.slow);
    let (info, _) = read_all(&conn, &a.ws, Default::default()).await;
    assert!(!info.slow, "« Distants » décoché");
}

/// Commit signé, `gpg.program` local (non approuvé) qui écrit un témoin : `GitCommitGet` répond (`%G?`
/// sans vérification locale), aucun témoin.
#[tokio::test]
async fn commit_get_never_runs_local_gpg() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let witness = root.join("témoin");
    let signer = root.join("signe");
    let sign = "case \"$*\" in *--verify*) exit 1;; esac\ncat >/dev/null\n\
        echo '[GNUPG:] SIG_CREATED D 1 8 00 1700000000 X' >&2\n\
        printf -- '-----BEGIN PGP SIGNATURE-----\\n\\nx\\n-----END PGP SIGNATURE-----\\n'";
    script(&signer, &root.join("signé"), sign);
    common::git(&repo, &["config", "gpg.program", signer.to_str().unwrap()]);
    std::fs::write(repo.join("f"), "un\n").unwrap();
    common::git(&repo, &["add", "f"]);
    common::git(&repo, &["commit", "-q", "-S", "-m", "signé\n\ncorps"]);
    let sha = out(&repo, &["rev-parse", "HEAD"]);
    script(&repo.join("gpg"), &witness, "exit 1");
    common::git(&repo, &["config", "gpg.program", "./gpg"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let req = v1::GitCommitGet {
        workspace_id: a.ws.clone(),
        sha: sha.clone(),
    };
    let d = conn.git_commit_get(req.clone()).await.unwrap();
    assert!(!witness.exists(), "gpg du dépôt lancé, non approuvé");
    assert_eq!(d.sha, sha);
    assert_eq!(d.message, "signé\n\ncorps");
    assert_eq!(d.parents.len(), 1);
    let files: Vec<(&str, &str, u32)> = d
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.status.as_str(), f.added))
        .collect();
    assert_eq!(files, [("f", "A", 1)]);
    // Racine (même arbre, sans parent) : comparée à l'arbre vide.
    let tree = out(&repo, &["rev-parse", "HEAD^{tree}"]);
    let racine = out(&repo, &["commit-tree", &tree, "-m", "racine"]);
    let root_req = v1::GitCommitGet {
        sha: racine,
        ..req.clone()
    };
    let d = conn.git_commit_get(root_req).await.unwrap();
    assert!(d.parents.is_empty());
    let files: Vec<(&str, &str, u32)> = d
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.status.as_str(), f.added))
        .collect();
    assert_eq!(files, [("f", "A", 1)], "racine");
    let bad = v1::GitCommitGet {
        sha: "HEAD".into(),
        ..req
    };
    let r = conn.git_commit_get(bad).await;
    assert!(
        matches!(r, Err(nyris_runtime::client::ClientError::Daemon(e)) if e.code == "invalid_argument")
    );
}

/// Un faux git rend un message et des listes de fichiers de dizaines de Mio : `GitCommitGet` ne lit que ses
/// bornes (64 Kio de message, 5 000 fichiers) et lâche git avant la fin de sa sortie.
#[tokio::test]
async fn commit_get_reads_bounded() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let sha = out(&repo, &["rev-parse", "HEAD"]);
    let done = root.join("fini");
    let body = format!(
        r#"for last; do :; done
case " $* " in
*" log -1 "*"%x00%B "*) printf '%s|' "$last" "" A a@x 1 C c@x 2 N | tr '|' '\000'; yes m | head -c 50000000 && touch '{d}.log'; exit 0;;
*" diff-tree "*" --numstat "*) yes "$(printf '1\t0\tf')" | head -n 3000000 | tr '\n' '\000' && touch '{d}.num'; exit 0;;
*" diff-tree "*" --name-status "*) yes "$(printf 'A\tf')" | head -n 3000000 | tr '\t\n' '\000\000' && touch '{d}.st'; exit 0;;
esac"#,
        d = done.display()
    );
    let path = fake_git(&root, &body);
    let conn = home.desktop_git_with(&[("PATH", path.as_os_str())]).await;
    let a = added(&conn, &repo).await;
    let req = v1::GitCommitGet {
        workspace_id: a.ws.clone(),
        sha,
    };
    let d = conn.git_commit_get(req).await.unwrap();
    assert!(
        d.message.len() <= 64 << 10 && d.message.len() > 60 << 10,
        "{}",
        d.message.len()
    );
    assert_eq!((d.files.len(), d.files_truncated), (5000, true));
    tokio::time::sleep(Duration::from_secs(2)).await;
    for end in ["log", "num", "st"] {
        let marker = root.join(format!("fini.{end}"));
        assert!(!marker.exists(), "sortie {end} lue jusqu'au bout");
    }
}

/// Dépôt non approuvé qui pose son `gpg.ssh.allowedSignersFile` : la signature SSH n'est pas vérifiée
/// (`signature` vide, « non vérifiée »), jamais `G` ; approuvé, comme le terminal.
#[tokio::test]
async fn unapproved_signature_unverified() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let key = root.join("clé");
    let made = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", ""])
        .arg("-f")
        .arg(&key)
        .status()
        .unwrap();
    assert!(made.success());
    let signing = format!("user.signingkey={}", key.display());
    common::git(
        &repo,
        &[
            "-c",
            "gpg.format=ssh",
            "-c",
            &signing,
            "commit",
            "-q",
            "--allow-empty",
            "-S",
            "-m",
            "signé",
        ],
    );
    let email = out(&repo, &["log", "-1", "--format=%ce"]);
    let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    std::fs::write(repo.join("permis"), format!("{email} {public}")).unwrap();
    common::git(&repo, &["config", "gpg.ssh.allowedSignersFile", "permis"]);
    assert_eq!(
        out(&repo, &["log", "-1", "--format=%G?"]),
        "G",
        "banc : signature bonne"
    );
    let sha = out(&repo, &["rev-parse", "HEAD"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let req = v1::GitCommitGet {
        workspace_id: a.ws.clone(),
        sha,
    };
    let d = conn.git_commit_get(req.clone()).await.unwrap();
    assert_eq!(
        d.signature, "",
        "signature vérifiée par la configuration du dépôt"
    );
    conn.git_status_get(&a.ws).await.unwrap();
    approve(&conn, &a).await;
    let d = conn.git_commit_get(req).await.unwrap();
    assert_eq!(d.signature, "G", "approuvé : comme le terminal");
}

/// `diff.renameLimit=0` du dépôt (illimité : détection inexacte en O(n²)) : le détail passe sa propre borne
/// (`-l1000`) à chaque `diff-tree`.
#[tokio::test]
async fn commit_get_caps_rename_detection() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    common::git(&repo, &["config", "diff.renameLimit", "0"]);
    let calls = root.join("appels");
    let body = format!(
        "case \" $* \" in *\" diff-tree \"*) echo \"$*\" >> '{}';; esac",
        calls.display()
    );
    let path = fake_git(&root, &body);
    let conn = home.desktop_git_with(&[("PATH", path.as_os_str())]).await;
    let a = added(&conn, &repo).await;
    let req = v1::GitCommitGet {
        workspace_id: a.ws.clone(),
        sha: out(&repo, &["rev-parse", "HEAD"]),
    };
    conn.git_commit_get(req).await.unwrap();
    let calls = std::fs::read_to_string(&calls).unwrap();
    assert_eq!(calls.lines().count(), 2, "{calls}");
    for call in calls.lines() {
        assert!(call.split(' ').any(|a| a == "-l1000"), "{call}");
    }
}

/// Une recherche `CODE` bloquée (faux git qui rend un sha puis dort sur `-S`) et que rien n'annule rend au
/// bout de `GIT_TIMEOUT` (15 s) ce qu'elle a trouvé, `truncated` (opération longue), et son git est tué.
#[tokio::test]
async fn code_search_times_out() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let pid = root.join("pid");
    let head = out(&repo, &["rev-parse", "HEAD"]);
    let body = format!(
        "case \" $* \" in *\" -Saiguille \"*) echo $$ > '{}'; printf '{head}\\000'; exec sleep 60;; esac",
        pid.display()
    );
    let path = fake_git(&root, &body);
    let conn = home.desktop_git_with(&[("PATH", path.as_os_str())]).await;
    let a = added(&conn, &repo).await;
    let (info, _) = read_all(&conn, &a.ws, Default::default()).await;
    let search = v1::GitGraphSearch {
        graph_id: info.graph_id.clone(),
        query: "aiguille".into(),
        kind: v1::GraphSearchKind::Code as i32,
    };
    let at = Instant::now();
    let r = timeout(Duration::from_secs(30), conn.git_graph_search(search))
        .await
        .expect("recherche jamais bornée");
    let m = r.expect("résultats partiels, pas une erreur");
    assert_eq!((m.rows, m.truncated), (vec![0], true));
    assert!(
        at.elapsed() >= Duration::from_secs(14),
        "{:?}",
        at.elapsed()
    );
    let pid: i32 = std::fs::read_to_string(&pid)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    // SAFETY: `kill(2)` sans signal ne fait que tester l'existence du processus.
    let alive = || unsafe { libc::kill(pid, 0) } == 0;
    let deadline = Instant::now() + WAIT;
    while alive() {
        assert!(Instant::now() < deadline, "git -S vit après le délai");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// Tâche 4 : aperçu de fusion, « Accélérer le graphe », noms complets.

/// Issue de l'opération `op`.
async fn outcome(
    events: &mut broadcast::Receiver<v1::Event>,
    op: &str,
) -> Result<v1::OperationResult, v1::Error> {
    let done = timeout(WAIT, async {
        loop {
            if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                && d.op_id == op
            {
                return d.outcome;
            }
        }
    });
    match done.await.expect("opération jamais finie") {
        Some(v1::operation_done::Outcome::Result(r)) => Ok(r),
        Some(v1::operation_done::Outcome::Error(e)) => Err(e),
        None => panic!("issue vide"),
    }
}

fn ref_req(ws: &str, kind: v1::GitRefKind, name: &str, target: &str) -> v1::GitRefOp {
    v1::GitRefOp {
        workspace_id: ws.into(),
        kind: kind.into(),
        name: name.into(),
        target: target.into(),
        ..Default::default()
    }
}

/// Opération de références lancée et finie ; un refus immédiat rendu tel quel.
async fn ref_op(
    conn: &Connection,
    events: &mut broadcast::Receiver<v1::Event>,
    req: v1::GitRefOp,
) -> Result<v1::OperationResult, v1::Error> {
    match conn.git_ref_op(req).await {
        Ok(op) => outcome(events, &op).await,
        Err(nyris_runtime::client::ClientError::Daemon(e)) => Err(e),
        Err(e) => panic!("{e:?}"),
    }
}

fn daemon_code<T: std::fmt::Debug>(r: Result<T, nyris_runtime::client::ClientError>) -> String {
    match r {
        Err(nyris_runtime::client::ClientError::Daemon(e)) => e.code,
        other => panic!("refus attendu : {other:?}"),
    }
}

/// `f` vaut `text` dans un nouveau commit de `repo`.
fn commit_file(repo: &Path, name: &str, text: &str, message: &str) {
    std::fs::write(repo.join(name), text).unwrap();
    common::git(repo, &["add", name]);
    common::git(repo, &["commit", "-q", "--no-verify", "-m", message]);
}

/// Base `f = un`, puis `main` : `f = deux` ; `x` : `f = trois` ; `propre` : un autre fichier. HEAD sur `main`.
fn diverged(repo: &Path) {
    commit_file(repo, "f", "un\n", "base");
    common::git(repo, &["branch", "x"]);
    common::git(repo, &["branch", "propre"]);
    commit_file(repo, "f", "deux\n", "main");
    common::git(repo, &["switch", "-q", "x"]);
    commit_file(repo, "f", "trois\n", "x");
    common::git(repo, &["switch", "-q", "propre"]);
    commit_file(repo, "g", "autre\n", "propre");
    common::git(repo, &["switch", "-q", "main"]);
}

fn preview_req(ws: &str, ours: &str, theirs: &str) -> v1::GitMergePreview {
    v1::GitMergePreview {
        workspace_id: ws.into(),
        ours: ours.into(),
        theirs: theirs.into(),
    }
}

/// Sans conflit : `clean` ; même fichier changé des deux côtés : `conflicted == ["f"]` ; noms courts refusés.
#[tokio::test]
async fn merge_preview_clean_and_conflicts() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    diverged(&repo);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let p = conn
        .git_merge_preview(preview_req(&a.ws, "refs/heads/main", "refs/heads/propre"))
        .await
        .unwrap();
    assert!(p.clean && p.conflicted.is_empty(), "{p:?}");
    let x = out(&repo, &["rev-parse", "x"]);
    let p = conn
        .git_merge_preview(preview_req(&a.ws, "refs/heads/main", &x))
        .await
        .unwrap();
    assert!(!p.clean);
    assert_eq!(p.conflicted, ["f"]);
    for (ours, theirs) in [("main", "refs/heads/x"), ("refs/heads/main", "--output=z")] {
        let r = conn
            .git_merge_preview(preview_req(&a.ws, ours, theirs))
            .await;
        assert_eq!(daemon_code(r), "invalid_argument", "{ours} {theirs}");
    }
}

/// Plus de 5000 chemins en conflit (faux `merge-tree` qui en rend 5001) : 5000 gardés, `truncated`.
#[tokio::test]
async fn merge_preview_truncates_conflicts() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let body = "case \" $* \" in *\" merge-tree \"*) printf 'abc\\000'; i=0; \
        while [ $i -le 5000 ]; do printf 'p%d\\000' $i; i=$((i+1)); done; exit 1;; esac";
    let path = fake_git(&root, body);
    let conn = home.desktop_git_with(&[("PATH", path.as_os_str())]).await;
    let a = added(&conn, &repo).await;
    let p = conn
        .git_merge_preview(preview_req(&a.ws, "refs/heads/main", "refs/heads/main"))
        .await
        .unwrap();
    assert!(!p.clean);
    assert_eq!((p.conflicted.len(), p.truncated), (5000, true));
}

/// La quarantaine (et son dossier parent) est privée : 0700.
#[tokio::test]
async fn quarantine_is_private() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let modes = root.join("modes");
    let body = format!(
        "case \" $* \" in *\" merge-tree \"*) ls -ld \"$GIT_OBJECT_DIRECTORY\" \"$GIT_OBJECT_DIRECTORY/..\" >> '{}';; esac",
        modes.display()
    );
    let path = fake_git(&root, &body);
    let conn = home.desktop_git_with(&[("PATH", path.as_os_str())]).await;
    let a = added(&conn, &repo).await;
    conn.git_merge_preview(preview_req(&a.ws, "refs/heads/main", "refs/heads/main"))
        .await
        .unwrap();
    let modes = std::fs::read_to_string(&modes).unwrap();
    assert_eq!(modes.lines().count(), 2, "{modes}");
    for line in modes.lines() {
        assert!(line.starts_with("drwx------"), "{line}");
    }
}

/// L'aperçu n'écrit aucun objet dans le dépôt (`count-objects -v` identique) et ne laisse aucune quarantaine.
#[tokio::test]
async fn quarantine_leaves_no_object() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    diverged(&repo);
    let before = out(&repo, &["count-objects", "-v"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let p = conn
        .git_merge_preview(preview_req(&a.ws, "refs/heads/main", "refs/heads/x"))
        .await
        .unwrap();
    assert_eq!(p.conflicted, ["f"]);
    assert_eq!(out(&repo, &["count-objects", "-v"]), before);
    let quarantine = home.paths.data_dir.join("git").join("quarantine");
    let left: Vec<_> = std::fs::read_dir(&quarantine)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
}

/// Pilote de fusion local non approuvé (`merge.x.driver`, `.gitattributes` `f merge=x`) sur un vrai conflit :
/// `merge_preview_unavailable`, le pilote ne tourne pas ; le même `merge-tree` au terminal le lance.
#[tokio::test]
async fn unapproved_driver_makes_preview_unavailable() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    commit_file(&repo, ".gitattributes", "f merge=x\n", "attributs");
    diverged(&repo);
    let witness = root.join("témoin");
    let driver = root.join("drv");
    script(&driver, &witness, "exit 1");
    let value = format!("{} %O %A %B", driver.display());
    common::git(&repo, &["config", "merge.x.driver", &value]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let r = conn
        .git_merge_preview(preview_req(&a.ws, "refs/heads/main", "refs/heads/x"))
        .await;
    assert_eq!(daemon_code(r), "merge_preview_unavailable");
    assert!(!witness.exists(), "pilote du dépôt lancé, non approuvé");
    // Banc : sans le refus, ce conflit lance bien le pilote.
    let config = root.join("gitconfig");
    Command::new("git")
        .args(["merge-tree", "--write-tree", "main", "x"])
        .current_dir(&repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", &config)
        .output()
        .unwrap();
    assert!(witness.exists(), "banc : le pilote ne tourne pas");
}

/// Noms complets sur un vrai git : extraire `refs/heads/x` ; une branche distante n'est jamais extraite
/// (`remote_only_branch`), le panneau crée une branche qui la suit ; supprimer `refs/heads/x`, puis
/// `GitUndo` la recrée.
#[tokio::test]
async fn checkout_full_names_on_real_git() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    common::git(&repo, &["branch", "x"]);
    let nowhere = root.join("nulle-part");
    common::git(
        &repo,
        &["remote", "add", "origin", nowhere.to_str().unwrap()],
    );
    common::git(&repo, &["update-ref", "refs/remotes/origin/y", "HEAD"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    ref_op(
        &conn,
        &mut events,
        ref_req(&a.ws, K::Checkout, "refs/heads/x", ""),
    )
    .await
    .unwrap();
    assert_eq!(out(&repo, &["symbolic-ref", "HEAD"]), "refs/heads/x");
    let e = ref_op(
        &conn,
        &mut events,
        ref_req(&a.ws, K::Checkout, "refs/remotes/origin/y", ""),
    )
    .await
    .unwrap_err();
    assert_eq!(e.code, "remote_only_branch");
    let track = v1::GitRefOp {
        checkout: true,
        ..ref_req(&a.ws, K::BranchCreate, "y", "refs/remotes/origin/y")
    };
    ref_op(&conn, &mut events, track).await.unwrap();
    assert_eq!(out(&repo, &["symbolic-ref", "HEAD"]), "refs/heads/y");
    assert_eq!(
        out(&repo, &["rev-parse", "--abbrev-ref", "y@{upstream}"]),
        "origin/y"
    );
    ref_op(
        &conn,
        &mut events,
        ref_req(&a.ws, K::Checkout, "refs/heads/main", ""),
    )
    .await
    .unwrap();
    let sha = out(&repo, &["rev-parse", "refs/heads/x"]);
    let deleted = ref_op(
        &conn,
        &mut events,
        ref_req(&a.ws, K::BranchDelete, "refs/heads/x", ""),
    )
    .await
    .unwrap();
    assert_eq!(deleted.journaled, Some(true));
    assert_eq!(out(&repo, &["branch", "--list", "x"]), "");
    let undo = v1::GitUndo {
        workspace_id: a.ws.clone(),
        dry_run: false,
    };
    conn.git_undo(undo).await.unwrap();
    assert_eq!(out(&repo, &["rev-parse", "refs/heads/x"]), sha);
}

/// « Appliquer » un stash par son sha (`target`) : celui-là, même s'il n'est pas en tête.
#[tokio::test]
async fn stash_apply_by_sha() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    commit_file(&repo, "f", "un\n", "f");
    std::fs::write(repo.join("f"), "ancien\n").unwrap();
    common::git(&repo, &["stash", "push", "-q"]);
    let old = out(&repo, &["rev-parse", "refs/stash"]);
    std::fs::write(repo.join("f"), "récent\n").unwrap();
    common::git(&repo, &["stash", "push", "-q"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    let apply = ref_req(&a.ws, v1::GitRefKind::StashApply, "", &old);
    ref_op(&conn, &mut events, apply).await.unwrap();
    assert_eq!(std::fs::read_to_string(repo.join("f")).unwrap(), "ancien\n");
}

/// Supprimer un stash par son sha (`target`, celui que le graphe montre) : refusé s'il n'est plus en tête,
/// rien touché. Restaurer `stash@{1}` par son sha ne bouge pas `refs/stash` : le graphe est relu quand
/// même (génération + 1 sans ce stash).
#[tokio::test]
async fn stash_gestures_below_top_refresh_graph() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    commit_file(&repo, "f", "un\n", "f");
    std::fs::write(repo.join("f"), "ancien\n").unwrap();
    common::git(&repo, &["stash", "push", "-q"]);
    let old = out(&repo, &["rev-parse", "refs/stash"]);
    std::fs::write(repo.join("g"), "récent\n").unwrap();
    common::git(&repo, &["add", "g"]);
    common::git(&repo, &["stash", "push", "-q"]);
    let top = out(&repo, &["rev-parse", "refs/stash"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    complete(&conn, &info.graph_id).await;
    let drop = ref_req(&a.ws, K::StashDrop, "", &old);
    let e = ref_op(&conn, &mut events, drop).await.unwrap_err();
    assert_eq!(e.code, "invalid_argument", "{}", e.message);
    assert_eq!(out(&repo, &["rev-parse", "refs/stash"]), top, "rien touché");
    let listed = |repo: &Path| out(repo, &["stash", "list", "--format=%H"]);
    assert_eq!(listed(&repo).lines().count(), 2);
    let pop = ref_req(&a.ws, K::StashPop, "", &old);
    ref_op(&conn, &mut events, pop).await.unwrap();
    assert_eq!(listed(&repo), top);
    let page = generation(&conn, &mut events, &a.checkout, &info.graph_id, 2).await;
    assert!(page.rows.iter().all(|r| hex(&r.sha) != old), "stash retiré");
}

/// Dépôt sans commit-graph : `commit_graph == false` ; « Accélérer le graphe » sans approbation sur un
/// dépôt à crochet réussit (aucun crochet ne tourne : pas de `git_trust_required`), non journalisé ;
/// `GitChanged{graph}`, puis `commit_graph == true`.
#[tokio::test]
async fn commit_graph_write_flips_flag() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    commit(&repo, "deux");
    let witness = root.join("témoin");
    script(&repo.join(".git/hooks/pre-commit"), &witness, "exit 1");
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    complete(&conn, &info.graph_id).await;
    assert!(!info.commit_graph);
    let mut events = conn.events();
    let write = ref_req(&a.ws, v1::GitRefKind::CommitGraphWrite, "", "");
    let op = conn
        .git_ref_op(write)
        .await
        .expect("pas d'approbation demandée");
    git_changed(&mut events, "graph", &a.checkout).await;
    let done = outcome(&mut events, &op).await.unwrap();
    assert_eq!(done.journaled, Some(false));
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    assert!(info.commit_graph);
    assert!(!witness.exists());
}

/// « Accélérer le graphe » sur un emplacement approuvé tourne quand même neutralisé (Ruling B1 : toujours,
/// entretien d'arrière-plan) : crochets coupés, `gc.auto=0`.
#[tokio::test]
async fn commit_graph_write_neutral_when_approved() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let seen = root.join("env");
    let body = format!(
        "case \" $* \" in *\" commit-graph \"*) env | grep '^GIT_CONFIG_' >> '{}';; esac",
        seen.display()
    );
    let path = fake_git(&root, &body);
    let conn = home.desktop_git_with(&[("PATH", path.as_os_str())]).await;
    let a = added(&conn, &repo).await;
    conn.git_status_get(&a.ws).await.unwrap();
    approve(&conn, &a).await;
    let mut events = conn.events();
    let write = ref_req(&a.ws, v1::GitRefKind::CommitGraphWrite, "", "");
    let op = conn.git_ref_op(write).await.unwrap();
    outcome(&mut events, &op).await.unwrap();
    let seen = std::fs::read_to_string(&seen).unwrap();
    assert!(seen.contains("=core.hooksPath"), "{seen}");
    assert!(seen.contains("=gc.auto"), "{seen}");
}

/// Arrêt pendant « Accélérer le graphe » (faux git qui dort sur `commit-graph`) et une seconde qui attend le
/// verrou de l'espace : le démon sort dans le budget, git tué.
#[tokio::test]
async fn shutdown_during_commit_graph_write() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let pids = root.join("pids");
    let body = format!(
        "case \" $* \" in *\" commit-graph \"*) echo $$ >> '{}'; exec sleep 30;; esac",
        pids.display()
    );
    let path = fake_git(&root, &body);
    let conn = home.desktop_git_with(&[("PATH", path.as_os_str())]).await;
    let a = added(&conn, &repo).await;
    let write = || ref_req(&a.ws, v1::GitRefKind::CommitGraphWrite, "", "");
    conn.git_ref_op(write()).await.unwrap();
    let deadline = Instant::now() + WAIT;
    while !pids.exists() {
        assert!(Instant::now() < deadline, "commit-graph jamais lancé");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    conn.git_ref_op(write()).await.unwrap();
    let pid: i32 = std::fs::read_to_string(&pids)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let at = Instant::now();
    conn.shutdown().await.unwrap();
    let daemon = home.daemon.as_mut().unwrap();
    while daemon.0.try_wait().unwrap().is_none() {
        assert!(
            at.elapsed() < Duration::from_secs(4),
            "démon retenu par commit-graph"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        std::fs::read_to_string(&pids).unwrap().lines().count(),
        1,
        "le second a lancé git sans le verrou"
    );
    // SAFETY: `kill(2)` sans signal ne fait que tester l'existence du processus.
    let alive = || unsafe { libc::kill(pid, 0) } == 0;
    let deadline = Instant::now() + WAIT;
    while alive() {
        assert!(Instant::now() < deadline, "commit-graph vit après l'arrêt");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Le flux synthétique des bancs : `commits` commits tous atteints depuis les branches, une fusion par
/// `merge_every`, commit-graph selon le drapeau ; refait à l'identique (même sha de `main`).
#[test]
fn synthetic_repo_shape() {
    use common::synthetic::{add_remote_refs, synthetic_repo};
    let dir = tempfile::tempdir().unwrap();
    let repo = synthetic_repo(dir.path(), 500, 5, 50, false);
    let count = |args: &[&str]| out(&repo, args).lines().count();
    assert_eq!(count(&["rev-list", "--branches"]), 500);
    assert_eq!(count(&["rev-list", "--branches", "--merges"]), 9);
    assert_eq!(count(&["branch", "--format=%(refname)"]), 5);
    assert!(!repo.join(".git/objects/info/commit-graph").exists());
    let main = out(&repo, &["rev-parse", "main"]);
    let other = tempfile::tempdir().unwrap();
    let again = synthetic_repo(other.path(), 500, 5, 50, true);
    assert_eq!(
        out(&again, &["rev-parse", "main"]),
        main,
        "flux déterministe"
    );
    assert!(again.join(".git/objects/info/commit-graph").is_file());
    add_remote_refs(&again, 30);
    add_remote_refs(&again, 30);
    // `count` lit le premier dépôt : les distantes ne vont qu'au dépôt nommé.
    assert_eq!(count(&["for-each-ref", "refs/remotes/"]), 0);
    assert_eq!(
        out(&again, &["for-each-ref", "refs/remotes/"])
            .lines()
            .count(),
        30
    );
}

/// Bancs du graphe (spec §5.21) sur le dépôt synthétique de 150 000 commits (40 branches, une fusion tous
/// les 50 commits), gardé sous `target/nyris-bench/`. À lancer seuls : `--ignored --test-threads=1`.
const BENCH_COMMITS: usize = 150_000;

fn bench_repo(commit_graph: bool) -> PathBuf {
    common::synthetic::synthetic_repo(
        &common::synthetic::bench_dir(),
        BENCH_COMMITS,
        40,
        50,
        commit_graph,
    )
}

/// Ouverture chronométrée du graphe de `repo` (`filter`) sur un démon neuf : réponse de `GitGraphOpen`
/// (lectures de la file d'arrière-plan, plus 200 ms d'attente de la première page au plus), page des 200
/// premières lignes reçue, puis `complete` ; les infos à la fin.
async fn timed_open(
    repo: &Path,
    filter: v1::GraphFilter,
) -> (Duration, Duration, Duration, v1::GraphInfo) {
    let mut home = Home::new().await;
    let conn = home.desktop_git().await;
    let a = added(&conn, repo).await;
    let start = Instant::now();
    let info = conn
        .git_graph_open(open_req(&a.ws, filter.clone()))
        .await
        .unwrap();
    let opened = start.elapsed();
    let id = info.graph_id.clone();
    let mut ready = info.ready;
    while ready < 200 {
        tokio::time::sleep(Duration::from_millis(1)).await;
        ready = conn.git_graph_rows(&id, 0, 1).await.unwrap().ready;
    }
    let page = conn.git_graph_rows(&id, 0, 200).await.unwrap();
    let first = start.elapsed();
    assert_eq!(page.rows.len(), 200);
    loop {
        if conn.git_graph_rows(&id, 0, 1).await.unwrap().complete {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "flux jamais fini"
        );
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    let full = start.elapsed();
    let info = conn.git_graph_open(open_req(&a.ws, filter)).await.unwrap();
    assert!(info.error.is_none(), "{:?}", info.error);
    assert!(
        !info.truncated && info.skipped == 0 && !info.flat,
        "{info:?}"
    );
    (opened, first, full, info)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}

/// Première page (200 lignes prêtes et reçues) : ≤ 250 ms commit-graph présent ; sans, pour référence.
#[tokio::test]
#[ignore = "banc : chiffres au rapport, jamais en CI"]
async fn bench_first_page_150k() {
    for cg in [true, false] {
        let repo = bench_repo(cg);
        let (_, first, _, info) = timed_open(&repo, Default::default()).await;
        assert_eq!(info.commit_graph, cg);
        assert_eq!(info.ready as usize, BENCH_COMMITS);
        eprintln!(
            "BANC bench_first_page_150k commit_graph={cg} : {:.1} ms",
            ms(first)
        );
        if cg {
            assert!(first <= Duration::from_millis(250), "{first:?}");
        }
    }
}

/// 150 000 commits lus et disposés (`complete`) : ≤ 3 s commit-graph présent ; sans, pour référence.
#[tokio::test]
#[ignore = "banc : chiffres au rapport, jamais en CI"]
async fn bench_full_150k() {
    for cg in [true, false] {
        let repo = bench_repo(cg);
        let (_, _, full, info) = timed_open(&repo, Default::default()).await;
        assert_eq!(info.ready as usize, BENCH_COMMITS);
        eprintln!(
            "BANC bench_full_150k commit_graph={cg} : {:.0} ms, {} couloirs",
            ms(full),
            info.lanes
        );
        if cg {
            assert!(full <= Duration::from_secs(3), "{full:?}");
        }
    }
}

/// Page de 300 lignes servie par le démon, transport local compris : médiane ≤ 5 ms sur 200 pages
/// réparties dans l'historique.
#[tokio::test]
#[ignore = "banc : chiffres au rapport, jamais en CI"]
async fn bench_page_300() {
    let repo = bench_repo(true);
    let mut home = Home::new().await;
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let info = conn
        .git_graph_open(open_req(&a.ws, Default::default()))
        .await
        .unwrap();
    complete(&conn, &info.graph_id).await;
    let mut times = Vec::new();
    for i in 0..200u32 {
        let from = i * 7_919 % (BENCH_COMMITS as u32 - 300);
        let start = Instant::now();
        let page = conn
            .git_graph_rows(&info.graph_id, from, 300)
            .await
            .unwrap();
        times.push(start.elapsed());
        assert_eq!(page.rows.len(), 300);
    }
    times.sort();
    let (median, p95, max) = (times[100], times[190], times[199]);
    eprintln!(
        "BANC bench_page_300 : médiane {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        ms(median),
        ms(p95),
        ms(max)
    );
    assert!(median <= Duration::from_millis(5), "{median:?}");
}

/// 30 000 références distantes, « Distants » coché : ouverture (première page) et flux complet mesurés,
/// sans budget. Dépôt à part : les autres bancs n'ont pas ces références.
#[tokio::test]
#[ignore = "banc : chiffres au rapport, jamais en CI"]
async fn bench_remotes_30k() {
    let repo = common::synthetic::synthetic_repo(
        &common::synthetic::bench_dir().join("remotes-30000"),
        BENCH_COMMITS,
        40,
        50,
        true,
    );
    common::synthetic::add_remote_refs(&repo, 30_000);
    let filter = v1::GraphFilter {
        remotes: true,
        ..Default::default()
    };
    let (opened, first, full, info) = timed_open(&repo, filter).await;
    assert_eq!(info.remote_refs, 30_000);
    assert!(info.slow, "plus de 2 000 pointes");
    eprintln!(
        "BANC bench_remotes_30k : ouverture rendue {:.1} ms, première page {:.1} ms, complet {:.0} ms, {} lignes, \
         {} couloirs, {} références",
        ms(opened),
        ms(first),
        ms(full),
        info.ready,
        info.lanes,
        info.refs.len()
    );
}
