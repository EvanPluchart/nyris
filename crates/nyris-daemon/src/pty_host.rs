//! Client du pty-host détaché (socket `pty-host-v1`) : connexion, lancement
//! s'il est absent, requêtes multiplexées et événements des PTY.
//!
//! Le démon ne l'arrête jamais : le pty-host survit aux relances du démon,
//! `kill -9` compris, et le démon suivant retrouve ses PTY (spec §5.1).
//!
//! R14 : `read_frame` et `write_frame` ne sont appelés que par la lectrice et
//! l'écrivain, jamais dans un `select!` ; annuler un appelant ne coupe aucune
//! trame.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use nyris_protocol::v1::{
    self, HostHello, HostRequest, HostResponse, PtyHostFrame, host_request::Method, host_response,
    pty_host_frame::Kind,
};
use nyris_protocol::{FrameError, PTY_HOST_MAJOR, read_frame, write_frame};
use nyris_runtime::client::{self, ClientError};
use nyris_runtime::{Endpoint, Paths, token};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout};

/// Seule capacité dont ce démon se sert.
const BASE: &str = "pty.base.v1";
/// Délai total de [`PtyHostClient::connect_or_launch`].
const START_TIMEOUT: Duration = Duration::from_secs(5);
/// Attente du `HostHello` de l'hôte. Au-delà, un autre client tient la place
/// unique : on abandonne, [`supervise`] réessaie plus tard.
const HELLO_TIMEOUT: Duration = Duration::from_secs(2);
const RETRY_EVERY: Duration = Duration::from_millis(50);
/// Relance au plus à ce rythme (hôte qui meurt au démarrage).
const RELAUNCH_EVERY: Duration = Duration::from_secs(1);
/// Pause de [`supervise`] entre deux connexions, doublée à chaque échec.
const RECONNECT_EVERY: Duration = Duration::from_millis(500);
const RECONNECT_MAX: Duration = Duration::from_secs(10);
/// Trames en attente d'écriture.
const OUTBOX: usize = 64;
/// Événements en attente ; au-delà, la lecture est suspendue (l'hôte garde
/// les octets non accusés).
const EVENTS: usize = 64;

/// `NYRIS_PTY_HOST_BIN` s'il est défini, sinon `nyris-pty-host` à côté de
/// l'exécutable courant.
pub fn default_binary() -> PathBuf {
    if let Some(bin) = std::env::var_os("NYRIS_PTY_HOST_BIN").filter(|v| !v.is_empty()) {
        return bin.into();
    }
    let name = format!("nyris-pty-host{}", std::env::consts::EXE_SUFFIX);
    match std::env::current_exe() {
        Ok(exe) => exe.with_file_name(name),
        Err(_) => name.into(),
    }
}

/// Ce que le pty-host signale, dans l'ordre du fil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PtyEvent {
    /// `offset` : position de `data[0]` dans le flux du PTY.
    Data {
        pty_id: String,
        offset: u64,
        data: Vec<u8>,
    },
    /// Après le dernier `Data`. `code` `None` : PTY disparu de `List`, code
    /// inconnu. `signal` : tué par ce signal.
    Exit {
        pty_id: String,
        code: Option<i32>,
        signal: Option<i32>,
    },
    /// Connexion perdue : plus aucun événement.
    Lost,
}

/// Destinataires des réponses. `open` passe à faux quand la lectrice
/// s'arrête : plus aucune attente n'est ajoutée.
struct Routes {
    open: bool,
    pending: HashMap<u64, oneshot::Sender<host_response::Result>>,
}

/// Connexion authentifiée au pty-host : la place unique de client est à nous
/// tant qu'elle vit. La lâcher la ferme ; le pty-host et ses PTY continuent.
pub struct PtyHostClient {
    capabilities: Vec<String>,
    outbox: mpsc::Sender<PtyHostFrame>,
    routes: Arc<Mutex<Routes>>,
    events: Mutex<Option<mpsc::Receiver<PtyEvent>>>,
    next_id: AtomicU64,
    reader: JoinHandle<()>,
    writer: JoinHandle<()>,
}

