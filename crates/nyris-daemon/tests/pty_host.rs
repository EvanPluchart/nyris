//! Démon ↔ pty-host détaché : le démon se connecte au socket du pty-host, et
//! un démon relancé (arrêt propre ou `kill -9`) retrouve les mêmes PTY.
//!
//! Les pty-host réels sont lancés par le test avec un délai de retrait court
//! et tués par leur PID ; les démons aussi. Les faux pty-host publient sur le
//! point d'accès du pty-host avec `endpoint::publish`.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nyris_daemon::endpoint::{self, Listener, Stream};
use nyris_daemon::pty_host::PtyHostClient;
use nyris_daemon::{DaemonError, run};
use nyris_protocol::v1::{
    self, ClientKind, HostHello, HostRequest, HostResponse, PtyHostFrame, host_request::Method,
    host_response, pty_host_frame::Kind,
};
use nyris_protocol::{PTY_HOST_MAJOR, read_frame, write_frame};
use nyris_runtime::client::{Connection, connect};
use nyris_runtime::{Paths, token};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::task::JoinHandle;
use tokio::time::timeout;

fn home() -> (tempfile::TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::from_home(dir.path().to_path_buf()).unwrap();
    (dir, paths)
}

fn frame(kind: Kind) -> PtyHostFrame {
    PtyHostFrame { kind: Some(kind) }
}

async fn send<S: AsyncWrite + Unpin>(s: &mut S, kind: Kind) {
    write_frame(s, &frame(kind)).await.unwrap();
}

/// Trame suivante dans `within` ; `None` si rien n'arrive.
async fn next<S: AsyncRead + Unpin>(s: &mut S, within: Duration) -> Option<Kind> {
    match timeout(within, read_frame::<_, PtyHostFrame>(s)).await {
        Ok(got) => Some(
            got.unwrap()
                .expect("EOF inattendu")
                .kind
                .expect("trame vide"),
        ),
        Err(_) => None,
    }
}

