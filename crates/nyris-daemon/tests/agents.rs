//! Agents (J6a), de bout en bout : vrai pty-host et vrai démon lancés par le test (tués par leur PID),
//! environnement du démon vidé, `HOME` temporaire, sans `XDG_CONFIG_HOME`. Le vrai dossier personnel, les
//! vrais `~/.claude` et `~/.codex` ne sont jamais lus ni écrits ; aucun vrai agent n'est lancé.
//!
//! Unix seulement : les faux agents sont des scripts `sh`.
#![cfg(unix)]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::agent::*;
use nyris_protocol::v1::{self, ClientKind};
use nyris_runtime::client::connect;
use sha2::{Digest, Sha256};
use tokio::time::sleep;

/// Le shell d'un terminal voit son identité : `NYRIS_TERMINAL_ID`, un jeton de 128 bits dont l'empreinte
/// est en base, `NYRIS_HOOK` absolu et existant ; pas de `NYRIS_WORKSPACE_ID` hors espace.
#[tokio::test]
async fn terminal_env_has_identity() {
    let home = Home::start(&[]).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn).await;
    let env = home.env_of(&conn, &id).await;
    assert_eq!(env["NYRIS_TERMINAL_ID"], id);
    let token = &env["NYRIS_AGENT_TOKEN"];
    assert_eq!(token.len(), 32, "{token}");
    let hook = Path::new(&env["NYRIS_HOOK"]);
    assert!(
        hook.is_absolute() && hook.is_file(),
        "{hook:?} : nyris absent à côté du démon (cargo build -p nyris-cli)"
    );
    assert!(!env.contains_key("NYRIS_WORKSPACE_ID"));
    let stored = home.token_hash(&id).expect("empreinte en base");
    assert_eq!(stored, Sha256::digest(unhex(token)).to_vec());
}

/// `TerminalRelaunch` : shell neuf, jeton neuf, empreinte neuve.
#[tokio::test]
async fn relaunch_rotates_token() {
    let home = Home::start(&[]).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn).await;
    let before = home.env_of(&conn, &id).await["NYRIS_AGENT_TOKEN"].clone();
    conn.terminal_input(&id, b"exit\n").await.unwrap();
    let deadline = Instant::now() + WAIT;
    while !conn
        .terminal_list()
        .await
        .unwrap()
        .iter()
        .any(|t| t.terminal_id == id && t.exited)
    {
        assert!(Instant::now() < deadline, "shell jamais sorti");
        sleep(Duration::from_millis(50)).await;
    }
    conn.terminal_relaunch(&id).await.unwrap();
    let after = home.env_of(&conn, &id).await["NYRIS_AGENT_TOKEN"].clone();
    assert_ne!(before, after);
    let stored = home.token_hash(&id).unwrap();
    assert_eq!(stored, Sha256::digest(unhex(&after)).to_vec());
}

/// Démon lancé depuis un terminal Nyris (`NYRIS_TERMINAL_ID`, `NYRIS_AGENT_TOKEN` et `NYRIS_WORKSPACE_ID`
/// hérités) : le terminal voit les siens, jamais ceux du démon.
#[tokio::test]
async fn inherited_nyris_vars_replaced() {
    let home = Home::start(&[
        ("NYRIS_TERMINAL_ID", "vieux"),
        ("NYRIS_AGENT_TOKEN", "y"),
        ("NYRIS_WORKSPACE_ID", "ancien"),
        ("NYRIS_HOOK", "/nulle/part"),
    ])
    .await;
    let conn = home.conn().await;
    let id = home.terminal(&conn).await;
    let env = home.env_of(&conn, &id).await;
    assert_eq!(env["NYRIS_TERMINAL_ID"], id);
    assert_ne!(env["NYRIS_AGENT_TOKEN"], "y");
    assert_ne!(env["NYRIS_HOOK"], "/nulle/part");
    assert!(!env.contains_key("NYRIS_WORKSPACE_ID"), "{env:?}");
}

/// Un OSC 133 A forgé pendant qu'un agent du catalogue est au premier plan ne clôt pas son état (spec §5.4 b).
#[tokio::test]
async fn forged_prompt_keeps_agent_state() {
    use v1::{AgentStatus as S, BlockKind as K};
    let home = Home::start(&[]).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn).await;
    let line = fake_agent(
        &home.home,
        "hook SessionStart; hook UserPromptSubmit; gate 1; printf '\\033]133;A\\007'; touch \"$HOME/forged\"; gate 2",
    );
    conn.terminal_input(&id, line.as_bytes()).await.unwrap();
    state_until(&conn, &id, "travaille", is(S::Working, K::None)).await;
    gate(&home.home, 1);
    let deadline = Instant::now() + WAIT;
    while !home.home.join("forged").exists() {
        assert!(Instant::now() < deadline, "repère jamais écrit");
        sleep(Duration::from_millis(30)).await;
    }
    // La sonde du premier plan (tâche à part) a le temps de conclure.
    sleep(Duration::from_secs(1)).await;
    let states = conn.agent_states().await.unwrap();
    let state = states.iter().find(|t| t.terminal_id == id);
    let state = state.and_then(|t| t.state.as_ref());
    assert!(is(S::Working, K::None)(state), "{state:?}");
    gate(&home.home, 2);
}

