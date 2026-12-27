//! Démultiplexage d'une connexion au démon : une tâche lectrice et une tâche
//! écrivain par connexion. Réponses routées par `id`, flux par `stream_id`,
//! événements diffusés.
//!
//! R14 : `read_frame` et `write_frame` ne sont pas annulables en cours de trame.
//! Seules ces deux tâches les appellent, jamais dans un `select!` ; annuler un
//! appelant (`request`, `closed`) ne coupe donc aucune trame.

use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use nyris_protocol::v1::{self, Envelope, envelope::Kind, request::Method, response};
use nyris_protocol::{FrameError, read_frame, write_frame};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt as _};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use crate::client::{ClientError, ClosedReason};

/// Trames en attente d'écriture.
const OUTBOX: usize = 64;
/// Événements gardés pour un abonné lent avant `Lagged`.
const EVENTS: usize = 64;
/// Trames gardées par flux ; au-delà, le flux est fermé (voir `subscribe`).
const STREAM_BUFFER: usize = 64;

/// Destinataires des trames entrantes. `open` passe à faux quand la lectrice
/// s'arrête : plus aucune entrée n'est ajoutée, les attentes échouent.
#[derive(Debug)]
struct Routes {
    open: bool,
    pending: HashMap<u64, oneshot::Sender<Option<response::Result>>>,
    streams: HashMap<u64, mpsc::Sender<v1::StreamData>>,
}

#[derive(Debug)]
pub(crate) struct Mux {
    outbox: mpsc::Sender<Envelope>,
    routes: Arc<Mutex<Routes>>,
    events: broadcast::Sender<v1::Event>,
    closed: watch::Receiver<Option<ClosedReason>>,
    next_id: AtomicU64,
    reader: JoinHandle<()>,
    writer: JoinHandle<()>,
}

/// Lâcher la connexion la ferme : les deux tâches s'arrêtent avec elle.
impl Drop for Mux {
    fn drop(&mut self) {
        self.reader.abort();
        self.writer.abort();
    }
}

impl Mux {
    /// Démarre la lectrice et l'écrivain sur `stream`, poignée de main faite.
    pub(crate) fn start<S>(stream: S) -> Mux
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let (read_half, write_half) = tokio::io::split(stream);
        let (outbox, rx) = mpsc::channel(OUTBOX);
        let routes = Arc::new(Mutex::new(Routes {
            open: true,
            pending: HashMap::new(),
            streams: HashMap::new(),
        }));
        let (events, _) = broadcast::channel(EVENTS);
        let (closed_tx, closed) = watch::channel(None);
        let closed_tx = Arc::new(closed_tx);
        let reader = tokio::spawn(read_loop(
            read_half,
            routes.clone(),
            events.clone(),
            closed_tx.clone(),
            Detacher {
                outbox: outbox.clone(),
                routes: routes.clone(),
            },
        ));
        let writer = tokio::spawn(write_loop(write_half, rx, routes.clone(), closed_tx));
        Mux {
            outbox,
            routes,
            events,
            closed,
            next_id: AtomicU64::new(0),
            reader,
            writer,
        }
    }

    pub(crate) async fn request(&self, method: Method) -> Result<response::Result, ClientError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = oneshot::channel();
        {
            let mut routes = lock(&self.routes);
            if !routes.open {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
            }
            routes.pending.insert(id, tx);
        }
        let request = Kind::Request(v1::Request {
            id,
            method: Some(method),
        });
        let sent = self.outbox.send(Envelope {
            kind: Some(request),
        });
        if sent.await.is_err() {
            lock(&self.routes).pending.remove(&id);
            return Err(io::Error::from(io::ErrorKind::BrokenPipe).into());
        }
        // Appelant annulé : l'entrée reste jusqu'à la réponse, jetée à l'arrivée.
        match rx.await {
            Ok(Some(response::Result::Error(e))) => Err(ClientError::Daemon(e)),
            Ok(Some(result)) => Ok(result),
            Ok(None) => Err(ClientError::Protocol("réponse vide".into())),
            Err(_) => Err(io::Error::from(io::ErrorKind::UnexpectedEof).into()),
        }
    }

    pub(crate) fn events(&self) -> broadcast::Receiver<v1::Event> {
        self.events.subscribe()
    }

    /// Les trames d'un flux sans abonné sont jetées : s'abonner avant qu'elles
    /// n'arrivent. Un nouvel abonnement au même flux remplace le précédent.
    ///
    /// La lectrice n'attend jamais un abonné : s'il laisse `STREAM_BUFFER`
    /// trames en attente, son flux est fermé (`recv` rend `None` une fois la
    /// file vidée) et les suivantes sont jetées. L'abonné se réattache alors
    /// pour repartir d'un instantané neuf.
    pub(crate) fn subscribe(&self, stream_id: u64) -> mpsc::Receiver<v1::StreamData> {
        let (tx, rx) = mpsc::channel(STREAM_BUFFER);
        let mut routes = lock(&self.routes);
        // Connexion fermée : `tx` lâché ici, `recv` rend `None` aussitôt.
        if routes.open {
            routes.streams.insert(stream_id, tx);
        }
        rx
    }

    pub(crate) fn detacher(&self) -> Detacher {
        Detacher {
            outbox: self.outbox.clone(),
            routes: self.routes.clone(),
        }
    }

    pub(crate) async fn closed(&self) -> ClosedReason {
        let mut closed = self.closed.clone();
        match closed.wait_for(Option::is_some).await {
            Ok(reason) => reason.clone().unwrap_or(ClosedReason::Eof),
            Err(_) => ClosedReason::Eof,
        }
    }

    /// Attend la fin de la lectrice : EOF ou erreur.
    pub(crate) async fn finished(&mut self) {
        let _ = (&mut self.reader).await;
    }
}

