//! Git de J5 de bout en bout : vrai démon lancé par le test (git isolé, `HOME` au dossier du test), vrai
//! pty-host tué par son PID.
#![cfg(unix)]

mod common;

use std::ffi::OsStr;
use std::process::Command;
use std::time::Duration;

use common::Home;
use nyris_protocol::v1::{self, request::Method, response};
use nyris_runtime::client::{ClientError, CloneReply, Connection};
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(15);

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