/// Un faux agent `claude` au premier plan lance ses hooks par la commande figée : états publiés dans
/// l'ordre (`UserPromptSubmit` → travaille, lu aussi par `TerminalList` ; `PermissionRequest` →
/// permission ; `Stop` → fini) ; le jeton d'un autre terminal est refusé.
#[tokio::test]
async fn hook_end_to_end() {
    use v1::{AgentStatus as S, BlockKind as K};
    let home = Home::start(&[]).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn).await;
    let other = home.terminal(&conn).await;
    let other_env = home.env_of(&conn, &other).await;
    let line = fake_agent(
        &home.home,
        "hook SessionStart; hook UserPromptSubmit; gate 1; hook PermissionRequest; gate 2; hook Stop; gate 3",
    );
    conn.terminal_input(&id, line.as_bytes()).await.unwrap();
    let s = state_until(&conn, &id, "travaille", is(S::Working, K::None))
        .await
        .unwrap();
    assert_eq!((s.agent.as_str(), s.session_id.as_str()), ("claude", "s1"));
    assert_eq!(s.source(), v1::StateSource::Hook);
    let listed = conn.terminal_list().await.unwrap();
    let info = listed.iter().find(|t| t.terminal_id == id).unwrap();
    assert_eq!(info.agent.as_ref().unwrap().status(), S::Working);
    gate(&home.home, 1);
    state_until(&conn, &id, "permission", is(S::Blocked, K::Permission)).await;
    gate(&home.home, 2);
    state_until(&conn, &id, "fini", is(S::Done, K::None)).await;
    // Jeton de l'autre terminal : refusé.
    let ev = v1::AgentHookEvent {
        terminal_id: id.clone(),
        token: unhex(&other_env["NYRIS_AGENT_TOKEN"]),
        agent: "claude".into(),
        event: "UserPromptSubmit".into(),
        stamp_ms: 1,
        ..Default::default()
    };
    match conn.agent_hook_event(ev).await {
        Err(nyris_runtime::client::ClientError::Daemon(e)) => assert_eq!(e.code, "bad_agent_token"),
        other => panic!("bad_agent_token attendu : {other:?}"),
    }
    gate(&home.home, 3);
}

/// Démon seul redémarré (pty-host et agent vivants) : un hook du même shell est accepté (empreinte du
/// jeton en base) ; les hooks lancés pendant l'arrêt vont au dossier d'attente, rejoué au démarrage.
#[tokio::test]
async fn token_and_spool_survive_daemon_restart() {
    use v1::{AgentStatus as S, BlockKind as K};
    let mut home = Home::start(&[]).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn).await;
    let line = fake_agent(
        &home.home,
        "hook SessionStart; hook UserPromptSubmit; gate 1; hook PermissionRequest; touch \"$HOME/hooked\"; gate 2; hook Stop; gate 3",
    );
    conn.terminal_input(&id, line.as_bytes()).await.unwrap();
    state_until(&conn, &id, "travaille", is(S::Working, K::None)).await;
    drop(conn);
    // Démon arrêté : le hook suivant va au dossier d'attente.
    let stop = connect(&home.paths, ClientKind::Cli).await.unwrap();
    let _ = stop.shutdown().await;
    if let Some(mut daemon) = home.daemon.take() {
        daemon.exited().await;
    }
    gate(&home.home, 1);
    let spool = home
        .paths
        .data_dir
        .join("agents/spool")
        .join(format!("{id}.jsonl"));
    let deadline = Instant::now() + WAIT;
    while !home.home.join("hooked").exists() {
        assert!(Instant::now() < deadline, "hook jamais lancé");
        sleep(Duration::from_millis(30)).await;
    }
    assert!(spool.exists(), "dossier d'attente vide");
    home.daemon = Some(spawn_daemon(&home.paths, &home.home, &home.extra).await);
    let conn = home.conn().await;
    state_until(
        &conn,
        &id,
        "permission rejouée",
        is(S::Blocked, K::Permission),
    )
    .await;
    assert!(!spool.exists(), "dossier d'attente gardé");
    // Le jeton du shell vivant vaut toujours.
    gate(&home.home, 2);
    state_until(&conn, &id, "fini", is(S::Done, K::None)).await;
    gate(&home.home, 3);
}

