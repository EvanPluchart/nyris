//! Connexion multiplexée : requêtes concurrentes, événements et flux sur une
//! même connexion. Les tests de routage parlent à un faux démon scripté (point
//! d'accès publié par `endpoint::publish`), les autres à de vrais démons.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use nyris_daemon::endpoint::{self, Listener, Stream};
use nyris_protocol::v1::{self, Envelope, envelope::Kind, request::Method, response};
use nyris_protocol::{PROTOCOL_VERSION, read_frame, write_frame};
use nyris_runtime::client::{ClientError, ClosedReason, Connection, connect, ensure_daemon_with};
use nyris_runtime::{Paths, token};
use tokio::task::JoinSet;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(10);

fn daemon_bin() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_nyris-daemon"))
}

/// Dossier temporaire d'un vrai démon et de son pty-host, arrêtés à la
/// destruction (voir `client.rs`).
struct Home {
    paths: Paths,
    _host: common::Proc,
    _dir: tempfile::TempDir,
}

impl Home {
    async fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().to_path_buf()).unwrap();
        let host = common::launch_host(&paths).await;
        Home {
            paths,
            _host: host,
            _dir: dir,
        }
    }

    async fn daemon(&self) -> Connection {
        ensure_daemon_with(&self.paths, v1::ClientKind::Cli, daemon_bin())
            .await
            .unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        common::stop_daemons(&self.paths);
    }
}

/// Faux démon : publie le point d'accès et le jeton, puis joue un script.
struct Fake {
    paths: Paths,
    listener: Listener,
    _dir: tempfile::TempDir,
}

impl Fake {
    async fn new() -> Fake {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().to_path_buf()).unwrap();
        let listener = endpoint::publish(&paths.endpoint().unwrap(), &paths.lock_path())
            .await
            .unwrap();
        token::create(&paths.token_path()).unwrap();
        Fake {
            paths,
            listener,
            _dir: dir,
        }
    }

    /// Connexion cliente et côté serveur, poignée de main faite.
    async fn pair(&mut self) -> (Connection, Box<dyn Stream>) {
        self.pair_with(&[]).await
    }

    /// `pair`, le démon annonçant aussi `caps`.
    async fn pair_with(&mut self, caps: &[&str]) -> (Connection, Box<dyn Stream>) {
        let paths = self.paths.clone();
        let client = tokio::spawn(async move { connect(&paths, v1::ClientKind::Cli).await });
        let mut server = self.listener.accept().await.unwrap();
        match recv(&mut server).await {
            Kind::Hello(_) => {}
            other => panic!("Hello attendu : {other:?}"),
        }
        let ack = Kind::HelloAck(v1::HelloAck {
            protocol_version: PROTOCOL_VERSION,
            daemon_version: "faux".into(),
            host_id: "faux".into(),
            capabilities: ["mux.v1"].iter().chain(caps).map(|&c| c.into()).collect(),
        });
        send(&mut server, ack).await;
        (client.await.unwrap().unwrap(), server)
    }
}

async fn send(s: &mut Box<dyn Stream>, kind: Kind) {
    write_frame(s, &Envelope { kind: Some(kind) })
        .await
        .unwrap();
}

async fn recv(s: &mut Box<dyn Stream>) -> Kind {
    timeout(WAIT, read_frame::<_, Envelope>(s))
        .await
        .expect("rien reçu en 10 s")
        .unwrap()
        .and_then(|e| e.kind)
        .expect("trame attendue")
}

/// Requête suivante reçue par le faux démon : son id.
async fn request_id(s: &mut Box<dyn Stream>) -> u64 {
    match recv(s).await {
        Kind::Request(r) => r.id,
        other => panic!("Request attendue : {other:?}"),
    }
}

/// `Status` dont le pid porte `pid`, pour reconnaître la réponse.
fn status_response(id: u64, pid: u32) -> Kind {
    Kind::Response(v1::Response {
        id,
        result: Some(response::Result::Status(v1::Status {
            pid,
            ..Default::default()
        })),
    })
}

