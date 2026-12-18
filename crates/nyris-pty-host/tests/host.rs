//! Le pty-host détaché, vu par un client de son socket : PTY Unix réels,
//! octets gardés jusqu'à l'accusé, un client à la fois, retrait après inactivité.
#![cfg(unix)]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use nyris_protocol::v1::{
    Ack, Data, Exit, HostHello, HostRequest, HostResponse, Kill, List, ListOk, PtyHostFrame,
    PtyInfo, Resize, Spawn, Write, host_request::Method, host_response, pty_host_frame::Kind,
};
use nyris_protocol::{read_frame, write_frame};
use nyris_runtime::{Endpoint, Paths, token};
use tokio::net::UnixStream;
use tokio::net::unix::OwnedWriteHalf;
use tokio::sync::mpsc;
use tokio::time::timeout;

const CAP: u64 = 8 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(10);

/// Un pty-host lancé pour le test, tué par son PID à la fin.
struct Host {
    child: Child,
    paths: Paths,
    _home: tempfile::TempDir,
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Host {
    fn start(idle_ms: Option<u64>) -> Host {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(home.path().to_path_buf()).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_nyris-pty-host"));
        command
            .env("NYRIS_HOME", home.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        if let Some(ms) = idle_ms {
            command.env("NYRIS_PTY_HOST_IDLE_MS", ms.to_string());
        }
        let mut host = Host {
            child: command.spawn().unwrap(),
            paths,
            _home: home,
        };
        // Le jeton est posé après la publication du socket.
        let deadline = Instant::now() + Duration::from_secs(3);
        while token::read(&host.paths.pty_host_token_path()).is_err() {
            assert!(
                host.child.try_wait().unwrap().is_none(),
                "le pty-host est sorti"
            );
            assert!(Instant::now() < deadline, "pas de jeton du pty-host");
            std::thread::sleep(Duration::from_millis(20));
        }
        host
    }

    fn socket(&self) -> PathBuf {
        match self.paths.pty_host_endpoint().unwrap() {
            Endpoint::UnixSocket { dir, name } => dir.join(name),
            Endpoint::NamedPipe(_) => unreachable!(),
        }
    }

    async fn raw(&self) -> Client {
        Client::start(UnixStream::connect(self.socket()).await.unwrap())
    }

    /// Connexion authentifiée, `HostHello` de l'hôte reçu.
    async fn connect(&self) -> Client {
        let mut client = self.raw().await;
        let token = token::read(&self.paths.pty_host_token_path()).unwrap();
        client.hello(&token).await;
        match client.frame().await {
            Some(Kind::Hello(hello)) => {
                assert_eq!(hello.major, 1);
                assert!(hello.capabilities.iter().any(|c| c == "pty.base.v1"));
            }
            other => panic!("HostHello attendu : {other:?}"),
        }
        client
    }

    /// Attend la sortie du pty-host (au plus `limit`).
    fn wait_exit(&mut self, limit: Duration) -> Option<std::process::ExitStatus> {
        let deadline = Instant::now() + limit;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Some(status);
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Client du test : une tâche lit les trames, les événements reçus pendant
/// une requête sont gardés dans `events`.
struct Client {
    writer: OwnedWriteHalf,
    frames: mpsc::UnboundedReceiver<PtyHostFrame>,
    events: VecDeque<Kind>,
    next_id: u64,
}

impl Client {
    fn start(stream: UnixStream) -> Client {
        let (mut reader, writer) = stream.into_split();
        let (tx, frames) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok(Some(frame)) = read_frame::<_, PtyHostFrame>(&mut reader).await {
                if tx.send(frame).is_err() {
                    break;
                }
            }
        });
        Client {
            writer,
            frames,
            events: VecDeque::new(),
            next_id: 0,
        }
    }

    async fn send(&mut self, kind: Kind) {
        write_frame(&mut self.writer, &PtyHostFrame { kind: Some(kind) })
            .await
            .unwrap();
    }

    async fn hello(&mut self, token: &[u8]) {
        self.send(Kind::Hello(HostHello {
            major: 1,
            minor: 0,
            capabilities: vec![],
            token: token.to_vec(),
        }))
        .await;
    }

    /// Trame suivante ; `None` à la fermeture.
    async fn frame(&mut self) -> Option<Kind> {
        timeout(WAIT, self.frames.recv())
            .await
            .expect("pas de trame dans le délai")
            .map(|f| f.kind.unwrap())
    }

    async fn request(&mut self, method: Method) -> host_response::Result {
        self.next_id += 1;
        let id = self.next_id;
        self.send(Kind::Request(HostRequest {
            id,
            method: Some(method),
        }))
        .await;
        loop {
            match self.frame().await {
                Some(Kind::Response(HostResponse { id: got, result })) if got == id => {
                    return result.unwrap();
                }
                Some(other) => self.events.push_back(other),
                None => panic!("connexion fermée avant la réponse {id}"),
            }
        }
    }

    async fn spawn(&mut self, pty_id: &str, argv: &[&str]) -> u32 {
        let spawn = Spawn {
            pty_id: pty_id.into(),
            argv: argv.iter().map(|a| a.to_string()).collect(),
            cwd: String::new(),
            env: vec![],
            cols: 80,
            rows: 24,
        };
        match self.request(Method::Spawn(spawn)).await {
            host_response::Result::Spawned(ok) => ok.pid,
            other => panic!("SpawnOk attendu : {other:?}"),
        }
    }

    async fn write(&mut self, pty_id: &str, data: &[u8]) {
        let write = Write {
            pty_id: pty_id.into(),
            data: data.to_vec(),
        };
        let result = self.request(Method::Write(write)).await;
        assert!(
            matches!(result, host_response::Result::Done(_)),
            "{result:?}"
        );
    }

    async fn list(&mut self) -> Vec<PtyInfo> {
        match self.request(Method::List(List {})).await {
            host_response::Result::Listed(ListOk { ptys }) => ptys,
            other => panic!("ListOk attendu : {other:?}"),
        }
    }

    async fn info(&mut self, pty_id: &str) -> PtyInfo {
        let ptys = self.list().await;
        ptys.into_iter()
            .find(|p| p.pty_id == pty_id)
            .unwrap_or_else(|| panic!("{pty_id} absent de List"))
    }

    async fn ack(&mut self, pty_id: &str, offset: u64) {
        self.send(Kind::Ack(Ack {
            pty_id: pty_id.into(),
            offset,
            exit_seen: false,
        }))
        .await;
    }

    /// Accuse `Exit` et les octets jusqu'à `offset` (fin du flux).
    async fn ack_exit(&mut self, pty_id: &str, offset: u64) {
        self.send(Kind::Ack(Ack {
            pty_id: pty_id.into(),
            offset,
            exit_seen: true,
        }))
        .await;
    }

    /// Attend que `pty_id` disparaisse de `List`.
    async fn until_forgotten(&mut self, pty_id: &str) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while self.list().await.iter().any(|p| p.pty_id == pty_id) {
            assert!(Instant::now() < deadline, "PTY jamais retiré");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn event(&mut self) -> Kind {
        match self.events.pop_front() {
            Some(event) => event,
            None => self.frame().await.expect("connexion fermée"),
        }
    }

    /// Octets de `pty_id` depuis l'offset `from`, jusqu'à ce que `done` les
    /// accepte ou jusqu'à `Exit`. Vérifie que les offsets se suivent.
    async fn read_from(
        &mut self,
        pty_id: &str,
        from: u64,
        ack: bool,
        done: impl Fn(&[u8]) -> bool,
    ) -> (Vec<u8>, Option<Exit>) {
        let mut out = Vec::new();
        loop {
            match self.event().await {
                Kind::Data(Data {
                    pty_id: id,
                    offset,
                    data,
                }) if id == pty_id => {
                    assert_eq!(offset, from + out.len() as u64, "trou ou doublon");
                    out.extend_from_slice(&data);
                    if ack {
                        self.ack(pty_id, from + out.len() as u64).await;
                    }
                    if done(&out) {
                        return (out, None);
                    }
                }
                Kind::Exit(exit) if exit.pty_id == pty_id => return (out, Some(exit)),
                other => panic!("trame inattendue : {other:?}"),
            }
        }
    }

    async fn until_exit(&mut self, pty_id: &str, from: u64, ack: bool) -> (Vec<u8>, Exit) {
        let (out, exit) = self.read_from(pty_id, from, ack, |_| false).await;
        (out, exit.unwrap())
    }
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w == needle.as_bytes())
}

#[tokio::test]
async fn spawn_echo_reads_output() {
    let host = Host::start(None);
    let mut client = host.connect().await;

    let pid = client.spawn("a", &["sh", "-c", "printf hi"]).await;
    assert!(pid > 0);
    let (out, exit) = client.until_exit("a", 0, true).await;

    assert!(contains(&out, "hi"), "{:?}", String::from_utf8_lossy(&out));
    assert_eq!((exit.code, exit.signal), (0, 0));
}

#[tokio::test]
async fn resize_reaches_child() {
    let host = Host::start(None);
    let mut client = host.connect().await;
    client.spawn("a", &["sh", "-c", "read x; stty size"]).await;

    let resize = Resize {
        pty_id: "a".into(),
        cols: 100,
        rows: 30,
    };
    let result = client.request(Method::Resize(resize)).await;
    assert!(
        matches!(result, host_response::Result::Done(_)),
        "{result:?}"
    );
    assert_eq!(client.info("a").await.cols, 100);
    client.write("a", b"\n").await;
    let (out, exit) = client.until_exit("a", 0, true).await;

    assert!(
        contains(&out, "30 100"),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(exit.code, 0);
}

#[tokio::test]
async fn unacked_bytes_replayed_on_reconnect() {
    let host = Host::start(None);
    let mut first = host.connect().await;
    first.spawn("a", &["sh", "-c", "printf hello"]).await;
    let (seen, _) = first.until_exit("a", 0, false).await;
    assert!(contains(&seen, "hello"));
    drop(first);

    let mut second = host.connect().await;
    let (replayed, exit) = second.until_exit("a", 0, false).await;

    assert_eq!(replayed, seen);
    assert_eq!(exit.code, 0);
    let info = second.info("a").await;
    assert_eq!(
        (info.acked_offset, info.next_offset),
        (0, seen.len() as u64)
    );
    assert!(info.exited);
}

#[tokio::test]
async fn ack_releases_bytes() {
    let host = Host::start(None);
    let mut first = host.connect().await;
    first.spawn("a", &["sh", "-c", "printf abc; read x"]).await;
    let (seen, _) = first
        .read_from("a", 0, false, |out| contains(out, "abc"))
        .await;
    first.ack("a", seen.len() as u64).await;
    let info = first.info("a").await;
    assert_eq!(info.acked_offset, seen.len() as u64);
    assert_eq!(info.next_offset, seen.len() as u64);
    drop(first);

    let mut second = host.connect().await;
    // La relecture précède toute réponse : rien ne doit arriver avant `ListOk`.
    let info = second.info("a").await;
    assert!(second.events.is_empty(), "{:?}", second.events);
    assert_eq!(info.acked_offset, seen.len() as u64);

    second.write("a", b"\n").await;
    let (rest, exit) = second.until_exit("a", seen.len() as u64, true).await;
    assert_eq!(exit.code, 0);
    // `Exit` et tout accusés : le PTY disparaît.
    second.ack_exit("a", (seen.len() + rest.len()) as u64).await;
    second.until_forgotten("a").await;
}

#[tokio::test]
async fn exit_replayed_until_acknowledged() {
    let host = Host::start(None);
    let mut first = host.connect().await;
    first.spawn("a", &["sh", "-c", "printf bye; exit 3"]).await;
    // Octets accusés, `Exit` reçu mais pas accusé : le client meurt.
    let (out, exit) = first.until_exit("a", 0, true).await;
    assert_eq!(exit.code, 3);
    let end = out.len() as u64;
    drop(first);

    let mut second = host.connect().await;
    match second.event().await {
        Kind::Exit(exit) => assert_eq!((exit.pty_id.as_str(), exit.code), ("a", 3)),
        other => panic!("Exit rejoué attendu : {other:?}"),
    }
    let info = second.info("a").await;
    assert!(info.exited);
    assert_eq!(info.exit_code, 3);
    assert_eq!((info.acked_offset, info.next_offset), (end, end));

    // Un accusé d'`Exit` qui n'atteint pas la fin du flux ne compte pas.
    second.ack_exit("a", end.saturating_sub(1)).await;
    assert!(second.info("a").await.exited, "accusé partiel ignoré");
    second.ack_exit("a", end).await;
    second.until_forgotten("a").await;
}

#[tokio::test]
async fn cap_pauses_reading() {
    let host = Host::start(None);
    let mut first = host.connect().await;
    let pid = first
        .spawn(
            "a",
            &[
                "sh",
                "-c",
                "exec dd if=/dev/zero bs=1048576 count=12 2>/dev/null",
            ],
        )
        .await;
    // Sans démon : personne n'accuse.
    drop(first);
    tokio::time::sleep(Duration::from_millis(200)).await;

    let mut second = host.connect().await;
    let deadline = Instant::now() + WAIT;
    let mut info = second.info("a").await;
    while info.next_offset < CAP {
        assert!(
            Instant::now() < deadline,
            "plafond jamais atteint : {info:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
        info = second.info("a").await;
    }
    assert_eq!(info.next_offset - info.acked_offset, CAP, "{info:?}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let later = second.info("a").await;
    assert_eq!(later.next_offset, info.next_offset, "lecture non suspendue");
    // `dd` vit, bloqué en écriture (ni sorti ni zombie).
    // SAFETY: `kill(pid, 0)` ne fait que tester l'existence du processus.
    assert_eq!(
        unsafe { libc::kill(pid as libc::pid_t, 0) },
        0,
        "dd disparu"
    );
    let stat = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let stat = String::from_utf8_lossy(&stat.stdout);
    assert!(
        !stat.trim().is_empty() && !stat.trim().starts_with('Z'),
        "{stat:?}"
    );

    // Les accusés relancent la lecture ; rien n'a été écrasé.
    let (out, exit) = second.until_exit("a", 0, true).await;
    assert_eq!(out.len(), 12 * 1024 * 1024);
    assert!(out.iter().all(|&b| b == 0));
    assert_eq!(exit.code, 0);
}

#[tokio::test]
async fn idle_exit_after_60s() {
    // Délai injecté : 300 ms au lieu de 60 s.
    let mut host = Host::start(Some(300));
    let client = host.connect().await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(
        host.child.try_wait().unwrap().is_none(),
        "un client attaché retient le pty-host"
    );
    drop(client);

    let status = host
        .wait_exit(Duration::from_secs(2))
        .expect("le pty-host doit se retirer seul");
    assert!(status.success(), "{status}");
    // Jamais d'unlink : le socket reste, le publieur suivant le remplacera.
    assert!(host.socket().exists());
}

#[tokio::test]
async fn survives_client_disconnect() {
    let mut host = Host::start(Some(300));
    let mut first = host.connect().await;
    first.spawn("a", &["sh", "-c", "read x; echo got-$x"]).await;
    drop(first);

    // Plus de client, mais un PTY : pas de retrait.
    assert!(host.wait_exit(Duration::from_secs(1)).is_none());

    let mut second = host.connect().await;
    let info = second.info("a").await;
    assert!(!info.exited);
    second.write("a", b"ok\n").await;
    let (out, exit) = second.until_exit("a", 0, true).await;
    assert!(
        contains(&out, "got-ok"),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(exit.code, 0);
}

#[tokio::test]
async fn second_client_waits_until_first_closes() {
    let host = Host::start(None);
    let first = host.connect().await;
    let token = token::read(&host.paths.pty_host_token_path()).unwrap();
    let mut second = host.raw().await;
    second.hello(&token).await;

    assert!(
        timeout(Duration::from_millis(300), second.frames.recv())
            .await
            .is_err(),
        "un seul client à la fois"
    );
    drop(first);
    assert!(matches!(second.frame().await, Some(Kind::Hello(_))));
}

#[tokio::test]
async fn bad_token_is_refused() {
    let host = Host::start(None);
    let mut client = host.raw().await;
    client.hello(&[0; 32]).await;

    match client.frame().await {
        Some(Kind::Response(HostResponse {
            id: 0,
            result: Some(host_response::Result::Err(err)),
        })) => assert_eq!(err.code, "bad_token"),
        other => panic!("refus attendu : {other:?}"),
    }
    assert!(
        client.frame().await.is_none(),
        "connexion fermée après refus"
    );
}

#[tokio::test]
async fn kill_sends_sighup_by_default() {
    let host = Host::start(None);
    let mut client = host.connect().await;
    client.spawn("a", &["sh", "-c", "read x"]).await;

    let kill = Kill {
        pty_id: "a".into(),
        signal: 0,
    };
    let result = client.request(Method::Kill(kill)).await;
    assert!(
        matches!(result, host_response::Result::Done(_)),
        "{result:?}"
    );
    let (_, exit) = client.until_exit("a", 0, true).await;

    assert_eq!((exit.code, exit.signal), (128 + 1, 1));
}

#[tokio::test]
async fn unknown_request_is_refused_and_connection_stays() {
    let host = Host::start(None);
    let mut client = host.connect().await;
    client
        .send(Kind::Request(HostRequest {
            id: 42,
            method: None,
        }))
        .await;

    match client.frame().await {
        Some(Kind::Response(HostResponse {
            id: 42,
            result: Some(host_response::Result::Err(err)),
        })) => assert_eq!(err.code, "unsupported"),
        other => panic!("refus attendu : {other:?}"),
    }
    assert!(client.list().await.is_empty());
}

#[tokio::test]
async fn env_entry_without_equals_is_bad_request() {
    let host = Host::start(None);
    let mut client = host.connect().await;
    let spawn = Spawn {
        pty_id: "a".into(),
        argv: vec!["true".into()],
        cwd: String::new(),
        env: vec!["PATH=/usr/bin:/bin".into(), "NOEQUALS".into()],
        cols: 80,
        rows: 24,
    };

    match client.request(Method::Spawn(spawn)).await {
        host_response::Result::Err(err) => assert_eq!(err.code, "bad_request"),
        other => panic!("refus attendu : {other:?}"),
    }
    assert!(client.list().await.is_empty());
}
