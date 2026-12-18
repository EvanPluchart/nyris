//! Chaque test lance son propre démon (`run` dans une tâche tokio) sous un
//! dossier temporaire, et l'arrête (`Shutdown`) ou l'interrompt à la fin.
//! Sans binaire de pty-host : le lien au pty-host est testé dans `pty_host.rs`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use nyris_daemon::endpoint::{Liveness, Stream, probe};
use nyris_daemon::{DaemonError, run};
use nyris_protocol::v1::{self, Envelope, envelope::Kind, hello::Auth, request::Method};
use nyris_protocol::{PROTOCOL_VERSION, read_frame, write_frame};
use nyris_runtime::{Endpoint, Paths, token};
use tokio::io::AsyncWriteExt;
use tokio::task::JoinHandle;
use tokio::time::timeout;

/// Absent : aucun pty-host lancé, donc aucun à arrêter après le test.
fn pty_host_bin() -> PathBuf {
    PathBuf::from("/nonexistent/nyris-pty-host")
}

struct Daemon {
    _home: tempfile::TempDir,
    paths: Paths,
    token: [u8; 32],
    handle: Option<JoinHandle<Result<(), DaemonError>>>,
}

/// Filet de sécurité : un test qui échoue n'arrête pas son démon.
impl Drop for Daemon {
    fn drop(&mut self) {
        if let Some(handle) = &self.handle {
            handle.abort();
        }
    }
}

