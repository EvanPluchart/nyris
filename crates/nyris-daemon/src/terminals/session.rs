//! Un terminal : son émulateur sur un thread dédié (le parseur ne bloque jamais l'exécuteur tokio),
//! ses métadonnées, et les demandes que le reste du démon lui adresse.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc as std_mpsc};

use nyris_protocol::v1::{self, event};
use nyris_term::{Cursor, DEFAULT_SCROLLBACK, Emulator, ReplyPalette, Row};
use prost::Message;
use tokio::sync::{Notify, broadcast, mpsc, oneshot, watch};

use super::{Done, Host, MESSAGE_BUDGET, pty_host_error, unavailable};
use crate::server::response;

/// Morceaux de l'instantané envoyé à l'attachement.
const CHUNK: usize = 64 * 1024;
/// En attente de traitement : la lectrice du pty-host s'arrête au-delà de `HIGH` et reprend sous
/// `LOW` (contre-pression de session, comme Orca).
pub(super) const HIGH: usize = 256 * 1024;
const LOW: usize = 128 * 1024;
/// Réponses de l'émulateur pas encore écrites dans le PTY. Au-delà, les nouvelles sont jetées
/// (comme xterm) : une application qui interroge sans lire son entrée ne fait pas grossir le démon.
const MAX_REPLIES: usize = 64 * 1024;

/// Opération sur le PTY, faite dans l'ordre par la tâche d'écriture du terminal ; `done` : réponse
/// au client.
pub(super) enum OpKind {
    Write(Vec<u8>),
    /// Réponse de l'émulateur, comptée dans `MAX_REPLIES`.
    Reply(Vec<u8>),
    Resize((u16, u16)),
}

struct Op {
    kind: OpKind,
    done: Option<Done>,
}

pub(super) struct Meta {
    pub pid: u32,
    pub title: Option<String>,
    /// `Some(code)` une fois sorti ; `code` `None` : inconnu.
    pub exit: Option<Option<i32>>,
    pub cols: u16,
    pub rows: u16,
    /// Connexion pilote : la dernière (hors CLI) qui a tapé ou redimensionné.
    pub pilot: Option<u64>,
    /// Taille de la vue de chaque connexion qui l'a donnée.
    pub views: HashMap<u64, (u16, u16)>,
    /// Fin des octets du PTY acceptés (le rejeu après reconnexion est dédoublonné).
    pub accepted: u64,
}

pub(super) enum Cmd {
    Data(Vec<u8>),
    Resize(u16, u16),
    Palette(ReplyPalette, (u16, u16)),
    Attach(oneshot::Sender<(Vec<Vec<u8>>, Arc<View>)>),
    View(oneshot::Sender<Arc<View>>),
    Scrollback(Range<usize>, oneshot::Sender<Vec<Row>>),
    Close,
}

/// Ce qu'un client affiche : l'écran actif, et des compteurs cumulés que chaque client compare à
/// ceux de sa dernière image.
pub(super) struct View {
    pub cols: u16,
    pub lines: u16,
    pub rows: Vec<Row>,
    pub hashes: Vec<u64>,
    pub cursor: Cursor,
    pub modes: u32,
    pub style: (u8, bool),
    pub title: Option<String>,
    /// Lignes poussées dans l'historique depuis le début.
    pub scrolled: u64,
    /// Change quand l'historique est remplacé (compte de lignes perdu).
    pub epoch: u64,
}

pub(super) struct Terminal {
    pub id: String,
    pub cwd: String,
    pub background: bool,
    meta: Arc<Mutex<Meta>>,
    cmd: std_mpsc::Sender<Cmd>,
    /// Octets confiés au thread, pas encore traités.
    pending: Arc<AtomicUsize>,
    drained: Arc<Notify>,
    generation: watch::Receiver<u64>,
    /// File d'écriture propre au terminal : un PTY qui ne lit plus ne retarde pas les autres.
    ops: mpsc::UnboundedSender<Op>,
}

/// Ce qu'un terminal publie, et la connexion au pty-host du moment.
#[derive(Clone)]
pub(super) struct Outputs {
    pub events: broadcast::Sender<v1::Event>,
    pub host: watch::Receiver<Host>,
}