/// Arrête un flux sans attendre : plus de destinataire ici, et `TerminalDetach` au démon (`id` 0,
/// réponse jetée à l'arrivée).
#[derive(Debug)]
pub(crate) struct Detacher {
    outbox: mpsc::Sender<Envelope>,
    routes: Arc<Mutex<Routes>>,
}

impl Detacher {
    pub(crate) fn detach(&self, stream_id: u64) {
        lock(&self.routes).streams.remove(&stream_id);
        let detach = Envelope {
            kind: Some(Kind::Request(v1::Request {
                id: 0,
                method: Some(Method::TerminalDetach(v1::TerminalDetach { stream_id })),
            })),
        };
        // File pleine : envoyé dès qu'une place se libère, si un exécuteur tourne ici.
        if let Err(mpsc::error::TrySendError::Full(detach)) = self.outbox.try_send(detach)
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let outbox = self.outbox.clone();
            runtime.spawn(async move { outbox.send(detach).await });
        }
    }
}

fn lock(routes: &Mutex<Routes>) -> MutexGuard<'_, Routes> {
    // Aucune section critique ne panique ; un poison ne laisse rien d'incohérent.
    routes.lock().unwrap_or_else(|e| e.into_inner())
}

async fn read_loop<R>(
    mut r: R,
    routes: Arc<Mutex<Routes>>,
    events: broadcast::Sender<v1::Event>,
    closed: Arc<watch::Sender<Option<ClosedReason>>>,
    detacher: Detacher,
) where
    R: AsyncRead + Unpin,
{
    let reason = loop {
        let kind = match read_frame::<_, Envelope>(&mut r).await {
            Ok(Some(envelope)) => envelope.kind,
            Ok(None) | Err(FrameError::Truncated) => break ClosedReason::Eof,
            Err(e) => break ClosedReason::Error(e.to_string()),
        };
        match kind {
            Some(Kind::Response(response)) => {
                // Pas d'attente : appelant annulé, la réponse est jetée.
                if let Some(tx) = lock(&routes).pending.remove(&response.id) {
                    let _ = tx.send(response.result);
                }
            }
            Some(Kind::Event(event)) => {
                if matches!(event.kind, Some(v1::event::Kind::ShuttingDown(_))) {
                    closed.send_replace(Some(ClosedReason::ShuttingDown));
                }
                let _ = events.send(event);
            }
            Some(Kind::StreamData(data)) => {
                let id = data.stream_id;
                let Some(tx) = lock(&routes).streams.get(&id).cloned() else {
                    continue;
                };
                // La lectrice n'attend jamais : abonné plein ou parti, son flux
                // est fermé (`recv` rend `None` une fois vidé) et le démon cesse de l'envoyer.
                if tx.try_send(data).is_err() {
                    let current = lock(&routes)
                        .streams
                        .get(&id)
                        .is_some_and(|s| s.same_channel(&tx));
                    if current {
                        detacher.detach(id);
                    }
                }
            }
            None => {}
            Some(other) => break ClosedReason::Error(format!("trame inattendue : {other:?}")),
        }
    };
    close(&routes, &closed, reason);
}

