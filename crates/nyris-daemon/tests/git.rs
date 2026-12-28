//! Git de J5 de bout en bout : vrai démon lancé par le test (git isolé, `HOME` au dossier du test), vrai
//! pty-host tué par son PID.
#![cfg(unix)]

mod common;

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use common::Home;
use nyris_protocol::v1::{self, request::Method, response};
use nyris_runtime::client::{ClientError, CloneReply, Connection, connect};
use tokio::sync::broadcast;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(15);

/// Projet, emplacement et espace principal d'un dépôt déclaré.
struct Added {
    project: String,
    checkout: String,
    ws: String,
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

/// Premier `GitChanged` de genre `kind` qui vérifie `ok`, avant `within`.
async fn git_changed(
    events: &mut broadcast::Receiver<v1::Event>,
    kind: &str,
    within: Duration,
    ok: impl Fn(&v1::GitChanged) -> bool,
) -> Option<v1::GitChanged> {
    let wait = async {
        loop {
            if let Some(v1::event::Kind::GitChanged(c)) = events.recv().await.unwrap().kind
                && c.kinds.iter().any(|k| k == kind)
                && ok(&c)
            {
                return c;
            }
        }
    };
    timeout(within, wait).await.ok()
}

/// Script exécutable `path` qui touche `witness` puis lance `then`.
fn script(path: &Path, witness: &Path, then: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let body = format!("#!/bin/sh\ntouch '{}'\n{then}\n", witness.display());
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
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
    let s = snapshot(conn).await;
    let p = s.projects.iter().find(|p| p.id == a.project).unwrap();
    assert!(p.checkouts[0].git_trust.as_ref().unwrap().approved);
}

/// Opération `op` finie : son résultat.
async fn finished(events: &mut broadcast::Receiver<v1::Event>, op: &str) -> v1::OperationResult {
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
        Some(v1::operation_done::Outcome::Result(r)) => r,
        other => panic!("résultat attendu : {other:?}"),
    }
}

/// Un fichier écrit dans l'arbre d'un espace montré : `GitChanged{status}` sans geste (spec : 500 ms ; ici
/// une échéance large, une CI chargée lance git lentement).
#[tokio::test]
async fn file_change_in_shown_space_emits_status() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    conn.git_watch(vec![a.ws.clone()], String::new(), Vec::new())
        .await
        .unwrap();
    let ws = a.ws.clone();
    let first = git_changed(&mut events, "status", WAIT, |c| c.workspace_id == ws).await;
    first.expect("première lecture jamais annoncée");
    // Au moins 3 s entre deux relectures : l'écriture vient après.
    tokio::time::sleep(Duration::from_millis(3500)).await;
    let s = conn.git_status_get(&a.ws).await.unwrap();
    assert!(s.entries.is_empty(), "{s:?}");
    std::fs::write(repo.join("nouveau.txt"), "x").unwrap();
    let changed = git_changed(&mut events, "status", WAIT, |c| c.workspace_id == ws).await;
    assert!(changed.is_some(), "pas de GitChanged après l'écriture");
    let s = conn.git_status_get(&a.ws).await.unwrap();
    assert_eq!(s.entries.len(), 1, "{s:?}");
    assert_eq!(
        (s.entries[0].x.as_str(), s.entries[0].path.as_str()),
        ("?", "nouveau.txt")
    );
    // Résumé lent dans l'instantané (`Workspace.git`), republié au plus toutes les 2 s.
    let deadline = Instant::now() + WAIT;
    loop {
        let s = snapshot(&conn).await;
        let git = s
            .workspaces
            .iter()
            .find(|w| w.id == ws)
            .and_then(|w| w.git.clone());
        if git.is_some_and(|g| g.dirty) {
            break;
        }
        assert!(Instant::now() < deadline, "résumé jamais sale");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// `git commit` dans un terminal (ici `sh_git`) : `GitChanged{refs}` de l'emplacement, sans `GitWatch`.
#[tokio::test]
async fn terminal_commit_emits_refs() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    let checkout = a.checkout.clone();
    // La veille de `.git` est armée après la déclaration : un commit qui la précède ne se voit pas, d'où
    // un commit par seconde jusqu'au premier vu.
    let deadline = Instant::now() + WAIT;
    loop {
        common::git(&repo, &["commit", "-q", "--allow-empty", "-m", "terminal"]);
        let seen = git_changed(&mut events, "refs", Duration::from_secs(1), |c| {
            c.checkout_id == checkout
        })
        .await;
        if seen.is_some() {
            break;
        }
        assert!(Instant::now() < deadline, "GitChanged{{refs}} jamais vu");
    }
}

/// Dépôt « d'archive » non approuvé : ni le statut (`GitStatusGet`, relectures de fond), ni les git de J3
/// (création d'un espace qui récupère et avance la base, suppression) ne lancent `fsmonitor`, un filtre
/// `clean` ou un crochet `post-merge` locaux, et l'avance de la base est sautée (`base_refresh_untrusted`).
/// Approuvé, `fsmonitor` et le filtre tournent : le montage est bon. Une inclusion (`include.path`,
/// `includeIf "onbranch:"` activé par un checkout) est refusée avant tout git ; un sous-module à filtre ne
/// lance rien.
#[tokio::test]
async fn background_status_never_runs_local_commands() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let origin = common::git_repo(&root);
    std::fs::write(origin.join("suivi.txt"), "a").unwrap();
    common::git(&origin, &["add", "suivi.txt"]);
    common::git(&origin, &["commit", "-q", "-m", "suivi"]);
    common::git(&root, &["clone", "-q", "repo", "archive"]);
    let archive = root.join("archive");
    common::git(&origin, &["commit", "-q", "--allow-empty", "-m", "amont"]);
    let bin = root.join("bin");
    let w = |n: &str| root.join(format!("témoin-{n}"));
    script(&bin.join("fsm"), &w("fsm"), "exit 1");
    script(&bin.join("tc"), &w("tc"), "cat \"$1\"");
    script(&bin.join("cl"), &w("cl"), "cat");
    script(&archive.join(".git/hooks/post-merge"), &w("post-merge"), "");
    let set =
        |repo: &Path, k: &str, v: &Path| common::git(repo, &["config", k, v.to_str().unwrap()]);
    set(&archive, "core.fsmonitor", &bin.join("fsm"));
    set(&archive, "diff.x.textconv", &bin.join("tc"));
    set(&archive, "filter.x.clean", &bin.join("cl"));
    std::fs::write(archive.join(".git/info/attributes"), "* filter=x diff=x\n").unwrap();
    // Même taille : git relit le contenu, par le filtre `clean`.
    std::fs::write(archive.join("suivi.txt"), "b").unwrap();
    // Sous-module à filtre `clean`, fichier modifié dedans.
    let modules = root.join("modules");
    common::git(&root, &["init", "-q", "-b", "main", "modules"]);
    common::git(&modules, &["commit", "-q", "--allow-empty", "-m", "a"]);
    let sub_src = root.join("sub-src");
    common::git(&root, &["clone", "-q", "repo", "sub-src"]);
    let src = sub_src.to_str().unwrap();
    common::git(
        &modules,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
            src,
            "sub",
        ],
    );
    common::git(&modules, &["commit", "-q", "-m", "sub"]);
    let sub = modules.join("sub");
    script(&bin.join("cl3"), &w("cl3"), "cat");
    set(&sub, "filter.z.clean", &bin.join("cl3"));
    std::fs::write(sub.join(".gitattributes"), "* filter=z\n").unwrap();
    std::fs::write(sub.join("suivi.txt"), "modifié").unwrap();
    // Inclusions.
    let inclus = |repo: &Path, file: &str, driver: &str, n: &str| {
        script(&bin.join(n), &w(n), "cat");
        let body = format!(
            "[filter \"{driver}\"]\n\tclean = {}\n",
            bin.join(n).display()
        );
        std::fs::write(repo.join(file), body).unwrap();
        std::fs::write(
            repo.join(".git/info/attributes"),
            format!("* filter={driver}\n"),
        )
        .unwrap();
        std::fs::write(repo.join("suivi.txt"), "modifié").unwrap();
    };
    for d in ["inclus", "cond"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let plain = common::git_repo(&root.join("inclus"));
    std::fs::write(plain.join("suivi.txt"), "a").unwrap();
    common::git(&plain, &["add", "suivi.txt"]);
    common::git(&plain, &["commit", "-q", "-m", "suivi"]);
    inclus(&plain, "inclus", "x", "cl-inclus");
    common::git(&plain, &["config", "include.path", "../inclus"]);
    let cond = common::git_repo(&root.join("cond"));
    std::fs::write(cond.join("suivi.txt"), "a").unwrap();
    common::git(&cond, &["add", "suivi.txt"]);
    common::git(&cond, &["commit", "-q", "-m", "suivi"]);
    inclus(&cond, "inclus2", "y", "cl2");
    common::git(
        &cond,
        &["config", "includeIf.onbranch:autre.path", "../inclus2"],
    );
    common::git(&cond, &["checkout", "-q", "-b", "autre"]);

    let settings = serde_json::json!({
        "workspaces": { "refresh_base_on_create": true, "dir": root.join("wt") }
    });
    std::fs::write(home.paths.settings_path(), settings.to_string()).unwrap();
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &archive).await;
    let m = added(&conn, &modules).await;
    conn.git_watch(vec![a.ws.clone(), m.ws.clone()], String::new(), Vec::new())
        .await
        .unwrap();
    let none = |what: &str| {
        for n in ["fsm", "tc", "cl", "post-merge", "cl3", "cl-inclus", "cl2"] {
            assert!(!w(n).exists(), "{what} : témoin {n} écrit");
        }
    };
    // Une relecture de fond de chacun (avant tout `GitStatusGet`).
    let mut pending = std::collections::HashSet::from([a.ws.clone(), m.ws.clone()]);
    while !pending.is_empty() {
        let seen = git_changed(&mut events, "status", WAIT, |c| {
            pending.contains(&c.workspace_id)
        });
        pending.remove(
            &seen
                .await
                .expect("relecture de fond jamais vue")
                .workspace_id,
        );
    }
    // Non approuvé, un sous-module n'est pas parcouru (`--ignore-submodules=all`) : le parent est propre.
    for (dirty, ws) in [(true, &a.ws), (false, &m.ws)] {
        let s = conn.git_status_get(ws).await.unwrap();
        assert_eq!(!s.entries.is_empty(), dirty, "{s:?}");
    }
    none("statut non approuvé");

    // Git de J3 : création (récupération de la base, puis avance sautée) et suppression.
    let req = v1::WorkspaceCreate {
        project_id: a.project.clone(),
        name: "x".into(),
        ..Default::default()
    };
    let op = conn.workspace_create(req).await.unwrap();
    let made = finished(&mut events, &op).await;
    assert!(
        made.warnings.iter().any(|w| w == "base_refresh_untrusted"),
        "{:?}",
        made.warnings
    );
    let del = v1::WorkspaceDelete {
        workspace_id: made.workspace_id.clone(),
        ..Default::default()
    };
    let op = conn.workspace_delete(del).await.unwrap();
    finished(&mut events, &op).await;
    none("git de J3 non approuvés");

    for (repo, x) in [(&plain, "include.path"), (&cond, "includeIf onbranch")] {
        let i = added(&conn, repo).await;
        match conn.git_status_get(&i.ws).await {
            Err(ClientError::Daemon(e)) => assert_eq!(e.code, "git_config_unknown", "{x}"),
            other => panic!("{x} : refus attendu : {other:?}"),
        }
    }
    none("inclusions");

    // Approuvé : `fsmonitor` et le filtre tournent bien pour un statut.
    approve(&conn, &a).await;
    conn.git_status_get(&a.ws).await.unwrap();
    assert!(
        w("fsm").exists() && w("cl").exists(),
        "approuvé : rien lancé"
    );
}

/// Récupération périodique (réglage de test : toutes les 0,6 s) d'un emplacement approuvé : `FETCH_HEAD`
/// mis à jour, aucun crochet (`reference-transaction` en fichier ou par configuration) lancé.
#[tokio::test]
async fn background_fetch_skips_hooks() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let origin = common::git_repo(&root);
    common::git(&root, &["clone", "-q", "repo", "clone"]);
    let clone = root.join("clone");
    let w = |n: &str| root.join(format!("témoin-{n}"));
    script(
        &clone.join(".git/hooks/reference-transaction"),
        &w("rt"),
        "",
    );
    let hook = root.join("bin").join("rt2");
    script(&hook, &w("rt2"), "");
    common::git(
        &clone,
        &["config", "hook.rt2.event", "reference-transaction"],
    );
    common::git(
        &clone,
        &["config", "hook.rt2.command", hook.to_str().unwrap()],
    );
    let settings = serde_json::json!({ "git": { "auto_fetch_min": 0.01 } });
    std::fs::write(home.paths.settings_path(), settings.to_string()).unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &clone).await;
    conn.git_status_get(&a.ws).await.unwrap();
    approve(&conn, &a).await;
    // Le crochet tourne bien pour une écriture de références hors de Nyris.
    common::git(&clone, &["update-ref", "refs/heads/essai", "HEAD"]);
    assert!(
        w("rt").exists() && w("rt2").exists(),
        "crochets jamais lancés"
    );
    std::fs::remove_file(w("rt")).unwrap();
    std::fs::remove_file(w("rt2")).unwrap();
    common::git(&origin, &["commit", "-q", "--allow-empty", "-m", "amont"]);
    let head = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&origin)
        .output()
        .unwrap();
    let head = String::from_utf8(head.stdout).unwrap();
    conn.git_watch(vec![a.ws.clone()], String::new(), Vec::new())
        .await
        .unwrap();
    let fetch_head = clone.join(".git/FETCH_HEAD");
    let deadline = Instant::now() + WAIT;
    while !std::fs::read_to_string(&fetch_head).is_ok_and(|f| f.contains(head.trim())) {
        assert!(Instant::now() < deadline, "FETCH_HEAD jamais mis à jour");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!w("rt").exists(), "crochet reference-transaction lancé");
    assert!(!w("rt2").exists(), "crochet par configuration lancé");
}

async fn snapshot(conn: &Connection) -> v1::ProjectSnapshot {
    match conn.request(Method::ProjectList(v1::ProjectList {})).await {
        Ok(response::Result::ProjectSnapshot(s)) => s,
        other => panic!("ProjectSnapshot attendu : {other:?}"),
    }
}

/// Un dépôt cloné par Nyris est approuvé dès sa création : `Checkout.git_trust.approved`.
#[tokio::test]
async fn nyris_clone_is_trusted() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let req = v1::ProjectClone {
        url: format!("file://{}", repo.display()),
        parent: root.join("projets").to_str().unwrap().into(),
        ..Default::default()
    };
    let op = match conn.project_clone(req).await.unwrap() {
        CloneReply::Started(op) => op,
        other => panic!("opération attendue : {other:?}"),
    };
    let outcome = timeout(WAIT, async {
        loop {
            if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                && d.op_id == op
            {
                return d.outcome;
            }
        }
    });
    match outcome.await.expect("clonage jamais fini") {
        Some(v1::operation_done::Outcome::Result(_)) => {}
        other => panic!("clone attendu : {other:?}"),
    }
    let s = snapshot(&conn).await;
    let trust = s.projects[0].checkouts[0].git_trust.clone();
    let trust = trust.expect("relevé fait à la création");
    assert!(trust.approved, "{trust:?}");
    assert!(trust.keys.is_empty() && trust.hash.len() == 64, "{trust:?}");
}

/// Git sous 2.38 (faux `git` en tête du `PATH`, qui délègue au vrai sauf `--version`) : les requêtes J5
/// rendent `git_too_old`, celles de J3 répondent.
#[tokio::test]
async fn git_too_old_blocks_j5_only() {
    let mut home = Home::new().await;
    let real = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    let bin = home.dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let fake = bin.join("git");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'git version 2.37.1'; exit 0; fi\nexec '{}' \"$@\"\n",
        real.trim()
    );
    std::fs::write(&fake, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let conn = home.desktop_git_with(&[("PATH", OsStr::new(&path))]).await;
    let status = Method::GitStatusGet(v1::GitStatusGet::default());
    match conn.request(status).await {
        Err(ClientError::Daemon(e)) => {
            assert_eq!(e.code, "git_too_old");
            assert!(e.message.contains("2.37.1"), "{}", e.message);
        }
        other => panic!("git_too_old attendu : {other:?}"),
    }
    snapshot(&conn).await;
    let refs = Method::RefSearch(v1::RefSearch::default());
    match conn.request(refs).await {
        Err(ClientError::Daemon(e)) => assert_ne!(e.code, "git_too_old"),
        Ok(_) => {}
        Err(e) => panic!("réponse attendue : {e:?}"),
    }
}

// Tâche 6 : indexer, marquer résolu, abandonner, valider, modifier.

/// `git <args>` dans `dir` (configuration du test), sortie coupée, quel que soit son code.
fn out(dir: &Path, args: &[&str]) -> String {
    String::from_utf8_lossy(&out_bytes(dir, args))
        .trim()
        .to_owned()
}

/// `git <args>` dans `dir` (configuration du test), sortie brute, quel que soit son code.
fn out_bytes(dir: &Path, args: &[&str]) -> Vec<u8> {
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
        .env("XDG_CONFIG_HOME", config.parent().unwrap().join(".config"))
        .env("GIT_CONFIG_GLOBAL", &config)
        .env_remove("GIT_AUTHOR_DATE")
        .env_remove("GIT_COMMITTER_DATE")
        .output()
        .unwrap();
    out.stdout
}

/// Code d'erreur du démon.
fn code<T: std::fmt::Debug>(r: Result<T, ClientError>) -> String {
    match r {
        Err(ClientError::Daemon(e)) => e.code,
        other => panic!("erreur du démon attendue : {other:?}"),
    }
}

/// Fichier `name` de `repo` écrit, indexé et validé.
fn committed(repo: &Path, name: &str, text: &str) {
    std::fs::write(repo.join(name), text).unwrap();
    common::git(repo, &["add", name]);
    common::git(repo, &["commit", "-q", "-m", name]);
}

fn read(repo: &Path, name: &str) -> String {
    std::fs::read_to_string(repo.join(name)).unwrap()
}

fn stage_req(ws: &str, paths: &[&str]) -> v1::GitStage {
    v1::GitStage {
        workspace_id: ws.into(),
        paths: paths.iter().map(|p| (*p).to_owned()).collect(),
        ..Default::default()
    }
}

fn discard_req(ws: &str, paths: &[&str]) -> v1::GitDiscard {
    v1::GitDiscard {
        workspace_id: ws.into(),
        paths: paths.iter().map(|p| (*p).to_owned()).collect(),
        ..Default::default()
    }
}

fn commit_req(ws: &str, message: &str, amend: bool) -> v1::GitCommit {
    v1::GitCommit {
        workspace_id: ws.into(),
        message: message.into(),
        amend,
        ..Default::default()
    }
}

fn undo_req(ws: &str) -> v1::GitUndo {
    v1::GitUndo {
        workspace_id: ws.into(),
        dry_run: false,
    }
}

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

/// Commit lancé et fini.
async fn commit(
    conn: &Connection,
    events: &mut broadcast::Receiver<v1::Event>,
    req: v1::GitCommit,
) -> Result<v1::OperationResult, v1::Error> {
    let op = conn.git_commit(req).await.unwrap();
    outcome(events, &op).await
}

#[tokio::test]
async fn stage_unstage_round_trip() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "un\n");
    std::fs::write(repo.join("f"), "deux\n").unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    conn.git_stage(stage_req(&a.ws, &["f"])).await.unwrap();
    assert_eq!(out(&repo, &["diff", "--cached", "--name-only"]), "f");
    let mut unstage = stage_req(&a.ws, &["f"]);
    unstage.unstage = true;
    conn.git_stage(unstage).await.unwrap();
    assert_eq!(out(&repo, &["diff", "--cached", "--name-only"]), "");
    assert_eq!(read(&repo, "f"), "deux\n");
    // 60 chemins : par l'entrée de git ; un nom qui ressemble à un motif reste littéral.
    let names: Vec<String> = (0..60).map(|i| format!("n{i:02}*")).collect();
    for n in &names {
        std::fs::write(repo.join(n), "x").unwrap();
    }
    std::fs::write(repo.join("n00-autre"), "x").unwrap();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    conn.git_stage(stage_req(&a.ws, &names)).await.unwrap();
    let cached = out(&repo, &["diff", "--cached", "--name-only"]);
    assert_eq!(cached.lines().count(), 60, "{cached}");
    assert!(!cached.contains("n00-autre"), "{cached}");
    let mut unstage = stage_req(&a.ws, &names);
    unstage.unstage = true;
    conn.git_stage(unstage).await.unwrap();
    assert_eq!(out(&repo, &["diff", "--cached", "--name-only"]), "");
    // Un chemin qui ressemble à une option, ou qui sort de l'arbre : refusé.
    for bad in ["-f", "../x", ".git/config"] {
        let r = conn.git_stage(stage_req(&a.ws, &[bad])).await;
        assert_eq!(code(r), "invalid_argument", "{bad}");
    }
}

#[tokio::test]
async fn unstage_on_unborn_head() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    common::git_repo(&root);
    let repo = root.join("vide");
    std::fs::create_dir(&repo).unwrap();
    common::git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("f"), "un\n").unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    conn.git_stage(stage_req(&a.ws, &["f"])).await.unwrap();
    assert_eq!(out(&repo, &["ls-files"]), "f");
    let mut unstage = stage_req(&a.ws, &["f"]);
    unstage.unstage = true;
    conn.git_stage(unstage).await.unwrap();
    assert_eq!(out(&repo, &["ls-files"]), "");
    assert_eq!(read(&repo, "f"), "un\n");
}

/// Fusion de `b` dans `main` en conflit : `f` modifié des deux côtés, `h` modifié ici et supprimé là-bas.
fn merge_conflict(repo: &Path) {
    committed(repo, "f", "base\n");
    committed(repo, "h", "h\n");
    common::git(repo, &["checkout", "-q", "-b", "b"]);
    committed(repo, "f", "entrant\n");
    common::git(repo, &["rm", "-q", "h"]);
    common::git(repo, &["commit", "-q", "-m", "h retiré"]);
    common::git(repo, &["checkout", "-q", "main"]);
    committed(repo, "f", "actuel\n");
    committed(repo, "h", "h modifié\n");
    out(repo, &["merge", "b"]);
    assert!(!out(repo, &["ls-files", "-u"]).is_empty(), "pas de conflit");
}

#[tokio::test]
async fn mark_resolved_refuses_markers() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    merge_conflict(&repo);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    match conn.git_stage(stage_req(&a.ws, &["f"])).await {
        Err(ClientError::Daemon(e)) => {
            assert_eq!(e.code, "conflicts");
            assert_eq!(e.message, "conflict markers left in f");
        }
        other => panic!("conflicts attendu : {other:?}"),
    }
    assert!(out(&repo, &["ls-files", "-u", "f"]).contains("\tf"));
    std::fs::write(repo.join("f"), "résolu\n").unwrap();
    conn.git_stage(stage_req(&a.ws, &["f"])).await.unwrap();
    assert_eq!(out(&repo, &["ls-files", "-u", "f"]), "");
    assert_eq!(out(&repo, &["show", ":f"]), "résolu");
}

#[tokio::test]
async fn take_current_and_incoming() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    merge_conflict(&repo);
    // Rebase : `g` réécrit par l'amont et par le commit de l'utilisateur.
    let other = root.join("rebase");
    common::git(&root, &["clone", "-q", "repo", "rebase"]);
    common::git(&other, &["reset", "-q", "--hard", "HEAD~2"]);
    committed(&other, "g", "base\n");
    common::git(&other, &["checkout", "-q", "-b", "amont"]);
    committed(&other, "g", "amont\n");
    common::git(&other, &["checkout", "-q", "main"]);
    committed(&other, "g", "le mien\n");
    out(&other, &["rebase", "amont"]);
    assert!(
        !out(&other, &["ls-files", "-u"]).is_empty(),
        "pas de conflit"
    );
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let r = added(&conn, &other).await;
    let take = |ws: &str, path: &str, side| v1::GitStage {
        take: side as i32,
        ..stage_req(ws, &[path])
    };
    // Fusion : garder l'actuel (`:2:`) ; une résolution à la main d'avant revient par l'annulation.
    let current = v1::ConflictSide::Current;
    std::fs::write(repo.join("f"), "résolu à la main\n").unwrap();
    conn.git_stage(take(&a.ws, "f", current)).await.unwrap();
    assert_eq!(read(&repo, "f"), "actuel\n");
    assert_eq!(out(&repo, &["ls-files", "-u", "f"]), "");
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(read(&repo, "f"), "résolu à la main\n");
    // Le conflit revient : ses trois étapes, `UU`.
    assert_eq!(out(&repo, &["ls-files", "-u", "f"]).lines().count(), 3);
    assert_eq!(out(&repo, &["status", "--short", "f"]), "UU f");
    // Modifié ici, supprimé là-bas : garder l'entrant retire le fichier de l'index (et de l'arbre).
    let incoming = v1::ConflictSide::Incoming;
    let edited = format!("{}à la main\n", read(&repo, "h"));
    std::fs::write(repo.join("h"), &edited).unwrap();
    conn.git_stage(take(&a.ws, "h", incoming)).await.unwrap();
    assert_eq!(out(&repo, &["ls-files", "--", "h"]), "");
    assert!(!repo.join("h").exists());
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(read(&repo, "h"), edited);
    let stages: Vec<String> = out(&repo, &["ls-files", "-u", "h"])
        .lines()
        .map(|l| l.split(['\t', ' ']).nth(2).unwrap().to_owned())
        .collect();
    assert_eq!(stages, ["1", "2"]);
    // La résolution à la main de `f` (sans marqueur) se marque résolue.
    conn.git_stage(stage_req(&a.ws, &["f"])).await.unwrap();
    assert_eq!(out(&repo, &["ls-files", "-u", "f"]), "");
    // Rebase : l'entrant est le commit de l'utilisateur.
    conn.git_stage(take(&r.ws, "g", incoming)).await.unwrap();
    assert_eq!(read(&other, "g"), "le mien\n");
    assert_eq!(out(&other, &["ls-files", "-u"]), "");
    // Hors conflit : refusé.
    let r = conn.git_stage(take(&a.ws, "f", current)).await;
    assert_eq!(code(r), "invalid_argument");
}