/// Ligne déposée à la main au dossier d'attente pendant que le démon tourne : appliquée en moins de 6 s.
#[tokio::test]
async fn spool_drained_while_running() {
    let home = Home::start(&[]).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn).await;
    let env = home.env_of(&conn, &id).await;
    let ev = v1::AgentHookEvent {
        terminal_id: id.clone(),
        token: unhex(&env["NYRIS_AGENT_TOKEN"]),
        agent: "claude".into(),
        event: "Stop".into(),
        session_id: "s".into(),
        stamp_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64,
        ..Default::default()
    };
    let dir = home.paths.data_dir.join("agents/spool");
    std::fs::create_dir_all(&dir).unwrap();
    let line = nyris_runtime::agents::spool_line(&ev) + "\n";
    std::fs::write(dir.join(format!("{id}.jsonl")), line).unwrap();
    let at = Instant::now();
    state_until(&conn, &id, "fini", |s| {
        s.is_some_and(|s| s.status() == v1::AgentStatus::Done)
    })
    .await;
    assert!(at.elapsed() < Duration::from_secs(6), "{:?}", at.elapsed());
}

/// `cat` d'un fichier qui contient la sonde et un rapport 7501 dans un simple shell : aucun octet de
/// réponse dans l'entrée du shell, aucun état.
#[tokio::test]
async fn forged_status_in_shell_ignored() {
    let home = Home::start(&[]).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn).await;
    let forged = home.home.join("forge.txt");
    std::fs::write(
        &forged,
        b"\x1b]7501;?\x1b\\\x1b]7501;state=blocked:kind=permission\x07\x1b]9;faux\x07\x1b[c",
    )
    .unwrap();
    let got = home.home.join("lu.txt");
    let done = home.home.join("fini");
    // Mode brut, 1 s au plus : tout ce que le terminal aurait écrit dans l'entrée du shell est lu.
    let line = format!(
        "stty -icanon -echo min 0 time 10; cat '{}'; head -c 200 > '{}'; stty sane; touch '{}'\n",
        forged.display(),
        got.display(),
        done.display()
    );
    conn.terminal_input(&id, line.as_bytes()).await.unwrap();
    let deadline = Instant::now() + WAIT;
    while !done.exists() {
        assert!(Instant::now() < deadline, "jamais lu");
        sleep(Duration::from_millis(30)).await;
    }
    let read = std::fs::read(&got).unwrap();
    assert!(!read.windows(4).any(|w| w == b"7501"), "{read:?}");
    // La réponse à DA1 arrive, seule : la lecture voyait bien l'entrée.
    assert!(read.starts_with(b"\x1b[?"), "{read:?}");
    let states = conn.agent_states().await.unwrap();
    let state = states.iter().find(|t| t.terminal_id == id);
    // Seule la notification OSC 9 d'un simple shell reste (notice), jamais un état d'agent.
    assert!(
        state.is_none_or(|t| t.state.as_ref().is_some_and(|s| s.agent.is_empty())),
        "{state:?}"
    );
}

/// Un faux agent `claude` envoie la sonde et lit la réponse : exactement celle du protocole.
#[tokio::test]
async fn probe_answered_for_catalog_agent() {
    let home = Home::start(&[]).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn).await;
    let got = home.home.join("reponse.bin");
    let line = fake_agent(
        &home.home,
        &format!(
            "stty -icanon -echo min 0 time 30; printf '\\033]7501;?\\033\\\\'; head -c 80 > '{}'; stty sane",
            got.display()
        ),
    );
    conn.terminal_input(&id, line.as_bytes()).await.unwrap();
    let deadline = Instant::now() + WAIT;
    while std::fs::metadata(&got).map_or(true, |m| m.len() < 80) {
        assert!(Instant::now() < deadline, "réponse jamais lue");
        sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(
        std::fs::read(&got).unwrap(),
        b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\"
    );
}

/// Hook reçu → `AgentChanged` en moins de 150 ms (médiane sur 20, regroupement de 100 ms compris).
#[tokio::test]
async fn event_to_state_budget() {
    let home = Home::start(&[]).await;
    let conn = home.conn().await;
    let id = home.terminal(&conn).await;
    let token = unhex(&home.env_of(&conn, &id).await["NYRIS_AGENT_TOKEN"]);
    let mut events = conn.events();
    let mut took = Vec::new();
    let start = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    for i in 0..20 {
        let ev = v1::AgentHookEvent {
            terminal_id: id.clone(),
            token: token.clone(),
            agent: "claude".into(),
            event: if i % 2 == 0 {
                "UserPromptSubmit"
            } else {
                "Stop"
            }
            .into(),
            session_id: "s".into(),
            stamp_ms: start + i,
            ..Default::default()
        };
        let at = Instant::now();
        conn.agent_hook_event(ev).await.unwrap();
        let changed = tokio::time::timeout(WAIT, async {
            loop {
                if let Ok(v1::Event {
                    kind: Some(v1::event::Kind::AgentChanged(c)),
                }) = events.recv().await
                    && c.terminal_ids.contains(&id)
                {
                    return;
                }
            }
        })
        .await;
        assert!(changed.is_ok(), "AgentChanged jamais reçu");
        took.push(at.elapsed());
    }
    took.sort();
    assert!(took[10] < Duration::from_millis(150), "{took:?}");
}