/// Lance un démon et attend qu'il écoute et ait publié son jeton.
async fn start() -> Daemon {
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::from_home(home.path().to_path_buf()).unwrap();
    let handle = tokio::spawn(run(paths.clone(), pty_host_bin()));
    let endpoint = paths.endpoint().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if handle.is_finished() {
            panic!("le démon s'est arrêté : {:?}", handle.await);
        }
        if let Ok(token) = token::read(&paths.token_path())
            && probe(&endpoint).await == Liveness::Connected
        {
            return Daemon {
                _home: home,
                paths,
                token,
                handle: Some(handle),
            };
        }
        assert!(Instant::now() < deadline, "démon pas prêt en 5 s");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

impl Daemon {
    fn endpoint(&self) -> Endpoint {
        self.paths.endpoint().unwrap()
    }

    async fn connect(&self) -> Box<dyn Stream> {
        match self.endpoint() {
            #[cfg(unix)]
            Endpoint::UnixSocket { dir, name } => Box::new(
                tokio::net::UnixStream::connect(dir.join(name))
                    .await
                    .unwrap(),
            ),
            #[cfg(windows)]
            Endpoint::NamedPipe(name) => {
                // Toutes les instances peuvent être prises un court instant.
                let deadline = Instant::now() + Duration::from_secs(2);
                loop {
                    match tokio::net::windows::named_pipe::ClientOptions::new().open(&name) {
                        Ok(client) => return Box::new(client),
                        Err(e) if Instant::now() > deadline => panic!("{e}"),
                        Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
                    }
                }
            }
            other => panic!("point d'accès inattendu : {other:?}"),
        }
    }

    /// Connexion authentifiée et son `HelloAck`, suivi de l'état du pty-host
    /// (indisponible : pas de binaire).
    async fn authed(&self) -> (Box<dyn Stream>, v1::HelloAck) {
        let mut s = self.connect().await;
        let auth = Auth::LocalToken(self.token.to_vec());
        send(&mut s, hello(PROTOCOL_VERSION, Some(auth))).await;
        let ack = match recv(&mut s).await.and_then(|e| e.kind) {
            Some(Kind::HelloAck(ack)) => ack,
            other => panic!("HelloAck attendu : {other:?}"),
        };
        let pty_host = v1::event::Kind::PtyHostState(v1::PtyHostState { alive: false });
        assert_eq!(
            recv(&mut s).await.and_then(|e| e.kind),
            Some(Kind::Event(v1::Event {
                kind: Some(pty_host)
            })),
            "PtyHostState attendu juste après HelloAck"
        );
        (s, ack)
    }

    /// Envoie `auth` dans un `Hello` et renvoie le refus, suivi d'un EOF.
    async fn rejected(&self, protocol_version: u32, auth: Option<Auth>) -> v1::HelloRejected {
        let mut s = self.connect().await;
        send(&mut s, hello(protocol_version, auth)).await;
        let rejected = match recv(&mut s).await.and_then(|e| e.kind) {
            Some(Kind::HelloRejected(rejected)) => rejected,
            other => panic!("HelloRejected attendu : {other:?}"),
        };
        assert_eq!(recv(&mut s).await, None, "EOF attendu après le refus");
        rejected
    }

    /// `Shutdown` → `Ok` puis EOF, et `run` retourne `Ok`.
    async fn stop(mut self) {
        let (mut s, _) = self.authed().await;
        send(&mut s, request(1, Method::Shutdown(v1::Shutdown {}))).await;
        assert_eq!(
            result(&mut s, 1).await,
            v1::response::Result::Ok(v1::Empty {})
        );
        assert_eq!(recv(&mut s).await, None, "EOF attendu après Ok");
        let handle = self.handle.take().unwrap();
        let ran = timeout(Duration::from_secs(5), handle).await;
        assert!(matches!(ran, Ok(Ok(Ok(())))), "{ran:?}");
    }
}

fn hello(protocol_version: u32, auth: Option<Auth>) -> Envelope {
    Envelope {
        kind: Some(Kind::Hello(v1::Hello {
            protocol_version,
            client_kind: v1::ClientKind::Cli as i32,
            client_version: "test".into(),
            capabilities: vec![],
            auth,
        })),
    }
}

fn request(id: u64, method: Method) -> Envelope {
    Envelope {
        kind: Some(Kind::Request(v1::Request {
            id,
            method: Some(method),
        })),
    }
}

async fn send(s: &mut Box<dyn Stream>, envelope: Envelope) {
    write_frame(s, &envelope).await.unwrap();
}

/// Trame suivante ; `None` à l'EOF.
async fn recv(s: &mut Box<dyn Stream>) -> Option<Envelope> {
    timeout(Duration::from_secs(10), read_frame(s))
        .await
        .expect("rien reçu en 10 s")
        .unwrap()
}

/// Résultat de la réponse `id`.
async fn result(s: &mut Box<dyn Stream>, id: u64) -> v1::response::Result {
    match recv(s).await.and_then(|e| e.kind) {
        Some(Kind::Response(v1::Response {
            id: got,
            result: Some(result),
        })) if got == id => result,
        other => panic!("réponse {id} attendue : {other:?}"),
    }
}

#[tokio::test]
async fn good_token_gets_status() {
    let d = start().await;
    let (mut s, ack) = d.authed().await;
    assert_eq!(ack.protocol_version, 1);
    assert!(!ack.host_id.is_empty());

    send(&mut s, request(1, Method::GetStatus(v1::GetStatus {}))).await;
    let v1::response::Result::Status(status) = result(&mut s, 1).await else {
        panic!("Status attendu");
    };
    assert_eq!(status.protocol_version, 1);
    assert_eq!(status.pid, std::process::id());
    assert_eq!(status.host_id, ack.host_id);
    assert!(status.started_at_ms > 0);
    // Pty-host introuvable : le démon sert quand même.
    assert!(!status.pty_host_alive);

    // Requête sans méthode connue : erreur, la connexion reste ouverte.
    send(
        &mut s,
        Envelope {
            kind: Some(Kind::Request(v1::Request {
                id: 2,
                method: None,
            })),
        },
    )
    .await;
    let v1::response::Result::Error(error) = result(&mut s, 2).await else {
        panic!("Error attendue");
    };
    assert_eq!(error.code, "unknown_method");
    send(&mut s, request(3, Method::GetStatus(v1::GetStatus {}))).await;
    assert!(matches!(
        result(&mut s, 3).await,
        v1::response::Result::Status(_)
    ));

    drop(s);
    d.stop().await;
}

#[tokio::test]
async fn bad_token_is_rejected() {
    let d = start().await;
    let rejected = d
        .rejected(PROTOCOL_VERSION, Some(Auth::LocalToken(vec![0; 32])))
        .await;
    assert_eq!(rejected.reason(), v1::RejectReason::BadToken);
    // Pas d'authentification du tout : même refus.
    let rejected = d.rejected(PROTOCOL_VERSION, None).await;
    assert_eq!(rejected.reason(), v1::RejectReason::BadToken);
    d.stop().await;
}

#[tokio::test]
async fn version_mismatch_is_rejected() {
    let d = start().await;
    // Le bon jeton ne change rien : la version est vérifiée d'abord.
    let rejected = d
        .rejected(999, Some(Auth::LocalToken(d.token.to_vec())))
        .await;
    assert_eq!(rejected.reason(), v1::RejectReason::UnsupportedVersion);
    assert_eq!(rejected.daemon_protocol_version, 1);
    d.stop().await;
}

#[tokio::test]
async fn device_proof_is_rejected_in_j0() {
    let d = start().await;
    let proof = Auth::DeviceProof(v1::DeviceProof {
        device_id: "appareil".into(),
        signature: vec![1, 2, 3],
    });
    let rejected = d.rejected(PROTOCOL_VERSION, Some(proof)).await;
    assert_eq!(rejected.reason(), v1::RejectReason::UnsupportedAuth);
    d.stop().await;
}

#[tokio::test]
async fn first_frame_not_hello_closes() {
    let d = start().await;
    let mut s = d.connect().await;
    send(&mut s, request(1, Method::GetStatus(v1::GetStatus {}))).await;
    assert_eq!(recv(&mut s).await, None);
    d.stop().await;
}

#[tokio::test]
async fn hello_timeout_closes() {
    let d = start().await;
    let mut s = d.connect().await;
    let start = Instant::now();
    let got = timeout(Duration::from_secs(6), read_frame::<_, Envelope>(&mut s)).await;
    assert!(matches!(got, Ok(Ok(None))), "{got:?}");
    assert!(start.elapsed() < Duration::from_secs(6));
    d.stop().await;
}

#[tokio::test]
async fn garbage_frame_does_not_kill_daemon() {
    let d = start().await;
    let mut bad = d.connect().await;
    bad.write_all(&u32::MAX.to_be_bytes()).await.unwrap();
    bad.flush().await.unwrap();
    // Le démon ferme cette connexion-là…
    // 1 s : bien avant le délai de poignée de main (5 s), c'est la trame
    // trop grande qui la ferme.
    let got = timeout(Duration::from_secs(1), read_frame::<_, Envelope>(&mut bad)).await;
    assert!(matches!(got, Ok(Ok(None) | Err(_))), "{got:?}");

    // …et sert toujours les autres.
    let (mut s, _) = d.authed().await;
    send(&mut s, request(1, Method::GetStatus(v1::GetStatus {}))).await;
    assert!(matches!(
        result(&mut s, 1).await,
        v1::response::Result::Status(_)
    ));
    drop(s);
    d.stop().await;
}

#[tokio::test]
async fn shutdown_stops_daemon_and_keeps_socket_file() {
    let mut d = start().await;
    let (mut other, _) = d.authed().await;
    let (mut s, _) = d.authed().await;

    send(&mut s, request(7, Method::Shutdown(v1::Shutdown {}))).await;
    assert_eq!(
        result(&mut s, 7).await,
        v1::response::Result::Ok(v1::Empty {})
    );
    assert_eq!(recv(&mut s).await, None, "EOF attendu après Ok");
    // EOF seulement une fois l'écoute fermée et le verrou rendu (R6).
    let endpoint = d.endpoint();
    #[cfg(unix)]
    assert_eq!(probe(&endpoint).await, Liveness::Refused);
    #[cfg(windows)]
    assert_ne!(probe(&endpoint).await, Liveness::Connected);

    // Les autres connexions reçoivent ShuttingDown, puis EOF.
    let shutting_down = Envelope {
        kind: Some(Kind::Event(v1::Event {
            kind: Some(v1::event::Kind::ShuttingDown(v1::ShuttingDown {})),
        })),
    };
    assert_eq!(recv(&mut other).await, Some(shutting_down));
    assert_eq!(recv(&mut other).await, None);

    let ran = timeout(Duration::from_secs(5), d.handle.take().unwrap()).await;
    assert!(matches!(ran, Ok(Ok(Ok(())))), "{ran:?}");
    #[cfg(unix)]
    if let Endpoint::UnixSocket { dir, name } = &endpoint {
        assert!(
            dir.join(name).exists(),
            "le socket ne doit jamais être supprimé"
        );
    }
    // Le verrou de vie est rendu : un nouveau démon peut publier. Sous
    // Windows, seulement une fois les clients partis (une instance du tube
    // vit tant qu'un client la tient).
    drop((s, other));
    nyris_daemon::endpoint::publish(&endpoint, &d.paths.lock_path())
        .await
        .unwrap();
}