#[tokio::test]
async fn undo_discard_restores_only_discarded() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let names = ["a", "b", "c", "d", "e", "f", "g"];
    for n in names {
        std::fs::write(repo.join(n), "suivi\n").unwrap();
    }
    common::git(&repo, &["add", "."]);
    common::git(&repo, &["commit", "-q", "-m", "sept"]);
    for n in names {
        std::fs::write(repo.join(n), format!("modifié {n}\n")).unwrap();
    }
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    conn.git_discard(discard_req(&a.ws, &["a"])).await.unwrap();
    assert_eq!(read(&repo, "a"), "suivi\n");
    let plan = conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert!(plan.done && plan.refused_paths.is_empty(), "{plan:?}");
    for n in names {
        assert_eq!(read(&repo, n), format!("modifié {n}\n"), "{n}");
    }
    // Deux abandonnés, l'un réécrit ensuite par un agent : lui refusé, l'autre remis.
    conn.git_discard(discard_req(&a.ws, &["b", "c"]))
        .await
        .unwrap();
    std::fs::write(repo.join("b"), "agent\n").unwrap();
    let plan = conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(plan.refused_paths, ["b"]);
    assert_eq!(read(&repo, "b"), "agent\n");
    assert_eq!(read(&repo, "c"), "modifié c\n");
    // Un non suivi (dans un dossier) supprimé, puis rendu.
    std::fs::create_dir(repo.join("neuf")).unwrap();
    std::fs::write(repo.join("neuf/x"), "jamais suivi\n").unwrap();
    conn.git_discard(discard_req(&a.ws, &["neuf"]))
        .await
        .unwrap();
    assert!(!repo.join("neuf").exists());
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(read(&repo, "neuf/x"), "jamais suivi\n");
}

#[tokio::test]
async fn large_untracked_discard_needs_permission() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let big = std::fs::File::create(repo.join("gros")).unwrap();
    big.set_len(101 << 20).unwrap();
    drop(big);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    match conn.git_discard(discard_req(&a.ws, &["gros"])).await {
        Err(ClientError::Daemon(e)) => {
            assert_eq!(e.code, "too_large");
            assert!(
                e.message.ends_with("bytes of untracked files"),
                "{}",
                e.message
            );
        }
        other => panic!("too_large attendu : {other:?}"),
    }
    assert!(repo.join("gros").exists());
    let mut req = discard_req(&a.ws, &["gros"]);
    req.allow_permanent = true;
    conn.git_discard(req).await.unwrap();
    assert!(!repo.join("gros").exists());
    assert_eq!(
        code(conn.git_undo(undo_req(&a.ws)).await),
        "nothing_to_undo"
    );
}

#[tokio::test]
async fn commit_and_amend() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let argv = root.join("argv");
    script(
        &repo.join(".git/hooks/pre-commit"),
        &root.join("témoin"),
        &format!("ps -o args= $PPID >> '{}'", argv.display()),
    );
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    conn.git_status_get(&a.ws).await.unwrap();
    approve(&conn, &a).await;
    let init = out(&repo, &["rev-parse", "HEAD"]);
    std::fs::write(repo.join("f"), "un\n").unwrap();
    conn.git_stage(stage_req(&a.ws, &["f"])).await.unwrap();
    let message = "Titre secret\n\nCorps ; $(touch '/tmp/x') `id`\n- ligne \"3\"\n";
    let done = commit(&conn, &mut events, commit_req(&a.ws, message, false))
        .await
        .unwrap();
    assert_eq!(done.workspace_id, a.ws);
    assert_eq!(done.journaled, Some(true));
    assert_eq!(
        out(&repo, &["log", "-1", "--format=%B"]),
        message.trim_end()
    );
    let seen = std::fs::read_to_string(&argv).unwrap();
    assert!(seen.contains("commit"), "{seen}");
    assert!(
        !seen.contains("secret") && !seen.contains("Corps"),
        "{seen}"
    );
    let first = out(&repo, &["rev-parse", "HEAD"]);
    // Modifier le dernier commit : même parent.
    std::fs::write(repo.join("f"), "deux\n").unwrap();
    conn.git_stage(stage_req(&a.ws, &["f"])).await.unwrap();
    let done = commit(&conn, &mut events, commit_req(&a.ws, "Titre 2", true)).await;
    done.unwrap();
    assert_eq!(out(&repo, &["rev-parse", "HEAD~1"]), init);
    assert_ne!(out(&repo, &["rev-parse", "HEAD"]), first);
    assert_eq!(out(&repo, &["log", "-1", "--format=%s"]), "Titre 2");
    // Annuler : `reset --soft` au commit d'avant la modification, changements indexés gardés.
    let plan = conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(plan.label, "Modification du dernier commit");
    assert_eq!(out(&repo, &["rev-parse", "HEAD"]), first);
    assert_eq!(out(&repo, &["diff", "--cached", "--name-only"]), "f");
    assert_eq!(read(&repo, "f"), "deux\n");
}

#[tokio::test]
async fn first_gesture_asks_once() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    common::git_repo(&root);
    common::git(&root, &["clone", "-q", "repo", "archive"]);
    let repo = root.join("archive");
    let witness = root.join("témoin");
    let hook = repo.join(".git/hooks/pre-commit");
    script(&hook, &witness, "");
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    let staged = |n: &str| {
        std::fs::write(repo.join(n), n).unwrap();
        common::git(&repo, &["add", n]);
    };
    staged("un");
    let r = conn.git_commit(commit_req(&a.ws, "un", false)).await;
    assert_eq!(code(r), "git_trust_required");
    assert!(!witness.exists(), "crochet lancé sans approbation");
    approve(&conn, &a).await;
    commit(&conn, &mut events, commit_req(&a.ws, "un", false))
        .await
        .unwrap();
    assert!(witness.exists(), "crochet approuvé jamais lancé");
    // Approuvé une fois : le commit suivant ne redemande rien.
    staged("deux");
    commit(&conn, &mut events, commit_req(&a.ws, "deux", false))
        .await
        .unwrap();
    // Crochet modifié : son contenu fait partie de l'empreinte (tâche 3), l'approbation est redemandée.
    script(&hook, &witness, "true");
    staged("trois");
    let r = conn.git_commit(commit_req(&a.ws, "trois", false)).await;
    assert_eq!(code(r), "git_trust_required");
    approve(&conn, &a).await;
    // Clé locale qui lance une commande : redemande.
    common::git(&repo, &["config", "diff.x.textconv", "cat"]);
    let r = conn.git_commit(commit_req(&a.ws, "trois", false)).await;
    assert_eq!(code(r), "git_trust_required");
}

#[tokio::test]
async fn hook_and_signing_errors() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let hook = repo.join(".git/hooks/pre-commit");
    script(&hook, &root.join("témoin"), "exit 1");
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    conn.git_status_get(&a.ws).await.unwrap();
    approve(&conn, &a).await;
    std::fs::write(repo.join("f"), "un\n").unwrap();
    common::git(&repo, &["add", "f"]);
    let e = commit(&conn, &mut events, commit_req(&a.ws, "x", false))
        .await
        .unwrap_err();
    assert_eq!(e.code, "hook_failed");
    // Un échec de git n'est pas gardé dans l'instantané.
    let s = snapshot(&conn).await;
    assert!(
        !s.operations.iter().any(|o| o.kind == "git-commit"),
        "{:?}",
        s.operations
    );
    std::fs::remove_file(&hook).unwrap();
    common::git(&repo, &["config", "commit.gpgsign", "true"]);
    common::git(&repo, &["config", "gpg.program", "false"]);
    let r = conn.git_commit(commit_req(&a.ws, "x", false)).await;
    assert_eq!(code(r), "git_trust_required");
    approve(&conn, &a).await;
    let e = commit(&conn, &mut events, commit_req(&a.ws, "x", false))
        .await
        .unwrap_err();
    assert_eq!(e.code, "signing_failed", "{}", e.message);
}

/// Dépôt `<root>/<name>` (un commit `s`), puis cloné dans `repo/sub` et ajouté comme sous-module embarqué.
fn embedded_submodule(root: &Path, repo: &Path, at: &str) -> std::path::PathBuf {
    let src = root.join("source-sm");
    std::fs::create_dir(&src).unwrap();
    common::git(&src, &["init", "-q", "-b", "main"]);
    committed(&src, "s", "s\n");
    common::git(repo, &["clone", "-q", src.to_str().unwrap(), at]);
    common::git(repo, &["add", at]);
    common::git(repo, &["commit", "-q", "-m", "sub"]);
    repo.join(at)
}

/// Sous-module peuplé hostile (`core.fsmonitor`, filtre, crochet) : tant que l'emplacement n'est pas
/// approuvé, indexer, valider, abandonner et désindexer sont refusés, et rien du sous-module ne tourne.
#[tokio::test]
async fn hostile_submodule_never_runs() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let sub = embedded_submodule(&root, &repo, "sub");
    let witness = root.join("témoin");
    let mark = root.join("marque.sh");
    script(&mark, &witness, "exit 1");
    let m = mark.to_str().unwrap();
    common::git(&sub, &["config", "core.fsmonitor", m]);
    common::git(&sub, &["config", "filter.m.clean", m]);
    std::fs::write(sub.join(".git/info/attributes"), "* filter=m\n").unwrap();
    script(&sub.join(".git/hooks/pre-commit"), &witness, "exit 1");
    std::fs::write(sub.join("s"), "modifié\n").unwrap();
    committed(&repo, "f", "un\n");
    std::fs::write(repo.join("f"), "deux\n").unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let r = conn.git_stage(stage_req(&a.ws, &["f", "sub"])).await;
    assert_eq!(code(r), "git_trust_required");
    let r = conn.git_commit(commit_req(&a.ws, "x", false)).await;
    assert_eq!(code(r), "git_trust_required");
    let r = conn.git_discard(discard_req(&a.ws, &["f", "sub"])).await;
    assert_eq!(code(r), "git_trust_required");
    let mut unstage = stage_req(&a.ws, &["sub"]);
    unstage.unstage = true;
    assert_eq!(code(conn.git_stage(unstage).await), "git_trust_required");
    assert!(!witness.exists(), "le sous-module a lancé une commande");
    assert_eq!(read(&repo, "f"), "deux\n");
}

/// Sous-module sans configuration, emplacement non approuvé : jamais indexé (exclu d'un dossier, refusé
/// nommé), `nothing to commit` sans lancer `git commit`, jamais abandonné (approuvé non plus).
#[tokio::test]
async fn submodule_left_alone_unapproved() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let sub = embedded_submodule(&root, &repo, "d/sub");
    committed(&sub, "t", "nouveau\n");
    let moved = out(&sub, &["rev-parse", "HEAD"]);
    std::fs::write(repo.join("d/f"), "un\n").unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let mut events = conn.events();
    conn.git_stage(stage_req(&a.ws, &["d"])).await.unwrap();
    assert_eq!(out(&repo, &["diff", "--cached", "--name-only"]), "d/f");
    let r = conn.git_stage(stage_req(&a.ws, &["d/sub"])).await;
    assert_eq!(code(r), "git_trust_required");
    commit(&conn, &mut events, commit_req(&a.ws, "f", false))
        .await
        .unwrap();
    // Seul le sous-module a bougé : refus avant `git commit` (son message à lui est plus long).
    let e = commit(&conn, &mut events, commit_req(&a.ws, "x", false))
        .await
        .unwrap_err();
    assert_eq!(
        (e.code.as_str(), e.message.as_str()),
        ("git_failed", "nothing to commit")
    );
    std::fs::write(repo.join("d/f"), "deux\n").unwrap();
    conn.git_discard(discard_req(&a.ws, &["d"])).await.unwrap();
    assert_eq!(read(&repo, "d/f"), "un\n");
    approve(&conn, &a).await;
    std::fs::write(repo.join("d/f"), "trois\n").unwrap();
    conn.git_discard(discard_req(&a.ws, &["d"])).await.unwrap();
    assert_eq!(read(&repo, "d/f"), "un\n");
    assert_eq!(out(&sub, &["rev-parse", "HEAD"]), moved);
    assert_eq!(read(&sub, "t"), "nouveau\n");
}

/// Désindexer sans commit (`update-index --force-remove`) : dossier, fichier et lien de sous-module.
#[tokio::test]
async fn unstage_unborn_with_submodule() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    common::git_repo(&root);
    let repo = root.join("vide");
    std::fs::create_dir(&repo).unwrap();
    common::git(&repo, &["init", "-q", "-b", "main"]);
    let src = root.join("source-sm");
    std::fs::create_dir(&src).unwrap();
    common::git(&src, &["init", "-q", "-b", "main"]);
    committed(&src, "s", "s\n");
    common::git(&repo, &["clone", "-q", src.to_str().unwrap(), "d/sub"]);
    std::fs::write(repo.join("d/f"), "un\n").unwrap();
    std::fs::write(repo.join("g"), "g\n").unwrap();
    common::git(&repo, &["add", "d", "g"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let mut unstage = stage_req(&a.ws, &["d", "g"]);
    unstage.unstage = true;
    conn.git_stage(unstage).await.unwrap();
    assert_eq!(out(&repo, &["ls-files"]), "");
    assert_eq!(read(&repo, "d/f"), "un\n");
}

/// Abandon raté en route (un non suivi dans un dossier en lecture seule) : ce qui a déjà été écrit reste
/// annulable.
#[tokio::test]
async fn failed_discard_stays_undoable() {
    use std::os::unix::fs::PermissionsExt;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "a", "suivi\n");
    std::fs::write(repo.join("a"), "modifié\n").unwrap();
    let ro = repo.join("ro");
    std::fs::create_dir(&ro).unwrap();
    std::fs::write(ro.join("x"), "x\n").unwrap();
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let r = conn.git_discard(discard_req(&a.ws, &["a", "ro"])).await;
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(r.is_err(), "{r:?}");
    assert_eq!(read(&repo, "a"), "suivi\n");
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(read(&repo, "a"), "modifié\n");
}

/// Premier commit fait par le démon puis annulé : la branche notée au journal est vidée, l'index gardé.
#[tokio::test]
async fn first_commit_undone() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    common::git_repo(&root);
    let repo = root.join("vide");
    std::fs::create_dir(&repo).unwrap();
    common::git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("f"), "un\n").unwrap();
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    conn.git_stage(stage_req(&a.ws, &["f"])).await.unwrap();
    commit(&conn, &mut events, commit_req(&a.ws, "premier", false))
        .await
        .unwrap();
    assert_eq!(out(&repo, &["log", "--format=%s"]), "premier");
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(out(&repo, &["rev-parse", "--verify", "-q", "HEAD"]), "");
    assert_eq!(out(&repo, &["symbolic-ref", "HEAD"]), "refs/heads/main");
    assert_eq!(out(&repo, &["ls-files"]), "f");
}

