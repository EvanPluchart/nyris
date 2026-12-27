//! Lien d'une vue au démon : une tâche Tokio, propriétaire du `TerminalStream` (son `Drop` envoie
//! `TerminalDetach` là où tourne un exécuteur) et de la file d'entrée, lâchée avec le [`Link`].
//!
//! Fin de flux : `terminal_list` ; terminal absent → `Forgotten`, sinon `Reattaching` puis réattache
//! (attente 100 ms doublée jusqu'à 2 s), l'instantané neuf arrivant comme un `Update`. Le canal
//! `Inbound` est borné : une vue qui ne lit plus bloque la pompe, qui ne lit plus le flux, et le
//! démon ferme l'abonné lent ; la vue repart alors d'un instantané neuf.

use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Task};
use nyris_protocol::v1;
use nyris_runtime::client::{ClientError, Connection, TerminalUpdate};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinSet;
use tokio::time::Instant;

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
/// Page d'historique en échec : redemandée après ce délai, `SCROLLBACK_RETRIES` fois au plus, puis
/// `Inbound::RowsFailed` (le modèle ne redemande pas de lui-même).
const SCROLLBACK_RETRY: Duration = Duration::from_millis(500);
const SCROLLBACK_RETRIES: u32 = 3;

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
    /// Marque derrière un envoi : `Inbound::Delivered` quand les octets d'avant ont reçu leur accusé.
    Mark(u64),
    /// Recherche dans l'écran et l'historique ; une seule en vol par vue (sa réponse est
    /// `Inbound::Search`, sans ticket : l'ordre suit celui des envois).
    Search(SearchQuery),
}

#[derive(Debug, PartialEq)]
pub struct SearchQuery {
    pub query: String,
    pub regex: bool,
    pub case_sensitive: bool,
}

/// Démon → vue.
#[derive(Debug)]
pub enum Inbound {
    Update(TerminalUpdate),
    Rows {
        ticket: u64,
        rows: v1::Rows,
    },
    /// Page d'historique toujours en échec après les nouveaux essais du lien.
    RowsFailed {
        ticket: u64,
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
    /// Accusé de `Outbound::Mark` : `ok` faux si une entrée d'avant s'est perdue.
    Delivered {
        ticket: u64,
        ok: bool,
    },
    /// Réponse à `Outbound::Search` ; l'erreur est le message affiché par la barre.
    Search(Result<v1::SearchResult, String>),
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
            if let QueuedOp::Mark(ticket) = op {
                let ok = queue.delivered();
                if in_tx.send(Inbound::Delivered { ticket, ok }).await.is_err() {
                    return;
                }
                continue;
            }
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
                    QueuedOp::Mark(_) => unreachable!("marque passée sans requête"),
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
                let got =
                    fetch_with_retry(|| conn.terminal_scrollback(&id, req.start, req.count)).await;
                if let Err(e) = &got {
                    tracing::warn!("historique de {id} : {e}");
                }
                let _ = in_tx.send(rows_reply(req.ticket, got)).await;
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
        Outbound::Mark(ticket) => queue.push(QueuedOp::Mark(ticket)),
        Outbound::Search(q) => {
            tasks.spawn(async move {
                let got = conn
                    .terminal_search(&id, &q.query, q.regex, q.case_sensitive)
                    .await;
                let _ = in_tx.send(Inbound::Search(got.map_err(search_error))).await;
            });
        }
    }
}

/// Message de la barre de recherche : motif refusé (celui de `regex`), démon trop ancien, ou
/// autre échec.
fn search_error(e: ClientError) -> String {
    match e {
        ClientError::Daemon(e) if e.code == "bad_request" => e.message,
        ClientError::Daemon(e) if e.code == "unknown_method" => {
            "Recherche indisponible : démon trop ancien, relancez-le".into()
        }
        e => format!("Recherche impossible : {e}"),
    }
}

