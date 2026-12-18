//! Terminaux du démon (spec §5.1, §5.2) : un émulateur par terminal sur son thread (`session`), les
//! octets du pty-host routés vers lui, les images par client (`frames`).
//!
//! Tâches autour du pty-host :
//! - `supervise` tient la connexion (reconnexion comprise) ; sa lectrice (`follow`) vide sans
//!   relâche `PtyHostClient::events()` et n'attend jamais une requête au pty-host : la file des
//!   événements partage la lectrice avec les réponses, l'attendre là serait un interblocage ;
//! - `write_ops` envoie dans l'ordre les écritures (frappe des clients, réponses des émulateurs) et
//!   les redimensionnements ;
//! - les autres requêtes (`Spawn`, `Kill`) partent des tâches de requête du serveur.

mod frames;
mod session;

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use nyris_protocol::v1::{self, ClientKind, Envelope, event, response};
use nyris_runtime::Paths;
use nyris_term::ReplyPalette;
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

use crate::pty_host::{PtyEvent, PtyHostClient};
use crate::server::{ConnHandle, response};
use session::{Cmd, HIGH, Outputs, Terminal};

/// Pause de `supervise` entre deux connexions, doublée à chaque échec.
const RECONNECT_EVERY: Duration = Duration::from_millis(500);
const RECONNECT_MAX: Duration = Duration::from_secs(10);
/// Attente du pty-host par `TerminalCreate` juste après le démarrage du démon.
const HOST_WAIT: Duration = Duration::from_secs(5);
/// Événements gardés pour une connexion lente avant `Lagged`.
const EVENTS: usize = 256;
/// Taille d'un PTY découvert par ses octets avant la réponse à `List`.
const ADOPTED_SIZE: (u16, u16) = (80, 24);
/// Lignes d'historique par `TerminalScrollback`.
const MAX_SCROLLBACK_ROWS: usize = 500;

type Host = Option<Arc<PtyHostClient>>;
type Done = (u64, mpsc::OwnedPermit<Envelope>);
/// Rendu d'un client : palette et taille de cellule en pixels.
type ClientInfo = (ReplyPalette, (u16, u16));

/// Opération sur un PTY, envoyée dans l'ordre par `write_ops` ; `done` : réponse au client.
pub(crate) struct PtyOp {
    pty_id: String,
    kind: OpKind,
    done: Option<Done>,
}

enum OpKind {
    Write(Vec<u8>),
    Resize((u16, u16)),
}

pub(crate) struct Terminals {
    map: Mutex<HashMap<String, Arc<Terminal>>>,
    host: watch::Receiver<Host>,
    out: Outputs,
    /// Palette et cellule de chaque connexion (`TerminalSetClientInfo`).
    clients: Mutex<HashMap<u64, ClientInfo>>,
    /// Flux ouverts `(connexion, stream_id)`.
    streams: Arc<Mutex<HashSet<(u64, u64)>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // Aucune section critique ne panique ; un poison ne laisse rien d'incohérent.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn error(code: &str, message: impl Into<String>) -> v1::Error {
    v1::Error {
        code: code.into(),
        message: message.into(),
    }
}

fn not_found(id: &str) -> v1::Error {
    error("not_found", format!("terminal {id} inconnu"))
}

fn unavailable() -> v1::Error {
    error("pty_host_unavailable", "pty-host injoignable")
}

fn pty_host_error(e: io::Error) -> v1::Error {
    error("pty_host", e.to_string())
}

/// Bornes de l'émulateur (`nyris-term`) : la taille gardée ici est toujours la sienne.
fn size(cols: u32, rows: u32) -> (u16, u16) {
    (cols.clamp(2, 1000) as u16, rows.clamp(1, 1000) as u16)
}

