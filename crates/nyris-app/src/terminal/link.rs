//! Lien d'une vue au démon : une tâche Tokio, propriétaire du `TerminalStream` (son `Drop` envoie
//! `TerminalDetach` là où tourne un exécuteur) et de la file d'entrée, lâchée avec le [`Link`].
//!
//! Fin de flux : `terminal_list` ; terminal absent → `Forgotten`, sinon `Reattaching` puis réattache
//! (attente 100 ms doublée jusqu'à 2 s), l'instantané neuf arrivant comme un `Update`. Le canal
//! `Inbound` est borné : une vue qui ne lit plus bloque la pompe, qui ne lit plus le flux, et le
//! démon ferme l'abonné lent ; la vue repart alors d'un instantané neuf.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, Task};
use nyris_protocol::v1;
use nyris_runtime::client::{ClientError, Connection, TerminalUpdate};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinSet;

use super::input_queue::{InputQueue, QueuedOp, SendResult};
use super::model::FetchRequest;
use crate::gpui_tokio::{JoinError, Tokio};

/// Places du canal `Inbound` : autant que la file d'un abonné du démon.
pub const INBOUND_CAPACITY: usize = 64;
const REATTACH_FIRST: Duration = Duration::from_millis(100);
const REATTACH_MAX: Duration = Duration::from_secs(2);
/// Attente du PID d'un shell relancé : au-delà de l'attente du pty-host par le démon (5 s), la relance
/// est différée (hôte perdu, lancement refusé) et le terminal n'a pas de shell.
const RELAUNCH_WAIT: Duration = Duration::from_secs(8);
const RELAUNCH_POLL: Duration = Duration::from_millis(100);

/// Vue → démon.
#[derive(Debug, PartialEq)]
pub enum Outbound {
    Input(Vec<u8>),
    Resize(u16, u16),
    Scrollback(FetchRequest),
    ClientInfo(v1::TerminalSetClientInfo),
    Relaunch,
    Clear,
    Reset,
}

/// Démon → vue.
#[derive(Debug)]
pub enum Inbound {
    Update(TerminalUpdate),
    Rows {
        ticket: u64,
        rows: v1::Rows,
    },
    /// Flux fini, terminal encore connu : un instantané neuf suit.
    Reattaching,
    /// Le démon ne connaît plus le terminal.
    Forgotten,
    /// Relance faite, nouveau shell lancé : le bandeau de sortie s'efface.
    Relaunched,
    /// Relance refusée, ou shell jamais lancé (raison, affichée) : le bandeau reste, Entrée la
    /// redemande.
    RelaunchFailed(Option<String>),
}

pub struct Link {
    pub tx: UnboundedSender<Outbound>,
    pub rx: async_channel::Receiver<Inbound>,
    _task: Task<Result<(), JoinError>>,
}

/// S'attache à `terminal_id` à la taille (0, 0) : jamais pilote à l'attache, seule la vue focalisée
/// envoie sa taille (`Outbound::Resize`).
pub fn spawn_link(conn: Arc<Connection>, terminal_id: String, cx: &App) -> Link {
    let (tx, out_rx) = unbounded_channel();
    let (in_tx, rx) = async_channel::bounded(INBOUND_CAPACITY);
    let task = Tokio::spawn(cx, run(conn, terminal_id, out_rx, in_tx));
    Link {
        tx,
        rx,
        _task: task,
    }
}

/// Lien sans démon : la vue d'un côté, le test de l'autre.
#[cfg(test)]
pub fn test_link() -> (
    Link,
    UnboundedReceiver<Outbound>,
    async_channel::Sender<Inbound>,
) {
    let (tx, out_rx) = unbounded_channel();
    let (in_tx, rx) = async_channel::bounded(INBOUND_CAPACITY);
    let link = Link {
        tx,
        rx,
        _task: Task::ready(Ok(())),
    };
    (link, out_rx, in_tx)
}

async fn run(
    conn: Arc<Connection>,
    id: String,
    out_rx: UnboundedReceiver<Outbound>,
    in_tx: async_channel::Sender<Inbound>,
) {
    // Connexion fermée : plus rien à réessayer. L'espace de travail l'apprend par la coquille (même
    // connexion) et rattache ses vues à la suivante.
    tokio::select! {
        _ = conn.closed() => tracing::debug!("{id} : connexion fermée, lien arrêté"),
        _ = async {
            tokio::join!(
                pump(&conn, &id, in_tx.clone()),
                commands(&conn, &id, out_rx, in_tx),
            )
        } => {}
    }
}