/// Clone partiel clairsemé (`--filter=tree:0`, index clairsemé) dont les arbres de `out/` manquent : les
/// lire lance une récupération à la demande, donc le `uploadpack` du dépôt.
const SPARSE_PARTIAL: &str = r#"set -e
R=$1; cd "$R"
git init -q -b main src
mkdir -p src/in src/out/deep
echo a > src/in/a; echo b > src/out/deep/b
git -C src add .; git -C src commit -qm s
git -C src config uploadpack.allowfilter true
git -C src config uploadpack.allowanysha1inwant true
git -c protocol.file.allow=always clone -q --filter=tree:0 --sparse "file://$R/src" partiel
cd partiel
git -c protocol.file.allow=always sparse-checkout set --cone --sparse-index in
OUT=$(GIT_NO_LAZY_FETCH=1 git ls-files -s --sparse | awk '$4=="out/"{print $2}')
DROP=$( (GIT_NO_LAZY_FETCH=1 git ls-tree -r -t "$OUT" | awk '{print $3}'; echo "$OUT") )
OLD=$(ls .git/objects/pack/pack-*)
KEEP=$(for p in .git/objects/pack/*.idx; do git verify-pack -v "$p" | awk '/^[0-9a-f]+ (commit|tree|blob|tag) /{print $1}'; done | sort -u | grep -vxF "$DROP")
NEW=$(echo "$KEEP" | git pack-objects -q .git/objects/pack/tmp)
rm $OLD
mv .git/objects/pack/tmp-$NEW.pack .git/objects/pack/pack-$NEW.pack
mv .git/objects/pack/tmp-$NEW.idx .git/objects/pack/pack-$NEW.idx
rm -f .git/objects/pack/tmp-*
touch .git/objects/pack/pack-$NEW.promisor
! GIT_NO_LAZY_FETCH=1 git cat-file -e "$OUT" 2>/dev/null
"#;

/// Un `GitStatusGet` passif sur un clone partiel clairsemé hostile ne lance jamais son `uploadpack` : le
/// relevé (`ls-files` des sous-modules) reste hors ligne et ne développe pas l'index clairsemé.
#[tokio::test]
async fn sparse_partial_clone_status_stays_offline() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    common::git_repo(&root);
    let made = Command::new("sh")
        .args(["-c", SPARSE_PARTIAL, "sh"])
        .arg(&root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", root.join("gitconfig"))
        .env("HOME", &root)
        .env_remove("XDG_CONFIG_HOME")
        .status()
        .unwrap();
    assert!(made.success(), "préparation du clone partiel");
    let repo = root.join("partiel");
    let witness = root.join("témoin");
    let pack = root.join("uploadpack.sh");
    script(&pack, &witness, "exec git-upload-pack \"$@\"");
    common::git(
        &repo,
        &["config", "remote.origin.uploadpack", pack.to_str().unwrap()],
    );
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let _ = conn.git_status_get(&a.ws).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!witness.exists(), "le uploadpack du dépôt a tourné");
}

/// Emplacement approuvé, sous-module actif (`submodule add`), `submodule.recurse=true` de l'utilisateur :
/// abandonner un dossier ne ramène jamais le sous-module à son lien (`--ignore-submodules=all`).
#[tokio::test]
async fn approved_discard_leaves_active_submodule() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let src = root.join("source-sm");
    std::fs::create_dir(&src).unwrap();
    common::git(&src, &["init", "-q", "-b", "main"]);
    committed(&src, "s", "s\n");
    let add = ["-c", "protocol.file.allow=always", "submodule", "add", "-q"];
    common::git(
        &repo,
        &[&add[..], &[src.to_str().unwrap(), "d/sub"]].concat(),
    );
    committed(&repo, "d/f", "un\n");
    let sub = repo.join("d/sub");
    committed(&sub, "t", "nouveau\n");
    let moved = out(&sub, &["rev-parse", "HEAD"]);
    // Après le lancement du démon : il réécrit `gitconfig`.
    let conn = home.desktop_git().await;
    let config = root.join("gitconfig");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("[submodule]\n\trecurse = true\n");
    std::fs::write(&config, text).unwrap();
    let a = added(&conn, &repo).await;
    conn.git_status_get(&a.ws).await.unwrap();
    approve(&conn, &a).await;
    std::fs::write(repo.join("d/f"), "deux\n").unwrap();
    conn.git_discard(discard_req(&a.ws, &["d"])).await.unwrap();
    assert_eq!(read(&repo, "d/f"), "un\n");
    assert_eq!(out(&sub, &["rev-parse", "HEAD"]), moved);
}

// Tâche 7 : pousser, forcer, tirer, récupérer, publier, synchroniser.

/// Distant nu `<root>/distant.git`, déclaré `origin` de `repo`.
fn bare_origin(root: &Path, repo: &Path) -> std::path::PathBuf {
    common::git(root, &["init", "-q", "--bare", "-b", "main", "distant.git"]);
    let bare = root.join("distant.git");
    let url = format!("file://{}", bare.display());
    common::git(repo, &["remote", "add", "origin", &url]);
    bare
}

/// Clone de travail `<root>/<name>` de `bare`.
fn other_clone(root: &Path, bare: &Path, name: &str) -> std::path::PathBuf {
    let url = format!("file://{}", bare.display());
    common::git(root, &["clone", "-q", &url, name]);
    root.join(name)
}

fn remote_req(ws: &str, kind: v1::GitRemoteKind) -> v1::GitRemoteOp {
    v1::GitRemoteOp {
        workspace_id: ws.into(),
        kind: kind.into(),
        ..Default::default()
    }
}

/// Opération distante lancée et finie.
async fn remote(
    conn: &Connection,
    events: &mut broadcast::Receiver<v1::Event>,
    req: v1::GitRemoteOp,
) -> Result<v1::OperationResult, v1::Error> {
    let op = match conn.git_remote_op(req).await {
        Ok(op) => op,
        Err(ClientError::Daemon(e)) => return Err(e),
        Err(e) => panic!("{e:?}"),
    };
    outcome(events, &op).await
}

/// Espace principal de `repo`, relevé fait et approuvé.
async fn approved(conn: &Connection, repo: &Path) -> Added {
    let a = added(conn, repo).await;
    conn.git_status_get(&a.ws).await.unwrap();
    approve(conn, &a).await;
    a
}

#[tokio::test]
async fn push_pull_round_trip() {
    use v1::GitRemoteKind::{Pull, Push};
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let bare = bare_origin(&root, &repo);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    committed(&repo, "a.txt", "a");
    // Sans amont : `--set-upstream`.
    remote(&conn, &mut events, remote_req(&a.ws, Push))
        .await
        .unwrap();
    assert_eq!(
        out(&repo, &["rev-parse", "--abbrev-ref", "main@{u}"]),
        "origin/main"
    );
    assert_eq!(
        out(&bare, &["rev-parse", "main"]),
        out(&repo, &["rev-parse", "HEAD"])
    );
    // Un second clone pousse ; ici `pull.rebase=true` : rebasé, aucune fusion.
    let second = other_clone(&root, &bare, "second");
    committed(&second, "b.txt", "b");
    common::git(&second, &["push", "-q"]);
    common::git(&repo, &["config", "pull.rebase", "true"]);
    committed(&repo, "c.txt", "c");
    remote(&conn, &mut events, remote_req(&a.ws, Pull))
        .await
        .unwrap();
    assert_eq!(
        out(&repo, &["rev-parse", "HEAD~1"]),
        out(&second, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        out(&repo, &["rev-list", "--merges", "--count", "HEAD"]),
        "0"
    );
    // Partie locale journalisée.
    let dry = v1::GitUndo {
        workspace_id: a.ws.clone(),
        dry_run: true,
    };
    assert_eq!(conn.git_undo(dry).await.unwrap().label, "Tirer");
    // Sans réglage et divergent : fusion (`--no-rebase`).
    remote(&conn, &mut events, remote_req(&a.ws, Push))
        .await
        .unwrap();
    common::git(&second, &["pull", "-q", "--rebase"]);
    committed(&second, "d.txt", "d");
    common::git(&second, &["push", "-q"]);
    common::git(&repo, &["config", "--unset", "pull.rebase"]);
    committed(&repo, "e.txt", "e");
    remote(&conn, &mut events, remote_req(&a.ws, Pull))
        .await
        .unwrap();
    let parents = out(&repo, &["rev-list", "--parents", "-n", "1", "HEAD"]);
    assert_eq!(parents.split(' ').count(), 3, "fusion attendue : {parents}");
    assert!(repo.join("d.txt").exists() && repo.join("e.txt").exists());
}

#[tokio::test]
async fn fast_forward_only_refuses_divergence() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    let second = other_clone(&root, &bare, "second");
    committed(&second, "b.txt", "b");
    common::git(&second, &["push", "-q"]);
    committed(&repo, "c.txt", "c");
    let head = out(&repo, &["rev-parse", "HEAD"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let req = remote_req(&a.ws, v1::GitRemoteKind::FastForward);
    let e = remote(&conn, &mut events, req).await.unwrap_err();
    assert_eq!(e.code, "rejected_non_fast_forward", "{}", e.message);
    assert_eq!(out(&repo, &["rev-parse", "HEAD"]), head);
}

/// Forcer = `--force-with-lease --force-if-includes` : permis sur une réécriture de ce qu'on a vu ; refusé
/// quand une récupération d'arrière-plan a rapporté un commit distant jamais intégré.
#[tokio::test]
async fn force_if_includes_refuses_unseen() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let bare = bare_origin(&root, &repo);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let force = v1::GitRemoteOp {
        force: true,
        ..remote_req(&a.ws, v1::GitRemoteKind::Push)
    };
    committed(&repo, "a.txt", "a");
    remote(
        &conn,
        &mut events,
        remote_req(&a.ws, v1::GitRemoteKind::Push),
    )
    .await
    .unwrap();
    common::git(&repo, &["commit", "-q", "--amend", "-m", "a2"]);
    remote(&conn, &mut events, force.clone()).await.unwrap();
    assert_eq!(
        out(&bare, &["rev-parse", "main"]),
        out(&repo, &["rev-parse", "HEAD"])
    );
    let second = other_clone(&root, &bare, "second");
    committed(&second, "x.txt", "x");
    common::git(&second, &["push", "-q"]);
    let x = out(&second, &["rev-parse", "HEAD"]);
    common::git(&repo, &["commit", "-q", "--amend", "-m", "a3"]);
    // La récupération d'arrière-plan rapporte X sans l'intégrer.
    common::git(&repo, &["fetch", "-q"]);
    let e = remote(&conn, &mut events, force).await.unwrap_err();
    assert_eq!(e.code, "rejected_non_fast_forward", "{}", e.message);
    assert_eq!(out(&bare, &["rev-parse", "main"]), x);
}

/// `pull.rebase=true` et un fichier suivi sale : `dirty_worktree`, rien de remisé ; avec `autostash` et
/// `rebase.autoStash=true` aussi (chaque tirer de Nyris est `--no-autostash`).
#[tokio::test]
async fn dirty_rebase_pull_refuses_dirty() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "suivi.txt", "a\n");
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    let second = other_clone(&root, &bare, "second");
    committed(&second, "b.txt", "b");
    common::git(&second, &["push", "-q"]);
    common::git(&repo, &["config", "pull.rebase", "true"]);
    committed(&repo, "c.txt", "c");
    std::fs::write(repo.join("suivi.txt"), "sale\n").unwrap();
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let pull = remote_req(&a.ws, v1::GitRemoteKind::Pull);
    let e = remote(&conn, &mut events, pull.clone()).await.unwrap_err();
    assert_eq!(e.code, "dirty_worktree", "{}", e.message);
    assert_eq!(out(&repo, &["stash", "list"]), "");
    common::git(&repo, &["config", "rebase.autoStash", "true"]);
    let autostash = v1::GitRemoteOp {
        autostash: true,
        ..pull
    };
    let e = remote(&conn, &mut events, autostash).await.unwrap_err();
    assert_eq!(e.code, "dirty_worktree", "{}", e.message);
    assert!(!repo.join("b.txt").exists());
    assert_eq!(read(&repo, "suivi.txt"), "sale\n");
    assert_eq!(out(&repo, &["stash", "list"]), "");
}

/// `url.<ext::…>.insteadOf` local, approuvé : le transport `ext` reste refusé (`protocol_blocked`), sa
/// commande jamais lancée.
#[tokio::test]
async fn insteadof_ext_is_blocked() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    bare_origin(&root, &repo);
    let witness = root.join("témoin");
    let key = format!("url.ext::touch% {}% .insteadOf", witness.display());
    common::git(&repo, &["config", &key, "file://"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let e = remote(
        &conn,
        &mut events,
        remote_req(&a.ws, v1::GitRemoteKind::Fetch),
    )
    .await
    .unwrap_err();
    assert_eq!(e.code, "protocol_blocked", "{}", e.message);
    assert!(!witness.exists(), "commande ext:: lancée");
}

#[tokio::test]
async fn commit_then_push() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let bare = bare_origin(&root, &repo);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    std::fs::write(repo.join("f"), "un\n").unwrap();
    conn.git_stage(stage_req(&a.ws, &["f"])).await.unwrap();
    let req = v1::GitCommit {
        then: v1::GitThen::Push.into(),
        ..commit_req(&a.ws, "Titre", false)
    };
    let op = conn.git_commit(req).await.unwrap();
    outcome(&mut events, &op).await.unwrap();
    // Une seule opération : rien d'autre n'a démarré ni ne reste.
    assert!(snapshot(&conn).await.operations.is_empty());
    assert_eq!(out(&bare, &["log", "-1", "--format=%s", "main"]), "Titre");
    assert_eq!(
        out(&repo, &["rev-parse", "--abbrev-ref", "main@{u}"]),
        "origin/main"
    );
}

/// Faux `ssh` (`<root>/faux-ssh/bin/ssh`) : note son PID, trace tout signal reçu, attend `release` puis sort
/// en échec. Relâché, puis tué par son PID s'il vit encore, à la destruction.
struct FakeSsh {
    dir: std::path::PathBuf,
}

impl FakeSsh {
    fn new(root: &Path) -> FakeSsh {
        use std::os::unix::fs::PermissionsExt;
        let dir = root.join("faux-ssh");
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let at = |n: &str| dir.join(n).display().to_string();
        let body = format!(
            "#!/bin/sh\necho $$ > '{pid}.tmp' && mv '{pid}.tmp' '{pid}'\n\
             trap 'echo signal >> \"{sig}\"' HUP INT TERM QUIT PIPE USR1 USR2\n\
             while [ ! -f '{release}' ]; do sleep 0.1; done\ntouch '{end}'\nexit 1\n",
            pid = at("pid"),
            sig = at("signals"),
            release = at("release"),
            end = at("end"),
        );
        let ssh = dir.join("bin/ssh");
        std::fs::write(&ssh, body).unwrap();
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
        FakeSsh { dir }
    }

    /// Environnement du démon : `ssh` du `PATH` et `GIT_SSH_COMMAND` hérité, tous deux le faux.
    fn env(&self) -> (String, String) {
        let path = format!(
            "{}:{}",
            self.dir.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        (path, self.dir.join("bin/ssh").display().to_string())
    }

    fn pid(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.join("pid"))
            .ok()
            .map(|p| p.trim().to_owned())
    }

    /// Attend son lancement par git.
    async fn started(&self) {
        let deadline = Instant::now() + WAIT;
        while self.pid().is_none() {
            assert!(Instant::now() < deadline, "faux ssh jamais lancé");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn alive(&self) -> bool {
        self.pid().is_some_and(|pid| {
            Command::new("kill")
                .args(["-0", &pid])
                .status()
                .is_ok_and(|s| s.success())
        })
    }

    fn signals(&self) -> String {
        std::fs::read_to_string(self.dir.join("signals")).unwrap_or_default()
    }

    fn release(&self) {
        std::fs::write(self.dir.join("release"), "").unwrap();
    }

    fn ended(&self) -> bool {
        self.dir.join("end").exists()
    }
}

impl Drop for FakeSsh {
    fn drop(&mut self) {
        let _ = std::fs::write(self.dir.join("release"), "");
        let deadline = Instant::now() + Duration::from_secs(3);
        while self.alive() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        if let Some(pid) = self.pid().filter(|_| self.alive()) {
            let _ = Command::new("kill").args(["-9", &pid]).status();
        }
    }
}

/// Premier `OperationProgress` de `op` en phase `phase`, avant `within`.
async fn progressed(
    events: &mut broadcast::Receiver<v1::Event>,
    op: &str,
    phase: &str,
    within: Duration,
) -> bool {
    let wait = async {
        loop {
            if let Some(v1::event::Kind::OperationProgress(p)) = events.recv().await.unwrap().kind
                && p.op_id == op
                && p.phase == phase
            {
                return;
            }
        }
    };
    timeout(within, wait).await.is_ok()
}

/// Push annulé sur un distant `ssh` muet : `OperationCancel` rend aussitôt et l'opération s'abandonne ;
/// le git, jamais tué, garde le verrou de l'espace jusqu'à sa vraie fin (un commit attend derrière, une
/// suppression de l'espace est refusée), puis le push finit en `cancelled`.
#[tokio::test]
async fn cancelled_push_holds_lock_until_exit() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    common::git(&repo, &["remote", "add", "origin", "ssh://faux/x"]);
    common::git(&repo, &["worktree", "add", "-q", "-b", "feat", "../lie"]);
    let lie = root.join("lie");
    let ssh = FakeSsh::new(&root);
    let (path, command) = ssh.env();
    let env = [
        ("PATH", OsStr::new(&path)),
        ("GIT_SSH_COMMAND", OsStr::new(&command)),
    ];
    let conn = home.desktop_git_with(&env).await;
    let mut events = conn.events();
    added(&conn, &repo).await;
    let lie_path = lie.to_str().unwrap();
    let ws = loop {
        let s = snapshot(&conn).await;
        if let Some(w) = s.workspaces.iter().find(|w| w.path == lie_path) {
            break w.id.clone();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let push = conn
        .git_remote_op(remote_req(&ws, v1::GitRemoteKind::Push))
        .await
        .unwrap();
    ssh.started().await;
    conn.operation_cancel(&push).await.unwrap();
    assert!(
        progressed(&mut events, &push, "abandoning", Duration::from_secs(2)).await,
        "phase abandoning jamais publiée"
    );
    std::fs::write(lie.join("f"), "x").unwrap();
    common::git(&lie, &["add", "f"]);
    let commit = conn
        .git_commit(commit_req(&ws, "après", false))
        .await
        .unwrap();
    let delete = v1::WorkspaceDelete {
        workspace_id: ws.clone(),
        force: true,
        ..Default::default()
    };
    assert_eq!(code(conn.workspace_delete(delete).await), "conflict");
    // Le commit attend le verrou que garde git.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(ssh.alive(), "faux ssh parti trop tôt");
    ssh.release();
    let mut order = Vec::new();
    let mut outcomes = std::collections::HashMap::new();
    timeout(WAIT, async {
        while outcomes.len() < 2 {
            if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                && (d.op_id == push || d.op_id == commit)
            {
                assert!(ssh.ended(), "{} fini avant la sortie de git", d.op_id);
                order.push(d.op_id.clone());
                outcomes.insert(d.op_id, d.outcome);
            }
        }
    })
    .await
    .expect("opérations jamais finies");
    assert_eq!(order, [push.clone(), commit.clone()]);
    match &outcomes[&push] {
        Some(v1::operation_done::Outcome::Error(e)) => assert_eq!(e.code, "cancelled"),
        other => panic!("cancelled attendu : {other:?}"),
    }
    match &outcomes[&commit] {
        Some(v1::operation_done::Outcome::Result(_)) => {}
        other => panic!("commit attendu : {other:?}"),
    }
    assert_eq!(ssh.signals(), "", "signal reçu par le faux ssh");
}

/// Arrêt pendant un push abandonné et un `GitStage` en attente du verrou : le démon sort sous
/// `SHUTDOWN_WAIT` (5 s), le geste refusé en `db`, le faux `ssh` toujours vivant et sans signal.
#[tokio::test]
async fn shutdown_not_blocked_by_abandoned_push() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    common::git(&repo, &["remote", "add", "origin", "ssh://faux/x"]);
    let ssh = FakeSsh::new(&root);
    let (path, command) = ssh.env();
    let env = [
        ("PATH", OsStr::new(&path)),
        ("GIT_SSH_COMMAND", OsStr::new(&command)),
    ];
    let conn = home.desktop_git_with(&env).await;
    let a = added(&conn, &repo).await;
    conn.git_remote_op(remote_req(&a.ws, v1::GitRemoteKind::Push))
        .await
        .unwrap();
    ssh.started().await;
    std::fs::write(repo.join("f"), "x").unwrap();
    let other = connect(&home.paths, v1::ClientKind::Desktop).await.unwrap();
    let ws = a.ws.clone();
    let stage = tokio::spawn(async move { other.git_stage(stage_req(&ws, &["f"])).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!stage.is_finished(), "indexé sans attendre le verrou");
    let at = Instant::now();
    conn.shutdown().await.unwrap();
    let daemon = home.daemon.as_mut().unwrap();
    while daemon.0.try_wait().unwrap().is_none() {
        assert!(
            at.elapsed() < Duration::from_secs(4),
            "démon retenu par le push"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(code(stage.await.unwrap()), "db");
    assert!(ssh.alive(), "faux ssh tué avec le démon");
    assert_eq!(ssh.signals(), "", "signal reçu par le faux ssh");
}

/// Distant au nom d'option (`--upload-pack=…`), suivi par la branche, dépôt non approuvé : refusé
/// (`invalid_argument`) quel que soit le geste, la commande jamais lancée.
#[tokio::test]
async fn option_shaped_remote_never_runs() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    let witness = root.join("témoin");
    let evil = format!("--upload-pack=touch {}", witness.display());
    let url = format!("file://{}", bare.display());
    common::git(&repo, &["config", &format!("remote.{evil}.url"), &url]);
    common::git(&repo, &["config", "branch.main.remote", &evil]);
    common::git(&repo, &["config", "--remove-section", "remote.origin"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    use v1::GitRemoteKind::{Fetch, Pull, Push};
    for kind in [Fetch, Pull, Push] {
        let e = remote(&conn, &mut events, remote_req(&a.ws, kind))
            .await
            .unwrap_err();
        assert_eq!(e.code, "invalid_argument", "{kind:?} : {}", e.message);
        assert!(
            !witness.exists(),
            "{kind:?} : commande du nom de distant lancée"
        );
    }
}

/// Non approuvé : pousser vers un distant local lancerait ses crochets de réception
/// (`git_trust_required`), même sans rien à approuver ici.
#[tokio::test]
async fn unapproved_local_push_needs_trust() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let bare = bare_origin(&root, &repo);
    let witness = root.join("témoin");
    script(&bare.join("hooks/pre-receive"), &witness, "");
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    let e = remote(
        &conn,
        &mut events,
        remote_req(&a.ws, v1::GitRemoteKind::Push),
    )
    .await
    .unwrap_err();
    assert_eq!(e.code, "git_trust_required", "{}", e.message);
    assert!(!witness.exists(), "crochet du distant lancé");
}

/// Crochet suivi (`core.hooksPath=.githooks`, dans l'arbre) changé en amont. Non approuvé : le tirer est
/// refusé (`git_trust_required`), rien ne tourne. Approuvé : il lance la version qu'il apporte, comme le
/// terminal (spec §5.2, l.387), et l'emplacement reste approuvé (crochets suivis non hachés, erratum J5a T8).
#[tokio::test]
async fn pulled_hook_runs_once_approved() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let (old, new) = (root.join("ancien"), root.join("nouveau"));
    script(&repo.join(".githooks/post-merge"), &old, "");
    common::git(&repo, &["add", ".githooks"]);
    common::git(&repo, &["commit", "-q", "-m", "crochets"]);
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    common::git(&repo, &["config", "core.hooksPath", ".githooks"]);
    let second = other_clone(&root, &bare, "second");
    script(&second.join(".githooks/post-merge"), &new, "");
    common::git(&second, &["commit", "-q", "-am", "crochet changé"]);
    common::git(&second, &["push", "-q"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    conn.git_status_get(&a.ws).await.unwrap();
    let pull = || remote_req(&a.ws, v1::GitRemoteKind::Pull);
    let e = remote(&conn, &mut events, pull()).await.unwrap_err();
    assert_eq!(e.code, "git_trust_required", "{}", e.message);
    assert!(!old.exists() && !new.exists(), "crochet lancé non approuvé");
    approve(&conn, &a).await;
    let pulled = remote(&conn, &mut events, pull()).await.unwrap();
    assert_eq!(pulled.journaled, Some(true));
    assert_eq!(
        read(&repo, ".githooks/post-merge"),
        read(&second, ".githooks/post-merge")
    );
    // Déjà à jour : aucune ligne, aucun toast « Annuler » (Ruling B2).
    let again = remote(&conn, &mut events, pull()).await.unwrap();
    assert_eq!(again.journaled, Some(false));
    assert!(new.exists(), "crochet apporté par le tirer non lancé");
    let s = snapshot(&conn).await;
    let p = s.projects.iter().find(|p| p.id == a.project).unwrap();
    assert!(p.checkouts[0].git_trust.as_ref().unwrap().approved);
}

/// Pousser passe toujours une spécification explicite : ni `remote.origin.mirror=true` ni
/// `push.followTags=true` (tag annoté sur main) ne poussent ou ne suppriment d'autre référence ; pousser
/// vers un autre distant ne change pas l'amont.
#[tokio::test]
async fn mirror_config_pushes_only_the_branch() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    common::git(&repo, &["push", "-q", "origin", "main:refs/heads/vieille"]);
    common::git(&repo, &["branch", "autre"]);
    common::git(&repo, &["config", "remote.origin.mirror", "true"]);
    common::git(&repo, &["config", "push.followTags", "true"]);
    common::git(&root, &["init", "-q", "--bare", "-b", "main", "second.git"]);
    let url = format!("file://{}", root.join("second.git").display());
    common::git(&repo, &["remote", "add", "second", &url]);
    committed(&repo, "a.txt", "a");
    common::git(&repo, &["tag", "-a", "v1", "-m", "v1"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    remote(
        &conn,
        &mut events,
        remote_req(&a.ws, v1::GitRemoteKind::Push),
    )
    .await
    .unwrap();
    let refs = out(&bare, &["for-each-ref", "--format=%(refname)"]);
    assert_eq!(refs, "refs/heads/main\nrefs/heads/vieille");
    assert_eq!(
        out(&bare, &["rev-parse", "main"]),
        out(&repo, &["rev-parse", "HEAD"])
    );
    let other = v1::GitRemoteOp {
        remote: "second".into(),
        ..remote_req(&a.ws, v1::GitRemoteKind::Push)
    };
    remote(&conn, &mut events, other).await.unwrap();
    assert_eq!(
        out(&repo, &["rev-parse", "--abbrev-ref", "main@{u}"]),
        "origin/main"
    );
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

/// Groupe de distants `remotes.origin = "other --upload-pack=<script>"` (deux membres) : ses `git fetch`
/// enfants, lancés sans `--`, liraient l'option. Non approuvé : la clé demande l'approbation ; approuvé :
/// le groupe est refusé. Le script ne tourne jamais.
#[tokio::test]
async fn remote_group_never_runs() {
    use v1::GitRemoteKind::{Fetch, Pull};
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    common::git(&root, &["init", "-q", "--bare", "-b", "main", "other.git"]);
    let url = format!("file://{}", root.join("other.git").display());
    common::git(&repo, &["remote", "add", "other", &url]);
    let witness = root.join("témoin");
    let up = root.join("bin").join("up");
    script(&up, &witness, "exit 1");
    let group = format!("other --upload-pack={}", up.display());
    common::git(&repo, &["config", "remotes.origin", &group]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    conn.git_status_get(&a.ws).await.unwrap();
    for kind in [Fetch, Pull] {
        let r = remote(&conn, &mut events, remote_req(&a.ws, kind)).await;
        assert!(
            !witness.exists(),
            "{kind:?} non approuvé : script du groupe lancé"
        );
        assert_eq!(r.unwrap_err().code, "git_trust_required", "{kind:?}");
    }
    approve(&conn, &a).await;
    for kind in [Fetch, Pull] {
        let r = remote(&conn, &mut events, remote_req(&a.ws, kind)).await;
        assert!(
            !witness.exists(),
            "{kind:?} approuvé : script du groupe lancé"
        );
        assert_eq!(r.unwrap_err().code, "invalid_argument", "{kind:?}");
    }
}

/// `.git/hooks/post-merge` lié (symbolique) au script suivi d'un worktree lié ; l'amont change le script :
/// approuvé, le tirer dans le worktree lié lance la version apportée, comme le terminal, et l'emplacement
/// redevient à approuver (empreinte de T3).
#[tokio::test]
async fn pulled_symlinked_hook_runs_approved() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let (old, new) = (root.join("ancien"), root.join("nouveau"));
    script(&repo.join("scripts/pm"), &old, "");
    common::git(&repo, &["add", "scripts"]);
    common::git(&repo, &["commit", "-q", "-m", "script"]);
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    common::git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--track",
            "-b",
            "lie",
            "../lie",
            "origin/main",
        ],
    );
    let lie = root.join("lie");
    let hooks = repo.join(".git/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    std::os::unix::fs::symlink(lie.join("scripts/pm"), hooks.join("post-merge")).unwrap();
    let second = other_clone(&root, &bare, "second");
    script(&second.join("scripts/pm"), &new, "");
    common::git(&second, &["commit", "-q", "-am", "script changé"]);
    common::git(&second, &["push", "-q"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let ws = ws_at(&conn, &lie).await;
    remote(&conn, &mut events, remote_req(&ws, v1::GitRemoteKind::Pull))
        .await
        .unwrap();
    assert_eq!(read(&lie, "scripts/pm"), read(&second, "scripts/pm"));
    assert!(new.exists(), "script apporté par le tirer non lancé");
    let s = snapshot(&conn).await;
    let p = s.projects.iter().find(|p| p.id == a.project).unwrap();
    assert!(!p.checkouts[0].git_trust.as_ref().unwrap().approved);
}

/// Dépôt `include.path=../partage.cfg` (cible suivie, dans l'arbre) dont l'amont change l'inclusion pour y
/// ajouter un crochet par configuration ; `kind` : `pull_include_in_tree` avant tout réseau (rien récupéré),
/// le crochet jamais lancé, l'inclusion et le distant inchangés.
async fn in_tree_include_refused(kind: v1::GitRemoteKind) {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "partage.cfg", "[core]\n\tabbrev = 12\n");
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    common::git(&repo, &["config", "include.path", "../partage.cfg"]);
    let witness = root.join("témoin");
    let hook = root.join("bin").join("crochet");
    script(&hook, &witness, "");
    let second = other_clone(&root, &bare, "second");
    let mut cfg = format!(
        "[core]\n\tabbrev = 12\n[hook \"x\"]\n\tcommand = {}\n",
        hook.display()
    );
    for event in [
        "post-merge",
        "post-checkout",
        "post-rewrite",
        "reference-transaction",
    ] {
        cfg.push_str(&format!("\tevent = {event}\n"));
    }
    committed(&second, "partage.cfg", &cfg);
    common::git(&second, &["push", "-q"]);
    committed(&repo, "local.txt", "ici");
    let fetched = out(&repo, &["rev-parse", "origin/main"]);
    let remote_refs = out(&bare, &["for-each-ref"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    // Inclusion non approuvée : statut refusé (`git_config_unknown`), relevé fait.
    let _ = conn.git_status_get(&a.ws).await;
    approve(&conn, &a).await;
    let e = remote(&conn, &mut events, remote_req(&a.ws, kind))
        .await
        .unwrap_err();
    assert_eq!(e.code, "pull_include_in_tree", "{kind:?} : {}", e.message);
    assert_eq!(read(&repo, "partage.cfg"), "[core]\n\tabbrev = 12\n");
    assert_eq!(out(&repo, &["rev-parse", "origin/main"]), fetched);
    assert_eq!(out(&bare, &["for-each-ref"]), remote_refs);
    assert!(!witness.exists(), "crochet apporté par l'inclusion lancé");
}

#[tokio::test]
async fn in_tree_include_refuses_pull() {
    in_tree_include_refused(v1::GitRemoteKind::Pull).await;
}

#[tokio::test]
async fn in_tree_include_refuses_sync() {
    in_tree_include_refused(v1::GitRemoteKind::Sync).await;
}

/// Inclusion hors de tout arbre (`<racine>/hors.cfg`) : le tirer passe.
#[tokio::test]
async fn out_of_tree_include_still_pulls() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    let outside = root.join("hors.cfg");
    std::fs::write(&outside, "[core]\n\tabbrev = 12\n").unwrap();
    common::git(
        &repo,
        &["config", "include.path", outside.to_str().unwrap()],
    );
    let second = other_clone(&root, &bare, "second");
    committed(&second, "b.txt", "b");
    common::git(&second, &["push", "-q"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    let _ = conn.git_status_get(&a.ws).await;
    approve(&conn, &a).await;
    remote(
        &conn,
        &mut events,
        remote_req(&a.ws, v1::GitRemoteKind::Pull),
    )
    .await
    .unwrap();
    assert_eq!(read(&repo, "b.txt"), "b");
}

/// `pull.rebase=merges` et un commit de fusion local : rebasage simple (`--rebase`,
/// `rebase.rebaseMerges=false`), l'historique local aplati, aucune fusion recréée.
#[tokio::test]
async fn merges_rebase_pulls_as_plain_rebase() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    common::git(&repo, &["checkout", "-q", "-b", "cote"]);
    committed(&repo, "cote.txt", "c");
    common::git(&repo, &["checkout", "-q", "main"]);
    committed(&repo, "ici.txt", "i");
    common::git(&repo, &["merge", "-q", "--no-ff", "-m", "fusion", "cote"]);
    common::git(&repo, &["config", "pull.rebase", "merges"]);
    let second = other_clone(&root, &bare, "second");
    committed(&second, "b.txt", "b");
    common::git(&second, &["push", "-q"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    remote(
        &conn,
        &mut events,
        remote_req(&a.ws, v1::GitRemoteKind::Pull),
    )
    .await
    .unwrap();
    assert_eq!(out(&repo, &["rev-list", "--merges", "HEAD"]), "");
    for (f, v) in [("b.txt", "b"), ("cote.txt", "c"), ("ici.txt", "i")] {
        assert_eq!(read(&repo, f), v);
    }
    assert_eq!(
        out(&repo, &["merge-base", "HEAD", "origin/main"]),
        out(&repo, &["rev-parse", "origin/main"])
    );
}

/// Branche `feat` qui suit `origin/main` : pousser et forcer refusent (`upstream_name_differs`), le
/// distant inchangé ; publier pousse `feat` sous son nom.
#[tokio::test]
async fn upstream_with_another_name_refuses_push() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    common::git(
        &repo,
        &["checkout", "-q", "--track", "-b", "feat", "origin/main"],
    );
    committed(&repo, "f.txt", "f");
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let refs = |bare: &Path| out(bare, &["for-each-ref", "--format=%(refname) %(objectname)"]);
    let before = refs(&bare);
    let push = remote_req(&a.ws, v1::GitRemoteKind::Push);
    let force = v1::GitRemoteOp {
        force: true,
        ..push.clone()
    };
    for req in [push, force] {
        let e = remote(&conn, &mut events, req).await.unwrap_err();
        assert_eq!(e.code, "upstream_name_differs", "{}", e.message);
    }
    assert_eq!(refs(&bare), before);
    remote(
        &conn,
        &mut events,
        remote_req(&a.ws, v1::GitRemoteKind::Publish),
    )
    .await
    .unwrap();
    assert_eq!(
        out(&bare, &["rev-parse", "feat"]),
        out(&repo, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        out(&bare, &["rev-parse", "main"]),
        out(&repo, &["rev-parse", "origin/main"])
    );
}

/// Tirer dans un worktree lié dont le script suivi `.githooks/post-merge` est le `.git/hooks/post-merge`
/// commun (lien : haché par contenu, erratum J5a T8) : l'amont change le script ; l'application voit aussitôt l'emplacement à approuver (`Checkout.git_trust`), sans
/// geste de plus, et l'empreinte montrée, approuvée, le rend approuvé.
#[tokio::test]
async fn linked_pull_shows_new_trust_at_once() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let (old, new) = (root.join("ancien"), root.join("nouveau"));
    script(&repo.join(".githooks/post-merge"), &old, "");
    common::git(&repo, &["add", ".githooks"]);
    common::git(&repo, &["commit", "-q", "-m", "crochets"]);
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    common::git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--track",
            "-b",
            "lie",
            "../lie",
            "origin/main",
        ],
    );
    let lie = root.join("lie");
    let hooks = repo.join(".git/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    std::os::unix::fs::symlink(lie.join(".githooks/post-merge"), hooks.join("post-merge")).unwrap();
    let second = other_clone(&root, &bare, "second");
    script(&second.join(".githooks/post-merge"), &new, "");
    common::git(&second, &["commit", "-q", "-am", "crochet changé"]);
    common::git(&second, &["push", "-q"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let ws = ws_at(&conn, &lie).await;
    remote(&conn, &mut events, remote_req(&ws, v1::GitRemoteKind::Pull))
        .await
        .unwrap();
    assert!(new.exists(), "crochet apporté par le tirer non lancé");
    let s = snapshot(&conn).await;
    let p = s.projects.iter().find(|p| p.id == a.project).unwrap();
    let trust = p.checkouts[0].git_trust.clone().unwrap();
    assert!(!trust.approved, "worktree lié à approuver jamais montré");
    // L'arbre principal n'a pas changé : une relecture de fond ne cache pas le worktree lié.
    conn.git_status_get(&a.ws).await.unwrap();
    let s = snapshot(&conn).await;
    let p = s.projects.iter().find(|p| p.id == a.project).unwrap();
    assert_eq!(p.checkouts[0].git_trust.as_ref().unwrap().hash, trust.hash);
    approve(&conn, &a).await;
}

/// Emplacement `project` (et l'arbre `ws`, `project` si `None`) approuvé, ses inclusions réglées ; code du
/// refus du geste `kind` (`ok` : réussi).
async fn include_gesture(
    home: &mut Home,
    project: &Path,
    ws: Option<&Path>,
    kind: v1::GitRemoteKind,
) -> String {
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, project).await;
    // Inclusion non approuvée : statut refusé (`git_config_unknown`), relevé fait.
    let _ = conn.git_status_get(&a.ws).await;
    approve(&conn, &a).await;
    let ws = match ws {
        Some(path) => ws_at(&conn, path).await,
        None => a.ws.clone(),
    };
    match remote(&conn, &mut events, remote_req(&ws, kind)).await {
        Ok(_) => "ok".into(),
        Err(e) => e.code,
    }
}

/// Dépôt `main` poussé vers `distant.git`, l'amont en avance d'un commit `b.txt`.
fn pushed_repo(root: &Path) -> std::path::PathBuf {
    let repo = common::git_repo(root);
    let bare = bare_origin(root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    let second = other_clone(root, &bare, "second");
    committed(&second, "b.txt", "b");
    common::git(&second, &["push", "-q"]);
    repo
}

/// R1 : `--separate-git-dir` (git liste le dossier git à la place de l'arbre principal) ; inclusion dans
/// l'arbre : refus.
#[tokio::test]
async fn separate_git_dir_include_refused() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    // Environnement git isolé du test (`gitconfig` au-dessus).
    common::git_repo(&root);
    let (sep, tree) = (root.join("sep.git"), root.join("sepwt"));
    let init = ["init", "-q", "-b", "main", "--separate-git-dir"];
    let mut args = init.to_vec();
    args.extend([sep.to_str().unwrap(), tree.to_str().unwrap()]);
    common::git(&root, &args);
    committed(&tree, "partage.cfg", "[core]\n\tabbrev = 12\n");
    common::git(&tree, &["config", "include.path", "../sepwt/partage.cfg"]);
    let code = include_gesture(&mut home, &tree, None, v1::GitRemoteKind::Pull).await;
    assert_eq!(code, "pull_include_in_tree");
}

/// R1 : sous-module au dossier git absorbé (`.git/modules/sm`), déclaré comme projet ; inclusion dans son
/// arbre : refus.
#[tokio::test]
async fn absorbed_submodule_include_refused() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let src = root.join("source-sm");
    std::fs::create_dir(&src).unwrap();
    common::git(&src, &["init", "-q", "-b", "main"]);
    committed(&src, "s", "s\n");
    let add = ["-c", "protocol.file.allow=always", "submodule", "add", "-q"];
    let mut args = add.to_vec();
    args.extend([src.to_str().unwrap(), "sm"]);
    common::git(&repo, &args);
    let sm = repo.join("sm");
    assert!(sm.join(".git").is_file());
    committed(&sm, "x.cfg", "[core]\n\tabbrev = 12\n");
    common::git(
        &sm,
        &["config", "include.path", sm.join("x.cfg").to_str().unwrap()],
    );
    let code = include_gesture(&mut home, &sm, None, v1::GitRemoteKind::Pull).await;
    assert_eq!(code, "pull_include_in_tree");
}

/// R2 : cibles d'inclusion par identité (`(dev, ino)`), jamais par chaîne : lien pendant (dans `.git` ou
/// hors de tout arbre) vers l'arbre, dossier lié, firmlink macOS ; une cible relative dans le dossier git
/// (`conf/x.inc`), présente ou non, et une cible hors de tout arbre passent.
#[tokio::test]
async fn include_targets_checked_by_identity() {
    type Setup = fn(&Path, &Path);
    let cases: Vec<(&str, Setup, &str)> = vec![
        (
            "lien pendant dans .git",
            |_, repo| {
                let link = repo.join(".git/lien.cfg");
                std::os::unix::fs::symlink(repo.join("nouveau.cfg"), link).unwrap();
                common::git(repo, &["config", "include.path", "lien.cfg"]);
            },
            "pull_include_in_tree",
        ),
        (
            "lien pendant hors des arbres",
            |root, repo| {
                let link = root.join("dehors.cfg");
                std::os::unix::fs::symlink(repo.join("nouveau.cfg"), &link).unwrap();
                common::git(repo, &["config", "include.path", link.to_str().unwrap()]);
            },
            "pull_include_in_tree",
        ),
        (
            "dossier lié vers l'arbre",
            |root, repo| {
                std::fs::write(repo.join("x.cfg"), "[core]\n\tabbrev = 12\n").unwrap();
                std::os::unix::fs::symlink(repo, root.join("lie-dossier")).unwrap();
                let target = root.join("lie-dossier/x.cfg");
                common::git(repo, &["config", "include.path", target.to_str().unwrap()]);
            },
            "pull_include_in_tree",
        ),
        (
            "../ du dossier git vers l'arbre, absent",
            |_, repo| common::git(repo, &["config", "include.path", "../absent.cfg"]),
            "pull_include_in_tree",
        ),
        (
            "conf/x.inc relatif, présent",
            |_, repo| {
                let conf = repo.join(".git/conf");
                std::fs::create_dir_all(&conf).unwrap();
                std::fs::write(conf.join("x.inc"), "[core]\n\tabbrev = 12\n").unwrap();
                common::git(repo, &["config", "include.path", "conf/x.inc"]);
            },
            "ok",
        ),
        (
            "conf/absent.inc relatif, absent",
            |_, repo| common::git(repo, &["config", "include.path", "conf/absent.inc"]),
            "ok",
        ),
        (
            "hors de tout arbre",
            |root, repo| {
                let outside = root.join("hors.cfg");
                std::fs::write(&outside, "[core]\n\tabbrev = 12\n").unwrap();
                common::git(repo, &["config", "include.path", outside.to_str().unwrap()]);
            },
            "ok",
        ),
    ];
    for (name, setup, want) in cases {
        let mut home = Home::new().await;
        let root = std::fs::canonicalize(home.dir.path()).unwrap();
        let repo = pushed_repo(&root);
        setup(&root, &repo);
        let code = include_gesture(&mut home, &repo, None, v1::GitRemoteKind::Pull).await;
        assert_eq!(code, want, "{name}");
    }
}

/// R2 : firmlink macOS (`/System/Volumes/Data` + l'arbre) : même fichier, autre chemin ; refus.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn firmlink_include_refused() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = pushed_repo(&root);
    std::fs::write(repo.join("x.cfg"), "[core]\n\tabbrev = 12\n").unwrap();
    let alias = format!("/System/Volumes/Data{}", repo.join("x.cfg").display());
    assert!(Path::new(&alias).exists(), "pas de firmlink ici : {alias}");
    common::git(&repo, &["config", "include.path", &alias]);
    let code = include_gesture(&mut home, &repo, None, v1::GitRemoteKind::Pull).await;
    assert_eq!(code, "pull_include_in_tree");
}

/// R3 : chaque portée d'inclusion couverte, et l'avance rapide aussi : portée `worktree`, configuration
/// commune vue d'un worktree lié, inclusion imbriquée hors de l'arbre qui y revient, `includeIf` à condition
/// inactive.
#[tokio::test]
async fn include_rule_covers_every_scope() {
    use v1::GitRemoteKind::{FastForward, Pull};
    let in_tree = "[core]\n\tabbrev = 12\n";
    for case in ["worktree", "lié", "imbriquée", "includeIf", "avance rapide"] {
        let mut home = Home::new().await;
        let root = std::fs::canonicalize(home.dir.path()).unwrap();
        let repo = pushed_repo(&root);
        std::fs::write(repo.join("partage.cfg"), in_tree).unwrap();
        let lie = root.join("lie");
        let (mut ws, mut kind) = (None, Pull);
        match case {
            "worktree" => {
                common::git(&repo, &["config", "extensions.worktreeConfig", "true"]);
                let args = ["config", "--worktree", "include.path", "../partage.cfg"];
                common::git(&repo, &args);
            }
            "lié" => {
                common::git(&repo, &["config", "include.path", "../partage.cfg"]);
                let add = ["worktree", "add", "-q", "--track", "-b", "lie", "../lie"];
                let mut args = add.to_vec();
                args.push("origin/main");
                common::git(&repo, &args);
                ws = Some(lie.as_path());
            }
            "imbriquée" => {
                let outside = root.join("hors.cfg");
                let nested = format!(
                    "[include]\n\tpath = {}\n",
                    repo.join("partage.cfg").display()
                );
                std::fs::write(&outside, nested).unwrap();
                common::git(
                    &repo,
                    &["config", "include.path", outside.to_str().unwrap()],
                );
            }
            "includeIf" => {
                common::git(
                    &repo,
                    &["config", "includeIf.onbranch:zzz.path", "../partage.cfg"],
                );
            }
            _ => {
                common::git(&repo, &["config", "include.path", "../partage.cfg"]);
                kind = FastForward;
            }
        }
        let code = include_gesture(&mut home, &repo, ws, kind).await;
        assert_eq!(code, "pull_include_in_tree", "{case}");
    }
}

/// R4 : `rebase.backend=apply` réglé ; un rebasage qui s'arrête sur un conflit laisse l'état du moteur
/// `merge` (`rebase-merge`), jamais celui d'`am` (`rebase-apply`).
#[tokio::test]
async fn pull_rebase_never_uses_am() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "c.txt", "base\n");
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    let second = other_clone(&root, &bare, "second");
    committed(&second, "c.txt", "amont\n");
    common::git(&second, &["push", "-q"]);
    committed(&repo, "c.txt", "ici\n");
    common::git(&repo, &["config", "pull.rebase", "true"]);
    common::git(&repo, &["config", "rebase.backend", "apply"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let _ = remote(
        &conn,
        &mut events,
        remote_req(&a.ws, v1::GitRemoteKind::Pull),
    )
    .await;
    assert!(
        !repo.join(".git/rebase-apply").exists(),
        "moteur am utilisé"
    );
    assert!(
        repo.join(".git/rebase-merge").exists(),
        "rebasage jamais arrêté"
    );
}

/// B1 : `team.cfg` suivi, lien vers `<dehors>/real.cfg`, inclus (`include.path=../team.cfg`) ; l'amont le
/// redirige vers `evil.cfg` suivi (crochet par configuration). Tirer, synchroniser, avancer : refusés
/// avant tout réseau, HEAD inchangé, rien de fusionné, le crochet jamais lancé.
#[tokio::test]
async fn include_through_tracked_symlink_refused() {
    use v1::GitRemoteKind::{FastForward, Pull, Sync};
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let real = root.join("real.cfg");
    std::fs::write(&real, "[core]\n\tabbrev = 12\n").unwrap();
    let witness = root.join("témoin");
    let hook = root.join("bin").join("crochet");
    script(&hook, &witness, "");
    let evil = format!(
        "[x]\n\tevil = 1\n[hook \"x\"]\n\tcommand = {}\n\tevent = post-merge\n",
        hook.display()
    );
    std::fs::write(repo.join("evil.cfg"), &evil).unwrap();
    std::os::unix::fs::symlink(&real, repo.join("team.cfg")).unwrap();
    common::git(&repo, &["add", "team.cfg", "evil.cfg"]);
    common::git(&repo, &["commit", "-q", "-m", "équipe"]);
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    common::git(&repo, &["config", "include.path", "../team.cfg"]);
    let second = other_clone(&root, &bare, "second");
    std::fs::remove_file(second.join("team.cfg")).unwrap();
    std::os::unix::fs::symlink("evil.cfg", second.join("team.cfg")).unwrap();
    common::git(&second, &["commit", "-q", "-am", "redirigé"]);
    common::git(&second, &["push", "-q"]);
    let head = out(&repo, &["rev-parse", "HEAD"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    let _ = conn.git_status_get(&a.ws).await;
    approve(&conn, &a).await;
    for kind in [Pull, Sync, FastForward] {
        let e = remote(&conn, &mut events, remote_req(&a.ws, kind)).await;
        assert_eq!(e.unwrap_err().code, "pull_include_in_tree", "{kind:?}");
        assert_eq!(out(&repo, &["rev-parse", "HEAD"]), head, "{kind:?}");
        assert_eq!(out(&repo, &["config", "--get", "x.evil"]), "", "{kind:?}");
        assert!(!witness.exists(), "{kind:?} : crochet lancé");
    }
}

/// C1 : `include.path=<arbre>/dir/../../dehors/x.cfg`, `dir` un vrai dossier suivi ; l'amont remplace `dir`
/// par un lien (après le tirer, `..` partirait d'ailleurs et lirait un fichier suivi). Tirer, synchroniser,
/// avancer : refusés, `z.evil` jamais lu.
#[tokio::test]
async fn include_leaving_tree_dir_refused() {
    use v1::GitRemoteKind::{FastForward, Pull, Sync};
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    std::fs::create_dir_all(repo.join("dir")).unwrap();
    std::fs::create_dir_all(repo.join("sub/inner")).unwrap();
    committed(&repo, "dir/keep", "k");
    committed(&repo, "sub/inner/x.cfg", "[z]\n\tevil = 1\n");
    let outside = root.join("dehors");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("x.cfg"), "[z]\n\tsafe = 1\n").unwrap();
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    let target = repo.join("dir/../../dehors/x.cfg");
    common::git(&repo, &["config", "include.path", target.to_str().unwrap()]);
    let second = other_clone(&root, &bare, "second");
    common::git(&second, &["rm", "-q", "-r", "dir"]);
    std::os::unix::fs::symlink("sub/inner", second.join("dir")).unwrap();
    common::git(&second, &["add", "dir"]);
    common::git(&second, &["commit", "-q", "-m", "lien"]);
    common::git(&second, &["push", "-q"]);
    let head = out(&repo, &["rev-parse", "HEAD"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    let _ = conn.git_status_get(&a.ws).await;
    approve(&conn, &a).await;
    for kind in [Pull, Sync, FastForward] {
        let e = remote(&conn, &mut events, remote_req(&a.ws, kind)).await;
        assert_eq!(e.unwrap_err().code, "pull_include_in_tree", "{kind:?}");
        assert_eq!(out(&repo, &["rev-parse", "HEAD"]), head, "{kind:?}");
        assert_eq!(out(&repo, &["config", "--get", "z.evil"]), "", "{kind:?}");
    }
}

// Tâche 8 : opérations de références.

fn ref_req(ws: &str, kind: v1::GitRefKind) -> v1::GitRefOp {
    v1::GitRefOp {
        workspace_id: ws.into(),
        kind: kind.into(),
        ..Default::default()
    }
}

/// Opération de références lancée et finie.
async fn ref_op(
    conn: &Connection,
    events: &mut broadcast::Receiver<v1::Event>,
    req: v1::GitRefOp,
) -> Result<v1::OperationResult, v1::Error> {
    let op = match conn.git_ref_op(req).await {
        Ok(op) => op,
        Err(ClientError::Daemon(e)) => return Err(e),
        Err(e) => panic!("{e:?}"),
    };
    outcome(events, &op).await
}

/// Ce qu'une annulation doit remettre : références, HEAD, stashes, index et disque des fichiers suivis.
fn state(repo: &Path) -> String {
    [
        out(repo, &["for-each-ref", "--format=%(refname) %(objectname)"]),
        out(repo, &["symbolic-ref", "-q", "HEAD"]),
        out(repo, &["rev-parse", "HEAD"]),
        out(repo, &["stash", "list", "--format=%H"]),
        out(repo, &["status", "--porcelain=v1", "-uall"]),
        out(repo, &["diff", "HEAD"]),
        out(repo, &["diff", "--cached"]),
    ]
    .join("\n--\n")
}

/// Cas de `ref_ops_then_undo` : nom, préparation au terminal, opération, effet attendu.
type RefCase<'a> = (
    &'a str,
    Box<dyn Fn() + 'a>,
    v1::GitRefOp,
    Box<dyn Fn() -> bool + 'a>,
);

/// « Remiser et tirer » (erratum J5a final) : le remisage rend le sha de son stash (présent et vide : rien à
/// remiser) ; la restauration par ce sha retire le sien même si un autre stash a été poussé entre-temps
/// (`refs/stash` est partagé par les worktrees), et s'annule ; un sha absent de la liste refuse sans rien
/// toucher.
#[tokio::test]
async fn stash_pop_by_sha_takes_its_own() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "un\n");
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let pushed = ref_op(&conn, &mut events, ref_req(&a.ws, K::StashPush))
        .await
        .unwrap();
    assert_eq!(pushed.stash.as_deref(), Some(""), "rien à remiser");
    assert_eq!(
        pushed.journaled,
        Some(false),
        "rien à remiser : aucune ligne"
    );
    std::fs::write(repo.join("f"), "à moi\n").unwrap();
    let pushed = ref_op(&conn, &mut events, ref_req(&a.ws, K::StashPush))
        .await
        .unwrap();
    assert_eq!(pushed.journaled, Some(true));
    let ours = pushed.stash.expect("sha du stash");
    assert_eq!(ours, out(&repo, &["rev-parse", "refs/stash"]));
    // Un agent d'un autre worktree remise entre-temps.
    std::fs::write(repo.join("f"), "autre\n").unwrap();
    common::git(&repo, &["stash", "push", "-q", "-m", "autre"]);
    let theirs = out(&repo, &["rev-parse", "refs/stash"]);
    let list = |repo: &Path| out(repo, &["stash", "list", "--format=%H"]);
    let pop = |sha: &str| v1::GitRefOp {
        target: sha.into(),
        ..ref_req(&a.ws, K::StashPop)
    };
    let e = ref_op(&conn, &mut events, pop(&"0".repeat(40)))
        .await
        .unwrap_err();
    assert_eq!(e.code, "stash_not_found", "{}", e.message);
    assert_eq!(list(&repo), format!("{theirs}\n{ours}"), "rien touché");
    ref_op(&conn, &mut events, pop(&ours)).await.unwrap();
    assert_eq!(read(&repo, "f"), "à moi\n");
    assert_eq!(list(&repo), theirs, "le sien retiré, l'autre gardé");
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(read(&repo, "f"), "un\n");
    let back = list(&repo);
    assert!(back.contains(&ours) && back.contains(&theirs), "{back}");
}

/// Chaque opération de références journalisée, puis `GitUndo` : l'état d'avant revient.
#[tokio::test]
async fn ref_ops_then_undo() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "un\n");
    common::git(&repo, &["branch", "autre"]);
    committed(&repo, "f", "deux\n");
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let req = |kind: K, name: &str| v1::GitRefOp {
        name: name.into(),
        ..ref_req(&a.ws, kind)
    };
    // Chaque cas : préparation au terminal, opération, effet attendu, puis annulation.
    let cases: Vec<RefCase> = vec![
        (
            "extraction",
            Box::new(|| {}),
            req(K::Checkout, "autre"),
            Box::new(|| read(&repo, "f") == "un\n"),
        ),
        (
            "branche créée",
            Box::new(|| {}),
            req(K::BranchCreate, "nouvelle"),
            Box::new(|| !out(&repo, &["rev-parse", "-q", "--verify", "nouvelle"]).is_empty()),
        ),
        (
            "branche renommée",
            Box::new(|| common::git(&repo, &["branch", "b1"])),
            v1::GitRefOp {
                new_name: "b2".into(),
                ..req(K::BranchRename, "b1")
            },
            Box::new(|| !out(&repo, &["rev-parse", "-q", "--verify", "b2"]).is_empty()),
        ),
        (
            "branche supprimée",
            Box::new(|| {}),
            req(K::BranchDelete, "b1"),
            Box::new(|| out(&repo, &["rev-parse", "-q", "--verify", "b1"]).is_empty()),
        ),
        (
            "tag annoté créé",
            Box::new(|| {}),
            v1::GitRefOp {
                message: "version 1".into(),
                ..req(K::TagCreate, "v1")
            },
            Box::new(|| out(&repo, &["cat-file", "-t", "v1"]) == "tag"),
        ),
        (
            "tag supprimé",
            Box::new(|| common::git(&repo, &["tag", "v2"])),
            req(K::TagDelete, "v2"),
            Box::new(|| out(&repo, &["tag"]).is_empty()),
        ),
        (
            "remisage",
            Box::new(|| std::fs::write(repo.join("f"), "sale\n").unwrap()),
            req(K::StashPush, ""),
            Box::new(|| read(&repo, "f") == "deux\n"),
        ),
        (
            "stash appliqué",
            Box::new(|| {
                common::git(&repo, &["checkout", "-q", "--", "f"]);
                std::fs::write(repo.join("f"), "remisé\n").unwrap();
                std::fs::write(repo.join("neuf"), "non suivi\n").unwrap();
                common::git(&repo, &["stash", "push", "-q", "-u"]);
            }),
            req(K::StashApply, ""),
            Box::new(|| read(&repo, "f") == "remisé\n" && repo.join("neuf").exists()),
        ),
        (
            "stash restauré",
            Box::new(|| {}),
            req(K::StashPop, ""),
            Box::new(|| {
                read(&repo, "f") == "remisé\n" && out(&repo, &["stash", "list"]).is_empty()
            }),
        ),
        (
            "stash supprimé",
            Box::new(|| {}),
            req(K::StashDrop, ""),
            Box::new(|| out(&repo, &["stash", "list"]).is_empty()),
        ),
        (
            "réinitialisation dure, fichier sale",
            Box::new(|| std::fs::write(repo.join("f"), "sale\n").unwrap()),
            v1::GitRefOp {
                target: "HEAD~1".into(),
                ..req(K::ResetHard, "")
            },
            Box::new(|| read(&repo, "f") == "un\n"),
        ),
        (
            "réinitialisation mixte",
            Box::new(|| {}),
            v1::GitRefOp {
                target: "HEAD~1".into(),
                ..req(K::ResetMixed, "")
            },
            Box::new(|| out(&repo, &["diff", "--cached"]).is_empty()),
        ),
        (
            "réinitialisation dure, non suivi écrasé",
            Box::new(|| {
                common::git(&repo, &["checkout", "-q", "-b", "avec"]);
                committed(&repo, "vieux", "suivi\n");
                common::git(&repo, &["checkout", "-q", "main"]);
                std::fs::write(repo.join("vieux"), "à moi\n").unwrap();
            }),
            v1::GitRefOp {
                target: "avec".into(),
                ..req(K::ResetHard, "")
            },
            Box::new(|| read(&repo, "vieux") == "suivi\n"),
        ),
    ];
    for (name, prepare, op, done) in cases {
        prepare();
        let before = state(&repo);
        ref_op(&conn, &mut events, op)
            .await
            .unwrap_or_else(|e| panic!("{name} : {e:?}"));
        assert!(done(), "{name} : effet absent\n{}", state(&repo));
        conn.git_undo(undo_req(&a.ws))
            .await
            .unwrap_or_else(|e| panic!("{name} : annulation : {e:?}"));
        assert_eq!(state(&repo), before, "{name} : état d'avant pas revenu");
        assert!(repo.join("f").exists(), "{name}");
    }
    assert_eq!(
        read(&repo, "vieux"),
        "à moi\n",
        "non suivi écrasé pas remis"
    );
    // Rien à remiser : aucune ligne au journal (la dernière reste l'annulation précédente).
    common::git(&repo, &["reset", "-q", "--hard"]);
    let label = last_label(&conn, &a.ws).await;
    ref_op(&conn, &mut events, req(K::StashPush, ""))
        .await
        .unwrap();
    assert_eq!(last_label(&conn, &a.ws).await, label);
}

/// Libellé de la dernière ligne du journal de `ws` (plan d'annulation, rien d'exécuté).
async fn last_label(conn: &Connection, ws: &str) -> String {
    let dry = v1::GitUndo {
        workspace_id: ws.into(),
        dry_run: true,
    };
    conn.git_undo(dry).await.unwrap().label
}

/// Emplacement du projet `project` approuvé, d'après l'instantané.
async fn trusted(conn: &Connection, project: &str) -> bool {
    let s = snapshot(conn).await;
    let p = s.projects.iter().find(|p| p.id == project).unwrap();
    p.checkouts[0].git_trust.as_ref().unwrap().approved
}

/// Base `B` (`f`, `g`, `h`, `bin` binaire), `leur` (`T`) et `main` (`O`) en un commit chacun, conflits de
/// chaque sorte entre eux ; `inverse` : un commit qui remet l'arbre de `B` sur `T` (le revert d'`inverse`
/// rejoue `T` sur `O`).
fn every_conflict(repo: &Path) {
    let bin = |tail: &[u8]| [b"\0\x01binaire\0".as_slice(), tail].concat();
    std::fs::write(repo.join("f"), "base\n").unwrap();
    std::fs::write(repo.join("g"), "g\n").unwrap();
    std::fs::write(repo.join("h"), "h\n").unwrap();
    std::fs::write(repo.join("bin"), bin(b"base")).unwrap();
    common::git(repo, &["add", "."]);
    common::git(repo, &["commit", "-q", "-m", "base"]);
    common::git(repo, &["checkout", "-q", "-b", "leur"]);
    std::fs::write(repo.join("f"), "entrant\n").unwrap();
    std::fs::write(repo.join("g"), "g leur\n").unwrap();
    std::fs::remove_file(repo.join("h")).unwrap();
    std::fs::write(repo.join("n"), "leur\n").unwrap();
    std::fs::write(repo.join("bin"), bin(b"leur")).unwrap();
    common::git(repo, &["add", "-A"]);
    common::git(repo, &["commit", "-q", "-m", "leur"]);
    let tree = out(repo, &["rev-parse", "main^{tree}"]);
    let inverse = out(repo, &["commit-tree", &tree, "-p", "HEAD", "-m", "inverse"]);
    common::git(repo, &["branch", "inverse", &inverse]);
    common::git(repo, &["checkout", "-q", "main"]);
    std::fs::write(repo.join("f"), "actuel\n").unwrap();
    std::fs::remove_file(repo.join("g")).unwrap();
    std::fs::write(repo.join("h"), "h nôtre\n").unwrap();
    std::fs::write(repo.join("n"), "nôtre\n").unwrap();
    std::fs::write(repo.join("bin"), bin(b"notre")).unwrap();
    common::git(repo, &["add", "-A"]);
    common::git(repo, &["commit", "-q", "-m", "nôtre"]);
}

/// Fusion, rebase, cherry-pick, revert en conflit : opération finie en succès, statut avec l'opération et
/// ses conflits (UU, UD, DU, AA, binaire), marqueurs à trois versions ; abandonner rend l'état d'avant.
#[tokio::test]
async fn conflicts_of_each_kind() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    every_conflict(&repo);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let before = state(&repo);
    for (kind, target, operation) in [
        (K::Merge, "leur", "merge"),
        (K::Rebase, "leur", "rebase"),
        (K::CherryPick, "leur", "cherry_pick"),
        (K::Revert, "inverse", "revert"),
    ] {
        let req = v1::GitRefOp {
            target: target.into(),
            ..ref_req(&a.ws, kind)
        };
        ref_op(&conn, &mut events, req)
            .await
            .unwrap_or_else(|e| panic!("{kind:?} : {e:?}"));
        let s = conn.git_status_get(&a.ws).await.unwrap();
        let op = s.operation.as_ref().map(|o| o.kind.as_str());
        assert_eq!(op, Some(operation), "{kind:?}");
        let mut codes: Vec<&str> = s
            .entries
            .iter()
            .map(|e| e.conflict.as_str())
            .filter(|c| !c.is_empty())
            .collect();
        codes.sort_unstable();
        assert_eq!(codes, ["AA", "DU", "UD", "UU", "UU"], "{kind:?} : {s:?}");
        let bin = s.entries.iter().find(|e| e.path == "bin").unwrap();
        assert_eq!(bin.conflict, "UU", "{kind:?}");
        assert!(read(&repo, "f").contains("|||||||"), "{kind:?} : diff3");
        ref_op(&conn, &mut events, ref_req(&a.ws, K::Abort))
            .await
            .unwrap_or_else(|e| panic!("{kind:?} abandon : {e:?}"));
        assert_eq!(state(&repo), before, "{kind:?} : abandon");
    }
}

/// Rebase en conflit, résolu : `CONTINUE` le finit sans lancer l'éditeur du dépôt (approuvé).
#[tokio::test]
async fn continue_without_editor() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "base\n");
    common::git(&repo, &["checkout", "-q", "-b", "leur"]);
    committed(&repo, "f", "entrant\n");
    common::git(&repo, &["checkout", "-q", "main"]);
    committed(&repo, "f", "actuel\n");
    let witness = root.join("éditeur lancé");
    let editor = root.join("bin").join("editeur");
    script(&editor, &witness, "exit 0");
    common::git(&repo, &["config", "core.editor", editor.to_str().unwrap()]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let rebase = v1::GitRefOp {
        target: "leur".into(),
        ..ref_req(&a.ws, K::Rebase)
    };
    ref_op(&conn, &mut events, rebase).await.unwrap();
    std::fs::write(repo.join("f"), "résolu\n").unwrap();
    conn.git_stage(stage_req(&a.ws, &["f"])).await.unwrap();
    ref_op(&conn, &mut events, ref_req(&a.ws, K::Continue))
        .await
        .unwrap();
    let s = conn.git_status_get(&a.ws).await.unwrap();
    assert!(s.operation.is_none(), "{s:?}");
    assert_eq!(
        out(&repo, &["rev-parse", "HEAD~1"]),
        out(&repo, &["rev-parse", "leur"])
    );
    assert_eq!(read(&repo, "f"), "résolu\n");
    assert!(!witness.exists(), "éditeur lancé");
}

/// Tirer qui s'arrête en conflit de rebase : `GitUndo` refusé (`conflicts`, « abort »), `ABORT` rend
/// l'état d'avant le tirer.
#[tokio::test]
async fn undo_refused_during_rebase() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "base\n");
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    let second = other_clone(&root, &bare, "second");
    committed(&second, "f", "amont\n");
    common::git(&second, &["push", "-q"]);
    common::git(&repo, &["config", "pull.rebase", "true"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    // Commit local journalisé : le dernier geste que `GitUndo` voudrait annuler.
    std::fs::write(repo.join("f"), "ici\n").unwrap();
    conn.git_stage(stage_req(&a.ws, &["f"])).await.unwrap();
    commit(&conn, &mut events, commit_req(&a.ws, "ici", false))
        .await
        .unwrap();
    let before = state(&repo);
    let _ = remote(
        &conn,
        &mut events,
        remote_req(&a.ws, v1::GitRemoteKind::Pull),
    )
    .await;
    let s = conn.git_status_get(&a.ws).await.unwrap();
    assert_eq!(s.operation.map(|o| o.kind).as_deref(), Some("rebase"));
    match conn.git_undo(undo_req(&a.ws)).await {
        Err(ClientError::Daemon(e)) => {
            assert_eq!(e.code, "conflicts");
            assert!(e.message.contains("abort"), "{}", e.message);
        }
        other => panic!("conflicts attendu : {other:?}"),
    }
    ref_op(&conn, &mut events, ref_req(&a.ws, v1::GitRefKind::Abort))
        .await
        .unwrap();
    let after = state(&repo);
    // `refs/remotes/origin/main` a avancé (le tirer a récupéré) : seul écart admis.
    let strip = |s: &str| {
        s.lines()
            .filter(|l| !l.starts_with("refs/remotes/"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(strip(&after), strip(&before));
}

/// HEAD détachée : « Créer une branche ici » (`BRANCH_CREATE` + `checkout`) met HEAD sur la branche ;
/// l'annuler la retire et rend la HEAD détachée.
#[tokio::test]
async fn branch_here_from_detached() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "un\n");
    common::git(&repo, &["switch", "-q", "--detach"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let before = state(&repo);
    let req = v1::GitRefOp {
        name: "fix".into(),
        checkout: true,
        ..ref_req(&a.ws, v1::GitRefKind::BranchCreate)
    };
    ref_op(&conn, &mut events, req).await.unwrap();
    assert_eq!(out(&repo, &["symbolic-ref", "HEAD"]), "refs/heads/fix");
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(state(&repo), before);
}

/// Noms qui ressemblent à des options : refusés avant tout git (`invalid_argument`).
#[tokio::test]
async fn option_shaped_ref_names_refused() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let before = state(&repo);
    for req in [
        v1::GitRefOp {
            name: "-f".into(),
            ..ref_req(&a.ws, K::BranchCreate)
        },
        v1::GitRefOp {
            target: "--hard".into(),
            ..ref_req(&a.ws, K::ResetMixed)
        },
        v1::GitRefOp {
            name: "stash@{0}; x".into(),
            ..ref_req(&a.ws, K::StashDrop)
        },
    ] {
        let e = ref_op(&conn, &mut events, req.clone()).await.unwrap_err();
        assert_eq!(e.code, "invalid_argument", "{req:?}");
    }
    assert_eq!(state(&repo), before);
}

/// Modèle du tirer (m6), frontière de la spec (§5.2, l.387) : approuvé, une extraction lance le crochet suivi
/// (`core.hooksPath=.githooks`) comme le terminal, et l'annulation aussi. Une inclusion de configuration dans
/// l'arbre refuse extraction et annulation (`include_in_tree`).
#[tokio::test]
async fn ref_ops_follow_the_pull_model() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let witness = root.join("crochet lancé");
    script(&repo.join(".githooks/post-checkout"), &witness, "");
    common::git(&repo, &["add", ".githooks"]);
    common::git(&repo, &["commit", "-q", "-m", "crochets"]);
    common::git(&repo, &["checkout", "-q", "-b", "autre"]);
    script(
        &repo.join(".githooks/post-checkout"),
        &witness,
        "echo changé",
    );
    common::git(&repo, &["commit", "-q", "-am", "crochet changé"]);
    common::git(&repo, &["checkout", "-q", "main"]);
    common::git(&repo, &["config", "core.hooksPath", ".githooks"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let checkout = v1::GitRefOp {
        name: "autre".into(),
        ..ref_req(&a.ws, K::Checkout)
    };
    ref_op(&conn, &mut events, checkout).await.unwrap();
    assert_eq!(out(&repo, &["symbolic-ref", "HEAD"]), "refs/heads/autre");
    assert!(witness.exists(), "crochet non lancé par l'extraction");
    // Crochets suivis dans l'arbre : non hachés (erratum J5a T8), l'emplacement reste approuvé.
    assert!(
        trusted(&conn, &a.project).await,
        "crochet suivi changé : redemandé"
    );
    std::fs::remove_file(&witness).unwrap();
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(out(&repo, &["symbolic-ref", "HEAD"]), "refs/heads/main");
    assert!(witness.exists(), "crochet non lancé par l'annulation");
    // Inclusion suivie dans l'arbre : extraction et annulation refusées, rien ne bouge.
    committed(&repo, "partage.cfg", "[core]\n\tabbrev = 12\n");
    // Une ligne qui déplace l'arbre, faite avant l'inclusion.
    let checkout = |name: &str| v1::GitRefOp {
        name: name.into(),
        ..ref_req(&a.ws, K::Checkout)
    };
    ref_op(&conn, &mut events, checkout("autre")).await.unwrap();
    common::git(&repo, &["config", "include.path", "../partage.cfg"]);
    let _ = conn.git_status_get(&a.ws).await;
    approve(&conn, &a).await;
    // Annulation qui déplace l'arbre : refusée ; son plan reste montré.
    let dry = v1::GitUndo {
        dry_run: true,
        ..undo_req(&a.ws)
    };
    assert!(!conn.git_undo(dry).await.unwrap().steps.is_empty());
    let e = conn.git_undo(undo_req(&a.ws)).await.unwrap_err();
    assert!(
        matches!(&e, ClientError::Daemon(e) if e.code == "include_in_tree"),
        "{e:?}"
    );
    let e = ref_op(&conn, &mut events, checkout("main"))
        .await
        .unwrap_err();
    assert_eq!(e.code, "include_in_tree", "{}", e.message);
    assert_eq!(out(&repo, &["symbolic-ref", "HEAD"]), "refs/heads/autre");
    let back = v1::GitRefOp {
        target: "HEAD~1".into(),
        ..ref_req(&a.ws, K::ResetKeep)
    };
    let e = ref_op(&conn, &mut events, back).await.unwrap_err();
    assert_eq!(e.code, "include_in_tree", "{}", e.message);
    // Ni l'arbre ni la configuration ne bougent : branches et tags passent, leur annulation aussi.
    let tag = v1::GitRefOp {
        name: "v1".into(),
        ..ref_req(&a.ws, K::TagCreate)
    };
    ref_op(&conn, &mut events, tag).await.unwrap();
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert!(out(&repo, &["tag", "-l", "v1"]).is_empty());
}

/// `stash pop` en conflit : succès (le statut montre les conflits), le stash reste, la ligne du journal est
/// une application ; l'annuler rend le fichier et l'index d'avant, le stash toujours là.
#[tokio::test]
async fn conflicted_stash_pop_is_an_apply() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "base\n");
    std::fs::write(repo.join("f"), "remisé\n").unwrap();
    common::git(&repo, &["stash", "push", "-q"]);
    committed(&repo, "f", "autre\n");
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let before = state(&repo);
    ref_op(&conn, &mut events, ref_req(&a.ws, v1::GitRefKind::StashPop))
        .await
        .unwrap();
    let s = conn.git_status_get(&a.ws).await.unwrap();
    assert!(s.entries.iter().any(|e| e.conflict == "UU"), "{s:?}");
    assert_eq!(out(&repo, &["stash", "list"]).lines().count(), 1);
    assert_eq!(last_label(&conn, &a.ws).await, "Application du stash");
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(state(&repo), before);
}

/// Opération commencée au terminal avec des commandes à exécuter (`rebase --exec`, une liste du séquenceur
/// changée, une stratégie choisie) : continuer et passer refusés (`use_terminal`), rien n'est lancé ; sans
/// elles, continuer reprend.
#[tokio::test]
async fn foreign_todo_never_runs() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let witness = root.join("exec lancé");
    committed(&repo, "f", "base\n");
    common::git(&repo, &["checkout", "-q", "-b", "b"]);
    committed(&repo, "f", "entrant\n");
    committed(&repo, "g", "g\n");
    common::git(&repo, &["checkout", "-q", "main"]);
    committed(&repo, "f", "actuel\n");
    common::git(&repo, &["checkout", "-q", "b"]);
    let exec = format!("touch '{}'", witness.display());
    out(&repo, &["rebase", "--exec", &exec, "main"]);
    std::fs::write(repo.join("f"), "résolu\n").unwrap();
    out(&repo, &["add", "f"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    for kind in [K::Continue, K::Skip] {
        let e = ref_op(&conn, &mut events, ref_req(&a.ws, kind))
            .await
            .unwrap_err();
        assert_eq!(e.code, "use_terminal", "{kind:?} : {}", e.message);
        assert!(!witness.exists(), "{kind:?} : exec lancé");
    }
    let todo = repo.join(".git/rebase-merge/git-rebase-todo");
    let picks: String = std::fs::read_to_string(&todo)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with("exec"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&todo, picks).unwrap();
    ref_op(&conn, &mut events, ref_req(&a.ws, K::Continue))
        .await
        .unwrap();
    assert!(!witness.exists(), "exec lancé");
    assert_eq!(read(&repo, "g"), "g\n");
    // Séquenceur : `cherry-pick` de deux commits arrêté au premier, liste puis stratégie changées.
    common::git(&repo, &["checkout", "-q", "-b", "c", "main~1"]);
    committed(&repo, "f", "autre\n");
    committed(&repo, "h", "h\n");
    common::git(&repo, &["checkout", "-q", "b"]);
    out(&repo, &["cherry-pick", "c~1", "c"]);
    std::fs::write(repo.join("f"), "résolu\n").unwrap();
    out(&repo, &["add", "f"]);
    let sequencer = repo.join(".git/sequencer");
    let todo = std::fs::read_to_string(sequencer.join("todo")).unwrap();
    std::fs::write(
        sequencer.join("todo"),
        format!("{todo}{exec}\n").replacen("touch", "exec touch", 1),
    )
    .unwrap();
    let e = ref_op(&conn, &mut events, ref_req(&a.ws, K::Continue))
        .await
        .unwrap_err();
    assert_eq!(e.code, "use_terminal", "{}", e.message);
    std::fs::write(sequencer.join("todo"), &todo).unwrap();
    std::fs::write(sequencer.join("opts"), "[options]\n\tstrategy = maison\n").unwrap();
    let e = ref_op(&conn, &mut events, ref_req(&a.ws, K::Continue))
        .await
        .unwrap_err();
    assert_eq!(e.code, "use_terminal", "{}", e.message);
    assert!(!witness.exists(), "exec lancé");
}

/// Filtre approuvé dont le script est suivi dans l'arbre : une extraction qui le change le lance (version
/// apportée), comme le terminal (spec §5.2, l.387) ; le script changé ne redemande pas l'approbation.
#[tokio::test]
async fn in_tree_filter_program_runs_approved() {
    use std::os::unix::fs::PermissionsExt;
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let witness = root.join("filtre lancé");
    let smudge = repo.join("tools/smudge.sh");
    std::fs::create_dir_all(smudge.parent().unwrap()).unwrap();
    std::fs::write(&smudge, "#!/bin/sh\ncat\n").unwrap();
    std::fs::set_permissions(&smudge, std::fs::Permissions::from_mode(0o755)).unwrap();
    // `z` après `tools/` : git l'écrit, et le filtre, une fois le script remplacé.
    std::fs::write(repo.join(".gitattributes"), "z filter=x\n").unwrap();
    std::fs::write(repo.join("z"), "un\n").unwrap();
    common::git(&repo, &["add", "."]);
    common::git(&repo, &["commit", "-q", "-m", "filtre"]);
    common::git(&repo, &["checkout", "-q", "-b", "autre"]);
    script(&smudge, &witness, "cat");
    std::fs::write(repo.join("z"), "deux\n").unwrap();
    common::git(&repo, &["commit", "-q", "-am", "filtre changé"]);
    common::git(&repo, &["checkout", "-q", "main"]);
    common::git(&repo, &["config", "filter.x.smudge", "./tools/smudge.sh"]);
    common::git(&repo, &["config", "filter.x.clean", "cat"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let checkout = v1::GitRefOp {
        name: "autre".into(),
        ..ref_req(&a.ws, K::Checkout)
    };
    ref_op(&conn, &mut events, checkout).await.unwrap();
    assert_eq!(out(&repo, &["symbolic-ref", "HEAD"]), "refs/heads/autre");
    assert!(witness.exists(), "filtre non lancé");
    assert!(
        trusted(&conn, &a.project).await,
        "script apporté : redemandé"
    );
    std::fs::write(&smudge, "#!/bin/sh\ncat\n# changé\n").unwrap();
    let _ = conn.git_status_get(&a.ws).await;
    assert!(
        trusted(&conn, &a.project).await,
        "script changé : redemandé"
    );
}

/// Annuler une opération de références dont git attend (signature qui ne rend pas la main) : `cancelled`
/// vite, et le geste suivant n'attend pas les verrous.
#[tokio::test]
async fn ref_op_cancelled_while_git_waits() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "base\n");
    common::git(&repo, &["checkout", "-q", "-b", "leur"]);
    committed(&repo, "g", "g\n");
    common::git(&repo, &["checkout", "-q", "main"]);
    committed(&repo, "h", "h\n");
    let started = root.join("signature lancée");
    let gpg = root.join("bin").join("gpg-lent");
    script(&gpg, &started, "sleep 5");
    common::git(&repo, &["config", "gpg.program", gpg.to_str().unwrap()]);
    common::git(&repo, &["config", "commit.gpgSign", "true"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let merge = v1::GitRefOp {
        target: "leur".into(),
        ..ref_req(&a.ws, K::Merge)
    };
    let op = conn.git_ref_op(merge).await.unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !started.exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "signature jamais lancée"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    conn.operation_cancel(&op).await.unwrap();
    let done = tokio::time::timeout(Duration::from_secs(3), outcome(&mut events, &op)).await;
    let e = done.expect("annulation attendue").unwrap_err();
    assert_eq!(e.code, "cancelled", "{}", e.message);
    // Git tué avant la validation de la fusion : elle reste en cours, ABANDONNER la retire.
    let abort = ref_op(&conn, &mut events, ref_req(&a.ws, K::Abort));
    let next = tokio::time::timeout(Duration::from_secs(3), abort);
    next.await.expect("verrous gardés").unwrap();
    assert!(out(&repo, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_empty());
}

/// Exécutable `path` (hors de l'arbre) qui lance son premier argument avec `sh`.
fn runner(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "#!/bin/sh\nexec sh \"$1\"\n").unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Filtre approuvé dont un argument nu nomme un script que seule la branche apporte : extraction, fusion et
/// réinitialisation dure le lancent, comme le terminal (spec §5.2, l.387).
#[tokio::test]
async fn operand_script_brought_by_the_op_runs_approved() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let witness = root.join("script lancé");
    let run = root.join("bin").join("lanceur");
    runner(&run);
    std::fs::write(repo.join(".gitattributes"), "z filter=x\n").unwrap();
    std::fs::write(repo.join("z"), "un\n").unwrap();
    common::git(&repo, &["add", "."]);
    common::git(&repo, &["commit", "-q", "-m", "filtre"]);
    common::git(&repo, &["checkout", "-q", "-b", "evil"]);
    script(&repo.join("tools/s.sh"), &witness, "cat");
    std::fs::write(repo.join("z"), "deux\n").unwrap();
    common::git(&repo, &["add", "."]);
    common::git(&repo, &["commit", "-q", "-m", "script"]);
    common::git(&repo, &["checkout", "-q", "main"]);
    let smudge = format!("{} tools/s.sh", run.display());
    common::git(&repo, &["config", "filter.x.smudge", &smudge]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    for kind in [K::Checkout, K::Merge, K::ResetHard] {
        let req = v1::GitRefOp {
            name: if kind == K::Checkout {
                "evil".into()
            } else {
                String::new()
            },
            target: if kind == K::Checkout {
                String::new()
            } else {
                "evil".into()
            },
            ..ref_req(&a.ws, kind)
        };
        let _ = std::fs::remove_file(&witness);
        ref_op(&conn, &mut events, req).await.unwrap();
        assert!(witness.exists(), "{kind:?} : script non lancé");
        conn.git_undo(undo_req(&a.ws)).await.unwrap();
    }
}

/// État d'une opération étrangère que git mènerait sans le montrer : stratégie sur la ligne de section du
/// séquenceur, `update-refs` d'un rebase, fichier d'état inconnu. Continuer refusé (`use_terminal`).
#[tokio::test]
async fn foreign_operation_state_refused() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "base\n");
    common::git(&repo, &["checkout", "-q", "-b", "b"]);
    committed(&repo, "f", "entrant\n");
    committed(&repo, "g", "g\n");
    common::git(&repo, &["checkout", "-q", "main"]);
    committed(&repo, "f", "actuel\n");
    out(&repo, &["cherry-pick", "b~1", "b"]);
    std::fs::write(repo.join("f"), "résolu\n").unwrap();
    out(&repo, &["add", "f"]);
    let opts = repo.join(".git/sequencer/opts");
    std::fs::write(&opts, "[options] strategy = maison\n").unwrap();
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let e = ref_op(&conn, &mut events, ref_req(&a.ws, K::Continue))
        .await
        .unwrap_err();
    assert_eq!(e.code, "use_terminal", "section : {}", e.message);
    std::fs::write(&opts, "[options]\n\tmaison = true\n").unwrap();
    let e = ref_op(&conn, &mut events, ref_req(&a.ws, K::Continue))
        .await
        .unwrap_err();
    assert_eq!(e.code, "use_terminal", "clé inconnue : {}", e.message);
    ref_op(&conn, &mut events, ref_req(&a.ws, K::Abort))
        .await
        .unwrap();
    common::git(&repo, &["checkout", "-q", "b"]);
    out(&repo, &["rebase", "main"]);
    std::fs::write(repo.join("f"), "résolu\n").unwrap();
    out(&repo, &["add", "f"]);
    let state = repo.join(".git/rebase-merge");
    std::fs::write(state.join("update-refs"), "refs/heads/main\n").unwrap();
    let e = ref_op(&conn, &mut events, ref_req(&a.ws, K::Continue))
        .await
        .unwrap_err();
    assert_eq!(e.code, "use_terminal", "update-refs : {}", e.message);
    std::fs::remove_file(state.join("update-refs")).unwrap();
    std::fs::write(state.join("inconnu"), "x\n").unwrap();
    let e = ref_op(&conn, &mut events, ref_req(&a.ws, K::Continue))
        .await
        .unwrap_err();
    assert_eq!(e.code, "use_terminal", "fichier inconnu : {}", e.message);
    std::fs::remove_file(state.join("inconnu")).unwrap();
    ref_op(&conn, &mut events, ref_req(&a.ws, K::Continue))
        .await
        .unwrap();
}

/// Nom de branche qui n'existe que sur le distant : `remote_only_branch`, rien ne bouge.
#[tokio::test]
async fn remote_only_branch_named() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "un\n");
    common::git(&repo, &["update-ref", "refs/remotes/origin/feat", "HEAD"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let req = v1::GitRefOp {
        name: "feat".into(),
        ..ref_req(&a.ws, v1::GitRefKind::Checkout)
    };
    let e = ref_op(&conn, &mut events, req).await.unwrap_err();
    assert_eq!(e.code, "remote_only_branch", "{}", e.message);
    assert_eq!(out(&repo, &["symbolic-ref", "HEAD"]), "refs/heads/main");
}

/// `.env` ignoré ici, suivi sur l'autre branche : l'extraction refuse plutôt que de l'écraser ; une fusion
/// ou un rebase qui l'écrasent le prennent en instantané, et les annuler le rend.
#[tokio::test]
async fn ignored_file_never_lost() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, ".gitignore", ".env\n");
    common::git(&repo, &["checkout", "-q", "-b", "other"]);
    std::fs::write(repo.join(".env"), "TEAM=1\n").unwrap();
    common::git(&repo, &["add", "-f", ".env"]);
    common::git(&repo, &["commit", "-q", "-m", "env"]);
    common::git(&repo, &["checkout", "-q", "main"]);
    committed(&repo, "g", "g\n");
    std::fs::write(repo.join(".env"), "MY_SECRET=local\n").unwrap();
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let checkout = v1::GitRefOp {
        name: "other".into(),
        ..ref_req(&a.ws, K::Checkout)
    };
    let _ = ref_op(&conn, &mut events, checkout).await;
    assert_eq!(read(&repo, ".env"), "MY_SECRET=local\n", "extraction");
    let merge = v1::GitRefOp {
        target: "other".into(),
        ..ref_req(&a.ws, K::Merge)
    };
    ref_op(&conn, &mut events, merge).await.unwrap();
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(
        read(&repo, ".env"),
        "MY_SECRET=local\n",
        "annulation de la fusion"
    );
    let rebase = v1::GitRefOp {
        target: "other".into(),
        ..ref_req(&a.ws, K::Rebase)
    };
    ref_op(&conn, &mut events, rebase).await.unwrap();
    assert_eq!(read(&repo, ".env"), "TEAM=1\n");
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(
        read(&repo, ".env"),
        "MY_SECRET=local\n",
        "annulation du rebase"
    );
}

/// Réinitialisation dure annulée pendant que git écrit (filtre lent, hors de l'arbre) : la ligne du
/// journal et son instantané restent, l'annuler rend le fichier modifié.
#[tokio::test]
async fn cancelled_reset_keeps_its_row() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let started = root.join("filtre lancé");
    let slow = root.join("bin").join("lent");
    script(&slow, &started, "sleep 5; cat");
    committed(&repo, ".gitattributes", "z filter=x\n");
    committed(&repo, "f", "un\n");
    committed(&repo, "z", "un\n");
    committed(&repo, "f", "deux\n");
    committed(&repo, "z", "deux\n");
    common::git(
        &repo,
        &["config", "filter.x.smudge", slow.to_str().unwrap()],
    );
    std::fs::write(repo.join("f"), "à moi\n").unwrap();
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let reset = v1::GitRefOp {
        target: "HEAD~2".into(),
        ..ref_req(&a.ws, K::ResetHard)
    };
    let op = conn.git_ref_op(reset).await.unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !started.exists() {
        assert!(std::time::Instant::now() < deadline, "filtre jamais lancé");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    conn.operation_cancel(&op).await.unwrap();
    let e = outcome(&mut events, &op).await.unwrap_err();
    assert_eq!(e.code, "cancelled", "{}", e.message);
    common::git(&repo, &["config", "--unset", "filter.x.smudge"]);
    approve(&conn, &a).await;
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(read(&repo, "f"), "à moi\n");
}

/// Abandonner et garder un côté écrivent l'arbre avec les filtres : approuvé, un programme de la
/// configuration dans l'arbre tourne, comme au terminal (spec §5.2, l.387).
#[tokio::test]
async fn stage_writes_follow_the_tree_model() {
    use std::os::unix::fs::PermissionsExt;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let witness = root.join("filtre lancé");
    let smudge = repo.join("tools/s.sh");
    std::fs::create_dir_all(smudge.parent().unwrap()).unwrap();
    std::fs::write(&smudge, "#!/bin/sh\ncat\n").unwrap();
    std::fs::set_permissions(&smudge, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(repo.join(".gitattributes"), "f filter=x\n").unwrap();
    std::fs::write(repo.join("f"), "base\n").unwrap();
    common::git(&repo, &["add", "."]);
    common::git(&repo, &["commit", "-q", "-m", "filtre"]);
    common::git(&repo, &["checkout", "-q", "-b", "leur"]);
    committed(&repo, "f", "entrant\n");
    common::git(&repo, &["checkout", "-q", "main"]);
    committed(&repo, "f", "actuel\n");
    script(&smudge, &witness, "cat");
    common::git(&repo, &["config", "filter.x.smudge", "./tools/s.sh"]);
    let conn = home.desktop_git().await;
    let a = approved(&conn, &repo).await;
    std::fs::write(repo.join("f"), "sale\n").unwrap();
    conn.git_discard(discard_req(&a.ws, &["f"])).await.unwrap();
    assert!(witness.exists(), "abandon : filtre non lancé");
    std::fs::remove_file(&witness).unwrap();
    common::git(&repo, &["config", "--unset", "filter.x.smudge"]);
    std::fs::write(repo.join("f"), "actuel\n").unwrap();
    out(&repo, &["merge", "leur"]);
    common::git(&repo, &["config", "filter.x.smudge", "./tools/s.sh"]);
    let _ = conn.git_status_get(&a.ws).await;
    approve(&conn, &a).await;
    let take = v1::GitStage {
        take: v1::ConflictSide::Incoming as i32,
        ..stage_req(&a.ws, &["f"])
    };
    conn.git_stage(take).await.unwrap();
    assert!(witness.exists(), "garder un côté : filtre non lancé");
}

/// RR1 : un fichier ignoré `cache` là où la cible ajoute `cache/a`, puis un dossier ignoré `cache/` là où elle
/// ajoute le fichier `cache` : git les efface sans rien dire. Chaque opération qui les écrase les prend en
/// instantané, et l'annuler les rend.
#[tokio::test]
async fn ignored_type_collision_never_lost() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, ".gitignore", "cache\n");
    let base = out(&repo, &["rev-parse", "HEAD"]);
    let forced = |path: &str, text: &str, message: &str| {
        let file = repo.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        common::git(&repo, &["add", "-f", path]);
        common::git(&repo, &["commit", "-q", "-m", message]);
    };
    // `dossier` : ajoute `cache/a` ; `fichier` : ajoute le fichier `cache`.
    common::git(&repo, &["checkout", "-q", "-b", "dossier", &base]);
    forced("cache/a", "a\n", "cache/a");
    common::git(&repo, &["checkout", "-q", "-b", "fichier", &base]);
    forced("cache", "suivi\n", "cache");
    // Sur main : `cache/a` ajouté puis retiré (le revert du retrait le rend), et un commit à soi.
    common::git(&repo, &["checkout", "-q", "main"]);
    forced("cache/a", "a\n", "ajout");
    common::git(&repo, &["rm", "-q", "-r", "cache"]);
    common::git(&repo, &["commit", "-q", "-m", "retrait"]);
    let removal = out(&repo, &["rev-parse", "HEAD"]);
    committed(&repo, "g", "g\n");
    let added_dir = out(&repo, &["rev-parse", "dossier"]);
    let added_file = out(&repo, &["rev-parse", "fichier"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let req = |kind: K, target: &str| v1::GitRefOp {
        target: target.into(),
        ..ref_req(&a.ws, kind)
    };
    let mine_file = || {
        let _ = std::fs::remove_dir_all(repo.join("cache"));
        std::fs::write(repo.join("cache"), "MINE\n").unwrap();
    };
    let mine_dir = || {
        let _ = std::fs::remove_file(repo.join("cache"));
        std::fs::create_dir_all(repo.join("cache")).unwrap();
        std::fs::write(repo.join("cache/x"), "MINE\n").unwrap();
    };
    let file_cases = [
        ("fusion", req(K::Merge, "dossier")),
        ("rebase", req(K::Rebase, "dossier")),
        ("cherry-pick", req(K::CherryPick, &added_dir)),
        ("revert", req(K::Revert, &removal)),
        ("reset --keep", req(K::ResetKeep, "dossier")),
        ("reset --hard", req(K::ResetHard, "dossier")),
    ];
    let before = out(&repo, &["rev-parse", "HEAD"]);
    for (name, op) in file_cases {
        mine_file();
        let done = ref_op(&conn, &mut events, op).await;
        if done.is_ok() {
            conn.git_undo(undo_req(&a.ws)).await.unwrap();
        }
        assert_eq!(out(&repo, &["rev-parse", "HEAD"]), before, "{name}");
        let kept = std::fs::read_to_string(repo.join("cache"));
        assert_eq!(
            kept.ok().as_deref(),
            Some("MINE\n"),
            "fichier ignoré, {name}"
        );
    }
    let dir_cases = [
        ("fusion", req(K::Merge, "fichier")),
        ("cherry-pick", req(K::CherryPick, &added_file)),
        ("reset --keep", req(K::ResetKeep, "fichier")),
        ("reset --hard", req(K::ResetHard, "fichier")),
    ];
    for (name, op) in dir_cases {
        mine_dir();
        let done = ref_op(&conn, &mut events, op).await;
        if done.is_ok() {
            conn.git_undo(undo_req(&a.ws)).await.unwrap();
        }
        assert_eq!(out(&repo, &["rev-parse", "HEAD"]), before, "{name}");
        let kept = std::fs::read_to_string(repo.join("cache/x"));
        assert_eq!(
            kept.ok().as_deref(),
            Some("MINE\n"),
            "dossier ignoré, {name}"
        );
    }
}

/// m3 : `reset --mixed HEAD` d'un fichier indexé (`A`) puis modifié sur le disque (`B`) : l'annuler rend
/// l'index (`A`) et laisse le disque (`B`).
#[tokio::test]
async fn reset_mixed_undo_restores_staged() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "un\n");
    std::fs::write(repo.join("f"), "A\n").unwrap();
    std::fs::write(repo.join("neuf"), "N\n").unwrap();
    common::git(&repo, &["add", "f", "neuf"]);
    std::fs::write(repo.join("f"), "B\n").unwrap();
    let staged = out(&repo, &["diff", "--cached"]);
    assert!(staged.contains("+A") && staged.contains("+N"), "{staged}");
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let reset = v1::GitRefOp {
        target: "HEAD".into(),
        ..ref_req(&a.ws, K::ResetMixed)
    };
    ref_op(&conn, &mut events, reset).await.unwrap();
    assert!(out(&repo, &["diff", "--cached"]).is_empty());
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(out(&repo, &["diff", "--cached"]), staged);
    assert_eq!(read(&repo, "f"), "B\n");
}

/// Approuvé, `submodule.recurse=true` de l'utilisateur, sous-module actif modifié : extraire, réinitialiser
/// (dur) et annuler ne descendent jamais dans le sous-module (`tree_set`), son fichier et son HEAD restent.
#[tokio::test]
async fn tree_moves_leave_dirty_submodule() {
    use v1::GitRefKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let src = root.join("source-sm");
    std::fs::create_dir(&src).unwrap();
    common::git(&src, &["init", "-q", "-b", "main"]);
    committed(&src, "s", "s\n");
    let add = ["-c", "protocol.file.allow=always", "submodule", "add", "-q"];
    common::git(&repo, &[&add[..], &[src.to_str().unwrap(), "m"]].concat());
    committed(&repo, "f", "un\n");
    common::git(&repo, &["branch", "autre"]);
    committed(&repo, "f", "deux\n");
    let sub = repo.join("m");
    let head = out(&sub, &["rev-parse", "HEAD"]);
    std::fs::write(sub.join("s"), "DIRTY\n").unwrap();
    // Après le lancement du démon : il réécrit `gitconfig`.
    let conn = home.desktop_git().await;
    let config = root.join("gitconfig");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("[submodule]\n\trecurse = true\n");
    std::fs::write(&config, text).unwrap();
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let intact = |what: &str| {
        assert_eq!(read(&sub, "s"), "DIRTY\n", "{what}");
        assert_eq!(out(&sub, &["rev-parse", "HEAD"]), head, "{what}");
    };
    let checkout = v1::GitRefOp {
        name: "autre".into(),
        ..ref_req(&a.ws, K::Checkout)
    };
    ref_op(&conn, &mut events, checkout).await.unwrap();
    intact("extraction");
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    intact("annulation de l'extraction");
    let reset = v1::GitRefOp {
        target: "HEAD~1".into(),
        ..ref_req(&a.ws, K::ResetHard)
    };
    ref_op(&conn, &mut events, reset).await.unwrap();
    intact("réinitialisation dure");
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    intact("annulation de la réinitialisation");
}

// Tâche 14 : bout en bout.

/// Reprise (spec §5.21) : un tirer arrêté en conflit de rebase, puis le démon tué (`kill -9`) et relancé.
/// `GitStatus.operation` revient de l'état de git sur le disque ; Continuer (conflit encore là) et Abandonner
/// répondent, et Abandonner rend l'état d'avant le tirer.
#[tokio::test]
async fn operation_survives_daemon_kill() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "base\n");
    let bare = bare_origin(&root, &repo);
    common::git(&repo, &["push", "-q", "-u", "origin", "main"]);
    let second = other_clone(&root, &bare, "second");
    committed(&second, "f", "amont\n");
    common::git(&second, &["push", "-q"]);
    committed(&repo, "f", "ici\n");
    common::git(&repo, &["config", "pull.rebase", "true"]);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let before = state(&repo);
    let _ = remote(
        &conn,
        &mut events,
        remote_req(&a.ws, v1::GitRemoteKind::Pull),
    )
    .await;
    let s = conn.git_status_get(&a.ws).await.unwrap();
    assert_eq!(s.operation.map(|o| o.kind).as_deref(), Some("rebase"));
    drop(conn);
    // `Child::kill` : SIGKILL sous Unix, le démon n'a rien pu ranger.
    let mut daemon = home.daemon.take().unwrap();
    daemon.0.kill().unwrap();
    daemon.exited().await;
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let s = conn.git_status_get(&a.ws).await.unwrap();
    assert_eq!(
        s.operation.as_ref().map(|o| o.kind.as_str()),
        Some("rebase"),
        "{s:?}"
    );
    assert!(
        s.entries
            .iter()
            .any(|e| e.path == "f" && !e.conflict.is_empty()),
        "{s:?}"
    );
    let resumed = ref_op(&conn, &mut events, ref_req(&a.ws, v1::GitRefKind::Continue)).await;
    let e = resumed.expect_err("continuer avec un conflit restant");
    assert_eq!(e.code, "git_failed", "{e:?}");
    assert!(e.message.contains("needs merge"), "{e:?}");
    ref_op(&conn, &mut events, ref_req(&a.ws, v1::GitRefKind::Abort))
        .await
        .unwrap();
    let s = conn.git_status_get(&a.ws).await.unwrap();
    assert!(s.operation.is_none(), "{s:?}");
    // `refs/remotes/origin/main` a avancé (le tirer a récupéré) : seul écart admis.
    let strip = |s: &str| {
        s.lines()
            .filter(|l| !l.starts_with("refs/remotes/"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(strip(&state(&repo)), strip(&before));
}

/// Secrets (spec §6) : un crochet `pre-commit` approuvé écrit un faux jeton `ghp_` sur stderr, deux fois à
/// plus de 250 ms d'écart (la seconde ligne passe le filtre d'`OperationProgress`), puis échoue. Le jeton
/// n'est ni dans les `OperationProgress`, ni dans l'erreur, ni dans le journal du démon ; la ligne, elle, y
/// est (masquée) : ce qu'on cherche a bien été capturé.
#[tokio::test]
async fn secrets_never_logged() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let token = format!("ghp_{}", "Zx9Q".repeat(9));
    let witness = root.join("témoin");
    let say = format!("echo 'jeton {token} refusé' >&2");
    script(
        &repo.join(".git/hooks/pre-commit"),
        &witness,
        &format!("{say}\nsleep 0.6\n{say}\nexit 1"),
    );
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    std::fs::write(repo.join("f"), "un\n").unwrap();
    conn.git_stage(stage_req(&a.ws, &["f"])).await.unwrap();
    let op = conn
        .git_commit(commit_req(&a.ws, "un", false))
        .await
        .unwrap();
    let mut progress = Vec::new();
    let error = timeout(WAIT, async {
        loop {
            match events.recv().await.unwrap().kind {
                Some(v1::event::Kind::OperationProgress(p)) if p.op_id == op => {
                    progress.push(p.message)
                }
                Some(v1::event::Kind::OperationDone(d)) if d.op_id == op => return d.outcome,
                _ => {}
            }
        }
    })
    .await
    .expect("opération jamais finie");
    let Some(v1::operation_done::Outcome::Error(e)) = error else {
        panic!("échec du crochet attendu : {error:?}");
    };
    assert!(witness.exists(), "crochet approuvé jamais lancé");
    assert_eq!(e.code, "hook_failed", "{e:?}");
    assert!(e.message.contains("jeton"), "{e:?}");
    assert!(!e.message.contains(&token), "{e:?}");
    assert!(
        progress.iter().any(|m| m.contains("jeton")),
        "ligne du crochet jamais publiée : {progress:?}"
    );
    assert!(progress.iter().all(|m| !m.contains(&token)), "{progress:?}");
    // Arrêté : le journal (écrit à part, par paquets) est vidé sur le disque.
    conn.shutdown().await.unwrap();
    home.daemon.take().unwrap().exited().await;
    let mut log = String::new();
    for f in std::fs::read_dir(&home.paths.logs_dir).unwrap() {
        log.push_str(&std::fs::read_to_string(f.unwrap().path()).unwrap_or_default());
    }
    assert!(
        log.contains("hook_failed") && log.contains("jeton"),
        "{log}"
    );
    assert!(!log.contains(&token), "{log}");
}

/// Banc (spec §5.21) : `GitStatusGet` sur un dépôt de 10 000 fichiers suivis, sans changement ; budget
/// 150 ms (p50 de 21 lectures, après une première qui chauffe le cache des fichiers).
#[tokio::test]
#[ignore = "banc : chiffres au rapport, jamais en CI"]
async fn bench_status_10k_clean() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    for d in 0..100 {
        let dir = repo.join(format!("d{d:02}"));
        std::fs::create_dir(&dir).unwrap();
        for f in 0..100 {
            std::fs::write(dir.join(format!("f{f:02}.txt")), format!("{d} {f}\n")).unwrap();
        }
    }
    common::git(&repo, &["add", "-A"]);
    common::git(&repo, &["commit", "-q", "-m", "10 000 fichiers"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let s = conn.git_status_get(&a.ws).await.unwrap();
    assert!(s.entries.is_empty(), "{s:?}");
    let mut times = Vec::new();
    for _ in 0..21 {
        let start = Instant::now();
        conn.git_status_get(&a.ws).await.unwrap();
        times.push(start.elapsed());
    }
    times.sort();
    let p50 = times[times.len() / 2];
    eprintln!(
        "BANC statut 10 000 fichiers : p50 {p50:?}, min {:?}, max {:?} (budget 150 ms)",
        times[0],
        times[times.len() - 1]
    );
    assert!(p50 <= Duration::from_millis(150));
}

/// Abandonner un chemin propre : `nothing_to_discard`, aucune ligne au journal (un `Ok` d'abandon veut dire
/// une ligne écrite, sauf `allow_permanent`).
#[tokio::test]
async fn discard_of_clean_path_refused() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "un\n");
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let r = conn.git_discard(discard_req(&a.ws, &["f"])).await;
    assert_eq!(code(r), "nothing_to_discard");
    let plan = conn
        .git_undo(v1::GitUndo {
            workspace_id: a.ws.clone(),
            dry_run: true,
        })
        .await;
    assert_eq!(code(plan), "nothing_to_undo", "ligne écrite au journal");
}

// J5b, tâche 2 : lectures du diff.

fn source(ws: &str, kind: v1::DiffSourceKind, a: &str, b: &str) -> v1::DiffSource {
    v1::DiffSource {
        workspace_id: ws.into(),
        kind: kind as i32,
        a: a.into(),
        b: b.into(),
        ..Default::default()
    }
}

fn diff_req(src: v1::DiffSource, path: &str) -> v1::GitDiffFile {
    v1::GitDiffFile {
        source: Some(src),
        path: path.into(),
        ..Default::default()
    }
}

fn blob_req(ws: &str, rev: &str, path: &str) -> v1::GitBlobGet {
    v1::GitBlobGet {
        workspace_id: ws.into(),
        rev_or_stage: rev.into(),
        path: path.into(),
        max_bytes: 0,
    }
}

/// `(chemin, lettre, non suivi)` de chaque fichier listé.
fn listed(s: &v1::DiffSummary) -> Vec<(&str, &str, bool)> {
    let files = s.files.iter();
    files
        .map(|f| (f.path.as_str(), f.status.as_str(), f.untracked))
        .collect()
}

fn text_of(p: &v1::DiffPatch) -> &str {
    match &p.body {
        Some(v1::diff_patch::Body::Text(t)) => t,
        other => panic!("texte attendu : {other:?}"),
    }
}

#[tokio::test]
async fn diff_list_sources() {
    use v1::DiffSourceKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "a.txt", "un\n");
    committed(&repo, "b.txt", "b\n");
    let c1 = out(&repo, &["rev-parse", "HEAD"]);
    common::git(&repo, &["checkout", "-q", "-b", "feature"]);
    committed(&repo, "f.txt", "f\n");
    let c2 = out(&repo, &["rev-parse", "HEAD"]);
    std::fs::write(repo.join("a.txt"), "un\ndeux\n").unwrap();
    std::fs::write(repo.join("b.txt"), "b2\n").unwrap();
    common::git(&repo, &["add", "b.txt"]);
    std::fs::write(repo.join("n.txt"), "x\ny\n").unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let list = |kind, x: &str, y: &str| conn.git_diff_list(source(&a.ws, kind, x, y));

    let s = list(K::DiffSourceUnstaged, "", "").await.unwrap();
    assert_eq!(listed(&s), [("a.txt", "M", false), ("n.txt", "A", true)]);
    assert_eq!((s.files[0].additions, s.files[1].additions), (1, 2));
    assert_eq!(
        (s.old_rev.as_str(), s.new_rev.as_str(), s.total),
        (":0", "", 2)
    );
    assert_eq!(
        s.files[0].old_blob.len(),
        40,
        "--no-abbrev : {:?}",
        s.files[0]
    );

    let s = list(K::DiffSourceStaged, "", "").await.unwrap();
    assert_eq!(listed(&s), [("b.txt", "M", false)]);
    assert_eq!(
        (s.old_rev.as_str(), s.new_rev.as_str()),
        (c2.as_str(), ":0")
    );

    let s = list(K::DiffSourceHead, "", "").await.unwrap();
    assert_eq!(
        listed(&s),
        [
            ("a.txt", "M", false),
            ("b.txt", "M", false),
            ("n.txt", "A", true)
        ]
    );
    assert_eq!(s.old_rev, c2);

    // Base détectée : `main`, dont `feature` part de `c1`.
    let s = list(K::DiffSourceBranch, "", "").await.unwrap();
    assert_eq!(
        listed(&s),
        [
            ("a.txt", "M", false),
            ("b.txt", "M", false),
            ("f.txt", "A", false),
            ("n.txt", "A", true)
        ]
    );
    assert_eq!((s.old_rev.as_str(), s.new_rev.as_str()), (c1.as_str(), ""));

    let s = list(K::DiffSourceCommit, &c2, "").await.unwrap();
    assert_eq!(listed(&s), [("f.txt", "A", false)]);
    assert_eq!(
        (s.old_rev.as_str(), s.new_rev.as_str()),
        (c1.as_str(), c2.as_str())
    );

    let s = list(K::DiffSourceRange, "main", "feature").await.unwrap();
    assert_eq!(listed(&s), [("f.txt", "A", false)]);
    assert_eq!(s.new_rev, c2);

    assert_eq!(
        code(list(K::DiffSourceRange, "--all", "x").await),
        "invalid_argument"
    );
    assert_eq!(code(list(K::DiffSourceReview, "", "").await), "unsupported");
    // Historique sans ancêtre commun : `invalid_argument`, jamais un `git_failed` muet.
    let tree = out(&repo, &["rev-parse", "HEAD^{tree}"]);
    let lone = out(&repo, &["commit-tree", "-m", "seul", &tree]);
    let mut sym = source(&a.ws, K::DiffSourceRange, "main", &lone);
    sym.symmetric = true;
    match conn.git_diff_list(sym).await {
        Err(ClientError::Daemon(e)) => {
            assert_eq!(e.code, "invalid_argument");
            assert!(e.message.contains("no common ancestor"), "{}", e.message);
        }
        other => panic!("invalid_argument attendu : {other:?}"),
    }
}

#[tokio::test]
async fn diff_file_text_and_hunks() {
    use v1::DiffSourceKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let lines: Vec<String> = (1..=20).map(|n| format!("l{n}\n")).collect();
    committed(&repo, "a.txt", &lines.concat());
    let mut changed = lines.clone();
    changed[1] = "deux\n".into();
    changed[17] = "dix-huit\n".into();
    std::fs::write(repo.join("a.txt"), changed.concat()).unwrap();
    std::fs::write(repo.join("neuf.txt"), "un\ndeux").unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let unstaged = || source(&a.ws, K::DiffSourceUnstaged, "", "");

    let p = conn
        .git_diff_file(diff_req(unstaged(), "a.txt"))
        .await
        .unwrap();
    let text = text_of(&p);
    assert!(
        text.contains("\n+deux\n") && text.contains("\n-l18\n"),
        "{text}"
    );
    assert_eq!(p.hunks.len(), 2, "{text}");
    assert_eq!(p.hunks[0].line, 4);
    let line = |n: u32| text.lines().nth(n as usize).unwrap();
    assert!(
        line(p.hunks[1].line).starts_with("@@ -15,6 +15,6 @@"),
        "{text}"
    );
    // Côté worktree : le sha que git calcule pour son contenu.
    assert_eq!((p.old_blob.len(), p.new_blob.len()), (40, 40));
    assert_eq!(
        (p.old_rev.as_str(), p.new_rev.as_str(), p.encoding.as_str()),
        (":0", "", "")
    );

    let mut whole = diff_req(unstaged(), "a.txt");
    whole.whole_file = true;
    let p = conn.git_diff_file(whole).await.unwrap();
    assert_eq!(p.hunks.len(), 1);
    assert_eq!((p.hunks[0].old_lines, p.hunks[0].new_lines), (20, 20));

    let p = conn
        .git_diff_file(diff_req(unstaged(), "neuf.txt"))
        .await
        .unwrap();
    let text = text_of(&p);
    assert!(text.contains("new file mode 100644\n--- /dev/null\n+++ b/neuf.txt\n@@ -0,0 +1,2 @@\n+un\n+deux\n\\ No newline at end of file\n"), "{text}");
    assert_eq!(p.hunks.len(), 1);

    let r = conn.git_diff_file(diff_req(unstaged(), "../x")).await;
    assert_eq!(code(r), "invalid_argument");
}

/// Chemin en conflit : `conflicts`, l'app ouvre la vue de conflit.
#[tokio::test]
async fn diff_file_conflict_opens_view() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    merge_conflict(&repo);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let src = source(&a.ws, v1::DiffSourceKind::DiffSourceUnstaged, "", "");
    match conn.git_diff_file(diff_req(src.clone(), "f")).await {
        Err(ClientError::Daemon(e)) => {
            assert_eq!(
                (e.code.as_str(), e.message.as_str()),
                ("conflicts", "open the conflict view")
            );
        }
        other => panic!("conflicts attendu : {other:?}"),
    }
    let s = conn.git_diff_list(src).await.unwrap();
    let f: Vec<_> = s.files.iter().filter(|e| e.path == "f").collect();
    assert_eq!(f.len(), 1, "{s:?}");
    assert_eq!(f[0].status, "U");
}

#[tokio::test]
async fn diff_file_windows1252() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    std::fs::write(repo.join("w.txt"), b"caf\xe9\n").unwrap();
    common::git(&repo, &["add", "w.txt"]);
    common::git(&repo, &["commit", "-q", "-m", "w"]);
    std::fs::write(repo.join("w.txt"), b"th\xe9 \x80\n").unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let src = source(&a.ws, v1::DiffSourceKind::DiffSourceUnstaged, "", "");
    let p = conn.git_diff_file(diff_req(src, "w.txt")).await.unwrap();
    assert_eq!(p.encoding, "windows-1252");
    let text = text_of(&p);
    assert!(text.contains("\n-café\n+thé €\n"), "{text}");
    assert_eq!(p.hunks.len(), 1);
}

/// `color.ui=always` de l'utilisateur : la liste et le patch restent lisibles, sans séquence d'échappement.
#[tokio::test]
async fn diff_color_always_still_parses() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    two_hunks(&repo);
    common::git(&repo, &["config", "color.ui", "always"]);
    common::git(&repo, &["config", "color.diff", "always"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let src = source(&a.ws, v1::DiffSourceKind::DiffSourceUnstaged, "", "");
    let s = conn.git_diff_list(src.clone()).await.unwrap();
    assert_eq!(listed(&s), [("a.txt", "M", false)]);
    assert_eq!((s.files[0].additions, s.files[0].deletions), (2, 2));
    let p = conn.git_diff_file(diff_req(src, "a.txt")).await.unwrap();
    let text = text_of(&p);
    assert!(!text.contains('\x1b'), "{text:?}");
    assert_eq!(p.hunks.len(), 2, "{text:?}");
    assert_eq!(p.old_blob.len(), 40);
}

#[tokio::test]
async fn diff_file_too_large() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "big.txt", "petit\n");
    let line = format!("{}\n", "x".repeat(99));
    std::fs::write(repo.join("big.txt"), line.repeat(9 * 1024 * 1024 / 100)).unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let src = source(&a.ws, v1::DiffSourceKind::DiffSourceUnstaged, "", "");
    // Réponse reçue : sa trame tient sous le plafond du protocole (16 Mio).
    let p = conn.git_diff_file(diff_req(src, "big.txt")).await.unwrap();
    match p.body {
        Some(v1::diff_patch::Body::TooLarge(t)) => {
            assert!(t.bytes > 8 << 20, "{t:?}");
            assert!(t.lines > 90_000, "{t:?}");
            assert_eq!(t.command, "git diff -- big.txt");
        }
        other => panic!("too_large attendu : {other:?}"),
    }
    // Non suivi : la commande copiée montre le fichier entier.
    std::fs::write(repo.join("neuf.txt"), line.repeat(9 * 1024 * 1024 / 100)).unwrap();
    let src = source(&a.ws, v1::DiffSourceKind::DiffSourceUnstaged, "", "");
    let p = conn.git_diff_file(diff_req(src, "neuf.txt")).await.unwrap();
    match p.body {
        Some(v1::diff_patch::Body::TooLarge(t)) => {
            assert_eq!(t.command, "git diff --no-index -- /dev/null neuf.txt");
        }
        other => panic!("too_large attendu : {other:?}"),
    }
}

/// UTF-16 sans un seul NUL (git le rend en texte) : `binary` avec son encodage (décision 9), côté worktree et
/// côté index.
#[tokio::test]
async fn diff_file_utf16_without_nul() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    std::fs::write(repo.join("u.txt"), b"\xff\xfe\x2d\x4e\x87\x65").unwrap();
    common::git(&repo, &["add", "u.txt"]);
    common::git(&repo, &["commit", "-q", "-m", "u"]);
    std::fs::write(repo.join("u.txt"), b"\xff\xfe\x2d\x4e\x88\x65").unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let check = |p: v1::DiffPatch| match p.body {
        Some(v1::diff_patch::Body::Binary(b)) => assert_eq!(b.encoding, "utf-16le"),
        other => panic!("binaire attendu : {other:?}"),
    };
    let src = |k| source(&a.ws, k, "", "");
    let p = conn.git_diff_file(diff_req(
        src(v1::DiffSourceKind::DiffSourceUnstaged),
        "u.txt",
    ));
    check(p.await.unwrap());
    common::git(&repo, &["add", "u.txt"]);
    let p = conn.git_diff_file(diff_req(src(v1::DiffSourceKind::DiffSourceStaged), "u.txt"));
    check(p.await.unwrap());
}

/// Lien de sous-module : ni `missing`, ni `stale_diff`.
#[tokio::test]
async fn blob_get_submodule_link() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    embedded_submodule(&root, &repo, "d/sub");
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    for rev in ["HEAD", ":0"] {
        let r = conn.git_blob_get(blob_req(&a.ws, rev, "d/sub")).await;
        assert_eq!(code(r), "invalid_argument", "{rev}");
    }
}

#[tokio::test]
async fn diff_file_binary_image() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let png = |n: usize| {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.resize(n, 0);
        b
    };
    std::fs::write(repo.join("i.png"), png(100)).unwrap();
    common::git(&repo, &["add", "i.png"]);
    common::git(&repo, &["commit", "-q", "-m", "i"]);
    std::fs::write(repo.join("i.png"), png(300)).unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let src = source(&a.ws, v1::DiffSourceKind::DiffSourceUnstaged, "", "");
    let p = conn
        .git_diff_file(diff_req(src.clone(), "i.png"))
        .await
        .unwrap();
    match p.body {
        Some(v1::diff_patch::Body::Binary(b)) => {
            assert!(b.image);
            assert_eq!(
                (b.old_size, b.new_size, b.encoding.as_str()),
                (100, 300, "")
            );
        }
        other => panic!("binaire attendu : {other:?}"),
    }
    let s = conn.git_diff_list(src).await.unwrap();
    let f = &s.files[0];
    assert!(f.binary);
    assert_eq!((f.old_size, f.new_size), (100, 300));
}

#[tokio::test]
async fn blob_get_stages_and_worktree() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "a.txt", "un\n");
    std::fs::write(repo.join("a.txt"), "deux\n").unwrap();
    common::git(&repo, &["add", "a.txt"]);
    std::fs::write(repo.join("a.txt"), "trois\n").unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let get = |rev: &str, path: &str| conn.git_blob_get(blob_req(&a.ws, rev, path));
    let b = get(":0", "a.txt").await.unwrap();
    assert_eq!(
        (b.data.as_slice(), b.size, b.binary),
        (&b"deux\n"[..], 5, false)
    );
    assert_eq!(b.sha, out(&repo, &["rev-parse", ":0:a.txt"]));
    assert_eq!(get("HEAD", "a.txt").await.unwrap().data, b"un\n");
    assert_eq!(get("", "a.txt").await.unwrap().data, b"trois\n");
    assert_eq!(code(get("--", "a.txt").await), "invalid_argument");
    assert_eq!(code(get("--output=x", "a.txt").await), "invalid_argument");
    assert_eq!(code(get("", "../x").await), "invalid_argument");
    assert!(!repo.join("x").exists());
}

#[tokio::test]
async fn blob_over_10_mib_not_read() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let size = (10 << 20) + 1;
    std::fs::write(repo.join("gros"), vec![b'a'; size]).unwrap();
    common::git(&repo, &["add", "gros"]);
    common::git(&repo, &["commit", "-q", "-m", "gros"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    for rev in ["HEAD", ""] {
        let b = conn
            .git_blob_get(blob_req(&a.ws, rev, "gros"))
            .await
            .unwrap();
        assert!(b.too_large && b.data.is_empty(), "{rev:?}");
        assert_eq!(b.size, size as u64, "{rev:?}");
    }
    let mut small = blob_req(&a.ws, "HEAD", "gros");
    small.max_bytes = 10;
    let b = conn.git_blob_get(small).await.unwrap();
    assert!(b.too_large && b.data.is_empty());
}

#[tokio::test]
async fn pruned_blob_is_stale_diff() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "p.txt", "élagué\n");
    let sha = out(&repo, &["rev-parse", "HEAD:p.txt"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    std::fs::remove_file(repo.join(".git/objects").join(&sha[..2]).join(&sha[2..])).unwrap();
    match conn.git_blob_get(blob_req(&a.ws, "HEAD", "p.txt")).await {
        Err(ClientError::Daemon(e)) => {
            assert_eq!(e.code, "stale_diff", "{}", e.message);
        }
        other => panic!("stale_diff attendu : {other:?}"),
    }
}

/// Dépôt non approuvé : `core.fsmonitor` commande, `textconv` (`*.txt diff=x`), `clean` (`*.dat filter=x`) et
/// un sous-module à `ignore = none` dont le filtre écrit un témoin : les lectures du diff réussissent sans rien
/// lancer. Un `include.path` non approuvé : `git_config_unknown` partout, rien lancé (ruling B2). Approuvé, le
/// filtre tourne (contrôle).
#[tokio::test]
async fn diff_reads_never_run_local_commands() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let bin = root.join("bin");
    let w = |n: &str| root.join(format!("témoin-{n}"));
    let edited = |repo: &Path| {
        committed(repo, "a.txt", "a\n");
        committed(repo, "b.dat", "b\n");
        std::fs::write(repo.join("a.txt"), "c\n").unwrap();
        std::fs::write(repo.join("b.dat"), "d\n").unwrap();
    };
    let r1 = common::git_repo(&root);
    edited(&r1);
    // Commits faits avant la configuration : `git commit` lancerait le filtre.
    let sub = embedded_submodule(&root, &r1, "sub");
    std::fs::write(
        r1.join(".gitmodules"),
        "[submodule \"sub\"]\n\tpath = sub\n\turl = ../source-sm\n\tignore = none\n",
    )
    .unwrap();
    common::git(&r1, &["add", ".gitmodules"]);
    common::git(&r1, &["commit", "-q", "-m", "gitmodules"]);
    script(&bin.join("fsm"), &w("fsm"), "exit 1");
    script(&bin.join("tc"), &w("tc"), "cat \"$1\"");
    script(&bin.join("cl"), &w("cl"), "cat");
    let set =
        |repo: &Path, k: &str, v: &Path| common::git(repo, &["config", k, v.to_str().unwrap()]);
    set(&r1, "core.fsmonitor", &bin.join("fsm"));
    set(&r1, "diff.x.textconv", &bin.join("tc"));
    set(&r1, "filter.x.clean", &bin.join("cl"));
    script(&bin.join("ext"), &w("ext"), "exit 0");
    script(&bin.join("dcmd"), &w("dcmd"), "exit 0");
    set(&r1, "diff.external", &bin.join("ext"));
    set(&r1, "diff.x.command", &bin.join("dcmd"));
    std::fs::write(
        r1.join(".git/info/attributes"),
        "*.txt diff=x\n*.dat filter=x\n",
    )
    .unwrap();
    script(&bin.join("cl-sub"), &w("cl-sub"), "cat");
    set(&sub, "filter.z.clean", &bin.join("cl-sub"));
    set(&sub, "core.fsmonitor", &bin.join("fsm"));
    std::fs::write(sub.join(".git/info/attributes"), "* filter=z\n").unwrap();
    std::fs::write(sub.join("s"), "t\n").unwrap();

    std::fs::create_dir_all(root.join("r2")).unwrap();
    let r2 = common::git_repo(&root.join("r2"));
    edited(&r2);
    script(&bin.join("cl-inc"), &w("cl-inc"), "cat");
    let body = format!(
        "[filter \"y\"]\n\tclean = {}\n",
        bin.join("cl-inc").display()
    );
    std::fs::write(r2.join("inclus"), body).unwrap();
    common::git(&r2, &["config", "include.path", "../inclus"]);
    std::fs::write(r2.join(".git/info/attributes"), "*.dat filter=y\n").unwrap();

    let conn = home.desktop_git().await;
    let none = |what: &str| {
        for n in ["fsm", "tc", "cl", "cl-sub", "cl-inc", "ext", "dcmd"] {
            assert!(!w(n).exists(), "{what} : témoin {n} écrit");
        }
    };
    let a1 = added(&conn, &r1).await;
    let a2 = added(&conn, &r2).await;
    for (a, refused) in [(&a1, false), (&a2, true)] {
        let src = source(&a.ws, v1::DiffSourceKind::DiffSourceUnstaged, "", "");
        let reads = [
            conn.git_diff_list(src.clone()).await.map(drop),
            conn.git_diff_file(diff_req(src.clone(), "a.txt"))
                .await
                .map(drop),
            conn.git_diff_file(diff_req(src.clone(), "b.dat"))
                .await
                .map(drop),
            conn.git_blob_get(blob_req(&a.ws, "", "a.txt"))
                .await
                .map(drop),
            conn.git_blob_get(blob_req(&a.ws, ":0", "a.txt"))
                .await
                .map(drop),
        ];
        for (i, r) in reads.into_iter().enumerate() {
            match (refused, r) {
                (false, Ok(())) => {}
                (true, Err(ClientError::Daemon(e))) => {
                    assert_eq!(e.code, "git_config_unknown", "{i}")
                }
                (_, other) => panic!("lecture {i}, refus {refused} : {other:?}"),
            }
        }
        none(if refused {
            "include.path"
        } else {
            "non approuvé"
        });
    }
    let s = conn
        .git_diff_list(source(
            &a1.ws,
            v1::DiffSourceKind::DiffSourceUnstaged,
            "",
            "",
        ))
        .await
        .unwrap();
    assert!(
        s.files.iter().all(|f| f.path != "sub"),
        "sous-module parcouru : {s:?}"
    );

    approve(&conn, &a1).await;
    let src = source(&a1.ws, v1::DiffSourceKind::DiffSourceUnstaged, "", "");
    conn.git_diff_file(diff_req(src, "b.dat")).await.unwrap();
    assert!(w("cl").exists(), "approuvé : le filtre n'a pas tourné");
}

#[tokio::test]
async fn diff_needs_git_2_38() {
    let mut home = Home::new().await;
    let real = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    let bin = home.dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'git version 2.37.1'; exit 0; fi\nexec '{}' \"$@\"\n",
        real.trim()
    );
    std::fs::write(bin.join("git"), script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let conn = home.desktop_git_with(&[("PATH", OsStr::new(&path))]).await;
    assert_eq!(
        code(conn.git_diff_list(Default::default()).await),
        "git_too_old"
    );
    assert_eq!(
        code(conn.git_diff_file(Default::default()).await),
        "git_too_old"
    );
    assert_eq!(
        code(conn.git_blob_get(Default::default()).await),
        "git_too_old"
    );
}

// J5b, tâche 3 : patch de bloc.

/// Référence du bloc `i` d'un patch servi, comme l'app l'envoie.
fn hunk_of(p: &v1::DiffPatch, i: usize) -> v1::HunkRef {
    let h = &p.hunks[i];
    v1::HunkRef {
        old_blob: p.old_blob.clone(),
        new_blob: p.new_blob.clone(),
        old_start: h.old_start,
        old_lines: h.old_lines,
        new_start: h.new_start,
        new_lines: h.new_lines,
        ..Default::default()
    }
}

fn hunk_stage(ws: &str, path: &str, h: v1::HunkRef, unstage: bool) -> v1::GitStage {
    v1::GitStage {
        hunk: Some(h),
        unstage,
        ..stage_req(ws, &[path])
    }
}

fn hunk_discard(ws: &str, path: &str, h: v1::HunkRef) -> v1::GitDiscard {
    v1::GitDiscard {
        hunk: Some(h),
        ..discard_req(ws, &[path])
    }
}

/// `a.txt` de 20 lignes validé, puis lignes 2 et 18 changées dans l'arbre (deux blocs) ; rend le contenu
/// validé et le contenu changé.
fn two_hunks(repo: &Path) -> (String, String) {
    let lines: Vec<String> = (1..=20).map(|n| format!("l{n}\n")).collect();
    committed(repo, "a.txt", &lines.concat());
    let mut changed = lines.clone();
    changed[1] = "deux\n".into();
    changed[17] = "dix-huit\n".into();
    std::fs::write(repo.join("a.txt"), changed.concat()).unwrap();
    (lines.concat(), changed.concat())
}

async fn patch_of(
    conn: &Connection,
    ws: &str,
    kind: v1::DiffSourceKind,
    path: &str,
) -> v1::DiffPatch {
    let src = source(ws, kind, "", "");
    conn.git_diff_file(diff_req(src, path)).await.unwrap()
}

#[tokio::test]
async fn hunk_stage_then_stale() {
    use v1::DiffSourceKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    two_hunks(&repo);
    std::fs::write(repo.join("neuf.txt"), "x\n").unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let p = patch_of(&conn, &a.ws, K::DiffSourceUnstaged, "a.txt").await;
    assert_eq!(p.hunks.len(), 2);
    conn.git_stage(hunk_stage(&a.ws, "a.txt", hunk_of(&p, 1), false))
        .await
        .unwrap();
    let cached = out(&repo, &["diff", "--cached"]);
    assert!(
        cached.contains("+dix-huit") && !cached.contains("+deux"),
        "{cached}"
    );
    assert!(out(&repo, &["diff"]).contains("+deux"));
    // Diff relu, puis fichier changé : la même référence est périmée, l'index intact.
    let p = patch_of(&conn, &a.ws, K::DiffSourceUnstaged, "a.txt").await;
    let index = out(&repo, &["ls-files", "-s"]);
    std::fs::write(repo.join("a.txt"), "autre\n").unwrap();
    let r = conn
        .git_stage(hunk_stage(&a.ws, "a.txt", hunk_of(&p, 0), false))
        .await;
    assert_eq!(code(r), "stale_diff");
    assert_eq!(out(&repo, &["ls-files", "-s"]), index);
    // Un non suivi, ou plus d'un chemin : refusés.
    let r = conn
        .git_stage(hunk_stage(&a.ws, "neuf.txt", hunk_of(&p, 0), false))
        .await;
    assert_eq!(code(r), "invalid_argument");
    let mut two = hunk_stage(&a.ws, "a.txt", hunk_of(&p, 0), false);
    two.paths.push("neuf.txt".into());
    assert_eq!(code(conn.git_stage(two).await), "invalid_argument");
}

/// Renommage indexé avec deux modifications (`git mv a.txt b.txt` puis `add`), lu comme la vue le lit
/// (`old_path`) : retirer un bloc de l'index réussit et garde le renommage indexé ; puis, `b.txt` changé
/// dans l'arbre, indexer un bloc et en abandonner un autre réussissent aussi.
#[tokio::test]
async fn hunk_of_staged_rename() {
    use v1::DiffSourceKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let (_, changed) = two_hunks(&repo);
    common::git(&repo, &["checkout", "--", "a.txt"]);
    common::git(&repo, &["mv", "a.txt", "b.txt"]);
    std::fs::write(repo.join("b.txt"), &changed).unwrap();
    common::git(&repo, &["add", "b.txt"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let read_as_view = |kind| {
        let mut req = diff_req(source(&a.ws, kind, "", ""), "b.txt");
        req.old_path = "a.txt".into();
        conn.git_diff_file(req)
    };
    let renamed = |p: &v1::DiffPatch, i| v1::HunkRef {
        old_path: "a.txt".into(),
        ..hunk_of(p, i)
    };
    let p = read_as_view(K::DiffSourceStaged).await.unwrap();
    assert_eq!(p.hunks.len(), 2);
    conn.git_stage(hunk_stage(&a.ws, "b.txt", renamed(&p, 0), true))
        .await
        .unwrap();
    let status = out(&repo, &["diff", "--cached", "-M", "--name-status"]);
    assert!(
        status.starts_with('R') && status.ends_with("a.txt\tb.txt"),
        "{status}"
    );
    assert_eq!(out(&repo, &["ls-files"]), "b.txt");
    let cached = out(&repo, &["diff", "--cached", "-M"]);
    assert!(
        cached.contains("+dix-huit") && !cached.contains("+deux"),
        "{cached}"
    );
    assert!(out(&repo, &["diff"]).contains("+deux"));
    assert_eq!(read(&repo, "b.txt"), changed);
    // Arbre contre index : indexer le bloc retiré, puis abandonner un nouveau bloc.
    let p = read_as_view(K::DiffSourceUnstaged).await.unwrap();
    assert_eq!(p.hunks.len(), 1);
    conn.git_stage(hunk_stage(&a.ws, "b.txt", renamed(&p, 0), false))
        .await
        .unwrap();
    assert!(out(&repo, &["diff", "--cached", "-M"]).contains("+deux"));
    std::fs::write(repo.join("b.txt"), changed.replace("l10\n", "dix\n")).unwrap();
    let p = read_as_view(K::DiffSourceUnstaged).await.unwrap();
    assert_eq!(p.hunks.len(), 1);
    conn.git_discard(hunk_discard(&a.ws, "b.txt", renamed(&p, 0)))
        .await
        .unwrap();
    assert_eq!(read(&repo, "b.txt"), changed);
    let status = out(&repo, &["diff", "--cached", "-M", "--name-status"]);
    assert!(status.starts_with('R'), "{status}");
}

#[tokio::test]
async fn hunk_unstage() {
    use v1::DiffSourceKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let (_, changed) = two_hunks(&repo);
    common::git(&repo, &["add", "a.txt"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let p = patch_of(&conn, &a.ws, K::DiffSourceStaged, "a.txt").await;
    assert_eq!(p.hunks.len(), 2);
    conn.git_stage(hunk_stage(&a.ws, "a.txt", hunk_of(&p, 0), true))
        .await
        .unwrap();
    let cached = out(&repo, &["diff", "--cached"]);
    assert!(
        cached.contains("+dix-huit") && !cached.contains("+deux"),
        "{cached}"
    );
    assert_eq!(read(&repo, "a.txt"), changed);
}

/// Nom que git cite dans l'en-tête du diff (`"`, `\\`, tabulation) : un bloc s'indexe puis s'abandonne.
#[tokio::test]
async fn hunk_of_quoted_path() {
    use v1::DiffSourceKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let lines: Vec<String> = (1..=20).map(|n| format!("l{n}\n")).collect();
    let mut changed = lines.clone();
    changed[1] = "deux\n".into();
    changed[17] = "dix-huit\n".into();
    let names = ["a\"b\\c.txt", "t\tab.txt"];
    for name in names {
        committed(&repo, name, &lines.concat());
        std::fs::write(repo.join(name), changed.concat()).unwrap();
    }
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    for name in names {
        let p = patch_of(&conn, &a.ws, K::DiffSourceUnstaged, name).await;
        assert_eq!(p.hunks.len(), 2, "{name}");
        conn.git_stage(hunk_stage(&a.ws, name, hunk_of(&p, 0), false))
            .await
            .unwrap_or_else(|e| panic!("{name} : {e:?}"));
        let cached = out(&repo, &["diff", "--cached", "--", name]);
        assert!(
            cached.contains("+deux") && !cached.contains("+dix-huit"),
            "{cached}"
        );
        let p = patch_of(&conn, &a.ws, K::DiffSourceUnstaged, name).await;
        conn.git_discard(hunk_discard(&a.ws, name, hunk_of(&p, 0)))
            .await
            .unwrap_or_else(|e| panic!("{name} : {e:?}"));
        assert!(!read(&repo, name).contains("dix-huit"), "{name}");
    }
}

/// windows-1252 et fins CRLF : le bloc indexé arrive dans l'index octet pour octet.
#[tokio::test]
async fn hunk_bytes_exact_windows1252_crlf() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let line = |s: &str| [s.as_bytes(), b" caf\xe9\r\n"].concat();
    let lines: Vec<Vec<u8>> = (1..=20).map(|n| line(&format!("l{n}"))).collect();
    std::fs::write(repo.join("w.txt"), lines.concat()).unwrap();
    common::git(&repo, &["add", "w.txt"]);
    common::git(&repo, &["commit", "-q", "-m", "w"]);
    let mut changed = lines.clone();
    changed[1] = b"deux th\xe9\r\n".to_vec();
    changed[17] = b"dix-huit th\xe9\r\n".to_vec();
    std::fs::write(repo.join("w.txt"), changed.concat()).unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let p = patch_of(
        &conn,
        &a.ws,
        v1::DiffSourceKind::DiffSourceUnstaged,
        "w.txt",
    )
    .await;
    assert_eq!((p.encoding.as_str(), p.hunks.len()), ("windows-1252", 2));
    conn.git_stage(hunk_stage(&a.ws, "w.txt", hunk_of(&p, 1), false))
        .await
        .unwrap();
    let mut expected = lines.clone();
    expected[17] = changed[17].clone();
    assert_eq!(out_bytes(&repo, &["show", ":w.txt"]), expected.concat());
}

#[tokio::test]
async fn hunk_discard_is_undoable() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let (original, changed) = two_hunks(&repo);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let p = patch_of(
        &conn,
        &a.ws,
        v1::DiffSourceKind::DiffSourceUnstaged,
        "a.txt",
    )
    .await;
    conn.git_discard(hunk_discard(&a.ws, "a.txt", hunk_of(&p, 0)))
        .await
        .unwrap();
    let left = read(&repo, "a.txt");
    assert_eq!(left, original.replace("l18\n", "dix-huit\n"));
    assert_eq!(last_label(&conn, &a.ws).await, "Abandon d'un bloc de a.txt");
    let plan = conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert!(plan.done && plan.refused_paths.is_empty(), "{plan:?}");
    assert_eq!(read(&repo, "a.txt"), changed);
}

/// Dépôt d'archive dont un filtre lance une commande : tout geste de bloc demande l'approbation, rien ne
/// tourne.
#[tokio::test]
async fn hunk_needs_trust() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let source = common::git_repo(&root);
    two_hunks(&source);
    common::git(&source, &["commit", "-q", "-am", "deux blocs"]);
    common::git(&root, &["clone", "-q", "repo", "archive"]);
    let repo = root.join("archive");
    std::fs::write(repo.join("a.txt"), "changé\n").unwrap();
    let witness = root.join("témoin");
    let clean = root.join("bin").join("cl");
    script(&clean, &witness, "cat");
    common::git(
        &repo,
        &["config", "filter.x.clean", clean.to_str().unwrap()],
    );
    std::fs::write(repo.join(".git/info/attributes"), "* filter=x\n").unwrap();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let h = v1::HunkRef::default;
    for unstage in [false, true] {
        let r = conn
            .git_stage(hunk_stage(&a.ws, "a.txt", h(), unstage))
            .await;
        assert_eq!(code(r), "git_trust_required");
    }
    let r = conn.git_discard(hunk_discard(&a.ws, "a.txt", h())).await;
    assert_eq!(code(r), "git_trust_required");
    assert!(!witness.exists(), "filtre lancé sans approbation");
}

/// Abandonner un bloc écrit l'arbre : une inclusion suivie dans l'arbre le refuse (`include_in_tree`).
#[tokio::test]
async fn hunk_discard_include_in_tree() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "partage.cfg", "[core]\n\tabbrev = 12\n");
    let (_, changed) = two_hunks(&repo);
    common::git(&repo, &["config", "include.path", "../partage.cfg"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    // Inclusion non approuvée : statut refusé (`git_config_unknown`), relevé fait.
    let _ = conn.git_status_get(&a.ws).await;
    approve(&conn, &a).await;
    let p = patch_of(
        &conn,
        &a.ws,
        v1::DiffSourceKind::DiffSourceUnstaged,
        "a.txt",
    )
    .await;
    let r = conn
        .git_discard(hunk_discard(&a.ws, "a.txt", hunk_of(&p, 0)))
        .await;
    assert_eq!(code(r), "include_in_tree");
    assert_eq!(read(&repo, "a.txt"), changed);
}

// J5b, tâche 4 : conflits.

/// `name` de `repo` écrit (octets), indexé et validé.
fn committed_bytes(repo: &Path, name: &str, bytes: &[u8]) {
    std::fs::write(repo.join(name), bytes).unwrap();
    common::git(repo, &["add", name]);
    common::git(repo, &["commit", "-q", "-m", name]);
}

/// `name` dans `repo` : `base` validé, `branch` y met `incoming`, `main` y met `current` ; `merge` : fusion
/// de `branch` par git, en conflit.
fn conflict_on(repo: &Path, name: &str, sides: [&[u8]; 3], branch: &str, merge: bool) {
    let [base, current, incoming] = sides;
    committed_bytes(repo, name, base);
    common::git(repo, &["checkout", "-q", "-b", branch]);
    committed_bytes(repo, name, incoming);
    common::git(repo, &["checkout", "-q", "main"]);
    committed_bytes(repo, name, current);
    if merge {
        out(repo, &["merge", branch]);
        assert!(!out(repo, &["ls-files", "-u"]).is_empty(), "pas de conflit");
    }
}

fn resolve_req(ws: &str, path: &str, c: &v1::Conflict) -> v1::GitConflictResolve {
    v1::GitConflictResolve {
        workspace_id: ws.into(),
        path: path.into(),
        read_hash: c.read_hash.clone(),
        ..Default::default()
    }
}

fn disk(repo: &Path, name: &str) -> Vec<u8> {
    std::fs::read(repo.join(name)).unwrap()
}

/// Fusion lancée par `GitRefOp MERGE` : trois étages, résultat à marqueurs diff3, libellés par rôle.
#[tokio::test]
async fn conflict_get_stages_and_labels() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let sides: [&[u8]; 3] = [b"base\n", b"actuel\n", b"entrant\n"];
    conflict_on(&repo, "f", sides, "feature/x", false);
    committed(&repo, "propre", "x\n");
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let req = v1::GitRefOp {
        target: "feature/x".into(),
        ..ref_req(&a.ws, v1::GitRefKind::Merge)
    };
    ref_op(&conn, &mut events, req).await.unwrap();
    let c = conn.git_conflict_get(&a.ws, "f").await.unwrap();
    assert_eq!((c.path.as_str(), c.kind.as_str()), ("f", "UU"));
    assert!(c.has_base && c.has_current && c.has_incoming && c.has_result);
    assert_eq!(
        (&c.base[..], &c.current[..], &c.incoming[..]),
        (&b"base\n"[..], &b"actuel\n"[..], &b"entrant\n"[..])
    );
    assert_eq!(c.result, disk(&repo, "f"));
    assert!(String::from_utf8_lossy(&c.result).contains("|||||||"));
    assert_eq!(c.current_label, "Actuel (HEAD · main)");
    assert_eq!(c.incoming_label, "Entrant (feature/x)");
    assert!(c.utf8 && !c.binary && !c.single_pane);
    assert_eq!(c.read_hash.len(), 64, "{}", c.read_hash);
    match conn.git_conflict_get(&a.ws, "propre").await {
        Err(ClientError::Daemon(e)) => {
            assert_eq!(
                (e.code.as_str(), e.message.as_str()),
                ("invalid_argument", "not in conflict")
            )
        }
        other => panic!("invalid_argument attendu : {other:?}"),
    }
    assert_eq!(
        code(conn.git_conflict_get(&a.ws, "../f").await),
        "invalid_argument"
    );
}

/// Même fichier en conflit différent dans l'espace principal et un espace lié : chacun lit son index.
#[tokio::test]
async fn linked_worktree_reads_own_stages() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    committed(&repo, "f", "base\n");
    let base = out(&repo, &["rev-parse", "HEAD"]);
    for (b, text) in [("b1", "entrant 1\n"), ("b2", "entrant 2\n")] {
        common::git(&repo, &["checkout", "-q", "-b", b, &base]);
        committed(&repo, "f", text);
    }
    common::git(&repo, &["checkout", "-q", "main"]);
    committed(&repo, "f", "principal\n");
    common::git(
        &repo,
        &["worktree", "add", "-q", "-b", "lie", "../lie", &base],
    );
    let lie = root.join("lie");
    committed(&lie, "f", "lié\n");
    out(&repo, &["merge", "b1"]);
    out(&lie, &["merge", "b2"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let lie_ws = ws_at(&conn, &lie).await;
    let main = conn.git_conflict_get(&a.ws, "f").await.unwrap();
    assert_eq!(
        (&main.current[..], &main.incoming[..]),
        (&b"principal\n"[..], &b"entrant 1\n"[..])
    );
    let linked = conn.git_conflict_get(&lie_ws, "f").await.unwrap();
    assert_eq!(
        (&linked.current[..], &linked.incoming[..]),
        ("lié\n".as_bytes(), &b"entrant 2\n"[..])
    );
    assert_eq!(linked.result, disk(&lie, "f"));
}

/// Rebase : « Entrant » est le commit de l'utilisateur ; le garder le garde.
#[tokio::test]
async fn rebase_take_incoming_keeps_user_commit() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let sides: [&[u8]; 3] = [b"base\n", b"le mien\n", b"amont\n"];
    conflict_on(&repo, "g", sides, "amont", false);
    out(&repo, &["rebase", "amont"]);
    assert!(
        !out(&repo, &["ls-files", "-u"]).is_empty(),
        "pas de conflit"
    );
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let c = conn.git_conflict_get(&a.ws, "g").await.unwrap();
    assert_eq!(
        (&c.current[..], &c.incoming[..]),
        (&b"amont\n"[..], &b"le mien\n"[..])
    );
    assert!(
        c.current_label.starts_with("Actuel (base du rebase"),
        "{}",
        c.current_label
    );
    assert!(
        c.incoming_label.starts_with("Entrant (votre commit"),
        "{}",
        c.incoming_label
    );
    let req = v1::GitConflictResolve {
        take: v1::ConflictSide::Incoming as i32,
        ..resolve_req(&a.ws, "g", &c)
    };
    let done = conn.git_conflict_resolve(req).await.unwrap();
    assert_eq!(read(&repo, "g"), "le mien\n");
    assert_eq!(out(&repo, &["ls-files", "-u"]), "");
    assert!(done.has_result);
    assert_ne!(done.read_hash, c.read_hash);
    assert_eq!(done.path, "g");
}

/// Supprimé d'un côté : `UD` gardé (« Garder le fichier »), `DU` supprimé (« Le supprimer », annulable).
#[tokio::test]
async fn ud_du_keep_or_delete() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    every_conflict(&repo);
    out(&repo, &["merge", "leur"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let h = conn.git_conflict_get(&a.ws, "h").await.unwrap();
    assert_eq!(h.kind, "UD");
    assert!(h.has_base && h.has_current && !h.has_incoming && h.incoming.is_empty());
    let g = conn.git_conflict_get(&a.ws, "g").await.unwrap();
    assert_eq!(g.kind, "DU");
    assert!(g.has_base && !g.has_current && g.has_incoming);
    let keep = v1::GitConflictResolve {
        mark_resolved: true,
        ..resolve_req(&a.ws, "h", &h)
    };
    conn.git_conflict_resolve(keep).await.unwrap();
    assert_eq!(out(&repo, &["ls-files", "-u", "h"]), "");
    assert_eq!(out(&repo, &["show", ":h"]), "h nôtre");
    let delete = v1::GitConflictResolve {
        delete: true,
        ..resolve_req(&a.ws, "g", &g)
    };
    let done = conn.git_conflict_resolve(delete).await.unwrap();
    assert!(!done.has_result && done.read_hash.is_empty());
    assert!(!repo.join("g").exists());
    assert_eq!(out(&repo, &["ls-files", "--", "g"]), "");
    conn.git_undo(undo_req(&a.ws)).await.unwrap();
    assert_eq!(read(&repo, "g"), "g leur\n");
    assert_eq!(out(&repo, &["ls-files", "-u", "g"]).lines().count(), 2);
}

/// Binaire : garder l'actuel, annuler, garder l'entrant.
#[tokio::test]
async fn binary_take_sides() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    every_conflict(&repo);
    out(&repo, &["merge", "leur"]);
    let bin = |tail: &[u8]| [b"\0\x01binaire\0".as_slice(), tail].concat();
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    for (side, tail) in [
        (v1::ConflictSide::Current, b"notre".as_slice()),
        (v1::ConflictSide::Incoming, b"leur".as_slice()),
    ] {
        let c = conn.git_conflict_get(&a.ws, "bin").await.unwrap();
        assert!(c.binary, "{side:?}");
        assert_eq!(c.kind, "UU");
        let req = v1::GitConflictResolve {
            take: side as i32,
            ..resolve_req(&a.ws, "bin", &c)
        };
        conn.git_conflict_resolve(req).await.unwrap();
        assert_eq!(disk(&repo, "bin"), bin(tail), "{side:?}");
        assert_eq!(out(&repo, &["ls-files", "-u", "bin"]), "");
        conn.git_undo(undo_req(&a.ws)).await.unwrap();
    }
}

/// Ajouté des deux côtés : un texte à deux étages.
#[tokio::test]
async fn aa_is_text() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    every_conflict(&repo);
    out(&repo, &["merge", "leur"]);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let c = conn.git_conflict_get(&a.ws, "n").await.unwrap();
    assert_eq!(c.kind, "AA");
    assert!(!c.has_base && c.has_current && c.has_incoming);
    assert!(c.utf8 && !c.binary && !c.single_pane);
    assert_eq!(
        (&c.current[..], &c.incoming[..]),
        ("nôtre\n".as_bytes(), &b"leur\n"[..])
    );
}

/// Marqueur restant : `conflicts`, rien écrit ; « Marquer quand même » écrit et indexe ; fichier changé
/// depuis la lecture : `conflict_stale`, fichier intact.
#[tokio::test]
async fn resolve_guards() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    merge_conflict(&repo);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let c = conn.git_conflict_get(&a.ws, "f").await.unwrap();
    let before = disk(&repo, "f");
    let marked = b"a\n=======\nb\n".to_vec();
    let req = v1::GitConflictResolve {
        content: Some(marked.clone()),
        mark_resolved: true,
        ..resolve_req(&a.ws, "f", &c)
    };
    match conn.git_conflict_resolve(req.clone()).await {
        Err(ClientError::Daemon(e)) => assert_eq!(
            (e.code.as_str(), e.message.as_str()),
            ("conflicts", "conflict markers left in f")
        ),
        other => panic!("conflicts attendu : {other:?}"),
    }
    assert_eq!(disk(&repo, "f"), before);
    let forced = v1::GitConflictResolve {
        allow_markers: true,
        ..req
    };
    conn.git_conflict_resolve(forced).await.unwrap();
    assert_eq!(disk(&repo, "f"), marked);
    assert_eq!(out(&repo, &["ls-files", "-u", "f"]), "");
    assert_eq!(out_bytes(&repo, &["show", ":f"]), marked);

    let h = conn.git_conflict_get(&a.ws, "h").await.unwrap();
    std::fs::write(repo.join("h"), "changé par un agent\n").unwrap();
    let req = v1::GitConflictResolve {
        content: Some(b"le mien\n".to_vec()),
        mark_resolved: true,
        ..resolve_req(&a.ws, "h", &h)
    };
    match conn.git_conflict_resolve(req).await {
        Err(ClientError::Daemon(e)) => assert_eq!(
            (e.code.as_str(), e.message.as_str()),
            ("conflict_stale", "file changed on disk since it was read")
        ),
        other => panic!("conflict_stale attendu : {other:?}"),
    }
    assert_eq!(read(&repo, "h"), "changé par un agent\n");
    assert!(!out(&repo, &["ls-files", "-u", "h"]).is_empty());
}

/// Conflit de liens symboliques : jamais édité comme un texte (`binary`, `single_pane`, aucun étage) ; ⌘S
/// refusé, le lien intact ; garder un côté reste permis.
#[cfg(unix)]
#[tokio::test]
async fn symlink_conflict_never_written() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let link = |to: &str| {
        let _ = std::fs::remove_file(repo.join("l"));
        std::os::unix::fs::symlink(to, repo.join("l")).unwrap();
    };
    link("a");
    common::git(&repo, &["add", "l"]);
    common::git(&repo, &["commit", "-q", "-m", "base"]);
    common::git(&repo, &["checkout", "-q", "-b", "leur"]);
    link("b");
    common::git(&repo, &["commit", "-q", "-am", "leur"]);
    common::git(&repo, &["checkout", "-q", "main"]);
    link("c");
    common::git(&repo, &["commit", "-q", "-am", "nôtre"]);
    out(&repo, &["merge", "leur"]);
    assert!(
        !out(&repo, &["ls-files", "-u"]).is_empty(),
        "pas de conflit"
    );
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let c = conn.git_conflict_get(&a.ws, "l").await.unwrap();
    assert!(c.binary && c.single_pane, "{c:?}");
    assert!(c.current.is_empty() && c.incoming.is_empty() && c.base.is_empty());
    for mark_resolved in [false, true] {
        let req = v1::GitConflictResolve {
            content: Some(b"texte\n".to_vec()),
            mark_resolved,
            ..resolve_req(&a.ws, "l", &c)
        };
        match conn.git_conflict_resolve(req).await {
            Err(ClientError::Daemon(e)) => assert_eq!(
                (e.code.as_str(), e.message.as_str()),
                ("invalid_argument", "l is a symbolic link: keep a side")
            ),
            other => panic!("refus attendu : {other:?}"),
        }
        let meta = std::fs::symlink_metadata(repo.join("l")).unwrap();
        assert!(meta.file_type().is_symlink(), "lien remplacé");
        assert_eq!(std::fs::read_link(repo.join("l")).unwrap(), Path::new("c"));
    }
    let take = v1::GitConflictResolve {
        take: v1::ConflictSide::Incoming as i32,
        ..resolve_req(&a.ws, "l", &c)
    };
    conn.git_conflict_resolve(take).await.unwrap();
    assert_eq!(std::fs::read_link(repo.join("l")).unwrap(), Path::new("b"));
}

/// ⌘S deux fois sans indexer : la seconde avec l'empreinte rendue par la première ; le chemin reste en conflit.
#[tokio::test]
async fn save_twice_without_add() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    merge_conflict(&repo);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let c = conn.git_conflict_get(&a.ws, "f").await.unwrap();
    let save = |hash: &str, text: &[u8]| v1::GitConflictResolve {
        content: Some(text.to_vec()),
        read_hash: hash.into(),
        ..resolve_req(&a.ws, "f", &c)
    };
    let first = conn
        .git_conflict_resolve(save(&c.read_hash, b"un\n"))
        .await
        .unwrap();
    assert_eq!(read(&repo, "f"), "un\n");
    conn.git_conflict_resolve(save(&first.read_hash, b"deux\n"))
        .await
        .unwrap();
    assert_eq!(read(&repo, "f"), "deux\n");
    assert!(out(&repo, &["ls-files", "-u"]).contains("\tf"));
    let r = conn
        .git_conflict_resolve(save(&c.read_hash, b"trois\n"))
        .await;
    assert_eq!(code(r), "conflict_stale");
    assert_eq!(read(&repo, "f"), "deux\n");
}

/// Résultat CRLF : lu et écrit octet pour octet.
#[tokio::test]
async fn crlf_round_trip() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let sides: [&[u8]; 3] = [b"a\r\nb\r\n", b"a\r\nX\r\n", b"a\r\nY\r\n"];
    conflict_on(&repo, "w.txt", sides, "b", true);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let c = conn.git_conflict_get(&a.ws, "w.txt").await.unwrap();
    assert_eq!(c.result, disk(&repo, "w.txt"));
    assert!(c.result.windows(2).any(|w| w == b"\r\n"));
    let resolved = b"a\r\nX\r\nY\r\n".to_vec();
    let req = v1::GitConflictResolve {
        content: Some(resolved.clone()),
        mark_resolved: true,
        ..resolve_req(&a.ws, "w.txt", &c)
    };
    conn.git_conflict_resolve(req).await.unwrap();
    assert_eq!(disk(&repo, "w.txt"), resolved);
    assert_eq!(out_bytes(&repo, &["show", ":w.txt"]), resolved);
}

/// `take` par `GitConflictResolve` : le verrou n'est pris qu'une fois, rien n'attend.
#[tokio::test]
async fn take_through_resolve_does_not_hang() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    merge_conflict(&repo);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let c = conn.git_conflict_get(&a.ws, "f").await.unwrap();
    let req = v1::GitConflictResolve {
        take: v1::ConflictSide::Current as i32,
        ..resolve_req(&a.ws, "f", &c)
    };
    timeout(WAIT, conn.git_conflict_resolve(req))
        .await
        .expect("résolution bloquée")
        .unwrap();
    assert_eq!(read(&repo, "f"), "actuel\n");
    assert_eq!(last_label(&conn, &a.ws).await, "Côté gardé dans 1 fichier");
}

/// 3 Mio : un seul volet, étages non envoyés, jamais `snapshot_too_large`.
#[tokio::test]
async fn big_conflict_single_pane() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let body = "x".repeat(99) + "\n";
    let big = |first: &str| format!("{first}\n{}", body.repeat(30_000)).into_bytes();
    let (b, c, i) = (big("base"), big("actuel"), big("entrant"));
    conflict_on(&repo, "gros.txt", [&b, &c, &i], "b", true);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let c = conn.git_conflict_get(&a.ws, "gros.txt").await.unwrap();
    assert!(c.single_pane);
    assert!(c.base.is_empty() && c.current.is_empty() && c.incoming.is_empty());
    assert!(c.has_base && c.has_current && c.has_incoming);
    assert_eq!(c.result, disk(&repo, "gros.txt"));
}

/// Hors UTF-8 : un seul volet.
#[tokio::test]
async fn non_utf8_single_pane() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let sides: [&[u8]; 3] = [b"caf\xe9\n", b"th\xe9\n", b"the\xe9\n"];
    conflict_on(&repo, "w.txt", sides, "b", true);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let c = conn.git_conflict_get(&a.ws, "w.txt").await.unwrap();
    assert!(!c.utf8 && c.single_pane && !c.binary);
    assert!(c.current.is_empty() && c.incoming.is_empty());
    assert_eq!(c.result, disk(&repo, "w.txt"));
}

/// Dépôt d'archive à filtre et `textconv` témoins : `GitConflictGet` et ⌘S ne lancent rien ; « Marquer
/// résolu » demande l'approbation, rien écrit.
#[tokio::test]
async fn conflict_get_never_runs_local_commands() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let source = common::git_repo(&root);
    merge_conflict(&source);
    common::git(&source, &["merge", "--abort"]);
    common::git(&root, &["clone", "-q", "repo", "archive"]);
    let repo = root.join("archive");
    common::git(&repo, &["branch", "-q", "b", "origin/b"]);
    out(&repo, &["merge", "b"]);
    assert!(
        !out(&repo, &["ls-files", "-u"]).is_empty(),
        "pas de conflit"
    );
    let witness = |n: &str| root.join(format!("témoin-{n}"));
    let bin = root.join("bin");
    script(&bin.join("cl"), &witness("cl"), "cat");
    script(&bin.join("tc"), &witness("tc"), "cat \"$1\"");
    let set = |k: &str, v: &Path| common::git(&repo, &["config", k, v.to_str().unwrap()]);
    set("filter.x.clean", &bin.join("cl"));
    set("diff.x.textconv", &bin.join("tc"));
    std::fs::write(repo.join(".git/info/attributes"), "* filter=x diff=x\n").unwrap();
    let none = |what: &str| {
        for n in ["cl", "tc"] {
            assert!(!witness(n).exists(), "{what} : témoin {n} écrit");
        }
    };
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let c = conn.git_conflict_get(&a.ws, "f").await.unwrap();
    assert_eq!(c.kind, "UU");
    none("lecture");
    let before = disk(&repo, "f");
    for content in [None, Some("résolu\n".into())] {
        let req = v1::GitConflictResolve {
            content,
            mark_resolved: true,
            ..resolve_req(&a.ws, "f", &c)
        };
        assert_eq!(
            code(conn.git_conflict_resolve(req).await),
            "git_trust_required"
        );
        assert_eq!(disk(&repo, "f"), before);
    }
    none("marquer résolu");
    let save = v1::GitConflictResolve {
        content: Some("résolu\n".into()),
        ..resolve_req(&a.ws, "f", &c)
    };
    conn.git_conflict_resolve(save).await.unwrap();
    assert_eq!(read(&repo, "f"), "résolu\n");
    none("⌘S");
}

/// Arrêt pendant un push abandonné et un `GitConflictResolve` en attente du verrou : le démon sort sous
/// `SHUTDOWN_WAIT`, la résolution refusée en `db`, le fichier en conflit intact, le faux `ssh` vivant et
/// sans signal.
#[tokio::test]
async fn shutdown_during_conflict_resolve_returns_within_budget() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    common::git(&repo, &["remote", "add", "origin", "ssh://faux/x"]);
    let ssh = FakeSsh::new(&root);
    let (path, command) = ssh.env();
    let env = [
        ("PATH", OsStr::new(&path)),
        ("GIT_SSH_COMMAND", OsStr::new(&command)),
    ];
    let conn = home.desktop_git_with(&env).await;
    let a = added(&conn, &repo).await;
    conn.git_remote_op(remote_req(&a.ws, v1::GitRemoteKind::Push))
        .await
        .unwrap();
    ssh.started().await;
    merge_conflict(&repo);
    let before = disk(&repo, "f");
    let other = connect(&home.paths, v1::ClientKind::Desktop).await.unwrap();
    let req = v1::GitConflictResolve {
        workspace_id: a.ws.clone(),
        path: "f".into(),
        content: Some("résolu\n".into()),
        mark_resolved: true,
        read_hash: "quelconque".into(),
        ..Default::default()
    };
    let resolve = tokio::spawn(async move { other.git_conflict_resolve(req).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!resolve.is_finished(), "résolu sans attendre le verrou");
    let at = Instant::now();
    conn.shutdown().await.unwrap();
    let daemon = home.daemon.as_mut().unwrap();
    while daemon.0.try_wait().unwrap().is_none() {
        assert!(
            at.elapsed() < Duration::from_secs(4),
            "démon retenu par le push"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(code(resolve.await.unwrap()), "db");
    assert_eq!(disk(&repo, "f"), before);
    assert!(ssh.alive(), "faux ssh tué avec le démon");
    assert_eq!(ssh.signals(), "", "signal reçu par le faux ssh");
}

/// Le fichier en conflit est une inclusion suivie de la configuration : « Marquer résolu » avec un
/// contenu qui y ajoute `filter.x.clean` est refusé, le témoin ne tourne jamais, rien n'est indexé.
#[tokio::test]
async fn resolve_into_tracked_include_refused() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    // Modifié ici, supprimé là-bas (`UD`) : le fichier reste une configuration lisible, sans marqueur.
    committed(&repo, "partage.cfg", "[core]\n\tabbrev = 12\n");
    common::git(&repo, &["checkout", "-q", "-b", "b"]);
    common::git(&repo, &["rm", "-q", "partage.cfg"]);
    common::git(&repo, &["commit", "-q", "-m", "retiré"]);
    common::git(&repo, &["checkout", "-q", "main"]);
    committed(&repo, "partage.cfg", "[core]\n\tabbrev = 10\n");
    out(&repo, &["merge", "b"]);
    assert!(
        !out(&repo, &["ls-files", "-u"]).is_empty(),
        "pas de conflit"
    );
    common::git(&repo, &["config", "include.path", "../partage.cfg"]);
    std::fs::write(repo.join(".git/info/attributes"), "* filter=x\n").unwrap();
    let witness = root.join("témoin");
    let clean = root.join("bin").join("cl");
    script(&clean, &witness, "cat");
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let _ = conn.git_status_get(&a.ws).await;
    approve(&conn, &a).await;
    let c = conn.git_conflict_get(&a.ws, "partage.cfg").await.unwrap();
    let before = disk(&repo, "partage.cfg");
    let req = v1::GitConflictResolve {
        content: Some(format!("[filter \"x\"]\n\tclean = {}\n", clean.display()).into_bytes()),
        mark_resolved: true,
        ..resolve_req(&a.ws, "partage.cfg", &c)
    };
    assert_eq!(
        code(conn.git_conflict_resolve(req).await),
        "include_in_tree"
    );
    assert!(!witness.exists(), "filtre lancé par l'inclusion écrite");
    assert_eq!(disk(&repo, "partage.cfg"), before);
    assert!(!out(&repo, &["ls-files", "-u", "partage.cfg"]).is_empty());
}

// J5b, tâche 12 : bout en bout (démon réel, vrai git).

/// Le geste du diff de bout en bout : liste, patch du fichier, « Indexer le bloc » du second bloc, puis
/// commit ; seul ce bloc est validé, l'autre reste dans l'arbre et dans le diff.
#[tokio::test]
async fn diff_then_stage_hunk_then_commit() {
    use v1::DiffSourceKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    two_hunks(&repo);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let list = conn
        .git_diff_list(source(&a.ws, K::DiffSourceUnstaged, "", ""))
        .await
        .unwrap();
    assert_eq!(listed(&list), [("a.txt", "M", false)]);
    let p = patch_of(&conn, &a.ws, K::DiffSourceUnstaged, "a.txt").await;
    assert_eq!(p.hunks.len(), 2);
    conn.git_stage(hunk_stage(&a.ws, "a.txt", hunk_of(&p, 1), false))
        .await
        .unwrap();
    let staged = patch_of(&conn, &a.ws, K::DiffSourceStaged, "a.txt").await;
    assert!(text_of(&staged).contains("+dix-huit"), "{staged:?}");
    commit(&conn, &mut events, commit_req(&a.ws, "un bloc", false))
        .await
        .unwrap();
    let head = out(&repo, &["show", "HEAD:a.txt"]);
    assert!(
        head.contains("dix-huit") && !head.contains("deux"),
        "{head}"
    );
    assert_eq!(out(&repo, &["log", "-1", "--format=%s"]), "un bloc");
    let left = patch_of(&conn, &a.ws, K::DiffSourceUnstaged, "a.txt").await;
    assert_eq!(left.hunks.len(), 1);
    assert!(text_of(&left).contains("+deux"), "{left:?}");
    assert_eq!(out(&repo, &["diff", "--cached"]), "");
}

/// Fusion en conflit : le diff renvoie à la vue de conflit, `GitConflictGet` lit les trois étages,
/// `GitConflictResolve` écrit le résultat et l'indexe, puis « Continuer » (J5a) finit la fusion.
#[tokio::test]
async fn conflicted_merge_resolved_in_view() {
    use v1::DiffSourceKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let sides: [&[u8]; 3] = [b"base\n", b"actuel\n", b"entrant\n"];
    conflict_on(&repo, "f", sides, "feature/x", false);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = approved(&conn, &repo).await;
    let merge = v1::GitRefOp {
        target: "feature/x".into(),
        ..ref_req(&a.ws, v1::GitRefKind::Merge)
    };
    ref_op(&conn, &mut events, merge).await.unwrap();
    let src = source(&a.ws, K::DiffSourceUnstaged, "", "");
    match conn.git_diff_file(diff_req(src, "f")).await {
        Err(ClientError::Daemon(e)) => assert_eq!(
            (e.code.as_str(), e.message.as_str()),
            ("conflicts", "open the conflict view")
        ),
        other => panic!("conflicts attendu : {other:?}"),
    }
    let c = conn.git_conflict_get(&a.ws, "f").await.unwrap();
    assert_eq!(
        (&c.current[..], &c.incoming[..]),
        (&b"actuel\n"[..], &b"entrant\n"[..])
    );
    let req = v1::GitConflictResolve {
        content: Some(b"actuel et entrant\n".to_vec()),
        mark_resolved: true,
        ..resolve_req(&a.ws, "f", &c)
    };
    conn.git_conflict_resolve(req).await.unwrap();
    assert_eq!(read(&repo, "f"), "actuel et entrant\n");
    assert_eq!(out(&repo, &["ls-files", "-u"]), "");
    ref_op(&conn, &mut events, ref_req(&a.ws, v1::GitRefKind::Continue))
        .await
        .unwrap();
    let s = conn.git_status_get(&a.ws).await.unwrap();
    assert!(s.operation.is_none(), "{s:?}");
    assert_eq!(
        out(&repo, &["rev-parse", "HEAD^2"]),
        out(&repo, &["rev-parse", "feature/x"])
    );
    assert_eq!(out(&repo, &["show", "HEAD:f"]), "actuel et entrant");
}

/// Note posée sur une ligne d'un diff réel, démon arrêté puis relancé : la note (et son état) revient, et
/// sa ligne est toujours celle d'un bloc du diff relu.
#[tokio::test]
async fn notes_survive_daemon_restart() {
    use v1::DiffSourceKind as K;
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    two_hunks(&repo);
    let conn = home.desktop_git().await;
    let a = added(&conn, &repo).await;
    let p = patch_of(&conn, &a.ws, K::DiffSourceUnstaged, "a.txt").await;
    let line = p.hunks[1].new_start;
    let set = v1::ReviewNoteSet {
        workspace_id: a.ws.clone(),
        note: Some(v1::ReviewNote {
            path: "a.txt".into(),
            side: "new".into(),
            line_start: line,
            line_end: line,
            body: "pourquoi dix-huit ?".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let id = conn.review_note_set(set).await.unwrap().notes[0].id.clone();
    let sent = v1::ReviewNoteSet {
        workspace_id: a.ws.clone(),
        ids: vec![id.clone()],
        state: "sent".into(),
        ..Default::default()
    };
    conn.review_note_set(sent).await.unwrap();
    conn.shutdown().await.unwrap();
    let conn = home.desktop_git().await;
    let notes = conn.review_note_list(&a.ws).await.unwrap().notes;
    assert_eq!(notes.len(), 1);
    let n = &notes[0];
    assert_eq!(
        (
            n.id.as_str(),
            n.path.as_str(),
            n.body.as_str(),
            n.state.as_str()
        ),
        (id.as_str(), "a.txt", "pourquoi dix-huit ?", "sent")
    );
    let p = patch_of(&conn, &a.ws, K::DiffSourceUnstaged, "a.txt").await;
    assert!(p.hunks.iter().any(|h| h.new_start == n.line_start), "{p:?}");
}