/// Commande et environnement d'un nouveau terminal.
// ponytail: shell et environnement du démon ; la tâche 8 résout l'environnement de connexion et
// l'intégration au shell.
fn shell_command(argv: Vec<String>, env: Vec<String>) -> (Vec<String>, Vec<String>) {
    let argv = if argv.is_empty() {
        let shell = if cfg!(windows) {
            "cmd.exe".to_owned()
        } else {
            std::env::var("SHELL")
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "/bin/sh".to_owned())
        };
        vec![shell]
    } else {
        argv
    };
    // Un `env` non vide remplace celui du pty-host : on part de celui du démon.
    let env = std::env::vars_os()
        .filter_map(|(k, v)| Some(format!("{}={}", k.to_str()?, v.to_str()?)))
        .chain(env)
        .chain(
            [
                "TERM=xterm-256color",
                "COLORTERM=truecolor",
                "TERM_PROGRAM=Nyris",
            ]
            .map(String::from),
        )
        .collect();
    (argv, env)
}

fn home_dir() -> String {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(var).unwrap_or_default()
}

/// Démarre les terminaux et la connexion au pty-host. La tâche rendue tient la connexion :
/// l'interrompre la ferme (jamais le pty-host).
pub(crate) fn start(
    paths: Paths,
    bin: PathBuf,
    alive: watch::Sender<bool>,
) -> (Arc<Terminals>, JoinHandle<()>) {
    let (host_tx, host) = watch::channel(None);
    let (ops, ops_rx) = mpsc::unbounded_channel();
    let (events, _) = broadcast::channel(EVENTS);
    let terminals = Arc::new(Terminals {
        map: Mutex::new(HashMap::new()),
        host: host.clone(),
        out: Outputs { events, ops },
        clients: Mutex::new(HashMap::new()),
        streams: Arc::new(Mutex::new(HashSet::new())),
    });
    tokio::spawn(write_ops(ops_rx, host));
    let supervisor = tokio::spawn(supervise(paths, bin, alive, host_tx, terminals.clone()));
    (terminals, supervisor)
}

/// Connexion publiée tant qu'elle vit ; retirée (et donc fermée) même si `supervise` est
/// interrompue.
struct Attached<'a> {
    host: &'a watch::Sender<Host>,
    alive: &'a watch::Sender<bool>,
}

impl Drop for Attached<'_> {
    fn drop(&mut self) {
        self.host.send_replace(None);
        self.alive.send_replace(false);
    }
}