/// Flux → vue. Bloquée sur un canal plein, elle ne lit plus le flux : le démon ferme alors l'abonné.
async fn pump(conn: &Connection, id: &str, in_tx: async_channel::Sender<Inbound>) {
    let mut wait = REATTACH_FIRST;
    loop {
        if let Ok(mut stream) = conn.terminal_attach(id, 0, 0).await {
            wait = REATTACH_FIRST;
            while let Some(update) = stream.next().await {
                if in_tx.send(Inbound::Update(update)).await.is_err() {
                    return;
                }
            }
        }
        if let Ok(list) = conn.terminal_list().await
            && !list.iter().any(|t| t.terminal_id == id)
        {
            let _ = in_tx.send(Inbound::Forgotten).await;
            return;
        }
        if in_tx.send(Inbound::Reattaching).await.is_err() {
            return;
        }
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(REATTACH_MAX);
    }
}

/// Vue → démon. Entrées, tailles, relances, effacements et réinitialisations passent par la file
/// (une requête en vol) ; les autres requêtes partent à part. `JoinSet` : toutes s'arrêtent avec le lien.
async fn commands(
    conn: &Arc<Connection>,
    id: &str,
    mut out_rx: UnboundedReceiver<Outbound>,
    in_tx: async_channel::Sender<Inbound>,
) {
    let mut queue = InputQueue::default();
    // La requête en vol de la file (une au plus), et les autres.
    let mut sending: JoinSet<SendResult> = JoinSet::new();
    let mut tasks: JoinSet<()> = JoinSet::new();
    loop {
        let delay = queue.delay();
        if let Some(op) = queue.next_request() {
            let (conn, id, in_tx) = (conn.clone(), id.to_owned(), in_tx.clone());
            sending.spawn(async move {
                if let Some(delay) = delay {
                    tokio::time::sleep(delay).await;
                }
                match op {
                    QueuedOp::Input(bytes) => classify(conn.terminal_input(&id, &bytes).await),
                    QueuedOp::Resize(cols, rows) => {
                        classify(conn.terminal_resize(&id, cols, rows).await)
                    }
                    QueuedOp::Relaunch => relaunch(&conn, &id, &in_tx).await,
                    QueuedOp::Clear => classify(conn.terminal_clear(&id).await),
                    QueuedOp::Reset => classify(conn.terminal_reset(&id).await),
                }
            });
        }
        tokio::select! {
            msg = out_rx.recv() => match msg {
                None => return,
                Some(msg) => request(msg, conn, id, &in_tx, &mut queue, &mut tasks),
            },
            // Tâche paniquée : traitée comme une connexion perdue, la file ne reste pas bloquée.
            Some(done) = sending.join_next(), if !sending.is_empty() => {
                queue.on_result(done.unwrap_or(SendResult::Failed));
            }
            Some(_) = tasks.join_next(), if !tasks.is_empty() => {}
        }
    }
}

fn request(
    msg: Outbound,
    conn: &Arc<Connection>,
    id: &str,
    in_tx: &async_channel::Sender<Inbound>,
    queue: &mut InputQueue,
    tasks: &mut JoinSet<()>,
) {
    let (conn, id, in_tx) = (conn.clone(), id.to_owned(), in_tx.clone());
    match msg {
        Outbound::Input(bytes) => queue.push(QueuedOp::Input(bytes)),
        // Jamais de taille vide (le démon la refuserait, la vue ne l'envoie pas).
        Outbound::Resize(cols, rows) if cols > 0 && rows > 0 => {
            queue.push(QueuedOp::Resize(cols, rows))
        }
        Outbound::Resize(..) => {}
        Outbound::Scrollback(req) => {
            tasks.spawn(async move {
                // ponytail: une page en échec laisse le modèle attendre ; la réattache (instantané
                // neuf) le remet à zéro.
                match conn.terminal_scrollback(&id, req.start, req.count).await {
                    Ok(rows) => {
                        let ticket = req.ticket;
                        let _ = in_tx.send(Inbound::Rows { ticket, rows }).await;
                    }
                    Err(e) => tracing::warn!("historique de {id} : {e}"),
                }
            });
        }
        Outbound::ClientInfo(info) => {
            tasks.spawn(async move {
                if let Err(e) = conn.terminal_set_client_info(info).await {
                    tracing::warn!("palette du client : {e}");
                }
            });
        }
        // Dans la file : les octets tapés après partent derrière elle.
        Outbound::Relaunch => queue.push(QueuedOp::Relaunch),
        // Dans la file aussi : frappes d'avant effacées avec l'écran, celles d'après sur l'écran neuf.
        Outbound::Clear => queue.push(QueuedOp::Clear),
        Outbound::Reset => queue.push(QueuedOp::Reset),
    }
}

