//! Attention (J6c), de bout en bout : vrai pty-host et vrai démon, `HOME` temporaire, faux agent `claude`
//! (script `sh`). Le vrai dossier personnel, `~/.claude` et `~/.codex` ne sont jamais lus ni écrits.
//!
//! Unix seulement : les faux agents sont des scripts `sh`.
#![cfg(unix)]

mod common;

use std::time::{Duration, Instant};

use common::agent::*;
use nyris_protocol::v1;
use nyris_runtime::client::Connection;
use tokio::time::sleep;

/// Espace dossier de `dir` (créé), déclaré par `conn` : son identifiant.
async fn folder_space(conn: &Connection, dir: &std::path::Path) -> String {
    std::fs::create_dir_all(dir).unwrap();
    let path = dunce::canonicalize(dir).unwrap();
    conn.project_add(&path.to_string_lossy(), true)
        .await
        .unwrap();
    let snapshot = conn.project_list().await.unwrap();
    snapshot
        .workspaces
        .iter()
        .find(|w| std::path::Path::new(&w.path) == path)
        .map(|w| w.id.clone())
        .expect("espace du dossier")
}

fn unread(snapshot: &v1::ProjectSnapshot, ws: &str) -> bool {
    snapshot.workspaces.iter().any(|w| w.id == ws && w.unread)
}

/// Faux agent dans un terminal de l'espace `b`, client actif sur `a` : `Stop` → `done`, `b` non lu ;
/// `AgentSeen` → `idle` vu, lu par `AgentStatesGet`, `AgentChanged` reçu par un second client.
#[tokio::test]
async fn done_then_seen_end_to_end() {
    use v1::{AgentStatus as S, BlockKind as K};
    let home = Home::start(&[]).await;
    let conn = home.conn().await;
    let a = folder_space(&conn, &home.home.join("a")).await;
    let b = folder_space(&conn, &home.home.join("b")).await;
    conn.workspace_activate(&a).await.unwrap();
    let create = v1::TerminalCreate {
        cwd: home.home.join("b").to_string_lossy().into_owned(),
        workspace_id: b.clone(),
        cols: 100,
        rows: 30,
        ..Default::default()
    };
    let id = conn.terminal_create(create).await.unwrap();
    let line = fake_agent(
        &home.home,
        "hook UserPromptSubmit; gate 1; hook Stop; gate 2",
    );
    conn.terminal_input(&id, line.as_bytes()).await.unwrap();
    state_until(&conn, &id, "travaille", is(S::Working, K::None)).await;
    assert!(!unread(&conn.project_list().await.unwrap(), &b));
    gate(&home.home, 1);
    state_until(&conn, &id, "fini", is(S::Done, K::None)).await;
    let deadline = Instant::now() + WAIT;
    while !unread(&conn.project_list().await.unwrap(), &b) {
        assert!(Instant::now() < deadline, "b jamais non lu");
        sleep(Duration::from_millis(30)).await;
    }
    assert!(!unread(&conn.project_list().await.unwrap(), &a));

    let other = home.conn().await;
    let mut events = other.events();
    conn.agent_seen(vec![id.clone()]).await.unwrap();
    let s = state_until(&conn, &id, "vu", is(S::Idle, K::None))
        .await
        .unwrap();
    assert!(s.seen);
    let deadline = Instant::now() + WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let ev = tokio::time::timeout(left, events.recv())
            .await
            .expect("AgentChanged jamais reçu")
            .unwrap();
        // Celui de la fin a pu arriver d'abord : seul compte celui après lequel le second client lit `idle`.
        if let Some(v1::event::Kind::AgentChanged(c)) = ev.kind
            && c.terminal_ids.contains(&id)
        {
            let states = other.agent_states().await.unwrap();
            let idle = states.iter().any(|t| {
                t.terminal_id == id && t.state.as_ref().is_some_and(|s| s.status() == S::Idle)
            });
            if idle {
                break;
            }
        }
    }
    gate(&home.home, 2);
}