impl Drop for PtyHostClient {
    fn drop(&mut self) {
        self.reader.abort();
        self.writer.abort();
    }
}

/// Issue d'une tentative de connexion.
enum Attempt {
    /// Personne n'écoute : lancer le pty-host.
    Absent,
    /// Fenêtre de démarrage : jeton pas encore écrit ou de l'hôte précédent,
    /// hôte retiré entre la connexion et la poignée de main, tube occupé.
    Retry(io::Error),
    Fatal(io::Error),
}

impl PtyHostClient {
    /// Se connecte au pty-host de `paths`, en lançant `bin` détaché s'il est
    /// absent, puis s'authentifie. 5 s au plus en tout, et 2 s au plus
    /// d'attente du `HostHello` (place unique tenue par un autre client).
    pub async fn connect_or_launch(paths: &Paths, bin: &Path) -> io::Result<PtyHostClient> {
        let endpoint = paths.pty_host_endpoint().map_err(io::Error::other)?;
        let deadline = Instant::now() + START_TIMEOUT;
        let mut launched: Option<Instant> = None;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            // R14 : le délai couvre toute la poignée de main ; s'il expire, la
            // connexion est abandonnée avec la lecture en cours.
            let attempt = timeout(left.min(HELLO_TIMEOUT), handshake(&endpoint, paths)).await;
            let last = match attempt {
                Ok(Ok(client)) => return Ok(client),
                Ok(Err(Attempt::Fatal(e))) => return Err(e),
                Ok(Err(Attempt::Absent)) => {
                    // Un second hôte lancé en même temps perd le verrou et sort.
                    if launched.is_none_or(|at| at.elapsed() >= RELAUNCH_EVERY) {
                        client::spawn_detached(paths, bin).map_err(|e| {
                            io::Error::new(e.kind(), format!("{} : {e}", bin.display()))
                        })?;
                        launched = Some(Instant::now());
                    }
                    io::Error::new(io::ErrorKind::NotFound, "pty-host absent")
                }
                Ok(Err(Attempt::Retry(e))) => e,
                Err(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "le pty-host ne répond pas (place de client occupée ?)",
                    ));
                }
            };
            if Instant::now() + RETRY_EVERY >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("pty-host injoignable après 5 s : {last}"),
                ));
            }
            sleep(RETRY_EVERY).await;
        }
    }

    fn start<S>(stream: S, capabilities: Vec<String>) -> PtyHostClient
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let (read_half, write_half) = tokio::io::split(stream);
        let (outbox, rx) = mpsc::channel(OUTBOX);
        let (events_tx, events) = mpsc::channel(EVENTS);
        let routes = Arc::new(Mutex::new(Routes {
            open: true,
            pending: HashMap::new(),
        }));
        PtyHostClient {
            capabilities,
            outbox,
            reader: tokio::spawn(read_loop(read_half, routes.clone(), events_tx)),
            writer: tokio::spawn(write_loop(write_half, rx)),
            routes,
            events: Mutex::new(Some(events)),
            next_id: AtomicU64::new(0),
        }
    }

    /// Capacités annoncées par l'hôte ; `pty.base.v1` en fait toujours partie.
    pub fn capabilities(&self) -> &[String] {
        &self.capabilities
    }

    /// Événements de la connexion, à vider sans relâche : tant que la file est
    /// pleine, plus rien n'est lu, réponses comprises. Seul le premier appel
    /// les reçoit ; les suivants rendent un récepteur déjà fermé.
    pub fn events(&self) -> mpsc::Receiver<PtyEvent> {
        let taken = self.events.lock().unwrap_or_else(|e| e.into_inner()).take();
        taken.unwrap_or_else(|| mpsc::channel(1).1)
    }

    /// Crée un PTY ; rend le pid de l'enfant. Ses `Data` suivent la réponse.
    pub async fn spawn(&self, spawn: v1::Spawn) -> io::Result<u32> {
        match self.request(Method::Spawn(spawn)).await? {
            host_response::Result::Spawned(v1::SpawnOk { pid }) => Ok(pid),
            other => Err(unexpected(other)),
        }
    }

    pub async fn write(&self, pty_id: &str, data: Vec<u8>) -> io::Result<()> {
        let write = v1::Write {
            pty_id: pty_id.into(),
            data,
        };
        self.done(Method::Write(write)).await
    }

    pub async fn resize(&self, pty_id: &str, cols: u32, rows: u32) -> io::Result<()> {
        let resize = v1::Resize {
            pty_id: pty_id.into(),
            cols,
            rows,
        };
        self.done(Method::Resize(resize)).await
    }

    /// `signal` 0 : SIGHUP.
    pub async fn kill(&self, pty_id: &str, signal: i32) -> io::Result<()> {
        let kill = v1::Kill {
            pty_id: pty_id.into(),
            signal,
        };
        self.done(Method::Kill(kill)).await
    }

    pub async fn list(&self) -> io::Result<Vec<v1::PtyInfo>> {
        match self.request(Method::List(v1::List {})).await? {
            host_response::Result::Listed(v1::ListOk { ptys }) => Ok(ptys),
            other => Err(unexpected(other)),
        }
    }

    /// Octets gardés jusqu'à `offset` (exclu). `exit_seen`, avec `offset` à la
    /// fin du flux : `Exit` lu, l'hôte oublie le PTY.
    pub async fn ack(&self, pty_id: &str, offset: u64, exit_seen: bool) -> io::Result<()> {
        let ack = v1::Ack {
            pty_id: pty_id.into(),
            offset,
            exit_seen,
        };
        self.outbox
            .send(frame(Kind::Ack(ack)))
            .await
            .map_err(|_| lost())
    }

    async fn done(&self, method: Method) -> io::Result<()> {
        match self.request(method).await? {
            host_response::Result::Done(v1::Done {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }

    /// Annulable : l'attente d'un appelant parti est retirée avec lui.
    async fn request(&self, method: Method) -> io::Result<host_response::Result> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = oneshot::channel();
        {
            let mut routes = lock(&self.routes);
            if !routes.open {
                return Err(lost());
            }
            routes.pending.insert(id, tx);
        }
        // Retire l'attente à la sortie, appelant annulé compris ; après la
        // réponse, la lectrice l'a déjà retirée.
        let _pending = Pending {
            routes: &self.routes,
            id,
        };
        let request = HostRequest {
            id,
            method: Some(method),
        };
        if self
            .outbox
            .send(frame(Kind::Request(request)))
            .await
            .is_err()
        {
            return Err(lost());
        }
        match rx.await {
            Ok(host_response::Result::Err(e)) => {
                Err(io::Error::other(format!("{} : {}", e.code, e.message)))
            }
            Ok(result) => Ok(result),
            Err(_) => Err(lost()),
        }
    }
}

/// Une tentative : ouverture, jeton relu (l'hôte le recrée à chaque
/// démarrage), `HostHello` échangés.
async fn handshake(endpoint: &Endpoint, paths: &Paths) -> Result<PtyHostClient, Attempt> {
    let mut stream = match client::open(endpoint).await {
        Ok(stream) => stream,
        Err(ClientError::NotRunning) => return Err(Attempt::Absent),
        Err(ClientError::Io(e)) => return Err(Attempt::Retry(e)),
        Err(e) => return Err(Attempt::Fatal(io::Error::other(e))),
    };
    let token = token::read(&paths.pty_host_token_path()).map_err(Attempt::Retry)?;
    let hello = HostHello {
        major: PTY_HOST_MAJOR,
        minor: 0,
        capabilities: vec![BASE.into()],
        token: token.to_vec(),
    };
    write_frame(&mut stream, &frame(Kind::Hello(hello)))
        .await
        .map_err(retry)?;
    match read_frame::<_, PtyHostFrame>(&mut stream)
        .await
        .map_err(retry)?
        .and_then(|f| f.kind)
    {
        Some(Kind::Hello(hello)) if hello.capabilities.iter().any(|c| c == BASE) => {
            Ok(PtyHostClient::start(stream, hello.capabilities))
        }
        Some(Kind::Hello(hello)) => Err(Attempt::Fatal(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("pty-host sans {BASE} : {:?}", hello.capabilities),
        ))),
        // Jeton de l'hôte précédent, lu juste avant que le nouveau publie.
        Some(Kind::Response(HostResponse {
            result: Some(host_response::Result::Err(e)),
            ..
        })) if e.code == "bad_token" => Err(Attempt::Retry(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "jeton du pty-host refusé",
        ))),
        // EOF : hôte retiré (inactivité) entre la connexion et la poignée de main.
        None => Err(Attempt::Retry(io::ErrorKind::UnexpectedEof.into())),
        Some(other) => Err(Attempt::Fatal(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("HostHello attendu : {other:?}"),
        ))),
    }
}