fn shutting_down() -> v1::Event {
    v1::Event {
        kind: Some(v1::event::Kind::ShuttingDown(v1::ShuttingDown {})),
    }
}

fn stream_data(stream_id: u64, seq: u64, data: &[u8]) -> v1::StreamData {
    v1::StreamData {
        stream_id,
        seq,
        data: data.to_vec(),
    }
}

/// Dix requêtes en vol ; le faux démon répond dans l'ordre inverse, chacune
/// doit revenir à son appelant.
#[tokio::test]
async fn concurrent_requests_resolve_by_id() {
    let mut fake = Fake::new().await;
    let (conn, mut server) = fake.pair().await;
    let conn = Arc::new(conn);
    let mut calls = JoinSet::new();
    for _ in 0..10 {
        let conn = conn.clone();
        calls.spawn(async move { conn.status().await });
    }
    let mut ids = Vec::new();
    for _ in 0..10 {
        ids.push(request_id(&mut server).await);
    }
    for &id in ids.iter().rev() {
        send(&mut server, status_response(id, id as u32)).await;
    }
    let mut pids = Vec::new();
    while let Some(status) = timeout(WAIT, calls.join_next()).await.unwrap() {
        pids.push(u64::from(status.unwrap().unwrap().pid));
    }
    pids.sort_unstable();
    ids.sort_unstable();
    assert_eq!(pids, ids);
}

/// Le vrai démon sert dix `status()` concurrents sur une seule connexion.
#[tokio::test]
async fn concurrent_status_on_real_daemon() {
    let home = Home::new().await;
    let conn = Arc::new(home.daemon().await);
    let mut calls = JoinSet::new();
    for _ in 0..10 {
        let conn = conn.clone();
        calls.spawn(async move { conn.status().await });
    }
    let mut answered = 0;
    while let Some(status) = timeout(WAIT, calls.join_next()).await.unwrap() {
        assert_ne!(status.unwrap().unwrap().pid, std::process::id());
        answered += 1;
    }
    assert_eq!(answered, 10);
}

#[tokio::test]
async fn event_between_responses_is_not_an_error() {
    let mut fake = Fake::new().await;
    let (conn, mut server) = fake.pair().await;
    let mut events = conn.events();
    let script = async {
        let first = request_id(&mut server).await;
        send(&mut server, Kind::Event(shutting_down())).await;
        send(&mut server, status_response(first, 1)).await;
        let second = request_id(&mut server).await;
        send(&mut server, status_response(second, 2)).await;
    };
    let calls = async {
        let a = conn.request(Method::GetStatus(v1::GetStatus {})).await;
        let b = conn.status().await;
        (a, b)
    };
    let ((), (a, b)) = timeout(WAIT, async { tokio::join!(script, calls) })
        .await
        .unwrap();
    assert!(
        matches!(a, Ok(response::Result::Status(v1::Status { pid: 1, .. }))),
        "{a:?}"
    );
    assert_eq!(b.unwrap().pid, 2);
    let event = timeout(WAIT, events.recv()).await.unwrap().unwrap();
    assert_eq!(event, shutting_down());
}

#[tokio::test]
async fn stream_data_routed_by_stream_id() {
    let mut fake = Fake::new().await;
    let (conn, mut server) = fake.pair().await;
    let mut one = conn.subscribe(1);
    let mut two = conn.subscribe(2);
    let script = async {
        let id = request_id(&mut server).await;
        for data in [
            stream_data(2, 0, b"b"),
            stream_data(1, 0, b"a"),
            // Flux inconnu : ignoré, la connexion continue.
            stream_data(3, 0, b"?"),
            stream_data(1, 1, b"c"),
        ] {
            send(&mut server, Kind::StreamData(data)).await;
        }
        send(&mut server, status_response(id, 7)).await;
    };
    let ((), status) = timeout(WAIT, async { tokio::join!(script, conn.status()) })
        .await
        .unwrap();
    assert_eq!(status.unwrap().pid, 7);
    assert_eq!(one.recv().await, Some(stream_data(1, 0, b"a")));
    assert_eq!(one.recv().await, Some(stream_data(1, 1, b"c")));
    assert_eq!(two.recv().await, Some(stream_data(2, 0, b"b")));
    assert!(one.try_recv().is_err() && two.try_recv().is_err());
}

