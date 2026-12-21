//! Socket du pty-host : publication (verrou de vie, jeton), un client
//! authentifié à la fois, requêtes, retrait après inactivité.
//!
//! Un second client authentifié attend que le premier ait fermé sa connexion
//! (un démon relancé après un `kill -9` peut se connecter avant que l'hôte
//! n'ait lu la fin de l'ancienne). Une connexion qui ne s'authentifie pas ne
//! prend jamais la place.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use nyris_protocol::v1::{
    self, HostHello, HostResponse, PtyHostFrame, host_request::Method, host_response,
    pty_host_frame::Kind,
};
use nyris_protocol::{PTY_HOST_MAJOR, read_frame, write_frame};
use nyris_runtime::endpoint::{self, PublishError, Stream};
use nyris_runtime::{Paths, PathsError, token};
use tokio::io::{AsyncWrite, WriteHalf};
use tokio::sync::{Semaphore, mpsc};
use tokio::time::{Instant, sleep_until, timeout};

use crate::session::{self, CHUNK, Outbox, Session, err};

/// Capacités annoncées dans le `HostHello` de l'hôte. Pas d'inspection sous
/// Windows ; l'arbre de processus y est le job de l'enfant, les scripts
/// `.cmd`/`.bat` y sont lancés par `ComSpec` (`pty.batch.v1`), et ConPTY y reprend
/// le curseur sur demande (`pty.conpty_inherit_cursor.v1`).
#[cfg(unix)]
const CAPABILITIES: &[&str] = &["pty.base.v1", "pty.inspect.v1", "pty.kill_tree.v1"];
#[cfg(not(unix))]
const CAPABILITIES: &[&str] = &[
    "pty.base.v1",
    "pty.kill_tree.v1",
    "pty.batch.v1",
    "pty.conpty_inherit_cursor.v1",
];
/// Délai du `HostHello` d'un client.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Inactif, l'hôte vérifie au plus à ce rythme s'il doit se retirer.
const TICK: Duration = Duration::from_secs(1);

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("pty-host déjà lancé")]
    AlreadyRunning,
    #[error(transparent)]
    Paths(#[from] PathsError),
    #[error("publication du point d'accès : {0}")]
    Publish(#[from] PublishError),
    #[error("jeton du pty-host : {0}")]
    Token(io::Error),
}

#[derive(Default)]
struct Host {
    sessions: Mutex<HashMap<String, Arc<Session>>>,
}

impl Host {
    fn sessions(&self) -> MutexGuard<'_, HashMap<String, Arc<Session>>> {
        // Aucune section critique ne panique ; un poison ne laisse rien d'incohérent.
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn get(&self, id: &str) -> Result<Arc<Session>, v1::Err> {
        self.sessions()
            .get(id)
            .cloned()
            .ok_or_else(|| err("not_found", format!("PTY {id} inconnu")))
    }

    /// Oublie les PTY dont le client a accusé `Exit` et tous les octets.
    fn reap(&self) {
        self.sessions().retain(|_, s| !s.done());
    }
}

/// Publie `pty-host-v{M}` et sert jusqu'à `idle` sans PTY ni client. Le socket
/// n'est jamais supprimé ; le verrou de vie est rendu en sortant.
pub async fn run(paths: Paths, idle: Duration) -> Result<(), HostError> {
    let endpoint = paths.pty_host_endpoint()?;
    let published = async {
        let lock = endpoint::lock(&paths.pty_host_lock_path())?;
        // Verrou en main, jeton avant socket : un client qui se connecte dès la
        // publication ne lit jamais le jeton de l'hôte précédent.
        let token = token::create(&paths.pty_host_token_path()).map_err(HostError::Token)?;
        Ok((endpoint::publish_locked(&endpoint, lock).await?, token))
    };
    let (mut listener, token) = match published.await {
        Ok(published) => published,
        Err(HostError::Publish(PublishError::AlreadyRunning)) => {
            return Err(HostError::AlreadyRunning);
        }
        Err(e) => return Err(e),
    };
    tracing::info!(pid = std::process::id(), ?endpoint, "pty-host prêt");
    let host = Arc::new(Host::default());
    let slot = Arc::new(Semaphore::new(1));
    let mut idle_since = Some(Instant::now());
    loop {
        let wake = if host.sessions().is_empty() && slot.available_permits() == 1 {
            let since = *idle_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= idle {
                return Ok(());
            }
            (since + idle).min(Instant::now() + TICK)
        } else {
            idle_since = None;
            Instant::now() + TICK.min(idle)
        };
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(stream) => {
                    tokio::spawn(connection(stream, host.clone(), slot.clone(), token));
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            },
            () = sleep_until(wake) => {}
        }
    }
}

