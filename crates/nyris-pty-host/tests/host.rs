//! Le pty-host détaché, vu par un client de son socket : PTY réels (Unix,
//! ConPTY), octets gardés jusqu'à l'accusé, un client à la fois, retrait après
//! inactivité.
//!
//! Sous Windows, ConPTY émet ses propres séquences (titre, effacement…) : on
//! cherche une sous-chaîne, jamais une égalité.

use std::collections::VecDeque;
#[cfg(unix)]
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use nyris_protocol::v1::{
    Ack, Data, Exit, HostHello, HostRequest, HostResponse, Kill, List, ListOk, PtyHostFrame,
    PtyInfo, Resize, Spawn, Write, host_request::Method, host_response, pty_host_frame::Kind,
};
use nyris_protocol::{read_frame, write_frame};
use nyris_runtime::endpoint::Stream;
use nyris_runtime::{Endpoint, Paths, token};
use tokio::io::WriteHalf;
use tokio::sync::mpsc;
use tokio::time::timeout;

const CAP: u64 = 8 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(10);
/// Touche Entrée : ConPTY attend `\r`, un PTY Unix `\n` (en mode canonique).
const ENTER: &[u8] = if cfg!(windows) { b"\r" } else { b"\n" };

/// `sh -c unix` sous Unix, `cmd /d /c windows` sous Windows.
fn shell(unix: &str, windows: &str) -> Vec<String> {
    if cfg!(windows) {
        vec!["cmd".into(), "/d".into(), "/c".into(), windows.into()]
    } else {
        vec!["sh".into(), "-c".into(), unix.into()]
    }
}

/// Affiche `text` (ASCII, sans espace ni caractère spécial) puis sort avec 0.
/// Sous Windows, un `^` coupe `text` dans la ligne de commande : seule la
/// vraie sortie le contient, pas le titre de fenêtre que ConPTY émet.
fn echo_argv(text: &str) -> Vec<String> {
    let (head, tail) = text.split_at(1);
    shell(&format!("printf {text}"), &format!("echo {head}^{tail}"))
}

/// `text` suivi de la touche Entrée.
fn line(text: &str) -> Vec<u8> {
    [text.as_bytes(), ENTER].concat()
}