/// Relance, puis la vue l'apprend (bandeau effacé, ou Entrée de nouveau disponible). Requête
/// acceptée ne veut pas dire shell lancé : la relance reste en vol (les frappes attendent derrière)
/// jusqu'à ce que le nouveau shell ait un PID.
async fn relaunch(
    conn: &Connection,
    id: &str,
    in_tx: &async_channel::Sender<Inbound>,
) -> SendResult {
    let accepted = match conn.terminal_relaunch(id).await {
        // Relancé par un autre client entre-temps : vivant, comme voulu.
        Err(ClientError::Daemon(e)) if e.code == "not_exited" => Ok(()),
        r => r,
    };
    let (result, error) = match accepted {
        Ok(()) => started(conn, id).await,
        Err(e) => {
            tracing::warn!("relance de {id} : {e}");
            let error = e.to_string();
            (classify(Err(e)), Some(error))
        }
    };
    let msg = match result {
        SendResult::Ok => Inbound::Relaunched,
        SendResult::Busy => return result,
        SendResult::Exited | SendResult::Failed => Inbound::RelaunchFailed(error),
    };
    let _ = in_tx.send(msg).await;
    result
}

/// Attend le PID du shell relancé (le démon n'annonce ni le lancement ni son report).
// ponytail: `terminal_list` relu toutes les 100 ms pendant au plus 8 s ; un événement du démon
// (shell relancé, relance différée) l'éviterait.
pub(crate) async fn started(conn: &Connection, id: &str) -> (SendResult, Option<String>) {
    let deadline = Instant::now() + RELAUNCH_WAIT;
    loop {
        match conn.terminal_list().await {
            Err(e) => return (SendResult::Failed, Some(e.to_string())),
            Ok(list) => {
                if let Some(result) = relaunch_state(&list, id) {
                    return (result, None);
                }
            }
        }
        if Instant::now() >= deadline {
            tracing::warn!("{id} : shell relancé toujours sans PID");
            return (SendResult::Failed, Some("le shell n'a pas démarré".into()));
        }
        tokio::time::sleep(RELAUNCH_POLL).await;
    }
}

/// Où en est un terminal dont la relance a été acceptée ; `None` : shell pas encore lancé.
fn relaunch_state(list: &[v1::TerminalInfo], id: &str) -> Option<SendResult> {
    match list.iter().find(|t| t.terminal_id == id) {
        // Oublié : le flux le dira (`Forgotten`).
        None => Some(SendResult::Failed),
        // Lancé, déjà sorti : le bandeau reste, l'événement de sortie donne le code.
        Some(t) if t.exited => Some(SendResult::Exited),
        Some(t) if t.pid != 0 => Some(SendResult::Ok),
        Some(_) => None,
    }
}

fn classify(r: Result<(), ClientError>) -> SendResult {
    match r {
        Ok(()) => SendResult::Ok,
        // `starting` : relance demandée pendant la création du shell, renvoyée comme après `busy`.
        Err(ClientError::Daemon(e)) if e.code == "busy" || e.code == "starting" => SendResult::Busy,
        Err(ClientError::Daemon(e)) if e.code == "exited" => SendResult::Exited,
        Err(_) => SendResult::Failed,
    }
}

#[cfg(test)]
mod state_tests {
    use super::*;

    fn info(pid: u32, exited: bool) -> v1::TerminalInfo {
        v1::TerminalInfo {
            terminal_id: "t".into(),
            pid,
            exited,
            ..Default::default()
        }
    }

    /// PID 0 sans sortie : relance en attente, ou différée (hôte perdu, lancement refusé) ; la vue
    /// n'annonce un shell vivant qu'une fois son PID connu.
    #[test]
    fn relaunch_waits_for_a_pid() {
        assert_eq!(relaunch_state(&[info(0, false)], "t"), None);
        assert_eq!(
            relaunch_state(&[info(42, false)], "t"),
            Some(SendResult::Ok)
        );
        assert_eq!(
            relaunch_state(&[info(42, true)], "t"),
            Some(SendResult::Exited)
        );
        assert_eq!(relaunch_state(&[], "t"), Some(SendResult::Failed));
    }

