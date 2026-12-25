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
use nyris_runtime::client::{ClientError, CloneReply, Connection};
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

/// Un fichier écrit dans l'arbre d'un espace montré : `GitChanged{status}` en moins de 500 ms.
#[tokio::test]
async fn file_change_in_shown_space_emits_status() {
    let mut home = Home::new().await;
    let root = std::fs::canonicalize(home.dir.path()).unwrap();
    let repo = common::git_repo(&root);
    let conn = home.desktop_git().await;
    let mut events = conn.events();
    let a = added(&conn, &repo).await;
    conn.git_watch(vec![a.ws.clone()]).await.unwrap();
    let ws = a.ws.clone();
    let first = git_changed(&mut events, "status", WAIT, |c| c.workspace_id == ws).await;
    first.expect("première lecture jamais annoncée");
    // Au moins 3 s entre deux relectures : l'écriture vient après.
    tokio::time::sleep(Duration::from_millis(3500)).await;
    let s = conn.git_status_get(&a.ws).await.unwrap();
    assert!(s.entries.is_empty(), "{s:?}");
    let written = Instant::now();
    std::fs::write(repo.join("nouveau.txt"), "x").unwrap();
    let changed = git_changed(&mut events, "status", Duration::from_millis(500), |c| {
        c.workspace_id == ws
    })
    .await;
    assert!(
        changed.is_some(),
        "pas de GitChanged en 500 ms ({:?})",
        written.elapsed()
    );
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
    conn.git_watch(vec![a.ws.clone(), m.ws.clone()])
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
    conn.git_watch(vec![a.ws.clone()]).await.unwrap();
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