fn retry(e: FrameError) -> Attempt {
    Attempt::Retry(match e {
        FrameError::Io(e) => e,
        e => io::Error::new(io::ErrorKind::InvalidData, e),
    })
}

fn frame(kind: Kind) -> PtyHostFrame {
    PtyHostFrame { kind: Some(kind) }
}

fn lost() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "connexion au pty-host perdue")
}

fn unexpected(result: host_response::Result) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("réponse inattendue du pty-host : {result:?}"),
    )
}

struct Pending<'a> {
    routes: &'a Mutex<Routes>,
    id: u64,
}

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        lock(self.routes).pending.remove(&self.id);
    }
}

fn lock(routes: &Mutex<Routes>) -> MutexGuard<'_, Routes> {
    // Aucune section critique ne panique ; un poison ne laisse rien d'incohérent.
    routes.lock().unwrap_or_else(|e| e.into_inner())
}

async fn read_loop<R>(mut r: R, routes: Arc<Mutex<Routes>>, events: mpsc::Sender<PtyEvent>)
where
    R: AsyncRead + Unpin,
{
    loop {
        let kind = match read_frame::<_, PtyHostFrame>(&mut r).await {
            Ok(Some(frame)) => frame.kind,
            Ok(None) => break,
            Err(e) => {
                tracing::warn!(error = %e, "trame du pty-host invalide");
                break;
            }
        };
        let event = match kind {
            Some(Kind::Response(response)) => {
                // Sans résultat : l'émetteur lâché, l'appelant voit une erreur.
                let tx = lock(&routes).pending.remove(&response.id);
                if let (Some(tx), Some(result)) = (tx, response.result) {
                    let _ = tx.send(result);
                }
                continue;
            }
            Some(Kind::Data(data)) => PtyEvent::Data {
                pty_id: data.pty_id,
                offset: data.offset,
                data: data.data,
            },
            Some(Kind::Exit(exit)) => PtyEvent::Exit {
                pty_id: exit.pty_id,
                code: Some(exit.code),
                signal: (exit.signal != 0).then_some(exit.signal),
            },
            // Trame d'une version plus récente : ignorée.
            None => continue,
            Some(other) => {
                tracing::warn!(?other, "trame inattendue du pty-host");
                break;
            }
        };
        // Attente : un consommateur lent suspend la lecture (contre-pression).
        let _ = events.send(event).await;
    }
    {
        let mut routes = lock(&routes);
        routes.open = false;
        routes.pending.clear();
    }
    let _ = events.send(PtyEvent::Lost).await;
}