    /// Relance pendant la création du shell (`starting`) : renvoyée comme après `busy`.
    #[test]
    fn starting_is_retried_like_busy() {
        let daemon = |code: &str| {
            Err(ClientError::Daemon(v1::Error {
                code: code.into(),
                message: String::new(),
            }))
        };
        assert_eq!(classify(daemon("starting")), SendResult::Busy);
        assert_eq!(classify(daemon("busy")), SendResult::Busy);
        assert_eq!(classify(daemon("not_found")), SendResult::Failed);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::terminal::model::ScreenModel;
    use crate::test_support::Daemon;

    const WAIT: Duration = Duration::from_secs(15);

    struct Harness {
        tx: UnboundedSender<Outbound>,
        rx: async_channel::Receiver<Inbound>,
        model: ScreenModel,
        id: String,
        conn: Arc<Connection>,
        task: tokio::task::JoinHandle<()>,
    }

    impl Harness {
        async fn start(daemon: &Daemon) -> Harness {
            let conn = daemon.connect().await;
            let id = conn
                .terminal_create(v1::TerminalCreate::default())
                .await
                .unwrap();
            let (tx, out_rx) = unbounded_channel();
            let (in_tx, rx) = async_channel::bounded(INBOUND_CAPACITY);
            let task = tokio::spawn(run(conn.clone(), id.clone(), out_rx, in_tx));
            Harness {
                tx,
                rx,
                model: ScreenModel::from_snapshot(&v1::TerminalSnapshot::default()),
                id,
                conn,
                task,
            }
        }

        /// Message suivant, appliqué au modèle comme le fait la vue.
        async fn next(&mut self) -> Inbound {
            let msg = tokio::time::timeout(WAIT, self.rx.recv())
                .await
                .expect("rien du lien")
                .expect("lien fermé");
            match &msg {
                Inbound::Update(TerminalUpdate::Snapshot(s)) => {
                    self.model = ScreenModel::from_snapshot(s);
                }
                Inbound::Update(TerminalUpdate::Frame(f)) => {
                    if let Some(fetch) = self.model.apply_frame(f).fetch {
                        self.tx.send(Outbound::Scrollback(fetch)).unwrap();
                    }
                }
                _ => {}
            }
            msg
        }

        /// Attend l'invite (dernière ligne non vide finissant par `$`, `#`, `%` ou `>`) : une frappe
        /// envoyée avant est renvoyée en écho avant elle, et sa sortie partage la ligne de l'invite
        /// (`$ hi` sous dash).
        async fn ready(&mut self) {
            let deadline = Instant::now() + WAIT;
            loop {
                let text = self.model.visible_text();
                let last = text.iter().rfind(|l| !l.is_empty());
                if last.is_some_and(|l| l.ends_with(['$', '#', '%', '>'])) {
                    return;
                }
                assert!(Instant::now() < deadline, "invite pas vue : {last:?}");
                self.next().await;
            }
        }

        async fn until_text(&mut self, line: &str) {
            let deadline = Instant::now() + WAIT;
            while !self.model.visible_text().iter().any(|l| l == line) {
                assert!(Instant::now() < deadline, "« {line} » jamais affiché");
                self.next().await;
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn link_echo_roundtrip() {
        let Some(daemon) = Daemon::start().await else {
            return;
        };
        let mut h = Harness::start(&daemon).await;
        h.ready().await;
        h.tx.send(Outbound::Input(b"echo hi\r".to_vec())).unwrap();
        h.until_text("hi").await;
        h.task.abort();
    }

    /// Pendant `yes`, la vue ne lit plus : le démon ferme l'abonné lent, le lien annonce
    /// `Reattaching` puis un instantané neuf arrive ; le modèle reste cohérent.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn lagging_stream_reattaches() {
        let Some(daemon) = Daemon::start().await else {
            return;
        };
        let mut h = Harness::start(&daemon).await;
        h.ready().await;
        // Un second abonné, lu sans cesse, compte les images que le démon produit.
        let observer = daemon.connect().await;
        let mut watch = observer.terminal_attach(&h.id, 0, 0).await.unwrap();
        let frames = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = frames.clone();
        let counter = tokio::spawn(async move {
            while let Some(update) = watch.next().await {
                if let TerminalUpdate::Frame(_) = update {
                    counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
        });
        let seen = || frames.load(std::sync::atomic::Ordering::Relaxed);
        h.tx.send(Outbound::Input(b"yes\r".to_vec())).unwrap();
        // La vue ne lit plus : le canal se remplit, la pompe cesse de lire le flux.
        let deadline = Instant::now() + WAIT;
        while h.rx.len() < INBOUND_CAPACITY {
            assert!(Instant::now() < deadline, "canal jamais plein");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // Ensuite, la file du flux (64) déborde : l'abonné lent est fermé. Attendre que le démon
        // ait produit quatre fois plus d'images, vues par un abonné qui suit, et non un temps fixe
        // (sous charge, le démon en produit moins par seconde).
        let start = seen();
        while seen() < start + 4 * INBOUND_CAPACITY {
            assert!(
                Instant::now() < deadline,
                "le démon ne produit plus d'images"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        counter.abort();
        let deadline = Instant::now() + WAIT;
        while !matches!(h.next().await, Inbound::Reattaching) {
            assert!(Instant::now() < deadline, "jamais de réattache");
        }
        loop {
            assert!(
                Instant::now() < deadline,
                "pas d'instantané après la réattache"
            );
            if let Inbound::Update(TerminalUpdate::Snapshot(_)) = h.next().await {
                break;
            }
        }
        // Encore quelques images sur l'instantané neuf : rien ne panique, l'écran montre `yes`.
        for _ in 0..5 {
            h.next().await;
        }
        assert_eq!(h.model.viewport().len(), usize::from(h.model.lines));
        h.until_text("y").await;
        h.tx.send(Outbound::Input(vec![3])).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        h.task.abort();
    }

    /// Entrée sur le bandeau puis frappe aussitôt : la frappe part derrière la relance et atteint le
    /// nouveau shell (le démon répond `busy` tant qu'il n'est pas lancé).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn keys_typed_after_relaunch_reach_the_new_shell() {
        let Some(daemon) = Daemon::start().await else {
            return;
        };
        let mut h = Harness::start(&daemon).await;
        h.ready().await;
        h.tx.send(Outbound::Input(b"exit\r".to_vec())).unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            let list = h.conn.terminal_list().await.unwrap();
            if list.iter().any(|t| t.terminal_id == h.id && t.exited) {
                break;
            }
            assert!(Instant::now() < deadline, "le shell ne sort pas");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        h.tx.send(Outbound::Relaunch).unwrap();
        // Tapé avant l'invite du nouveau shell, exprès : son écho précède l'invite et la sortie la
        // suit sur sa ligne sous dash (« $ apres »). `ap""res` : l'écho ne contient pas « apres ».
        h.tx.send(Outbound::Input(b"echo ap\"\"res\r".to_vec()))
            .unwrap();
        let deadline = Instant::now() + WAIT;
        while !h.model.visible_text().iter().any(|l| l.ends_with("apres")) {
            assert!(Instant::now() < deadline, "« apres » jamais affiché");
            h.next().await;
        }
        h.task.abort();
    }

    /// Démon arrêté : le lien s'arrête au lieu de réessayer sans fin sur une connexion morte.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn link_stops_when_connection_closes() {
        let Some(mut daemon) = Daemon::start().await else {
            return;
        };
        let mut h = Harness::start(&daemon).await;
        h.ready().await;
        daemon.stop_daemon();
        tokio::time::timeout(WAIT, &mut h.task)
            .await
            .expect("lien toujours actif")
            .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn forgotten_terminal_reports_forgotten() {
        let Some(daemon) = Daemon::start().await else {
            return;
        };
        let mut h = Harness::start(&daemon).await;
        h.ready().await;
        h.tx.send(Outbound::Input(b"exit\r".to_vec())).unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            let list = h.conn.terminal_list().await.unwrap();
            if list.iter().any(|t| t.terminal_id == h.id && t.exited) {
                break;
            }
            assert!(Instant::now() < deadline, "le shell ne sort pas");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // Déjà sorti : le terminal est oublié.
        h.conn.terminal_kill(&h.id).await.unwrap();
        while !matches!(h.next().await, Inbound::Forgotten) {
            assert!(Instant::now() < deadline, "jamais « oublié »");
        }
        h.task.abort();
    }
}