/// Tient la connexion au pty-host toute la vie du démon : connexion (ou lancement), événements,
/// puis reconnexion en arrière-plan après une perte ou une attente trop longue.
async fn supervise(
    paths: Paths,
    bin: PathBuf,
    alive: watch::Sender<bool>,
    host: watch::Sender<Host>,
    terminals: Arc<Terminals>,
) {
    let mut pause = RECONNECT_EVERY;
    loop {
        match PtyHostClient::connect_or_launch(&paths, &bin).await {
            Ok(client) => {
                tracing::info!(capabilities = ?client.capabilities(), "pty-host attaché");
                let client = Arc::new(client);
                let attached = Attached {
                    host: &host,
                    alive: &alive,
                };
                host.send_replace(Some(client.clone()));
                alive.send_replace(true);
                terminals.follow(&client).await;
                drop(attached);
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

/// Écritures et redimensionnements, dans l'ordre d'arrivée, sur la connexion du moment.
async fn write_ops(mut ops: mpsc::UnboundedReceiver<PtyOp>, host: watch::Receiver<Host>) {
    while let Some(op) = ops.recv().await {
        let client = host.borrow().clone();
        let result = match (client, op.kind) {
            (None, _) => Err(unavailable()),
            (Some(c), OpKind::Write(data)) => {
                c.write(&op.pty_id, data).await.map_err(pty_host_error)
            }
            (Some(c), OpKind::Resize((cols, rows))) => c
                .resize(&op.pty_id, cols.into(), rows.into())
                .await
                .map_err(pty_host_error),
        };
        match (op.done, result) {
            (Some((id, permit)), result) => {
                let result = match result {
                    Ok(()) => response::Result::Ok(v1::Empty {}),
                    Err(e) => response::Result::Error(e),
                };
                permit.send(response(id, result));
            }
            (None, Err(e)) => {
                tracing::debug!(pty_id = op.pty_id, error = e.message, "écriture perdue")
            }
            (None, Ok(())) => {}
        }
    }
}

impl Terminals {
    fn map(&self) -> MutexGuard<'_, HashMap<String, Arc<Terminal>>> {
        lock(&self.map)
    }

    fn get(&self, id: &str) -> Option<Arc<Terminal>> {
        self.map().get(id).cloned()
    }

    fn op(&self, pty_id: &str, kind: OpKind, done: Option<Done>) {
        let op = PtyOp {
            pty_id: pty_id.into(),
            kind,
            done,
        };
        // `write_ops` vit tant que `self` (qui garde un émetteur) vit.
        let _ = self.out.ops.send(op);
    }

    pub(crate) fn events(&self) -> broadcast::Receiver<v1::Event> {
        self.out.events.subscribe()
    }

    fn exited(&self, term: &Terminal, code: Option<i32>) {
        if term.mark_exited(code) {
            let exited = v1::TerminalExited {
                terminal_id: term.id.clone(),
                code,
            };
            let kind = event::Kind::TerminalExited(exited);
            let _ = self.out.events.send(v1::Event { kind: Some(kind) });
        }
    }

    /// Terminal d'un PTY que ce démon n'a pas créé (démon relancé) : émulateur vide, puis les
    /// octets non accusés.
    // ponytail: la tâche 7 repartira du point de reprise et du journal.
    fn adopt(&self, pty_id: &str, size: (u16, u16), accepted: u64) -> Option<Arc<Terminal>> {
        let out = self.out.clone();
        match Terminal::start(pty_id.into(), String::new(), false, size, accepted, out) {
            Ok(term) => {
                tracing::info!(pty_id, "PTY repris");
                self.map().insert(pty_id.into(), term.clone());
                Some(term)
            }
            Err(e) => {
                tracing::error!(pty_id, error = %e, "thread du terminal");
                None
            }
        }
    }

    fn forget(&self, id: &str) {
        if let Some(term) = self.map().remove(id) {
            term.send(Cmd::Close);
        }
    }

    /// Suit une connexion au pty-host jusqu'à sa perte.
    async fn follow(&self, client: &PtyHostClient) {
        let mut events = client.events();
        // Seuls les PTY que l'hôte avait déjà (pid reçu) avant `List` peuvent y manquer : un `Spawn`
        // parti en même temps peut être traité après.
        let known: HashSet<String> = self
            .map()
            .values()
            .filter(|t| t.meta().pid != 0)
            .map(|t| t.id.clone())
            .collect();
        let list = client.list();
        tokio::pin!(list);
        let mut listed = false;
        loop {
            tokio::select! {
                // `List` d'abord : la requête part dès le premier tour, même sous un flot.
                biased;
                ptys = &mut list, if !listed => {
                    listed = true;
                    let Ok(ptys) = ptys else { return };
                    // La réponse s'applique d'abord ; les événements déjà en file (lus avant
                    // elle) passent ensuite, sans qu'une sortie inconnue n'écrase un vrai code.
                    let queued: Vec<PtyEvent> =
                        (0..events.len()).map_while(|_| events.try_recv().ok()).collect();
                    self.apply_list(client, ptys, &known, &queued).await;
                    for event in queued {
                        if !self.route(client, event).await {
                            return;
                        }
                    }
                }
                event = events.recv() => match event {
                    Some(event) => if !self.route(client, event).await { return },
                    None => return,
                },
            }
        }
    }

    /// État des PTY d'après `List`. `known` : PTY connus de l'hôte avant la requête ; `queued` :
    /// événements reçus avant la réponse, pas encore traités.
    async fn apply_list(
        &self,
        client: &PtyHostClient,
        ptys: Vec<v1::PtyInfo>,
        known: &HashSet<String>,
        queued: &[PtyEvent],
    ) {
        let listed: HashSet<&str> = ptys.iter().map(|p| p.pty_id.as_str()).collect();
        let exit_queued = |id: &str| {
            queued
                .iter()
                .any(|e| matches!(e, PtyEvent::Exit { pty_id, .. } if pty_id == id))
        };
        // Vivants pour nous, absents de la liste : sortis, code inconnu. Sauf si leur vraie sortie
        // attend en file.
        let vanished: Vec<Arc<Terminal>> = self
            .map()
            .values()
            .filter(|t| known.contains(&t.id) && t.meta().exit.is_none())
            .filter(|t| !listed.contains(t.id.as_str()) && !exit_queued(&t.id))
            .cloned()
            .collect();
        for term in vanished {
            self.exited(&term, None);
        }
        for pty in ptys {
            if pty.exited {
                if let Some(term) = self.get(&pty.pty_id) {
                    self.exited(&term, Some(pty.exit_code));
                }
                // Sorti, connu ou non : sans cet accusé, l'hôte le garde et ne se retire jamais.
                let _ = client.ack(&pty.pty_id, pty.next_offset, true).await;
                continue;
            }
            let size = size(pty.cols, pty.rows);
            let term = match self.get(&pty.pty_id) {
                Some(term) => term,
                None => match self.adopt(&pty.pty_id, size, pty.acked_offset) {
                    Some(term) => term,
                    None => continue,
                },
            };
            let mut meta = term.meta();
            meta.pid = pty.pid;
            // Taille du PTY, à l'émulateur seulement (repris à 80×24 avant la réponse).
            if (meta.cols, meta.rows) != size {
                (meta.cols, meta.rows) = size;
                term.send(Cmd::Resize(size.0, size.1));
            }
        }
    }

    /// Faux : connexion perdue.
    async fn route(&self, client: &PtyHostClient, event: PtyEvent) -> bool {
        match event {
            PtyEvent::Data {
                pty_id,
                offset,
                data,
            } => {
                let term = match self.get(&pty_id) {
                    Some(term) => term,
                    None => match self.adopt(&pty_id, ADOPTED_SIZE, offset) {
                        Some(term) => term,
                        None => return true,
                    },
                };
                self.accept_bytes(client, &term, offset, data).await;
            }
            PtyEvent::Exit {
                pty_id,
                code,
                signal,
            } => {
                tracing::info!(pty_id, ?code, ?signal, "PTY sorti");
                // Inconnu : son accusé part avec la réponse à `List`.
                if let Some(term) = self.get(&pty_id) {
                    self.exited(&term, code);
                    let end = term.meta().accepted;
                    let _ = client.ack(&pty_id, end, true).await;
                }
            }
            PtyEvent::Lost => return false,
        }
        true
    }

    /// Seul point où le démon accepte des octets d'un PTY : dédoublonnés (rejeu après reconnexion),
    /// confiés à l'émulateur, puis accusés. La tâche 7 le remplace : journal écrit, puis accusé.
    async fn accept_bytes(
        &self,
        client: &PtyHostClient,
        term: &Terminal,
        offset: u64,
        data: Vec<u8>,
    ) {
        let end = offset + data.len() as u64;
        let skip = {
            let mut meta = term.meta();
            if end <= meta.accepted {
                return;
            }
            if offset > meta.accepted {
                tracing::warn!(
                    pty_id = term.id,
                    from = meta.accepted,
                    to = offset,
                    "octets manquants"
                );
            }
            let skip = meta.accepted.saturating_sub(offset) as usize;
            meta.accepted = end;
            skip
        };
        term.feed(if skip == 0 {
            data
        } else {
            data[skip..].to_vec()
        });
        let _ = client.ack(&term.id, end, false).await;
        // ponytail: la pause tient toute la connexion au pty-host (le protocole de base n'a pas de
        // pause par PTY) : un terminal en retard suspend les autres jusqu'à passer sous 128 KiB.
        if term.pending() > HIGH {
            term.drained().await;
        }
    }

    async fn wait_host(&self) -> Result<Arc<PtyHostClient>, v1::Error> {
        let mut host = self.host.clone();
        match timeout(HOST_WAIT, host.wait_for(Option::is_some)).await {
            Ok(Ok(client)) => client.clone().ok_or_else(unavailable),
            _ => Err(unavailable()),
        }
    }

    pub(crate) async fn create(&self, req: v1::TerminalCreate) -> Result<String, v1::Error> {
        let client = self.wait_host().await?;
        let id = uuid::Uuid::now_v7().to_string();
        let (cols, rows) = size(
            if req.cols == 0 { 80 } else { req.cols },
            if req.rows == 0 { 24 } else { req.rows },
        );
        let cwd = if req.cwd.is_empty() {
            home_dir()
        } else {
            req.cwd
        };
        let (argv, env) = shell_command(req.argv, req.env);
        let term = Terminal::start(
            id.clone(),
            cwd.clone(),
            req.background,
            (cols, rows),
            0,
            self.out.clone(),
        )
        .map_err(|e| error("io", e.to_string()))?;
        // Inscrit avant `Spawn` : ses premiers octets peuvent précéder la réponse.
        self.map().insert(id.clone(), term.clone());
        let spawn = v1::Spawn {
            pty_id: id.clone(),
            argv,
            cwd,
            env,
            cols: cols.into(),
            rows: rows.into(),
        };
        match client.spawn(spawn).await {
            Ok(pid) => {
                term.meta().pid = pid;
                Ok(id)
            }
            Err(e) => {
                self.forget(&id);
                Err(error("spawn_failed", e.to_string()))
            }
        }
    }

    pub(crate) fn list(&self) -> Vec<v1::TerminalInfo> {
        let mut items: Vec<v1::TerminalInfo> = self
            .map()
            .values()
            .map(|t| {
                let meta = t.meta();
                v1::TerminalInfo {
                    terminal_id: t.id.clone(),
                    cwd: t.cwd.clone(),
                    title: meta.title.clone(),
                    pid: meta.pid,
                    exited: meta.exit.is_some(),
                    exit_code: meta.exit.flatten(),
                    background: t.background,
                }
            })
            .collect();
        // UUIDv7 : ordre de création.
        items.sort_by(|a, b| a.terminal_id.cmp(&b.terminal_id));
        items
    }

    pub(crate) async fn attach(
        &self,
        conn: &ConnHandle,
        req: v1::TerminalAttach,
    ) -> Result<u64, v1::Error> {
        let term = self
            .get(&req.terminal_id)
            .ok_or_else(|| not_found(&req.terminal_id))?;
        let key = (conn.id, req.stream_id);
        if !lock(&self.streams).insert(key) {
            return Err(error(
                "stream_in_use",
                format!("flux {} déjà ouvert", req.stream_id),
            ));
        }
        if req.cols > 0 && req.rows > 0 {
            term.meta().views.insert(conn.id, size(req.cols, req.rows));
        }
        let Some((chunks, base)) = term.attach().await else {
            lock(&self.streams).remove(&key);
            return Err(not_found(&req.terminal_id));
        };
        let streams = self.streams.clone();
        let conn = conn.clone();
        tokio::spawn(async move {
            frames::push(term, conn, key.1, chunks, base).await;
            lock(&streams).remove(&key);
        });
        Ok(key.1)
    }

    /// `conn` devient pilote de `term` (jamais la CLI) ; rend la taille à donner au PTY si elle change.
    fn take_pilot(
        &self,
        conn: &ConnHandle,
        term: &Terminal,
        view: Option<(u16, u16)>,
    ) -> Option<(u16, u16)> {
        if conn.kind == ClientKind::Cli {
            return None;
        }
        let mut meta = term.meta();
        if let Some(view) = view {
            meta.views.insert(conn.id, view);
        }
        if meta.pilot != Some(conn.id) {
            meta.pilot = Some(conn.id);
            if let Some(&(palette, cell)) = lock(&self.clients).get(&conn.id) {
                term.send(Cmd::Palette(palette, cell));
            }
        }
        let want = *meta.views.get(&conn.id)?;
        if want == (meta.cols, meta.rows) {
            return None;
        }
        (meta.cols, meta.rows) = want;
        term.send(Cmd::Resize(want.0, want.1));
        Some(want)
    }

    /// Frappe d'un client, dans l'ordre de ses requêtes : appelée par la lectrice de la connexion.
    pub(crate) fn input(
        &self,
        conn: &ConnHandle,
        id: u64,
        req: v1::TerminalInput,
        permit: mpsc::OwnedPermit<Envelope>,
    ) {
        let Some(term) = self.get(&req.terminal_id) else {
            permit.send(response(
                id,
                response::Result::Error(not_found(&req.terminal_id)),
            ));
            return;
        };
        if let Some(size) = self.take_pilot(conn, &term, None) {
            self.op(&term.id, OpKind::Resize(size), None);
        }
        self.op(&term.id, OpKind::Write(req.data), Some((id, permit)));
    }

    /// Comme [`Terminals::input`].
    pub(crate) fn resize(
        &self,
        conn: &ConnHandle,
        id: u64,
        req: v1::TerminalResize,
        permit: mpsc::OwnedPermit<Envelope>,
    ) {
        let Some(term) = self.get(&req.terminal_id) else {
            permit.send(response(
                id,
                response::Result::Error(not_found(&req.terminal_id)),
            ));
            return;
        };
        match self.take_pilot(conn, &term, Some(size(req.cols, req.rows))) {
            Some(size) => self.op(&term.id, OpKind::Resize(size), Some((id, permit))),
            None => {
                permit.send(response(id, response::Result::Ok(v1::Empty {})));
            }
        }
    }

    pub(crate) async fn scrollback(
        &self,
        req: v1::TerminalScrollback,
    ) -> Result<Vec<v1::Row>, v1::Error> {
        let term = self
            .get(&req.terminal_id)
            .ok_or_else(|| not_found(&req.terminal_id))?;
        let start = req.start as usize;
        let count = (req.count as usize).min(MAX_SCROLLBACK_ROWS);
        term.scrollback(start..start + count)
            .await
            .ok_or_else(|| not_found(&req.terminal_id))
    }

    pub(crate) async fn kill(&self, req: v1::TerminalKill) -> Result<(), v1::Error> {
        let id = &req.terminal_id;
        let term = self.get(id).ok_or_else(|| not_found(id))?;
        if term.meta().exit.is_some() {
            self.forget(id);
            return Ok(());
        }
        let client = self.host.borrow().clone().ok_or_else(unavailable)?;
        client.kill(id, 0).await.map_err(pty_host_error)
    }

    pub(crate) fn set_client_info(&self, conn: &ConnHandle, req: v1::TerminalSetClientInfo) {
        let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8];
        let palette = ReplyPalette {
            foreground: rgb(req.foreground),
            background: rgb(req.background),
        };
        let cell = (
            req.cell_width.clamp(1, 1000) as u16,
            req.cell_height.clamp(1, 1000) as u16,
        );
        lock(&self.clients).insert(conn.id, (palette, cell));
        for term in self.map().values() {
            if term.meta().pilot == Some(conn.id) {
                term.send(Cmd::Palette(palette, cell));
            }
        }
    }

    /// La connexion `conn` est fermée : plus pilote, plus de vue, plus de flux.
    pub(crate) fn disconnected(&self, conn: u64) {
        lock(&self.clients).remove(&conn);
        lock(&self.streams).retain(|&(c, _)| c != conn);
        for term in self.map().values() {
            let mut meta = term.meta();
            meta.views.remove(&conn);
            if meta.pilot == Some(conn) {
                meta.pilot = None;
            }
        }
    }
}