async fn write_loop<W>(mut w: W, mut rx: mpsc::Receiver<PtyHostFrame>)
where
    W: AsyncWrite + Unpin,
{
    while let Some(frame) = rx.recv().await {
        if write_frame(&mut w, &frame).await.is_err() {
            return;
        }
    }
}

/// Tient la connexion au pty-host toute la vie du démon : connexion (ou
/// lancement), événements, puis reconnexion en arrière-plan après une perte
/// ou une attente trop longue. `alive` suit la connexion. Annuler la tâche
/// ferme la connexion, jamais le pty-host.
pub async fn supervise(paths: Paths, bin: PathBuf, alive: watch::Sender<bool>) {
    // Fin connue du flux de chaque PTY vu vivant.
    let mut ends = HashMap::new();
    let mut pause = RECONNECT_EVERY;
    loop {
        match PtyHostClient::connect_or_launch(&paths, &bin).await {
            Ok(client) => {
                tracing::info!(capabilities = ?client.capabilities(), "pty-host attaché");
                alive.send_replace(true);
                follow(&client, &mut ends).await;
                alive.send_replace(false);
                tracing::warn!("connexion au pty-host perdue");
                pause = RECONNECT_EVERY;
            }
            Err(e) => {
                tracing::warn!(error = %e, "pty-host injoignable");
                // Binaire absent, hôte qui ne démarre pas : pas de boucle serrée.
                pause = (pause * 2).min(RECONNECT_MAX);
            }
        }
        sleep(pause).await;
    }
}