/// Un abonné qui ne lit pas ne retient ni les réponses ni les autres flux :
/// son flux est fermé une fois sa file pleine.
#[tokio::test]
async fn full_subscriber_does_not_block_responses() {
    let mut fake = Fake::new().await;
    let (conn, mut server) = fake.pair().await;
    let mut stalled = conn.subscribe(1);
    let mut live = conn.subscribe(2);
    let script = async {
        let id = request_id(&mut server).await;
        for seq in 0..100 {
            send(&mut server, Kind::StreamData(stream_data(1, seq, b"x"))).await;
        }
        send(&mut server, Kind::StreamData(stream_data(2, 0, b"y"))).await;
        send(&mut server, status_response(id, 9)).await;
    };
    let ((), status) = timeout(WAIT, async { tokio::join!(script, conn.status()) })
        .await
        .unwrap();
    assert_eq!(status.unwrap().pid, 9);
    assert_eq!(live.recv().await, Some(stream_data(2, 0, b"y")));
    let mut drained = 0;
    while let Some(data) = timeout(WAIT, stalled.recv()).await.unwrap() {
        assert_eq!(data.seq, drained);
        drained += 1;
    }
    assert!(
        (1..100).contains(&drained),
        "{drained} trames avant la fermeture"
    );
}

/// Répond à la prochaine `TerminalAttach` ; rend son `stream_id`.
async fn answer_attach(server: &mut Box<dyn Stream>) -> u64 {
    let Kind::Request(request) = recv(server).await else {
        panic!("Request attendue");
    };
    let Some(Method::TerminalAttach(attach)) = request.method else {
        panic!("TerminalAttach attendue : {request:?}");
    };
    let attached = v1::TerminalAttached {
        stream_id: attach.stream_id,
    };
    let response = v1::Response {
        id: request.id,
        result: Some(response::Result::TerminalAttached(attached)),
    };
    send(server, Kind::Response(response)).await;
    attach.stream_id
}

async fn expect_detach(server: &mut Box<dyn Stream>, stream_id: u64) {
    match recv(server).await {
        Kind::Request(r) => assert_eq!(
            r.method,
            Some(Method::TerminalDetach(v1::TerminalDetach { stream_id }))
        ),
        other => panic!("TerminalDetach attendue : {other:?}"),
    }
}

/// Un flux de terminal lâché, ou fermé faute d'être lu, est arrêté côté démon (`TerminalDetach`).
#[tokio::test]
async fn dropped_or_stalled_terminal_stream_detaches() {
    let mut fake = Fake::new().await;
    let (conn, mut server) = fake.pair().await;
    let (dropped, stream) = tokio::join!(
        answer_attach(&mut server),
        conn.terminal_attach("t", 80, 24)
    );
    drop(stream.unwrap());
    expect_detach(&mut server, dropped).await;

    let (stalled, _stream) = tokio::join!(
        answer_attach(&mut server),
        conn.terminal_attach("t", 80, 24)
    );
    for seq in 0..100 {
        send(
            &mut server,
            Kind::StreamData(stream_data(stalled, seq, b"x")),
        )
        .await;
    }
    expect_detach(&mut server, stalled).await;
}

/// Test J0 conservé, sur une connexion qui sert des requêtes pendant que
/// `closed()` attend.
#[tokio::test]
async fn closed_reports_shutting_down() {
    let home = Home::new().await;
    let a = Arc::new(home.daemon().await);
    let watcher = {
        let a = a.clone();
        tokio::spawn(async move { a.closed().await })
    };
    a.status().await.unwrap();
    let b = connect(&home.paths, v1::ClientKind::Cli).await.unwrap();
    b.shutdown().await.unwrap();

    let reason = timeout(Duration::from_secs(5), watcher)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(reason, ClosedReason::ShuttingDown);
}