fn frame(kind: Kind) -> PtyHostFrame {
    PtyHostFrame { kind: Some(kind) }
}

fn response(id: u64, result: host_response::Result) -> PtyHostFrame {
    frame(Kind::Response(HostResponse {
        id,
        result: Some(result),
    }))
}

/// Une connexion : `HostHello` authentifié, place de client unique, relecture,
/// puis requêtes jusqu'à la fermeture.
async fn connection(
    stream: Box<dyn Stream>,
    host: Arc<Host>,
    slot: Arc<Semaphore>,
    token: [u8; 32],
) {
    let (mut reader, mut writer) = tokio::io::split(stream);
    // R14 : délai dépassé, la connexion est fermée sans relire.
    let hello = match timeout(HELLO_TIMEOUT, read_frame::<_, PtyHostFrame>(&mut reader)).await {
        Ok(Ok(Some(PtyHostFrame {
            kind: Some(Kind::Hello(hello)),
        }))) => hello,
        _ => return,
    };
    let refused = if hello.major != PTY_HOST_MAJOR {
        Some(err(
            "unsupported_version",
            format!("version majeure {PTY_HOST_MAJOR} attendue"),
        ))
    } else if !token::matches(&token, &hello.token) {
        Some(err("bad_token", "jeton du pty-host invalide"))
    } else {
        None
    };
    if let Some(refused) = refused {
        tracing::warn!(code = refused.code, "client refusé");
        let _ = write_frame(
            &mut writer,
            &response(0, host_response::Result::Err(refused)),
        )
        .await;
        return;
    }
    let Ok(_permit) = slot.acquire_owned().await else {
        return;
    };

    let (tx, rx) = mpsc::unbounded_channel();
    let _ = tx.send(frame(Kind::Hello(HostHello {
        major: PTY_HOST_MAJOR,
        minor: 0,
        capabilities: CAPABILITIES.iter().map(|&c| c.into()).collect(),
        token: vec![],
    })));
    let sessions: Vec<_> = host.sessions().values().cloned().collect();
    tracing::info!(ptys = sessions.len(), "client attaché");
    for session in sessions {
        session.attach(&tx);
    }
    let writer = tokio::spawn(write_loop(writer, rx));

    while let Ok(Some(PtyHostFrame { kind })) = read_frame(&mut reader).await {
        match kind {
            // Trame d'une version plus récente : ignorée.
            None => {}
            Some(Kind::Request(request)) => {
                // Requête d'une version plus récente : refusée, la connexion reste.
                let Some(method) = request.method else {
                    let unknown = err("unsupported", "requête inconnue");
                    let _ = tx.send(response(request.id, host_response::Result::Err(unknown)));
                    continue;
                };
                let result = handle(&host, request.id, method, &tx)
                    .unwrap_or_else(|e| Some(host_response::Result::Err(e)));
                if let Some(result) = result {
                    let _ = tx.send(response(request.id, result));
                }
            }
            Some(Kind::Ack(ack)) => {
                if let Ok(session) = host.get(&ack.pty_id) {
                    session.ack(ack.offset, ack.exit_seen);
                    host.reap();
                }
            }
            Some(Kind::Ping(ping)) => {
                let _ = tx.send(frame(Kind::Pong(v1::Pong { nonce: ping.nonce })));
            }
            // Trame d'hôte envoyée par le client : protocole rompu.
            Some(_) => break,
        }
    }
    // Le client est parti : les octets restent gardés pour le suivant.
    tracing::info!("client parti");
    writer.abort();
}