impl Terminal {
    /// Lance le thread de l'émulateur. `accepted` : décalage du prochain octet attendu du PTY.
    pub fn start(
        id: String,
        cwd: String,
        background: bool,
        (cols, rows): (u16, u16),
        accepted: u64,
        out: Outputs,
    ) -> io::Result<Arc<Terminal>> {
        let (cmd, rx) = std_mpsc::channel();
        let (generation_tx, generation) = watch::channel(0);
        let meta = Arc::new(Mutex::new(Meta {
            pid: 0,
            title: None,
            exit: None,
            cols,
            rows,
            pilot: None,
            views: HashMap::new(),
            accepted,
        }));
        let pending = Arc::new(AtomicUsize::new(0));
        let drained = Arc::new(Notify::new());
        let replies = Arc::new(AtomicUsize::new(0));
        let (ops, ops_rx) = mpsc::unbounded_channel();
        tokio::spawn(write_ops(
            id.clone(),
            ops_rx,
            out.host.clone(),
            replies.clone(),
        ));
        let session = Session {
            id: id.clone(),
            emu: Emulator::new(cols, rows, DEFAULT_SCROLLBACK),
            meta: meta.clone(),
            pending: pending.clone(),
            drained: drained.clone(),
            generation: generation_tx,
            events: out.events,
            ops: ops.clone(),
            replies,
            replies_dropped: false,
            view: None,
            title: None,
            scrolled: 0,
            epoch: 0,
        };
        std::thread::Builder::new()
            .name(format!("terminal-{id}"))
            .spawn(move || session.run(rx))?;
        Ok(Arc::new(Terminal {
            id,
            cwd,
            background,
            meta,
            cmd,
            pending,
            drained,
            generation,
            ops,
        }))
    }

    /// Frappe (bornée par les requêtes en vol du client) ou redimensionnement.
    pub fn op(&self, kind: OpKind, done: Option<Done>) {
        // La tâche d'écriture vit tant que `self` garde un émetteur.
        let _ = self.ops.send(Op { kind, done });
    }

    pub fn meta(&self) -> MutexGuard<'_, Meta> {
        // Aucune section critique ne panique ; un poison ne laisse rien d'incohérent.
        self.meta.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Sans effet une fois le thread arrêté.
    pub fn send(&self, cmd: Cmd) {
        let _ = self.cmd.send(cmd);
    }

    pub fn feed(&self, data: Vec<u8>) {
        self.pending.fetch_add(data.len(), Ordering::AcqRel);
        self.send(Cmd::Data(data));
    }

    pub fn pending(&self) -> usize {
        self.pending.load(Ordering::Acquire)
    }

    /// Attend que les octets en attente passent sous `LOW`.
    pub async fn drained(&self) {
        // `notify_one` garde un réveil quand personne n'attend : aucun n'est perdu entre le test et
        // l'attente.
        while self.pending() >= LOW {
            self.drained.notified().await;
        }
    }

    /// Change à chaque modification de l'écran ; fermé quand le thread s'arrête.
    pub fn generation(&self) -> watch::Receiver<u64> {
        self.generation.clone()
    }

    /// Premier code de sortie gardé ; `true` s'il est nouveau.
    pub fn mark_exited(&self, code: Option<i32>) -> bool {
        let mut meta = self.meta();
        meta.exit.is_none() && {
            meta.exit = Some(code);
            true
        }
    }

    async fn ask<T>(&self, cmd: impl FnOnce(oneshot::Sender<T>) -> Cmd) -> Option<T> {
        let (tx, rx) = oneshot::channel();
        self.send(cmd(tx));
        rx.await.ok()
    }

    /// Instantané en morceaux et vue au même instant ; `None` si le terminal est fermé.
    pub async fn attach(&self) -> Option<(Vec<Vec<u8>>, Arc<View>)> {
        self.ask(Cmd::Attach).await
    }

    pub async fn view(&self) -> Option<Arc<View>> {
        self.ask(Cmd::View).await
    }

    pub async fn scrollback(&self, range: Range<usize>) -> Option<Vec<Row>> {
        self.ask(|tx| Cmd::Scrollback(range, tx)).await
    }
}

fn event(kind: event::Kind) -> v1::Event {
    v1::Event { kind: Some(kind) }
}

fn hash_row(row: &Row) -> u64 {
    let mut hasher = DefaultHasher::new();
    row.encode_to_vec().hash(&mut hasher);
    hasher.finish()
}

/// Le thread d'un terminal.
struct Session {
    id: String,
    emu: Emulator,
    meta: Arc<Mutex<Meta>>,
    pending: Arc<AtomicUsize>,
    drained: Arc<Notify>,
    generation: watch::Sender<u64>,
    events: broadcast::Sender<v1::Event>,
    ops: mpsc::UnboundedSender<Op>,
    /// Octets de réponse en file d'écriture.
    replies: Arc<AtomicUsize>,
    replies_dropped: bool,
    /// Vue de l'écran courant, calculée à la première demande.
    view: Option<Arc<View>>,
    title: Option<String>,
    scrolled: u64,
    epoch: u64,
}

impl Session {
    fn run(mut self, rx: std_mpsc::Receiver<Cmd>) {
        while let Ok(cmd) = rx.recv() {
            match cmd {
                Cmd::Data(data) => self.feed(&data),
                Cmd::Resize(cols, rows) => {
                    self.emu.resize(cols, rows);
                    self.epoch += 1;
                    self.changed();
                }
                Cmd::Palette(palette, (width, height)) => {
                    self.emu.set_reply_palette(palette);
                    self.emu.set_cell_size(width, height);
                }
                Cmd::Attach(reply) => {
                    let chunks = self.emu.snapshot().chunks(CHUNK);
                    let _ = reply.send((chunks, self.view()));
                }
                Cmd::View(reply) => {
                    let _ = reply.send(self.view());
                }
                Cmd::Scrollback(range, reply) => {
                    // Borné en octets : le client redemande la suite.
                    let mut budget = MESSAGE_BUDGET;
                    let rows = self.emu.scrollback_rows(range);
                    let rows = rows
                        .into_iter()
                        .take_while(|row| {
                            budget
                                .checked_sub(row.encoded_len())
                                .map(|left| budget = left)
                                .is_some()
                        })
                        .collect();
                    let _ = reply.send(rows);
                }
                Cmd::Close => break,
            }
        }
        // Plus rien ne sera traité : la lectrice du pty-host ne doit pas attendre ce terminal.
        self.pending.store(0, Ordering::Release);
        self.drained.notify_one();
    }