/// Un pty-host lancé pour le test, tué par son PID à la fin.
struct Host {
    child: Child,
    paths: Paths,
    /// Gardé vivant ; lu sous Windows seulement (fichier du test de plafond).
    #[cfg_attr(unix, allow(dead_code))]
    home: tempfile::TempDir,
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
            home,
        };
        // Le jeton est posé avant la publication du socket : `raw` réessaie.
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

    #[cfg(unix)]
    fn socket(&self) -> PathBuf {
        match self.paths.pty_host_endpoint().unwrap() {
            Endpoint::UnixSocket { dir, name } => dir.join(name),
            Endpoint::NamedPipe(_) => unreachable!(),
        }
    }

    async fn raw(&self) -> Client {
        let stream: Box<dyn Stream> = match self.paths.pty_host_endpoint().unwrap() {
            #[cfg(unix)]
            Endpoint::UnixSocket { dir, name } => {
                let deadline = Instant::now() + Duration::from_secs(2);
                loop {
                    match tokio::net::UnixStream::connect(dir.join(&name)).await {
                        Ok(stream) => break Box::new(stream),
                        Err(e) if Instant::now() > deadline => panic!("{e}"),
                        Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
                    }
                }
            }
            #[cfg(windows)]
            Endpoint::NamedPipe(name) => {
                // Toutes les instances peuvent être prises un court instant.
                let deadline = Instant::now() + Duration::from_secs(2);
                loop {
                    match tokio::net::windows::named_pipe::ClientOptions::new().open(&name) {
                        Ok(client) => break Box::new(client),
                        Err(e) if Instant::now() > deadline => panic!("{e}"),
                        Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
                    }
                }
            }
            #[allow(unreachable_patterns)]
            other => panic!("point d'accès inattendu : {other:?}"),
        };
        Client::start(stream)
    }

    /// Connexion authentifiée, `HostHello` de l'hôte reçu.
    async fn connect(&self) -> Client {
        let mut client = self.raw().await;
        let token = token::read(&self.paths.pty_host_token_path()).unwrap();
        client.hello(&token).await;
        match client.frame().await {
            Some(Kind::Hello(hello)) => {
                assert_eq!(hello.major, 1);
                for capability in ["pty.base.v1", "pty.kill_tree.v1"] {
                    assert!(hello.capabilities.iter().any(|c| c == capability));
                }
                for windows_only in ["pty.batch.v1", "pty.conpty_inherit_cursor.v1"] {
                    let announced = hello.capabilities.iter().any(|c| c == windows_only);
                    assert_eq!(announced, cfg!(windows), "{:?}", hello.capabilities);
                }
            }
            other => panic!("HostHello attendu : {other:?}"),
        }
        client
    }

    /// Attend la sortie du pty-host (au plus `limit`). Asynchrone : un
    /// `Client` lâché juste avant ne ferme sa connexion qu'une fois sa tâche
    /// de lecture annulée par le runtime.
    async fn wait_exit(&mut self, limit: Duration) -> Option<std::process::ExitStatus> {
        let deadline = Instant::now() + limit;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Some(status);
            }
            if Instant::now() >= deadline {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

/// Client du test : une tâche lit les trames, les événements reçus pendant
/// une requête sont gardés dans `events`.
struct Client {
    writer: WriteHalf<Box<dyn Stream>>,
    frames: mpsc::UnboundedReceiver<PtyHostFrame>,
    events: VecDeque<Kind>,
    next_id: u64,
    /// Tâche de lecture : elle tient l'autre moitié du flux, qui ne se ferme
    /// qu'une fois les deux moitiés lâchées.
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Client {
    fn start(stream: Box<dyn Stream>) -> Client {
        let (mut reader, writer) = tokio::io::split(stream);
        let (tx, frames) = mpsc::unbounded_channel();
        let task = tokio::spawn(async move {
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
            task,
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

    async fn spawn(&mut self, pty_id: &str, argv: Vec<String>) -> u32 {
        let spawn = Spawn {
            pty_id: pty_id.into(),
            argv,
            cwd: String::new(),
            env: vec![],
            cols: 80,
            rows: 24,
            inherit_cursor: false,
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

    let pid = client.spawn("a", echo_argv("hi")).await;
    assert!(pid > 0);
    let (out, exit) = client.until_exit("a", 0, true).await;

    assert!(contains(&out, "hi"), "{:?}", String::from_utf8_lossy(&out));
    assert_eq!((exit.code, exit.signal), (0, 0));
}

#[tokio::test]
async fn resize_reaches_child() {
    let host = Host::start(None);
    let mut client = host.connect().await;
    // Taille vue par l'enfant après une ligne lue.
    let (argv, expected) = if cfg!(windows) {
        let script = "[void][Console]::ReadLine(); $s = $Host.UI.RawUI.WindowSize; 'R' + $s.Height + 'C' + $s.Width";
        let argv = [
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ];
        (argv.map(String::from).to_vec(), "R30C100")
    } else {
        (shell("read x; stty size", ""), "30 100")
    };
    client.spawn("a", argv).await;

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
    client.write("a", ENTER).await;
    let (out, exit) = client.until_exit("a", 0, true).await;

    assert!(
        contains(&out, expected),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(exit.code, 0);
}

#[tokio::test]
async fn unacked_bytes_replayed_on_reconnect() {
    let host = Host::start(None);
    let mut first = host.connect().await;
    first.spawn("a", echo_argv("hello")).await;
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
    first
        .spawn(
            "a",
            shell("printf abc; read x", "echo abc& set /p x=& exit 0"),
        )
        .await;
    let (seen, _) = first
        .read_from("a", 0, false, |out| contains(out, "abc"))
        .await;
    first.ack("a", seen.len() as u64).await;
    let info = first.info("a").await;
    assert_eq!(info.acked_offset, seen.len() as u64);
    // ConPTY peut encore peindre après `abc` (curseur, titre) : Unix seul est
    // muet ensuite.
    #[cfg(unix)]
    assert_eq!(info.next_offset, seen.len() as u64);
    drop(first);

    let mut second = host.connect().await;
    let info = second.info("a").await;
    assert_eq!(info.acked_offset, seen.len() as u64);
    // La relecture précède toute réponse. Unix : rien avant `ListOk`.
    // Windows : seuls des octets peints après l'accusé, jamais d'accusés.
    #[cfg(unix)]
    assert!(second.events.is_empty(), "{:?}", second.events);
    #[cfg(windows)]
    for event in &second.events {
        if let Kind::Data(data) = event {
            assert!(
                data.offset >= seen.len() as u64,
                "octet accusé rejoué : {data:?}"
            );
        }
    }

    second.write("a", ENTER).await;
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
    first
        .spawn("a", shell("printf bye; exit 3", "echo bye& exit 3"))
        .await;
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

#[cfg(unix)]
#[tokio::test]
async fn cap_pauses_reading() {
    let host = Host::start(None);
    let mut first = host.connect().await;
    let pid = first
        .spawn(
            "a",
            shell("exec dd if=/dev/zero bs=1048576 count=12 2>/dev/null", ""),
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

/// ConPTY repeint un écran au lieu de recopier les octets : texte varié, et
/// ni longueur ni contenu exacts, seulement le plafond, la pause et la suite
/// sans trou.
#[cfg(windows)]
#[tokio::test]
async fn cap_pauses_reading_conpty() {
    let host = Host::start(None);
    let file = host.home.path().join("big.txt");
    let mut text = String::new();
    for i in 0.. {
        if text.len() >= 12 * 1024 * 1024 {
            break;
        }
        text +=
            &format!("{i:08} abcdefghijklmnopqrstuvwxyz ABCDEFGHIJKLMNOPQRSTUVWXYZ 0123456789\r\n");
    }
    std::fs::write(&file, text).unwrap();
    let mut first = host.connect().await;
    let argv = ["cmd", "/d", "/c", "type", &file.display().to_string()];
    first.spawn("a", argv.map(String::from).to_vec()).await;
    // Sans démon : personne n'accuse.
    drop(first);
    tokio::time::sleep(Duration::from_millis(200)).await;

    let mut second = host.connect().await;
    let deadline = Instant::now() + Duration::from_secs(60);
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

    // Les accusés relancent la lecture jusqu'à la fin.
    let (out, exit) = second.until_exit("a", 0, true).await;
    assert!(out.len() as u64 > CAP, "{}", out.len());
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
        .await
        .expect("le pty-host doit se retirer seul");
    assert!(status.success(), "{status}");
    // Jamais d'unlink : le socket reste, le publieur suivant le remplacera.
    #[cfg(unix)]
    assert!(host.socket().exists());
}

#[tokio::test]
async fn survives_client_disconnect() {
    let mut host = Host::start(Some(300));
    let mut first = host.connect().await;
    // `!x!` : `%x%` serait développé avant la lecture.
    let argv = if cfg!(windows) {
        ["cmd", "/d", "/v:on", "/c", "set /p x=& echo got-!x!"]
            .map(String::from)
            .to_vec()
    } else {
        shell("read x; echo got-$x", "")
    };
    first.spawn("a", argv).await;
    drop(first);

    // Plus de client, mais un PTY : pas de retrait.
    assert!(host.wait_exit(Duration::from_secs(1)).await.is_none());

    let mut second = host.connect().await;
    let info = second.info("a").await;
    assert!(!info.exited);
    second.write("a", &line("ok")).await;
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
    client.spawn("a", shell("read x", "set /p x=")).await;

    let kill = Kill {
        pty_id: "a".into(),
        signal: 0,
        tree: false,
    };
    let result = client.request(Method::Kill(kill)).await;
    assert!(
        matches!(result, host_response::Result::Done(_)),
        "{result:?}"
    );
    let (_, exit) = client.until_exit("a", 0, true).await;

    // Windows : pas de signal, l'enfant est terminé avec le code 1.
    let expected = if cfg!(windows) { (1, 0) } else { (128 + 1, 1) };
    assert_eq!((exit.code, exit.signal), expected);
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
        inherit_cursor: false,
    };

    match client.request(Method::Spawn(spawn)).await {
        host_response::Result::Err(err) => assert_eq!(err.code, "bad_request"),
        other => panic!("refus attendu : {other:?}"),
    }
    assert!(client.list().await.is_empty());
}

/// Job object de chaque PTY (Windows) : `Kill { tree }` et la mort de l'hôte finissent tout l'arbre
/// d'un shell vivant ; un shell sorti normalement relâche son job. Les processus suivis sont tenus
/// par une poignée ouverte (leur PID ne peut pas être réattribué) et nés après le shell du test :
/// le test ne tue que les siens.
#[cfg(windows)]
mod job {
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    use windows_sys::Win32::Foundation::{FILETIME, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };

    use super::*;

    const GONE_WITHIN: Duration = Duration::from_secs(5);
    /// Un client console reçoit `CTRL_CLOSE_EVENT` à la fermeture du pseudo-console : Windows lui
    /// laisse quelques secondes avant de le terminer.
    const CLOSE_WITHIN: Duration = Duration::from_secs(15);

    /// Deux `ping` : l'un dans sa propre console (`start`, hors du pseudo-console : seule la mort
    /// de l'hôte, par le job, l'atteint), l'autre au premier plan.
    fn pings() -> Vec<String> {
        shell("", "start /min ping -t 127.0.0.1& ping -t 127.0.0.1")
    }

    /// PID des enfants de `parent` nommés `exe` (sans casse), d'après un instantané.
    fn children(parent: u32, exe: &str) -> Vec<u32> {
        // SAFETY: instantané neuf, fermé par `OwnedHandle`.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        assert_ne!(
            snapshot,
            INVALID_HANDLE_VALUE,
            "{}",
            io::Error::last_os_error()
        );
        // SAFETY: poignée neuve, à nous seuls.
        let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = Vec::new();
        let handle = snapshot.as_raw_handle() as HANDLE;
        // SAFETY: `handle` est l'instantané ouvert, `entry` a sa taille renseignée.
        let mut more = unsafe { Process32FirstW(handle, &mut entry) } != 0;
        while more {
            let name = &entry.szExeFile;
            let name = String::from_utf16_lossy(
                &name[..name.iter().position(|&c| c == 0).unwrap_or(name.len())],
            );
            if entry.th32ParentProcessID == parent && name.eq_ignore_ascii_case(exe) {
                found.push(entry.th32ProcessID);
            }
            // SAFETY: comme ci-dessus.
            more = unsafe { Process32NextW(handle, &mut entry) } != 0;
        }
        found
    }

    /// Poignée sur `pid` et son instant de création (unités de 100 ns), s'il vit.
    fn open(pid: u32) -> Option<(OwnedHandle, u64)> {
        let access = PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION;
        // SAFETY: rend une poignée neuve ou nulle.
        let raw = unsafe { OpenProcess(access, 0, pid) };
        if raw.is_null() {
            return None;
        }
        // SAFETY: poignée neuve, à nous seuls.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
        // SAFETY: `raw` est ouvert avec le droit de requête ; quatre `FILETIME` à remplir.
        let ok = unsafe { GetProcessTimes(raw, &mut created, &mut exited, &mut kernel, &mut user) };
        let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
        (ok != 0 && alive(&handle)).then_some((handle, created))
    }

    fn alive(handle: &OwnedHandle) -> bool {
        // SAFETY: `handle` est un processus ouvert.
        unsafe { WaitForSingleObject(handle.as_raw_handle() as HANDLE, 0) != WAIT_OBJECT_0 }
    }

    /// Processus suivi ; terminé à la destruction s'il vit encore.
    struct Tracked {
        pid: u32,
        handle: OwnedHandle,
        created: u64,
    }

    impl Tracked {
        /// Le shell que le test vient de lancer.
        fn shell(pid: u32) -> Tracked {
            let (handle, created) = open(pid).expect("shell déjà sorti");
            Tracked {
                pid,
                handle,
                created,
            }
        }

        /// Attend `count` enfants `exe` de ce shell et les ouvre. Seuls ceux nés après lui
        /// comptent : un orphelin d'un autre lancement, dont le parent mort avait ce PID, n'est
        /// jamais adopté.
        async fn spawned(&self, exe: &str, count: usize) -> Vec<Tracked> {
            let deadline = Instant::now() + WAIT;
            loop {
                // Poignées nues tant que le compte n'y est pas : lâchées sans rien tuer.
                let ours: Vec<(u32, OwnedHandle, u64)> = children(self.pid, exe)
                    .into_iter()
                    .filter_map(|pid| open(pid).map(|(handle, created)| (pid, handle, created)))
                    .filter(|&(_, _, created)| created >= self.created)
                    .collect();
                if ours.len() >= count {
                    return ours
                        .into_iter()
                        .map(|(pid, handle, created)| Tracked {
                            pid,
                            handle,
                            created,
                        })
                        .collect();
                }
                assert!(
                    Instant::now() < deadline,
                    "{count} {exe} attendus, {} trouvés",
                    ours.len()
                );
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }

        fn alive(&self) -> bool {
            alive(&self.handle)
        }

        /// Attend la fin du processus (son objet signalé), `limit` au plus ; rend `false` s'il vit
        /// encore. Sur un fil bloquant : la tâche de lecture du client continue.
        async fn gone_within(&self, limit: Duration) -> bool {
            let handle = self.handle.try_clone().unwrap();
            let ms = limit.as_millis() as u32;
            tokio::task::spawn_blocking(move || {
                // SAFETY: `handle` est un processus ouvert, tenu par ce fil.
                unsafe {
                    WaitForSingleObject(handle.as_raw_handle() as HANDLE, ms) == WAIT_OBJECT_0
                }
            })
            .await
            .unwrap()
        }
    }

    impl Drop for Tracked {
        fn drop(&mut self) {
            if self.alive() {
                // SAFETY: notre poignée : jamais un autre processus que celui suivi.
                unsafe { TerminateProcess(self.handle.as_raw_handle() as HANDLE, 1) };
            }
        }
    }

    fn kill_tree(pty_id: &str) -> Method {
        Method::Kill(Kill {
            pty_id: pty_id.into(),
            signal: 0,
            tree: true,
        })
    }

    /// Fermer le panneau (`Kill { tree: true }`) relâche le job puis finit le shell : le `ping` au
    /// premier plan, client du pseudo-console, meurt avec sa fermeture (`CTRL_CLOSE_EVENT`) ; le
    /// `cmd` lancé par `start` dans sa propre console survit, même à l'oubli du PTY et à la mort de
    /// l'hôte, comme `start notepad` ou `code .` (comme sous Windows Terminal et chez Orca). Un
    /// échec dit ce qui vivait encore.
    #[tokio::test]
    async fn kill_tree_spares_started_programs() {
        let mut host = Host::start(None);
        let mut client = host.connect().await;
        let argv = shell(
            "",
            "start /min cmd /d /c ping -t 127.0.0.1& ping -t 127.0.0.1",
        );
        let shell = Tracked::shell(client.spawn("a", argv).await);
        let started = shell.spawned("CMD.EXE", 1).await.remove(0);
        // Suivi pour être tué à la fin : il vit dans la console du `cmd` de `start`.
        let started_ping = started.spawned("PING.EXE", 1).await.remove(0);
        let console = shell.spawned("PING.EXE", 1).await.remove(0);
        let closed = Instant::now();
        let result = client.request(kill_tree("a")).await;
        assert!(
            matches!(result, host_response::Result::Done(_)),
            "{result:?}"
        );
        // Avant `Exit`, qui ne part qu'une fois le pseudo-console fermé : un ping qui y resterait
        // attaché le retiendrait, l'échec dit alors ce qui vivait. Les trames attendent au client.
        let console_gone = console.gone_within(CLOSE_WITHIN).await;
        let seen = |what: &str| {
            format!(
                "{what} ; {:?} après la fermeture ; shell {} vivant : {} ; ping {} vivant : {} ; \
                 cmd de start {} vivant : {} (son ping {} vivant : {}) ; enfants du shell : \
                 cmd {:?}, ping {:?}",
                closed.elapsed(),
                shell.pid,
                shell.alive(),
                console.pid,
                console.alive(),
                started.pid,
                started.alive(),
                started_ping.pid,
                started_ping.alive(),
                children(shell.pid, "CMD.EXE"),
                children(shell.pid, "PING.EXE"),
            )
        };
        assert!(console_gone, "{}", seen("ping au premier plan vivant"));
        assert!(
            started.alive(),
            "{}",
            seen("cmd de start tué à la fermeture")
        );
        let Ok((out, exit)) = timeout(WAIT, client.until_exit("a", 0, true)).await else {
            panic!("{}", seen("aucun Exit"));
        };
        assert_eq!(
            exit.code,
            1,
            "{} ; sortie {:?}",
            seen("code de sortie"),
            String::from_utf8_lossy(&out)
        );
        // Le PTY oublié (sortie accusée), puis l'hôte mort : le job, relâché, ne tue rien.
        client.ack_exit("a", out.len() as u64).await;
        client.until_forgotten("a").await;
        host.child.kill().unwrap();
        host.child.wait().unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(started.alive(), "{}", seen("cmd de start tué avec l'hôte"));
    }

    /// L'hôte qui meurt ferme ses jobs : ni le shell ni ses `ping` ne lui survivent.
    #[tokio::test]
    async fn host_exit_leaves_no_orphan() {
        let mut host = Host::start(None);
        let mut client = host.connect().await;
        let shell = Tracked::shell(client.spawn("a", pings()).await);
        let pings = shell.spawned("PING.EXE", 2).await;
        host.child.kill().unwrap();
        host.child.wait().unwrap();
        for process in pings.iter().chain([&shell]) {
            assert!(
                process.gone_within(GONE_WITHIN).await,
                "processus {} vivant {GONE_WITHIN:?} après la mort de l'hôte",
                process.pid
            );
        }
    }

    /// Un shell sorti normalement relâche son job : le programme qu'il a lancé par `start` survit
    /// à un `Kill { tree }` arrivé après la sortie (course avec la fermeture de l'onglet), à
    /// l'oubli du PTY et à la mort de l'hôte, comme une tâche `nohup` sous Unix. Témoin : le `ping`
    /// d'un shell encore vivant meurt avec l'hôte, preuve que ses jobs ont été fermés.
    #[tokio::test]
    async fn normal_exit_releases_job() {
        let mut host = Host::start(None);
        let mut client = host.connect().await;
        let argv = shell("", "start /min ping -t 127.0.0.1& set /p x=& exit 0");
        let shell = Tracked::shell(client.spawn("a", argv).await);
        let started = shell.spawned("PING.EXE", 1).await;

        client.write("a", ENTER).await;
        let (out, exit) = client.until_exit("a", 0, true).await;
        assert_eq!(exit.code, 0);
        let result = client.request(kill_tree("a")).await;
        assert!(
            matches!(result, host_response::Result::Done(_)),
            "{result:?}"
        );
        client.ack_exit("a", out.len() as u64).await;
        client.until_forgotten("a").await;

        // Lancé après l'oubli de `a` : ses octets ne se mêlent pas à ceux de `a`.
        let witness_shell = Tracked::shell(client.spawn("b", pings()).await);
        let witness = witness_shell.spawned("PING.EXE", 2).await;
        host.child.kill().unwrap();
        host.child.wait().unwrap();
        for ping in &witness {
            assert!(
                ping.gone_within(GONE_WITHIN).await,
                "témoin {} vivant {GONE_WITHIN:?} après la mort de l'hôte",
                ping.pid
            );
        }
        for ping in &started {
            assert!(ping.alive(), "ping {} lancé par `start` tué", ping.pid);
        }
    }
}

/// Script `.cmd` lancé par `ComSpec` sous ConPTY : ses arguments arrivent tels quels, cités
/// (`ARG1="a&b"` : `%1` garde les guillemets, aucune commande ne s'exécute dans le script), et un
/// argument qui tente une injection n'exécute rien. `"` ou `%` dans un argument : refusé avant tout
/// lancement. Le titre de fenêtre émis par ConPTY porte la ligne de commande : seule la vraie sortie
/// contient `ARG1=`. Injection relative au dossier courant du script : la ligne affichée tient dans
/// les 80 colonnes (ConPTY coupe une ligne plus longue à la marge).
#[cfg(windows)]
#[tokio::test]
async fn cmd_script_runs() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("args.cmd");
    std::fs::write(&script, "@echo off\r\necho ARG1=%1 ARG2=%2 ARG3=%3\r\n").unwrap();
    let sentinel = dir.path().join("pwned.txt");
    let injection = "x&echo pwned>pwned.txt";
    let script = script.to_str().unwrap().to_owned();

    let host = Host::start(None);
    let mut client = host.connect().await;
    let spawn = Spawn {
        pty_id: "s".into(),
        argv: vec![script.clone(), "a&b".into(), "x|y".into(), injection.into()],
        cwd: dir.path().to_str().unwrap().into(),
        env: vec![],
        cols: 80,
        rows: 24,
        inherit_cursor: false,
    };
    match client.request(Method::Spawn(spawn)).await {
        host_response::Result::Spawned(_) => {}
        other => panic!("SpawnOk attendu : {other:?}"),
    }
    let (out, exit) = client.until_exit("s", 0, true).await;
    let text = String::from_utf8_lossy(&out);
    assert!(
        contains(
            &out,
            &format!(r#"ARG1="a&b" ARG2="x|y" ARG3="{injection}""#)
        ),
        "{text}"
    );
    assert_eq!(exit.code, 0, "{text}");
    assert!(!sentinel.exists(), "injection exécutée : {text}");

    for bad in [r#"a"b"#, "%TEMP%"] {
        let spawn = Spawn {
            pty_id: "refuse".into(),
            argv: vec![script.clone(), bad.into()],
            cwd: String::new(),
            env: vec![],
            cols: 80,
            rows: 24,
            inherit_cursor: false,
        };
        match client.request(Method::Spawn(spawn)).await {
            host_response::Result::Err(e) => assert_eq!(e.code, "bad_request", "{bad}"),
            other => panic!("refus attendu pour {bad} : {other:?}"),
        }
    }
}

/// `PSEUDOCONSOLE_INHERIT_CURSOR` : ConPTY demande la position du curseur (`ESC[6n`) et l'attend. Un
/// `Resize` reçu avant la réponse est servi sans attendre conhost (sinon la connexion entière, et avec
/// elle la réponse qui la suit, resterait bloquée) ; la réponse débloque ensuite le shell.
#[cfg(windows)]
#[tokio::test]
async fn resize_before_cursor_answer_never_blocks() {
    let host = Host::start(None);
    let mut client = host.connect().await;
    let spawn = Spawn {
        pty_id: "c".into(),
        argv: vec!["cmd".into(), "/d".into()],
        cwd: String::new(),
        env: vec![],
        cols: 80,
        rows: 24,
        inherit_cursor: true,
    };
    match client.request(Method::Spawn(spawn)).await {
        host_response::Result::Spawned(_) => {}
        other => panic!("SpawnOk attendu : {other:?}"),
    }
    let (out, exit) = client
        .read_from("c", 0, true, |o| contains(o, "\x1b[6n"))
        .await;
    assert!(exit.is_none(), "{:?}", String::from_utf8_lossy(&out));

    let resize = Resize {
        pty_id: "c".into(),
        cols: 100,
        rows: 30,
    };
    let result = timeout(
        Duration::from_secs(2),
        client.request(Method::Resize(resize)),
    )
    .await
    .expect("Resize bloqué par la requête de curseur sans réponse");
    assert!(
        matches!(result, host_response::Result::Done(_)),
        "{result:?}"
    );

    client.write("c", b"\x1b[1;1R").await;
    // `o^k` : seule la sortie de `echo` contient `ok`, pas l'écho de la frappe.
    client.write("c", &line("echo o^k")).await;
    let from = out.len() as u64;
    let (more, exit) = client
        .read_from("c", from, true, |o| contains(o, "ok"))
        .await;
    assert!(exit.is_none(), "{:?}", String::from_utf8_lossy(&more));
}