/// Page d'historique : `ask`, redemandée `SCROLLBACK_RETRIES` fois à `SCROLLBACK_RETRY` d'intervalle
/// tant qu'elle échoue ; terminal disparu (`not_found`) : aucun nouvel essai, le flux le dira.
async fn fetch_with_retry<F>(mut ask: impl FnMut() -> F) -> Result<v1::Rows, ClientError>
where
    F: Future<Output = Result<v1::Rows, ClientError>>,
{
    let mut retries = 0;
    loop {
        match ask().await {
            Err(ClientError::Daemon(e)) if e.code == "not_found" => {
                return Err(ClientError::Daemon(e));
            }
            Err(e) if retries < SCROLLBACK_RETRIES => {
                tracing::debug!("historique, nouvel essai : {e}");
                retries += 1;
                tokio::time::sleep(SCROLLBACK_RETRY).await;
            }
            got => return got,
        }
    }
}

/// Ce que la vue apprend d'une page d'historique.
fn rows_reply(ticket: u64, got: Result<v1::Rows, ClientError>) -> Inbound {
    match got {
        Ok(rows) => Inbound::Rows { ticket, rows },
        Err(_) => Inbound::RowsFailed { ticket },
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
    let outcome = relaunch_until(
        RELAUNCH_WAIT,
        id,
        || conn.terminal_relaunch(id),
        || conn.terminal_list(),
    )
    .await;
    let (result, msg) = relaunch_reply(outcome);
    let _ = in_tx.send(msg).await;
    result
}

/// Issue de l'attente d'un shell (relancé, ou pas encore lancé).
#[derive(Debug, PartialEq)]
pub(crate) enum Started {
    /// Shell lancé (PID connu).
    Ok,
    /// Lancé, déjà sorti : l'événement de sortie donne le code.
    Exited,
    /// Le démon ne connaît plus le terminal : le flux le dira (`Forgotten`).
    Gone,
    /// Relance refusée, ou toujours sans PID à l'échéance (raison, affichée).
    Failed(String),
    /// Connexion perdue : la reconnexion reprend l'attente, ce n'est pas un échec de la relance.
    Lost,
}

const NOT_STARTED: &str = "le shell n'a pas démarré";

/// Erreur d'une requête pendant l'attente : du démon (refus), sinon de la connexion.
fn refused_or_lost(e: ClientError) -> Started {
    match e {
        ClientError::Daemon(e) if e.code == "not_found" => Started::Gone,
        ClientError::Daemon(_) => Started::Failed(e.to_string()),
        e => {
            tracing::debug!("connexion perdue pendant l'attente du shell : {e}");
            Started::Lost
        }
    }
}

/// Ce que la file et la vue apprennent d'une relance.
fn relaunch_reply(outcome: Started) -> (SendResult, Inbound) {
    match outcome {
        Started::Ok => (SendResult::Ok, Inbound::Relaunched),
        Started::Exited => (SendResult::Exited, Inbound::RelaunchFailed(None)),
        Started::Gone => (SendResult::Gone, Inbound::RelaunchFailed(None)),
        Started::Failed(error) => {
            tracing::warn!("relance : {error}");
            (SendResult::Failed, Inbound::RelaunchFailed(Some(error)))
        }
        // Le lien s'arrête avec la connexion ; la vue garde son bandeau jusqu'à la reconnexion.
        Started::Lost => (SendResult::Failed, Inbound::Reattaching),
    }
}

/// Relance (`ask`), puis attente du PID (`list`), chacune en `wait` au plus. `starting` (création ou
/// restauration en cours, `List` du pty-host attendu) et `busy` sont redemandés toutes les 100 ms
/// jusqu'à l'échéance, jamais sans fin : un pty-host qui ne revient pas donne « le shell n'a pas
/// démarré ». Acceptée, la relance a de nouveau `wait` pour lancer le shell (le démon attend le
/// pty-host 5 s).
async fn relaunch_until<A, L>(
    wait: Duration,
    id: &str,
    mut ask: impl FnMut() -> A,
    list: impl FnMut() -> L,
) -> Started
where
    A: Future<Output = Result<(), ClientError>>,
    L: Future<Output = Result<Vec<v1::TerminalInfo>, ClientError>>,
{
    let deadline = Instant::now() + wait;
    loop {
        match ask().await {
            Ok(()) => break,
            Err(ClientError::Daemon(e)) => match e.code.as_str() {
                // Relancé par un autre client entre-temps : vivant, comme voulu.
                "not_exited" => break,
                "starting" | "busy" if Instant::now() < deadline => {
                    tokio::time::sleep(RELAUNCH_POLL).await
                }
                "starting" | "busy" => {
                    tracing::warn!("{id} : relance toujours refusée (`{}`)", e.code);
                    return Started::Failed(NOT_STARTED.into());
                }
                _ => return refused_or_lost(ClientError::Daemon(e)),
            },
            Err(e) => return refused_or_lost(e),
        }
    }
    wait_pid(Instant::now() + wait, id, list).await
}

/// Attend le PID du shell `id`, au plus 8 s (le démon n'annonce ni le lancement ni son report).
pub(crate) async fn started(conn: &Connection, id: &str) -> Started {
    wait_pid(Instant::now() + RELAUNCH_WAIT, id, || conn.terminal_list()).await
}

// ponytail: `terminal_list` relu toutes les 100 ms jusqu'à l'échéance ; un événement du démon
// (shell relancé, relance différée) l'éviterait.
async fn wait_pid<L>(deadline: Instant, id: &str, mut list: impl FnMut() -> L) -> Started
where
    L: Future<Output = Result<Vec<v1::TerminalInfo>, ClientError>>,
{
    loop {
        match list().await {
            Err(e) => return refused_or_lost(e),
            Ok(list) => {
                if let Some(state) = relaunch_state(&list, id) {
                    return state;
                }
            }
        }
        if Instant::now() >= deadline {
            tracing::warn!("{id} : shell relancé toujours sans PID");
            return Started::Failed(NOT_STARTED.into());
        }
        tokio::time::sleep(RELAUNCH_POLL).await;
    }
}

/// Où en est un terminal dont la relance a été acceptée ; `None` : shell pas encore lancé.
fn relaunch_state(list: &[v1::TerminalInfo], id: &str) -> Option<Started> {
    match list.iter().find(|t| t.terminal_id == id) {
        None => Some(Started::Gone),
        Some(t) if t.exited => Some(Started::Exited),
        Some(t) if t.pid != 0 => Some(Started::Ok),
        Some(_) => None,
    }
}

fn classify(r: Result<(), ClientError>) -> SendResult {
    match r {
        Ok(()) => SendResult::Ok,
        // `starting` : relance demandée pendant la création du shell, renvoyée comme après `busy`.
        Err(ClientError::Daemon(e)) if e.code == "busy" || e.code == "starting" => SendResult::Busy,
        Err(ClientError::Daemon(e)) if e.code == "exited" => SendResult::Exited,
        Err(ClientError::Daemon(e)) if e.code == "not_found" => SendResult::Gone,
        // Toute autre erreur (validation, effacement refusé) : cette requête seule.
        Err(ClientError::Daemon(e)) => {
            tracing::warn!("requête refusée : {} ({})", e.message, e.code);
            SendResult::Failed
        }
        // Connexion perdue : la coquille le journalise une fois ; la file qui se vide, en détail.
        Err(e) => {
            tracing::debug!("requête perdue avec la connexion : {e}");
            SendResult::Failed
        }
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

    fn daemon(code: &str) -> ClientError {
        ClientError::Daemon(v1::Error {
            code: code.into(),
            message: String::new(),
        })
    }

    /// PID 0 sans sortie : relance en attente, ou différée (hôte perdu, lancement refusé) ; la vue
    /// n'annonce un shell vivant qu'une fois son PID connu.
    #[test]
    fn relaunch_waits_for_a_pid() {
        assert_eq!(relaunch_state(&[info(0, false)], "t"), None);
        assert_eq!(relaunch_state(&[info(42, false)], "t"), Some(Started::Ok));
        assert_eq!(
            relaunch_state(&[info(42, true)], "t"),
            Some(Started::Exited)
        );
        assert_eq!(relaunch_state(&[], "t"), Some(Started::Gone));
    }

    /// Relance pendant la création du shell (`starting`) : renvoyée comme après `busy`. Terminal
    /// disparu (`not_found`) : `Gone` ; toute autre erreur : `Failed`, cette requête seule.
    #[test]
    fn starting_is_retried_like_busy() {
        assert_eq!(classify(Err(daemon("starting"))), SendResult::Busy);
        assert_eq!(classify(Err(daemon("busy"))), SendResult::Busy);
        assert_eq!(classify(Err(daemon("not_found"))), SendResult::Gone);
        assert_eq!(classify(Err(daemon("invalid"))), SendResult::Failed);
    }

    /// Message de la barre : celui de `regex` pour un motif refusé, une phrase claire pour un démon
    /// sans la capacité, l'erreur sinon (rien n'est redemandé : la barre ne reste pas en attente).
    #[test]
    fn search_errors_are_readable() {
        let refused = ClientError::Daemon(v1::Error {
            code: "bad_request".into(),
            message: "regex parse error: unclosed group".into(),
        });
        assert_eq!(search_error(refused), "regex parse error: unclosed group");
        assert!(search_error(daemon("unknown_method")).starts_with("Recherche indisponible"));
        assert!(search_error(daemon("not_found")).starts_with("Recherche impossible"));
    }

    /// Connexion perdue pendant l'attente du PID (relance acceptée, shell pas encore lancé) : la vue
    /// apprend une réattache, jamais « relance impossible » (report 3).
    #[tokio::test(start_paused = true)]
    async fn relaunch_wait_disconnect_is_not_failure() {
        let mut lists = 0;
        let outcome = relaunch_until(
            RELAUNCH_WAIT,
            "t",
            || async { Ok(()) },
            || {
                lists += 1;
                let n = lists;
                async move {
                    if n < 3 {
                        Ok(vec![info(0, false)])
                    } else {
                        Err(ClientError::Io(std::io::ErrorKind::UnexpectedEof.into()))
                    }
                }
            },
        )
        .await;
        assert_eq!(outcome, Started::Lost);
        let (result, msg) = relaunch_reply(outcome);
        assert_eq!(result, SendResult::Failed);
        assert!(matches!(msg, Inbound::Reattaching), "{msg:?}");
        // La requête de relance elle-même perdue avec la connexion : pareil.
        let outcome = relaunch_until(
            RELAUNCH_WAIT,
            "t",
            || async { Err(ClientError::Io(std::io::ErrorKind::BrokenPipe.into())) },
            || async { unreachable!("pas d'attente sans relance") },
        )
        .await;
        assert_eq!(outcome, Started::Lost);
    }

    /// Page d'historique en échec : le lien seul réessaie, 3 fois à 500 ms d'intervalle (4 essais en
    /// tout), puis la vue apprend `RowsFailed` ; terminal disparu : aucun nouvel essai (F16).
    #[tokio::test(start_paused = true)]
    async fn failed_page_is_retried() {
        let start = Instant::now();
        let mut asks = 0;
        let got = fetch_with_retry(|| {
            asks += 1;
            async { Err(daemon("internal")) }
        })
        .await;
        assert_eq!(asks, 4);
        assert_eq!(start.elapsed(), 3 * SCROLLBACK_RETRY);
        assert!(matches!(
            rows_reply(7, got),
            Inbound::RowsFailed { ticket: 7 }
        ));
        // Réussie au deuxième essai : la page arrive.
        let mut asks = 0;
        let got = fetch_with_retry(|| {
            asks += 1;
            let n = asks;
            async move {
                if n < 2 {
                    Err(daemon("internal"))
                } else {
                    Ok(v1::Rows::default())
                }
            }
        })
        .await;
        assert_eq!(asks, 2);
        assert!(matches!(
            rows_reply(8, got),
            Inbound::Rows { ticket: 8, .. }
        ));
        // Terminal disparu : un seul essai.
        let start = Instant::now();
        let mut asks = 0;
        let got = fetch_with_retry(|| {
            asks += 1;
            async { Err(daemon("not_found")) }
        })
        .await;
        assert_eq!((asks, start.elapsed()), (1, Duration::ZERO));
        assert!(got.is_err());
    }

    /// Terminal restauré dont le pty-host ne revient jamais : le démon répond `starting` sans fin.
    /// La relance est redemandée jusqu'à l'échéance de 8 s, puis le bandeau « le shell n'a pas
    /// démarré » ; jamais de nouvel essai sans fin.
    #[tokio::test(start_paused = true)]
    async fn starting_relaunch_gives_up_after_wait() {
        let start = Instant::now();
        let mut asks = 0;
        let outcome = relaunch_until(
            RELAUNCH_WAIT,
            "t",
            || {
                asks += 1;
                async { Err(daemon("starting")) }
            },
            || async { unreachable!("jamais acceptée") },
        )
        .await;
        assert_eq!(outcome, Started::Failed(NOT_STARTED.into()));
        assert!(asks > 1, "redemandée");
        let waited = start.elapsed();
        assert!(
            (RELAUNCH_WAIT..RELAUNCH_WAIT + Duration::from_secs(1)).contains(&waited),
            "{waited:?}"
        );
        let (result, msg) = relaunch_reply(outcome);
        assert_eq!(result, SendResult::Failed);
        assert!(
            matches!(&msg, Inbound::RelaunchFailed(Some(e)) if e == NOT_STARTED),
            "{msg:?}"
        );
        // Acceptée juste avant l'échéance, PID venu 1 s après : l'attente du PID a sa propre
        // échéance, pas de faux « le shell n'a pas démarré ».
        let start = Instant::now();
        let accept_at = RELAUNCH_WAIT - Duration::from_millis(100);
        let outcome = relaunch_until(
            RELAUNCH_WAIT,
            "t",
            || async move {
                if start.elapsed() < accept_at {
                    Err(daemon("starting"))
                } else {
                    Ok(())
                }
            },
            || async move {
                let pid = if start.elapsed() < accept_at + Duration::from_secs(1) {
                    0
                } else {
                    42
                };
                Ok(vec![info(pid, false)])
            },
        )
        .await;
        assert_eq!(outcome, Started::Ok);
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

    /// Recherche par le lien : la ligne absolue de la réponse est celle que le modèle affiche
    /// (`lines_pushed` + rangée), à la même époque ; un motif refusé revient en message.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn link_search_roundtrip() {
        let Some(daemon) = Daemon::start().await else {
            return;
        };
        let mut h = Harness::start(&daemon).await;
        h.ready().await;
        // `tr""ouve` : l'écho de la commande ne correspond pas.
        h.tx.send(Outbound::Input(b"echo tr\"\"ouve\r".to_vec()))
            .unwrap();
        h.until_text("trouve").await;
        h.ready().await;
        let search = |query: &str, regex: bool| {
            Outbound::Search(SearchQuery {
                query: query.into(),
                regex,
                case_sensitive: false,
            })
        };
        h.tx.send(search("TROUVE", false)).unwrap();
        let deadline = Instant::now() + WAIT;
        let found = loop {
            if let Inbound::Search(r) = h.next().await {
                break r.expect("recherche");
            }
            assert!(Instant::now() < deadline, "pas de réponse");
        };
        let row = h
            .model
            .viewport()
            .iter()
            .position(|r| r.is_some_and(|r| r.runs.iter().any(|run| run.text == "trouve")))
            .expect("ligne affichée") as u64;
        assert_eq!(found.epoch, h.model.epoch());
        let lines: Vec<(u64, u32, u32)> = found
            .matches
            .iter()
            .map(|m| (m.start_line, m.start_col, m.end_col))
            .collect();
        assert_eq!(lines, [(h.model.lines_pushed() + row, 0, 6)]);
        h.tx.send(search("a(", true)).unwrap();
        loop {
            if let Inbound::Search(r) = h.next().await {
                assert!(r.is_err_and(|e| e.contains("regex")), "motif refusé");
                break;
            }
            assert!(Instant::now() < deadline, "pas de réponse");
        }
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