#[tokio::test]
async fn hello_ack_announces_mux_v1() {
    let home = Home::new().await;
    let conn = home.daemon().await;
    assert!(
        conn.hello_ack().capabilities.iter().any(|c| c == "mux.v1"),
        "{:?}",
        conn.hello_ack().capabilities
    );
    assert!(conn.supports(nyris_protocol::CAP_TERMINAL_SEARCH));
    assert!(conn.supports(nyris_protocol::CAP_TERMINAL_PROBE));
    conn.shutdown().await.unwrap();
}

/// Démon sans `terminal.probe.v1` (plus ancien) : la sonde échoue aussitôt, sans rien envoyer (l'app
/// demande alors confirmation).
#[tokio::test]
async fn probe_without_capability_fails_unsent() {
    let mut fake = Fake::new().await;
    let (conn, _server) = fake.pair().await;
    assert!(!conn.supports(nyris_protocol::CAP_TERMINAL_PROBE));
    match timeout(WAIT, conn.terminal_probe("t")).await.unwrap() {
        Err(ClientError::Daemon(e)) => assert_eq!(e.code, "unknown_method"),
        other => panic!("unknown_method attendu : {other:?}"),
    }
}

/// Démon sans `terminal.search.v1` (plus ancien) : la recherche échoue aussitôt, rien n'est envoyé.
#[tokio::test]
async fn search_without_capability_fails_unsent() {
    let mut fake = Fake::new().await;
    let (conn, mut server) = fake.pair().await;
    assert!(!conn.supports(nyris_protocol::CAP_TERMINAL_SEARCH));
    let got = timeout(WAIT, conn.terminal_search("t", "x", false, false))
        .await
        .unwrap();
    match got {
        Err(ClientError::Daemon(e)) => assert_eq!(e.code, "unknown_method"),
        other => panic!("unknown_method attendu : {other:?}"),
    }
    // Première requête reçue par le faux démon : le `GetStatus` qui suit.
    let conn = Arc::new(conn);
    let status = tokio::spawn({
        let conn = conn.clone();
        async move { conn.status().await }
    });
    let id = match recv(&mut server).await {
        Kind::Request(v1::Request {
            id,
            method: Some(Method::GetStatus(_)),
        }) => id,
        other => panic!("GetStatus attendu : {other:?}"),
    };
    send(&mut server, status_response(id, 1)).await;
    assert_eq!(status.await.unwrap().unwrap().pid, 1);
}

/// Démon sans `layout.named.v1` (plus ancien) : il ignorerait le nom et écrirait la principale. Lecture
/// et écriture d'une autre disposition échouent aussitôt, rien n'est envoyé ; la principale passe.
#[tokio::test]
async fn named_layout_without_capability_fails_unsent() {
    let mut fake = Fake::new().await;
    let (conn, mut server) = fake.pair().await;
    assert!(!conn.supports(nyris_protocol::CAP_LAYOUT_NAMED));
    let set = timeout(WAIT, conn.layout_set_in("floating", "f", Some(3)))
        .await
        .unwrap();
    let get = timeout(WAIT, conn.layout_get_in("floating")).await.unwrap();
    for code in [set.map(drop), get.map(drop)].map(|r| match r {
        Err(ClientError::Daemon(e)) => e.code,
        other => panic!("unknown_method attendu : {other:?}"),
    }) {
        assert_eq!(code, "unknown_method");
    }
    // Première requête reçue par le faux démon : l'écriture de la principale qui suit.
    let conn = Arc::new(conn);
    let main = tokio::spawn({
        let conn = conn.clone();
        async move { conn.layout_set_in("main", "m", Some(3)).await }
    });
    let id = match recv(&mut server).await {
        Kind::Request(v1::Request {
            id,
            method: Some(Method::LayoutSet(set)),
        }) if set.tree_json == "m" => id,
        other => panic!("LayoutSet de la principale attendu : {other:?}"),
    };
    let layout = v1::Layout {
        version: 4,
        ..Default::default()
    };
    let reply = Kind::Response(v1::Response {
        id,
        result: Some(response::Result::Layout(layout)),
    });
    send(&mut server, reply).await;
    assert_eq!(main.await.unwrap().unwrap(), 4);
}