    fn feed(&mut self, data: &[u8]) {
        let alt = self.emu.alt_screen();
        let history = self.emu.history_size();
        self.emu.feed(data);
        // ponytail: lignes poussées dans l'historique comptées par l'écart de sa taille, exact tant
        // qu'il n'est pas plein. Historique plein (5000 lignes), effacé ou écran changé : compte perdu,
        // l'historique est annoncé remplacé. Un compte exact demanderait un compteur dans alacritty.
        let now = self.emu.history_size();
        if alt != self.emu.alt_screen() || now < history || now >= DEFAULT_SCROLLBACK {
            self.epoch += 1;
        } else {
            self.scrolled += (now - history) as u64;
        }

        let replies = self.emu.take_replies();
        if !replies.is_empty() {
            if self.replies.load(Ordering::Acquire) + replies.len() <= MAX_REPLIES {
                self.replies.fetch_add(replies.len(), Ordering::AcqRel);
                let reply = Op {
                    kind: OpKind::Reply(replies),
                    done: None,
                };
                let _ = self.ops.send(reply);
            } else if !self.replies_dropped {
                self.replies_dropped = true;
                tracing::warn!(
                    pty_id = self.id,
                    "réponses du terminal jetées : le PTY ne les lit pas"
                );
            }
        }
        if self.emu.take_bell() {
            let bell = v1::TerminalBell {
                terminal_id: self.id.clone(),
            };
            let _ = self.events.send(event(event::Kind::TerminalBell(bell)));
        }
        if self.emu.title() != self.title.as_deref() {
            self.title = self.emu.title().map(str::to_owned);
            self.meta.lock().unwrap_or_else(|e| e.into_inner()).title = self.title.clone();
            let title = v1::TerminalTitle {
                terminal_id: self.id.clone(),
                title: self.title.clone(),
            };
            let _ = self.events.send(event(event::Kind::TerminalTitle(title)));
        }

        let left = self.pending.fetch_sub(data.len(), Ordering::AcqRel) - data.len();
        if left < LOW {
            self.drained.notify_one();
        }
        self.changed();
    }

    fn changed(&mut self) {
        self.view = None;
        self.generation.send_modify(|g| *g += 1);
    }

    fn view(&mut self) -> Arc<View> {
        if let Some(view) = &self.view {
            return view.clone();
        }
        let rows = self.emu.visible_rows();
        let (cols, lines) = self.emu.size();
        let view = Arc::new(View {
            cols,
            lines,
            hashes: rows.iter().map(hash_row).collect(),
            rows,
            cursor: self.emu.cursor(),
            modes: self.emu.modes(),
            style: self.emu.cursor_style(),
            title: self.title.clone(),
            scrolled: self.scrolled,
            epoch: self.epoch,
        });
        self.view = Some(view.clone());
        view
    }
}

/// Écrit dans le PTY, dans l'ordre, les opérations d'un terminal, sur la connexion du moment.
/// N'attend que les réponses du pty-host : jamais la tâche qui vide ses événements.
async fn write_ops(
    pty_id: String,
    mut ops: mpsc::UnboundedReceiver<Op>,
    host: watch::Receiver<Host>,
    replies: Arc<AtomicUsize>,
) {
    while let Some(Op { kind, done }) = ops.recv().await {
        let client = host.borrow().clone();
        let reply_len = match &kind {
            OpKind::Reply(data) => data.len(),
            _ => 0,
        };
        let result = match (client, kind) {
            (None, _) => Err(unavailable()),
            (Some(c), OpKind::Write(data) | OpKind::Reply(data)) => {
                c.write(&pty_id, data).await.map_err(pty_host_error)
            }
            (Some(c), OpKind::Resize((cols, rows))) => c
                .resize(&pty_id, cols.into(), rows.into())
                .await
                .map_err(pty_host_error),
        };
        replies.fetch_sub(reply_len, Ordering::AcqRel);
        match (done, result) {
            (Some((id, permit)), result) => {
                let result = match result {
                    Ok(()) => v1::response::Result::Ok(v1::Empty {}),
                    Err(e) => v1::response::Result::Error(e),
                };
                permit.send(response(id, result));
            }
            (None, Err(e)) => tracing::debug!(pty_id, error = e.message, "écriture perdue"),
            (None, Ok(())) => {}
        }
    }
}