/// Traite une requête ; `Ok(None)` si la réponse est déjà partie.
fn handle(
    host: &Host,
    id: u64,
    method: Method,
    tx: &Outbox,
) -> Result<Option<host_response::Result>, v1::Err> {
    let done = || Some(host_response::Result::Done(v1::Done {}));
    match method {
        Method::Spawn(spawn) => {
            if host.sessions().contains_key(&spawn.pty_id) {
                return Err(err("exists", format!("PTY {} déjà présent", spawn.pty_id)));
            }
            let session = session::spawn(&spawn).inspect_err(|e| {
                tracing::warn!(pty_id = spawn.pty_id, code = e.code, "PTY non lancé")
            })?;
            let pid = session.info().pid;
            host.sessions().insert(spawn.pty_id, session.clone());
            // `SpawnOk` avant le premier `Data`.
            let _ = tx.send(response(
                id,
                host_response::Result::Spawned(v1::SpawnOk { pid }),
            ));
            session.attach(tx);
            Ok(None)
        }
        Method::Write(write) => host.get(&write.pty_id)?.write(write.data).map(|()| done()),
        Method::Resize(resize) => host
            .get(&resize.pty_id)?
            .resize(resize.cols, resize.rows)
            .map(|()| done()),
        Method::Kill(kill) => host
            .get(&kill.pty_id)?
            .kill(kill.signal, kill.tree)
            .map(|()| done()),
        #[cfg(unix)]
        Method::Inspect(inspect) => Ok(Some(host_response::Result::Inspected(
            host.get(&inspect.pty_id)?.inspect(),
        ))),
        #[cfg(not(unix))]
        Method::Inspect(_) => Err(err("unsupported", "pty.inspect.v1 non annoncée")),
        Method::List(v1::List {}) => {
            let ptys = host.sessions().values().map(|s| s.info()).collect();
            Ok(Some(host_response::Result::Listed(v1::ListOk { ptys })))
        }
    }
}

/// Écrit les trames de la connexion, équitablement : un PTY qui inonde ne retient ni les réponses ni
/// les octets des autres PTY. Avant chaque trame, la boîte est vidée dans [`Fair`].
async fn write_loop<W: AsyncWrite + Unpin>(
    mut w: WriteHalf<W>,
    mut rx: mpsc::UnboundedReceiver<PtyHostFrame>,
) {
    let mut fair = Fair::default();
    loop {
        while let Ok(frame) = rx.try_recv() {
            fair.push(frame);
        }
        let frame = match fair.next() {
            Some(frame) => frame,
            None => match rx.recv().await {
                Some(frame) => frame,
                None => return,
            },
        };
        if write_frame(&mut w, &frame).await.is_err() {
            return;
        }
    }
}

/// Ordre d'écriture : le contrôle (`HostHello`, réponses, `Pong`) d'abord, puis chaque PTY à son
/// tour, une trame chacun, ses `Data` contigus fusionnés jusqu'à [`CHUNK`]. L'ordre d'un PTY est
/// gardé (`Data` puis `Exit`) ; `SpawnOk`, envoyé avant `attach`, précède ses premiers `Data`. Seuls
/// ces deux ordres sont garantis : toute réponse (`List`, `Done` d'un `Write`, `Resize` ou `Kill`…)
/// peut passer devant des `Data` que son PTY a produits plus tôt. Rien n'en dépend : les accusés
/// sont des offsets d'octets, jamais « ce qui précède telle réponse ».
/// Mémoire : les trames de la boîte, déplacées ; la fusion recopie les octets fusionnés dans la
/// première trame (au plus [`CHUNK`] octets, une réallocation jusqu'à 2 × [`CHUNK`] le temps de son
/// écriture), une seule à la fois : borne de [`Outbox`] inchangée.
#[derive(Default)]
struct Fair {
    control: VecDeque<PtyHostFrame>,
    /// PTY ayant des trames en attente, dans l'ordre de leur tour.
    // ponytail: recherche linéaire, le démon plafonne le nombre de PTY (`terminal_limit`).
    ptys: VecDeque<(String, VecDeque<PtyHostFrame>)>,
}

impl Fair {
    fn push(&mut self, frame: PtyHostFrame) {
        let pty = match &frame.kind {
            Some(Kind::Data(d)) => &d.pty_id,
            Some(Kind::Exit(e)) => &e.pty_id,
            _ => return self.control.push_back(frame),
        };
        match self.ptys.iter_mut().find(|(id, _)| id == pty) {
            Some((_, queue)) => queue.push_back(frame),
            None => self.ptys.push_back((pty.clone(), VecDeque::from([frame]))),
        }
    }