/// Démon sans `layout.workspace.v1` (J2) : il refuserait le nom ou, plus ancien, écrirait la principale.
/// `ws:*` et `ui.sidebar` échouent aussitôt, rien n'est envoyé ; `floating` passe.
#[tokio::test]
async fn workspace_layout_without_capability_fails_unsent() {
    let mut fake = Fake::new().await;
    let (conn, mut server) = fake.pair_with(&[nyris_protocol::CAP_LAYOUT_NAMED]).await;
    assert!(!conn.supports(nyris_protocol::CAP_LAYOUT_WORKSPACE));
    let set = timeout(WAIT, conn.layout_set_in("ws:x", "w", None))
        .await
        .unwrap();
    let get = timeout(WAIT, conn.layout_get_in("ui.sidebar"))
        .await
        .unwrap();
    for code in [set.map(drop), get.map(drop)].map(|r| match r {
        Err(ClientError::Daemon(e)) => e.code,
        other => panic!("unknown_method attendu : {other:?}"),
    }) {
        assert_eq!(code, "unknown_method");
    }
    // Première requête reçue par le faux démon : la lecture du flottant qui suit.
    let conn = Arc::new(conn);
    let floating = tokio::spawn({
        let conn = conn.clone();
        async move { conn.layout_get_in("floating").await }
    });
    let id = match recv(&mut server).await {
        Kind::Request(v1::Request {
            id,
            method: Some(Method::LayoutGet(get)),
        }) if get.name == "floating" => id,
        other => panic!("LayoutGet du flottant attendu : {other:?}"),
    };
    let layout = v1::Layout {
        version: 2,
        ..Default::default()
    };
    let reply = Kind::Response(v1::Response {
        id,
        result: Some(response::Result::Layout(layout)),
    });
    send(&mut server, reply).await;
    assert_eq!(floating.await.unwrap().unwrap().version, 2);
}

/// Démon sans `project.v1` ni `layout.workspace.v1` (J2) : les méthodes de projets échouent aussitôt,
/// rien n'est envoyé ; un terminal d'espace aussi (J2 ignorerait `workspace_id` et le mettrait dans
/// `main`).
#[tokio::test]
async fn project_methods_without_capability_fail_unsent() {
    let mut fake = Fake::new().await;
    let (conn, mut server) = fake.pair_with(&[nyris_protocol::CAP_LAYOUT_NAMED]).await;
    assert!(!conn.supports(nyris_protocol::CAP_PROJECT));
    let create = v1::TerminalCreate {
        workspace_id: "w".into(),
        ..Default::default()
    };
    let codes = [
        timeout(WAIT, conn.project_list()).await.unwrap().map(drop),
        timeout(WAIT, conn.project_add("/x", false))
            .await
            .unwrap()
            .map(drop),
        timeout(WAIT, conn.import_orca(v1::ImportOrca::default()))
            .await
            .unwrap()
            .map(drop),
        timeout(WAIT, conn.terminal_create(create))
            .await
            .unwrap()
            .map(drop),
    ]
    .map(|r| match r {
        Err(ClientError::Daemon(e)) => e.code,
        other => panic!("unknown_method attendu : {other:?}"),
    });
    assert_eq!(codes, ["unknown_method"; 4]);
    // Première requête reçue par le faux démon : le `GetStatus` qui suit.
    let conn = Arc::new(conn);
    let status = tokio::spawn({
        let conn = conn.clone();
        async move { conn.status().await }
    });
    let id = match recv(&mut server).await {
        Kind::Request(v1::Request {
            id,
            method: Some(Method::GetStatus(_)),
        }) => id,
        other => panic!("GetStatus attendu : {other:?}"),
    };
    send(&mut server, status_response(id, 1)).await;
    assert_eq!(status.await.unwrap().unwrap().pid, 1);
}