/// La connexion est finie : plus aucune attente, `closed` dit pourquoi (le lien se reconnecte).
/// `ShuttingDown` reçu avant reste la raison.
fn close(
    routes: &Mutex<Routes>,
    closed: &watch::Sender<Option<ClosedReason>>,
    reason: ClosedReason,
) {
    {
        let mut routes = lock(routes);
        routes.open = false;
        routes.pending.clear();
        routes.streams.clear();
    }
    closed.send_if_modified(|current| {
        current.is_none() && {
            *current = Some(reason);
            true
        }
    });
}

/// Une écriture refusée (trame trop grosse) ou en échec ferme la connexion, côté écriture du socket
/// compris : jamais un écrivain mort sur une lectrice vivante, que personne ne verrait.
async fn write_loop<W>(
    mut w: W,
    mut rx: mpsc::Receiver<Envelope>,
    routes: Arc<Mutex<Routes>>,
    closed: Arc<watch::Sender<Option<ClosedReason>>>,
) where
    W: AsyncWrite + Unpin,
{
    while let Some(envelope) = rx.recv().await {
        if let Err(e) = write_frame(&mut w, &envelope).await {
            close(&routes, &closed, ClosedReason::Error(e.to_string()));
            // Le démon voit la fin du flux tout de suite, sans attendre le départ du dernier
            // `Arc<Connection>` qui lâcherait le socket.
            let _ = w.shutdown().await;
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// T9 tour 5 : l'écrivain qui ferme la connexion ferme aussi son côté du socket : le démon voit la
    /// fin du flux (EOF) tout de suite, sans attendre que le dernier `Arc<Connection>` parte.
    #[test]
    fn closed_writer_gives_the_daemon_an_eof() {
        use tokio::io::AsyncReadExt as _;
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let (ours, mut daemon) = tokio::io::duplex(1 << 16);
                let mux = Mux::start(ours);
                let big = Method::TerminalInput(v1::TerminalInput {
                    terminal_id: "t".into(),
                    data: vec![b'x'; nyris_protocol::MAX_FRAME_LEN + 1],
                });
                let wait = Duration::from_secs(5);
                let _ = tokio::time::timeout(wait, mux.request(big)).await;
                let reason = tokio::time::timeout(wait, mux.closed()).await;
                assert!(matches!(reason, Ok(ClosedReason::Error(_))), "{reason:?}");
                // Le `Mux` vit encore : seul l'écrivain a fermé.
                let mut byte = [0u8; 1];
                let read = tokio::time::timeout(wait, daemon.read(&mut byte)).await;
                assert!(matches!(read, Ok(Ok(0))), "EOF attendu : {read:?}");
                drop(mux);
            });
    }

    /// Une trame au-delà de `MAX_FRAME_LEN` : la requête échoue, la connexion se ferme (`closed`
    /// rend une erreur, le lien se reconnecte) et les requêtes suivantes échouent tout de suite,
    /// jamais une écriture muette.
    #[test]
    fn oversized_frame_closes_connection() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let (ours, _daemon) = tokio::io::duplex(1 << 16);
                let mux = Mux::start(ours);
                let big = Method::TerminalInput(v1::TerminalInput {
                    terminal_id: "t".into(),
                    data: vec![b'x'; nyris_protocol::MAX_FRAME_LEN + 1],
                });
                let wait = Duration::from_secs(5);
                let sent = tokio::time::timeout(wait, mux.request(big)).await;
                assert!(matches!(sent, Ok(Err(_))), "{sent:?}");
                let reason = tokio::time::timeout(wait, mux.closed()).await;
                assert!(matches!(reason, Ok(ClosedReason::Error(_))), "{reason:?}");
                let next = Method::TerminalInput(v1::TerminalInput::default());
                let next = tokio::time::timeout(wait, mux.request(next)).await;
                assert!(matches!(next, Ok(Err(_))), "{next:?}");
            });
    }
}