/// Suit une connexion jusqu'à sa perte. Gestion minimale tant que les
/// sessions de terminal n'existent pas : chaque octet et chaque sortie sont
/// accusés et tracés.
async fn follow(client: &PtyHostClient, ends: &mut HashMap<String, u64>) {
    let mut events = client.events();
    let list = client.list();
    tokio::pin!(list);
    let mut listed = false;
    loop {
        tokio::select! {
            // `List` d'abord : la requête part dès le premier tour, même sous
            // un flot d'événements.
            biased;
            ptys = &mut list, if !listed => {
                listed = true;
                let Ok(ptys) = ptys else { return };
                // Les événements rejoués avant cette réponse sont déjà en
                // file (la lectrice les y a mis avant de la lire) : ils
                // passent avant elle.
                for _ in 0..events.len() {
                    match events.try_recv() {
                        Ok(PtyEvent::Lost) | Err(_) => return,
                        Ok(event) => handle(client, ends, event).await,
                    }
                }
                for pty_id in vanished(ends, &ptys) {
                    let exit = PtyEvent::Exit { pty_id, code: None, signal: None };
                    handle(client, ends, exit).await;
                }
                for pty in ptys {
                    if pty.exited {
                        // Sorti, connu ou non : son `Exit` rejoué a précédé
                        // cette réponse. Sans cet accusé, l'hôte le garde et
                        // ne se retire jamais.
                        let _ = client.ack(&pty.pty_id, pty.next_offset, true).await;
                    } else {
                        let end = ends.entry(pty.pty_id).or_default();
                        *end = (*end).max(pty.next_offset);
                    }
                }
            }
            event = events.recv() => match event {
                Some(PtyEvent::Lost) | None => return,
                Some(event) => handle(client, ends, event).await,
            },
        }
    }
}

async fn handle(client: &PtyHostClient, ends: &mut HashMap<String, u64>, event: PtyEvent) {
    match event {
        PtyEvent::Data {
            pty_id,
            offset,
            data,
        } => {
            // ponytail: octets jetés jusqu'aux sessions de terminal (tâche 6),
            // qui accuseront après écriture au journal.
            let end = offset + data.len() as u64;
            tracing::trace!(pty_id, offset, len = data.len(), "octets du PTY");
            let _ = client.ack(&pty_id, end, false).await;
            let known = ends.entry(pty_id).or_default();
            *known = (*known).max(end);
        }
        PtyEvent::Exit {
            pty_id,
            code,
            signal,
        } => {
            tracing::info!(pty_id, ?code, ?signal, "PTY sorti");
            // Fin inconnue (aucun octet vu) : l'accusé part avec la réponse à `List`.
            if let Some(end) = ends.remove(&pty_id) {
                let _ = client.ack(&pty_id, end, true).await;
            }
        }
        PtyEvent::Lost => {}
    }
}

/// PTY déjà vus, absents de `List` : sortis, code inconnu.
fn vanished(ends: &HashMap<String, u64>, listed: &[v1::PtyInfo]) -> Vec<String> {
    let listed: HashSet<&str> = listed.iter().map(|p| p.pty_id.as_str()).collect();
    ends.keys()
        .filter(|id| !listed.contains(id.as_str()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanished_lists_known_ptys_missing_from_list() {
        let ends = HashMap::from([("a".to_string(), 3), ("b".to_string(), 0)]);
        let listed = [v1::PtyInfo {
            pty_id: "a".into(),
            ..Default::default()
        }];
        assert_eq!(vanished(&ends, &listed), ["b"]);
        assert!(vanished(&HashMap::new(), &listed).is_empty());
    }
}