    fn next(&mut self) -> Option<PtyHostFrame> {
        if let Some(frame) = self.control.pop_front() {
            return Some(frame);
        }
        let (id, mut queue) = self.ptys.pop_front()?;
        let mut frame = queue.pop_front()?;
        if let Some(Kind::Data(d)) = &mut frame.kind {
            while let Some(PtyHostFrame {
                kind: Some(Kind::Data(n)),
            }) = queue.front()
                && n.offset == d.offset + d.data.len() as u64
                && d.data.len() + n.data.len() <= CHUNK
            {
                if let Some(PtyHostFrame {
                    kind: Some(Kind::Data(n)),
                }) = queue.pop_front()
                {
                    d.data.extend(n.data);
                }
            }
        }
        if !queue.is_empty() {
            self.ptys.push_back((id, queue));
        }
        Some(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(pty: &str, offset: u64, len: usize) -> PtyHostFrame {
        frame(Kind::Data(v1::Data {
            pty_id: pty.into(),
            offset,
            data: vec![b'x'; len],
        }))
    }

    fn exit(pty: &str) -> PtyHostFrame {
        frame(Kind::Exit(v1::Exit {
            pty_id: pty.into(),
            code: 0,
            signal: 0,
        }))
    }

    fn done(id: u64) -> PtyHostFrame {
        response(id, host_response::Result::Done(v1::Done {}))
    }

    /// `(pty, offset, len)` pour `Data`, `(pty, 0, usize::MAX)` pour `Exit`, `("", id, 0)` sinon.
    fn drain(fair: &mut Fair) -> Vec<(String, u64, usize)> {
        std::iter::from_fn(|| fair.next())
            .map(|f| match f.kind.unwrap() {
                Kind::Data(d) => (d.pty_id, d.offset, d.data.len()),
                Kind::Exit(e) => (e.pty_id, 0, usize::MAX),
                Kind::Response(r) => (String::new(), r.id, 0),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    fn fair(frames: Vec<PtyHostFrame>) -> Fair {
        let mut fair = Fair::default();
        frames.into_iter().for_each(|f| fair.push(f));
        fair
    }

    #[test]
    fn control_never_waits_behind_data() {
        let mut fair = fair(vec![
            data("a", 0, CHUNK),
            data("a", CHUNK as u64, CHUNK),
            done(7),
            data("b", 0, 1),
            done(8),
        ]);
        let order = drain(&mut fair);
        assert_eq!(order[..2], [(String::new(), 7, 0), (String::new(), 8, 0)]);
    }

    #[test]
    fn spawn_ok_precedes_first_data() {
        // `handle` : `SpawnOk` de `b` dans la boîte, puis `attach` de `b` ; `a` inonde déjà.
        let spawned = response(1, host_response::Result::Spawned(v1::SpawnOk { pid: 9 }));
        let mut fair = fair(vec![
            data("a", 0, CHUNK),
            spawned,
            data("b", 0, 3),
            data("a", CHUNK as u64, CHUNK),
        ]);
        let order = drain(&mut fair);
        let spawn_ok = order.iter().position(|o| *o == (String::new(), 1, 0));
        let first_b = order.iter().position(|(p, ..)| p == "b");
        assert!(spawn_ok.unwrap() < first_b.unwrap(), "{order:?}");
    }

    #[test]
    fn exit_never_overtakes_its_data() {
        let mut fair = fair(vec![
            data("a", 0, 10),
            data("a", 10, 10),
            exit("a"),
            data("b", 0, 5),
            exit("b"),
        ]);
        assert_eq!(
            drain(&mut fair),
            [
                ("a".into(), 0, 20),
                ("b".into(), 0, 5),
                ("a".into(), 0, usize::MAX),
                ("b".into(), 0, usize::MAX),
            ]
        );
    }

    #[test]
    fn coalescing_stays_within_one_pty_and_one_chunk() {
        let half = (CHUNK / 2) as u64;
        let mut fair = fair(vec![
            data("a", 0, CHUNK / 2),
            data("b", 0, 1),
            data("a", half, CHUNK / 2),
            data("a", 2 * half, 1),
            data("b", 1, 1),
            // Non contigu : jamais fusionné.
            data("b", 5, 1),
        ]);
        assert_eq!(
            drain(&mut fair),
            [
                ("a".into(), 0, CHUNK),
                ("b".into(), 0, 2),
                ("a".into(), 2 * half, 1),
                ("b".into(), 5, 1),
            ]
        );
    }

    #[test]
    fn quiet_pty_waits_one_frame_per_busy_pty() {
        let mut frames: Vec<_> = (0..100)
            .map(|n| data("a", n * CHUNK as u64, CHUNK))
            .collect();
        frames.push(data("b", 0, 4));
        let mut fair = fair(frames);
        let order = drain(&mut fair);
        assert_eq!(order[1], ("b".into(), 0, 4));
        assert_eq!(order.len(), 101);
    }
}