/// Connexion de status au démon, une fois qu'il écoute.
async fn daemon_conn(paths: &Paths) -> Connection {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match connect(paths, ClientKind::Cli).await {
            Ok(conn) => return conn,
            Err(e) => assert!(Instant::now() < deadline, "démon injoignable : {e}"),
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Attend que `GetStatus` rapporte `pty_host_alive == want`.
async fn wait_alive(conn: &Connection, want: bool) {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let status = timeout(Duration::from_secs(1), conn.status())
            .await
            .expect("GetStatus doit répondre sans attendre le pty-host")
            .unwrap();
        if status.pty_host_alive == want {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "pty_host_alive != {want} après 8 s"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

// ---------------------------------------------------------------------------
// Vrai pty-host, vrais démons (Unix : PTY `sh`).

#[cfg(unix)]
mod real {
    use super::*;
    use common::Proc;
    use nyris_runtime::Endpoint;
    use tokio::net::UnixStream;

    /// Démon lancé par le test, qui vise le pty-host de `paths`.
    fn start_daemon(paths: &Paths) -> Proc {
        let child = std::process::Command::new(common::daemon_bin())
            .env("NYRIS_HOME", &paths.data_dir)
            .env("NYRIS_PTY_HOST_BIN", common::host_bin())
            .env("NYRIS_PTY_HOST_IDLE_MS", common::HOST_IDLE_MS)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        Proc(child)
    }

    async fn host_stream(paths: &Paths) -> UnixStream {
        let Endpoint::UnixSocket { dir, name } = paths.pty_host_endpoint().unwrap() else {
            unreachable!()
        };
        UnixStream::connect(dir.join(name)).await.unwrap()
    }

    fn hello(token: &[u8; 32]) -> Kind {
        Kind::Hello(HostHello {
            major: PTY_HOST_MAJOR,
            minor: 0,
            capabilities: vec![],
            token: token.to_vec(),
        })
    }

    /// Client direct du pty-host, place unique obtenue.
    async fn authed(paths: &Paths, token: &[u8; 32]) -> UnixStream {
        let mut s = host_stream(paths).await;
        send(&mut s, hello(token)).await;
        match next(&mut s, Duration::from_secs(5)).await {
            Some(Kind::Hello(_)) => s,
            other => panic!("HostHello attendu : {other:?}"),
        }
    }

    /// Réponse à la requête `id`, en sautant les `Data` et `Exit`.
    async fn response(s: &mut UnixStream, id: u64) -> host_response::Result {
        loop {
            match next(s, Duration::from_secs(5)).await {
                Some(Kind::Response(HostResponse {
                    id: got,
                    result: Some(result),
                })) if got == id => return result,
                Some(Kind::Data(_) | Kind::Exit(_)) => {}
                other => panic!("réponse {id} attendue : {other:?}"),
            }
        }
    }

    async fn request(s: &mut UnixStream, id: u64, method: Method) -> host_response::Result {
        let request = HostRequest {
            id,
            method: Some(method),
        };
        send(s, Kind::Request(request)).await;
        response(s, id).await
    }

    /// Un démon tient la place unique : un autre client authentifié attend.
    async fn assert_daemon_attached(paths: &Paths, token: &[u8; 32]) {
        let mut s = host_stream(paths).await;
        send(&mut s, hello(token)).await;
        assert_eq!(
            next(&mut s, Duration::from_millis(300)).await,
            None,
            "le démon doit être attaché au socket du pty-host"
        );
    }

    async fn stop_daemon(paths: &Paths, daemon: &mut Proc) {
        daemon_conn(paths).await.shutdown().await.unwrap();
        daemon.exited().await;
    }

    async fn keeps_pty_across_daemon_restart(brutal: bool) {
        let (_dir, paths) = home();
        let mut host = common::launch_host(&paths).await;
        let token = token::read(&paths.pty_host_token_path()).unwrap();

        // PTY créé pendant qu'aucun démon n'est attaché.
        let mut s = authed(&paths, &token).await;
        let spawn = v1::Spawn {
            pty_id: "pty-1".into(),
            argv: vec!["sh".into()],
            cols: 80,
            rows: 24,
            ..Default::default()
        };
        let host_response::Result::Spawned(v1::SpawnOk { pid }) =
            request(&mut s, 1, Method::Spawn(spawn)).await
        else {
            panic!("SpawnOk attendu");
        };
        drop(s);

        for round in 0..2 {
            let mut daemon = start_daemon(&paths);
            wait_alive(&daemon_conn(&paths).await, true).await;
            assert_daemon_attached(&paths, &token).await;
            if brutal && round == 0 {
                // Par le PID du démon que ce test a lancé.
                daemon.0.kill().unwrap();
                daemon.exited().await;
            } else {
                stop_daemon(&paths, &mut daemon).await;
            }
            assert!(
                host.0.try_wait().unwrap().is_none(),
                "le démon ne doit jamais arrêter le pty-host"
            );
        }

        // Même pty-host (même jeton), même PTY, vivant.
        assert_eq!(token::read(&paths.pty_host_token_path()).unwrap(), token);
        let mut s = authed(&paths, &token).await;
        let host_response::Result::Listed(listed) =
            request(&mut s, 2, Method::List(v1::List {})).await
        else {
            panic!("ListOk attendu");
        };
        let pty = listed
            .ptys
            .iter()
            .find(|p| p.pty_id == "pty-1")
            .unwrap_or_else(|| panic!("pty-1 absent : {listed:?}"));
        assert!(!pty.exited, "{pty:?}");
        assert_eq!(pty.pid, pid);
        // SAFETY: `pid` est celui du `sh` que ce test a créé.
        assert_eq!(unsafe { libc::kill(pid as libc::pid_t, 0) }, 0);
    }

    #[tokio::test]
    async fn daemon_restart_keeps_pty() {
        keeps_pty_across_daemon_restart(false).await;
    }

    #[tokio::test]
    async fn daemon_kill9_keeps_pty() {
        keeps_pty_across_daemon_restart(true).await;
    }

    /// Un client qui ne lit plus sa connexion n'arrête jamais la lecture des PTY (M9) : boîte d'envoi
    /// sans borne, payload borné par les octets non accusés (`CAP` par PTY). Deux PTY écrivent chacun
    /// 1 Mio (bien plus que les tampons du socket et du PTY) puis posent leur témoin ; le client
    /// suivant relit tout depuis l'offset 0, sans trou, jusqu'à `Exit`.
    #[tokio::test]
    async fn non_reading_client_never_stalls_pty_reads() {
        let (dir, paths) = home();
        let _host = common::launch_host(&paths).await;
        let token = token::read(&paths.pty_host_token_path()).unwrap();
        let ids = ["pty-a", "pty-b"];
        let mut stalled = authed(&paths, &token).await;
        for (n, id) in ids.iter().enumerate() {
            let marker = dir.path().join(id);
            let script = format!(
                "head -c 1048576 /dev/zero; echo FIN-{id}; touch '{}'",
                marker.display()
            );
            let spawn = v1::Spawn {
                pty_id: (*id).into(),
                argv: vec!["sh".into(), "-c".into(), script],
                cols: 80,
                rows: 24,
                ..Default::default()
            };
            let result = request(&mut stalled, n as u64 + 1, Method::Spawn(spawn)).await;
            assert!(
                matches!(result, host_response::Result::Spawned(_)),
                "{result:?}"
            );
        }
        // `stalled` ne lit plus rien : les PTY doivent quand même aller au bout.
        let deadline = Instant::now() + common::GUARD;
        while !ids.iter().all(|id| dir.path().join(id).exists()) {
            assert!(Instant::now() < deadline, "lecture des PTY arrêtée");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        drop(stalled);

        // Client suivant : tout est rejoué depuis l'offset 0, contigu, jusqu'à `Exit`.
        let mut s = authed(&paths, &token).await;
        let mut streams: std::collections::HashMap<String, Vec<u8>> = Default::default();
        let mut exited = 0;
        while exited < ids.len() {
            match next(&mut s, Duration::from_secs(5)).await {
                Some(Kind::Data(d)) => {
                    let stream = streams.entry(d.pty_id).or_default();
                    assert_eq!(d.offset, stream.len() as u64, "trou dans le flux");
                    stream.extend_from_slice(&d.data);
                }
                Some(Kind::Exit(_)) => exited += 1,
                other => panic!("Data ou Exit attendu : {other:?}"),
            }
        }
        for id in ids {
            let stream = &streams[id];
            assert!(stream.len() > 1_048_576, "{id} : {} octets", stream.len());
            let tail = String::from_utf8_lossy(&stream[stream.len() - 64..]);
            assert!(tail.contains(&format!("FIN-{id}")), "{tail:?}");
        }
    }

    /// Un PTY qui inonde ne retient pas l'écho d'un autre (écrivain équitable) : `pty-a` a 4 Mio en
    /// file chez l'hôte quand `pty-b` répond ; la réponse de `pty-b` passe avant ce stock, derrière
    /// au plus le tampon du socket et une trame de 64 Kio par PTY actif. Compté en octets, sans délai.
    #[tokio::test]
    async fn flooding_pty_never_holds_back_another_ptys_output() {
        let (dir, paths) = home();
        let _host = common::launch_host(&paths).await;
        let token = token::read(&paths.pty_host_token_path()).unwrap();
        let mut s = authed(&paths, &token).await;
        let [b_ready, a_full, b_said] = ["b-ready", "a-full", "b-said"].map(|f| dir.path().join(f));
        let scripts = [
            (
                "pty-b",
                // Sans écho du `\n` envoyé : ses seuls octets sont `MARK-B`.
                format!(
                    "stty -echo; touch '{}'; read x; echo MARK-B; touch '{}'",
                    b_ready.display(),
                    b_said.display()
                ),
            ),
            (
                "pty-a",
                format!(
                    "head -c 4194304 /dev/zero; touch '{}'; cat",
                    a_full.display()
                ),
            ),
        ];
        for (n, (id, script)) in scripts.into_iter().enumerate() {
            let spawn = v1::Spawn {
                pty_id: id.into(),
                argv: vec!["sh".into(), "-c".into(), script],
                cols: 80,
                rows: 24,
                ..Default::default()
            };
            let result = request(&mut s, n as u64 + 1, Method::Spawn(spawn)).await;
            assert!(
                matches!(result, host_response::Result::Spawned(_)),
                "{result:?}"
            );
        }
        // Plus rien n'est lu : le stock de `pty-a` s'accumule chez l'hôte, puis `pty-b` répond.
        let until = |path: PathBuf, what: &'static str| async move {
            let deadline = Instant::now() + common::GUARD;
            while !path.exists() {
                assert!(Instant::now() < deadline, "{what}");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        until(b_ready, "pty-b pas prêt").await;
        until(a_full, "pty-a n'a pas fini d'écrire").await;
        let write = v1::Write {
            pty_id: "pty-b".into(),
            data: b"\n".to_vec(),
        };
        let request = HostRequest {
            id: 3,
            method: Some(Method::Write(write)),
        };
        send(&mut s, Kind::Request(request)).await;
        until(b_said, "pty-b n'a pas répondu").await;

        // `MARK-B` en file chez l'hôte dès que `List` montre un offset non nul pour `pty-b` : `push`
        // avance l'offset et met la trame en file sous le même verrou. Tout octet de `pty-a` reçu
        // d'ici `MARK-B` compte, attente des réponses comprise.
        let (mut before, mut b) = (0usize, Vec::new());
        let count = |kind: Option<Kind>, before: &mut usize, b: &mut Vec<u8>| match kind {
            Some(Kind::Data(d)) if d.pty_id == "pty-a" => {
                *before += d.data.len();
                None
            }
            Some(Kind::Data(d)) => {
                b.extend_from_slice(&d.data);
                None
            }
            Some(Kind::Response(r)) => Some(r),
            Some(Kind::Exit(_)) => None,
            other => panic!("Data, Exit ou réponse attendue : {other:?}"),
        };
        let deadline = Instant::now() + common::GUARD;
        for id in 4.. {
            let list = HostRequest {
                id,
                method: Some(Method::List(v1::List {})),
            };
            send(&mut s, Kind::Request(list)).await;
            let pushed = loop {
                if let Some(HostResponse {
                    id: got,
                    result: Some(host_response::Result::Listed(l)),
                }) = count(
                    next(&mut s, Duration::from_secs(5)).await,
                    &mut before,
                    &mut b,
                ) && got == id
                {
                    break l
                        .ptys
                        .iter()
                        .any(|p| p.pty_id == "pty-b" && p.next_offset > 0);
                }
            };
            if pushed {
                break;
            }
            assert!(Instant::now() < deadline, "MARK-B jamais en file");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        while !String::from_utf8_lossy(&b).contains("MARK-B") {
            count(
                next(&mut s, Duration::from_secs(5)).await,
                &mut before,
                &mut b,
            );
        }
        assert!(
            before < 1024 * 1024,
            "{before} octets de pty-a avant la réponse de pty-b"
        );
    }
}

// ---------------------------------------------------------------------------
// Faux pty-host, démon dans le processus du test (toutes plateformes).

/// Démon lancé dans ce processus avec un binaire de pty-host absent : il ne
/// peut parler qu'au faux pty-host déjà publié.
struct Daemon(JoinHandle<Result<(), DaemonError>>);

impl Drop for Daemon {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn start_in_process(paths: &Paths) -> Daemon {
    let missing = PathBuf::from("/nonexistent/nyris-pty-host");
    Daemon(tokio::spawn(run(paths.clone(), missing)))
}

/// Publie un faux pty-host sur le point d'accès de `paths`, jeton d'abord.
async fn fake_host(paths: &Paths) -> (Listener, [u8; 32]) {
    let token = token::create(&paths.pty_host_token_path()).unwrap();
    let endpoint = paths.pty_host_endpoint().unwrap();
    let listener = endpoint::publish(&endpoint, &paths.pty_host_lock_path())
        .await
        .unwrap();
    (listener, token)
}

/// Accepte le démon (ou un `PtyHostClient`) et lit son `HostHello` (bon
/// jeton, bonne version).
async fn accept_daemon(listener: &mut Listener, token: &[u8; 32]) -> Box<dyn Stream> {
    let mut s = timeout(Duration::from_secs(8), listener.accept())
        .await
        .expect("le démon ne se connecte pas au pty-host")
        .unwrap();
    match next(&mut s, Duration::from_secs(5)).await {
        Some(Kind::Hello(hello)) => {
            assert_eq!(hello.major, PTY_HOST_MAJOR);
            assert_eq!(hello.token, token.to_vec());
        }
        other => panic!("HostHello attendu : {other:?}"),
    }
    s
}

fn base_hello() -> Kind {
    Kind::Hello(HostHello {
        major: PTY_HOST_MAJOR,
        minor: 0,
        capabilities: vec!["pty.base.v1".into()],
        token: vec![],
    })
}

fn listed(id: u64, ptys: Vec<v1::PtyInfo>) -> Kind {
    Kind::Response(HostResponse {
        id,
        result: Some(host_response::Result::Listed(v1::ListOk { ptys })),
    })
}

#[tokio::test]
async fn status_reports_pty_host_alive() {
    let (_dir, paths) = home();
    let (mut listener, token) = fake_host(&paths).await;
    let _daemon = start_in_process(&paths);
    let conn = daemon_conn(&paths).await;

    // Le pty-host fait attendre le démon (place unique prise) : le démon sert
    // quand même, et rapporte un pty-host indisponible.
    let stalled = accept_daemon(&mut listener, &token).await;
    wait_alive(&conn, false).await;

    // Le démon abandonne l'attente et réessaie en arrière-plan.
    let mut s = accept_daemon(&mut listener, &token).await;
    drop(stalled);
    send(&mut s, base_hello()).await;
    let serve = tokio::spawn(async move {
        while let Ok(Some(PtyHostFrame { kind })) = read_frame(&mut s).await {
            if let Some(Kind::Request(HostRequest {
                id,
                method: Some(Method::List(_)),
            })) = kind
            {
                send(&mut s, listed(id, vec![])).await;
            }
        }
    });
    wait_alive(&conn, true).await;

    // Connexion perdue : plus vivant.
    serve.abort();
    let _ = serve.await;
    wait_alive(&conn, false).await;
}

/// Un client connecté avant que le démon ne s'attache au pty-host apprend
/// l'attachement par un événement, sans relire `Status`.
#[tokio::test]
async fn client_connected_before_attach_gets_pty_host_state() {
    let (_dir, paths) = home();
    let (mut listener, token) = fake_host(&paths).await;
    let _daemon = start_in_process(&paths);
    let conn = daemon_conn(&paths).await;
    let mut events = conn.events();
    assert!(!conn.status().await.unwrap().pty_host_alive);

    let mut s = accept_daemon(&mut listener, &token).await;
    send(&mut s, base_hello()).await;
    let _serve = tokio::spawn(async move {
        while let Ok(Some(PtyHostFrame { kind })) = read_frame(&mut s).await {
            if let Some(Kind::Request(HostRequest {
                id,
                method: Some(Method::List(_)),
            })) = kind
            {
                send(&mut s, listed(id, vec![])).await;
            }
        }
    });
    let attached = v1::event::Kind::PtyHostState(v1::PtyHostState { alive: true });
    timeout(Duration::from_secs(5), async {
        while events.recv().await.unwrap().kind.as_ref() != Some(&attached) {}
    })
    .await
    .expect("PtyHostState { alive: true } attendu");
}

#[tokio::test]
async fn daemon_uses_only_announced_capabilities() {
    let (_dir, paths) = home();
    let (mut listener, token) = fake_host(&paths).await;
    let _daemon = start_in_process(&paths);
    let _conn = daemon_conn(&paths).await;

    let mut s = accept_daemon(&mut listener, &token).await;
    send(&mut s, base_hello()).await;
    // Rejeu : octets d'un PTY vivant, `Exit` d'un PTY que le démon ne connaît pas.
    send(
        &mut s,
        Kind::Data(v1::Data {
            pty_id: "vivant".into(),
            offset: 0,
            data: b"abc".to_vec(),
        }),
    )
    .await;
    send(
        &mut s,
        Kind::Exit(v1::Exit {
            pty_id: "parti".into(),
            code: 3,
            signal: 0,
        }),
    )
    .await;

    let ptys = vec![
        v1::PtyInfo {
            pty_id: "vivant".into(),
            pid: 10,
            cols: 80,
            rows: 24,
            acked_offset: 0,
            next_offset: 3,
            exited: false,
            exit_code: 0,
        },
        v1::PtyInfo {
            pty_id: "parti".into(),
            pid: 11,
            cols: 80,
            rows: 24,
            acked_offset: 7,
            next_offset: 7,
            exited: true,
            exit_code: 3,
        },
    ];
    let want = [
        v1::Ack {
            pty_id: "vivant".into(),
            offset: 3,
            exit_seen: false,
        },
        v1::Ack {
            pty_id: "parti".into(),
            offset: 7,
            exit_seen: true,
        },
    ];
    let mut acks = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !want.iter().all(|w| acks.contains(w)) {
        let left = deadline.saturating_duration_since(Instant::now());
        match next(&mut s, left).await {
            Some(Kind::Request(HostRequest { id, method })) => match method {
                Some(Method::List(_)) => send(&mut s, listed(id, ptys.clone())).await,
                Some(Method::Spawn(_) | Method::Write(_) | Method::Resize(_) | Method::Kill(_)) => {
                    panic!("requête inattendue sans terminal : {method:?}")
                }
                // `pty.inspect.v1` non annoncée par cet hôte : jamais demandée.
                Some(Method::Inspect(_)) | None => {
                    panic!("requête hors de pty.base.v1 : {method:?}")
                }
            },
            Some(Kind::Ack(ack)) => acks.push(ack),
            Some(other) => panic!("trame hors de pty.base.v1 : {other:?}"),
            None => panic!("accusés attendus {want:?}, reçus {acks:?}"),
        }
    }
}

/// Juste après un lancement : jeton de l'hôte précédent (`bad_token`), puis
/// hôte retiré avant de répondre (EOF) ; la même tentative de connexion
/// réessaie et aboutit.
#[tokio::test]
async fn connect_retries_after_bad_token_and_early_eof() {
    let (_dir, paths) = home();
    let (mut listener, token) = fake_host(&paths).await;
    let script = tokio::spawn(async move {
        let mut s = accept_daemon(&mut listener, &token).await;
        let refused = v1::Err {
            code: "bad_token".into(),
            message: String::new(),
        };
        let refused = HostResponse {
            id: 0,
            result: Some(host_response::Result::Err(refused)),
        };
        send(&mut s, Kind::Response(refused)).await;
        drop(s);
        drop(accept_daemon(&mut listener, &token).await);
        let mut s = accept_daemon(&mut listener, &token).await;
        send(&mut s, base_hello()).await;
        s
    });
    let missing = Path::new("/nonexistent/nyris-pty-host");
    let client = PtyHostClient::connect_or_launch(&paths, missing)
        .await
        .unwrap();
    assert_eq!(client.capabilities(), ["pty.base.v1"]);
    let _held = script.await.unwrap();
}

/// Ordre de `Exit` et de la réponse à `List` après une reconnexion.
#[derive(Clone, Copy, Debug)]
enum Replay {
    /// `Exit(X, 3)` juste avant la réponse, qui omet X : en file quand elle arrive.
    ExitThenListWithoutX,
    /// `Exit(X, 3)` juste avant la réponse, qui montre X sorti avec 3.
    ExitThenListExited,
    /// Réponse qui montre X vivant, puis `Exit(X, 3)`.
    ListAliveThenExit,
    /// Réponse qui montre X sorti avec 3, puis `Exit(X, 3)` : l'ordre courant, l'hôte écrit ses
    /// réponses avant le rejeu.
    ListExitedThenExit,
}

/// Le démon crée X par le faux pty-host, qui coupe puis rejoue sa sortie autour de la réponse à
/// `List` : un seul `TerminalExited { X, 3 }`, jamais de code inconnu par-dessus.
async fn exit_code_survives_reconnect(replay: Replay) {
    let (_dir, paths) = home();
    let (mut listener, token) = fake_host(&paths).await;
    let _daemon = start_in_process(&paths);
    let conn = daemon_conn(&paths).await;
    let mut events = conn.events();

    // Première connexion : `List` vide, puis la création de X.
    let mut s = accept_daemon(&mut listener, &token).await;
    send(&mut s, base_hello()).await;
    let host = tokio::spawn(async move {
        let mut pty_id = None;
        while pty_id.is_none() {
            match next(&mut s, Duration::from_secs(10)).await {
                Some(Kind::Request(HostRequest { id, method })) => match method {
                    Some(Method::List(_)) => send(&mut s, listed(id, vec![])).await,
                    Some(Method::Spawn(spawn)) => {
                        let ok = host_response::Result::Spawned(v1::SpawnOk { pid: 42 });
                        let response = HostResponse {
                            id,
                            result: Some(ok),
                        };
                        send(&mut s, Kind::Response(response)).await;
                        pty_id = Some(spawn.pty_id);
                    }
                    other => panic!("requête inattendue : {other:?}"),
                },
                Some(Kind::Ack(_)) => {}
                other => panic!("trame inattendue : {other:?}"),
            }
        }
        pty_id.unwrap()
    });
    let x = conn
        .terminal_create(v1::TerminalCreate {
            argv: vec!["sh".into()],
            cols: 80,
            rows: 24,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(host.await.unwrap(), x);
    // Coupure : le démon se reconnecte.

    let mut s = accept_daemon(&mut listener, &token).await;
    send(&mut s, base_hello()).await;
    let list_id = loop {
        match next(&mut s, Duration::from_secs(5)).await {
            Some(Kind::Request(HostRequest {
                id,
                method: Some(Method::List(_)),
            })) => break id,
            Some(Kind::Ack(_)) => {}
            other => panic!("List attendu : {other:?}"),
        }
    };
    let exit = Kind::Exit(v1::Exit {
        pty_id: x.clone(),
        code: 3,
        signal: 0,
    });
    let info = |exited| v1::PtyInfo {
        pty_id: x.clone(),
        pid: 42,
        cols: 80,
        rows: 24,
        exited,
        exit_code: if exited { 3 } else { 0 },
        ..Default::default()
    };
    match replay {
        Replay::ExitThenListWithoutX => {
            send(&mut s, exit).await;
            send(&mut s, listed(list_id, vec![])).await;
        }
        Replay::ExitThenListExited => {
            send(&mut s, exit).await;
            send(&mut s, listed(list_id, vec![info(true)])).await;
        }
        Replay::ListAliveThenExit => {
            send(&mut s, listed(list_id, vec![info(false)])).await;
            send(&mut s, exit).await;
        }
        Replay::ListExitedThenExit => {
            send(&mut s, listed(list_id, vec![info(true)])).await;
            send(&mut s, exit).await;
        }
    }
    let _host =
        tokio::spawn(async move { while next(&mut s, Duration::from_secs(30)).await.is_some() {} });

    // Le premier `TerminalExited` attendu sous garde large (signal réel, machine chargée) ; puis
    // une courte fenêtre seulement, pour prouver qu'aucun autre ne suit.
    let mut codes = Vec::new();
    let mut wait = common::GUARD;
    while let Ok(event) = timeout(wait, events.recv()).await {
        if let Some(v1::event::Kind::TerminalExited(e)) = event.unwrap().kind {
            codes.push((e.terminal_id, e.code));
            wait = Duration::from_millis(500);
        }
    }
    assert_eq!(codes, [(x.clone(), Some(3))], "{replay:?}");
    let listed = conn.terminal_list().await.unwrap();
    let info = listed.iter().find(|t| t.terminal_id == x).unwrap();
    assert!(
        info.exited && info.exit_code == Some(3),
        "{replay:?} : {info:?}"
    );
}

#[tokio::test]
async fn queued_exit_before_list_without_pty_keeps_code() {
    exit_code_survives_reconnect(Replay::ExitThenListWithoutX).await;
}

#[tokio::test]
async fn queued_exit_before_list_exited_reports_once() {
    exit_code_survives_reconnect(Replay::ExitThenListExited).await;
}

#[tokio::test]
async fn exit_after_list_keeps_code() {
    exit_code_survives_reconnect(Replay::ListAliveThenExit).await;
}

#[tokio::test]
async fn list_exited_then_exit_reports_once() {
    exit_code_survives_reconnect(Replay::ListExitedThenExit).await;
}

/// Un PTY sorti et inconnu du démon (son état perdu) arrive par `List` avant son rejeu, l'ordre
/// courant de l'hôte : le démon le reprend et ne l'accuse qu'une fois son rejeu reçu. Accusé sur la
/// seule réponse, l'hôte l'oublierait avant que ses derniers octets ne soient journalisés.
#[tokio::test]
async fn unknown_exited_pty_is_acked_only_after_its_replay() {
    let (_dir, paths) = home();
    let (mut listener, token) = fake_host(&paths).await;
    let _daemon = start_in_process(&paths);
    let conn = daemon_conn(&paths).await;
    let mut s = accept_daemon(&mut listener, &token).await;
    send(&mut s, base_hello()).await;
    let list_id = match next(&mut s, Duration::from_secs(5)).await {
        Some(Kind::Request(HostRequest {
            id,
            method: Some(Method::List(_)),
        })) => id,
        other => panic!("List attendu : {other:?}"),
    };
    let y = "pty-perdu";
    let info = v1::PtyInfo {
        pty_id: y.into(),
        pid: 42,
        cols: 80,
        rows: 24,
        acked_offset: 0,
        next_offset: 5,
        exited: true,
        exit_code: 3,
    };
    send(&mut s, listed(list_id, vec![info])).await;
    // Absence bornée, comme `assert_daemon_attached` : l'ancien démon accusait la fin et la sortie dès
    // la réponse. Un accusé de l'offset déjà accusé (0) n'oublie rien.
    let window = Instant::now() + Duration::from_millis(300);
    while let Some(frame) = next(&mut s, window.saturating_duration_since(Instant::now())).await {
        match frame {
            Kind::Ack(ack) if ack.exit_seen || ack.offset > 0 => {
                panic!("accusé avant le rejeu : {ack:?}")
            }
            Kind::Ack(_) => {}
            other => panic!("trame inattendue : {other:?}"),
        }
    }
    let data = Kind::Data(v1::Data {
        pty_id: y.into(),
        offset: 0,
        data: b"fin\r\n".to_vec(),
    });
    send(&mut s, data).await;
    let exit = Kind::Exit(v1::Exit {
        pty_id: y.into(),
        code: 3,
        signal: 0,
    });
    send(&mut s, exit).await;
    let ack = loop {
        match next(&mut s, common::GUARD).await {
            Some(Kind::Ack(ack)) if ack.exit_seen => break ack,
            Some(Kind::Ack(_)) => {}
            other => panic!("accusé attendu : {other:?}"),
        }
    };
    assert_eq!((ack.pty_id.as_str(), ack.offset), (y, 5));
    let listed = conn.terminal_list().await.unwrap();
    let info = listed
        .iter()
        .find(|t| t.terminal_id == y)
        .expect("PTY repris");
    assert!(info.exited && info.exit_code == Some(3), "{info:?}");
}
