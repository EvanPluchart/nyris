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
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use super::{Host, MESSAGE_BUDGET, error, pty_host_error, unavailable};

/// Morceaux de l'instantané envoyé à l'attachement.
const CHUNK: usize = 64 * 1024;
/// Octets confiés à l'émulateur, pas encore traités : au-delà de `HIGH`, plus d'accusé au pty-host
/// jusqu'à repasser sous `LOW` (contre-pression par PTY, comme Orca).
const HIGH: usize = 256 * 1024;
const LOW: usize = 128 * 1024;
/// Réponses de l'émulateur pas encore écrites dans le PTY. Au-delà, les nouvelles sont jetées
/// (comme xterm) : une application qui interroge sans lire son entrée ne fait pas grossir le démon.
const MAX_REPLIES: usize = 64 * 1024;
/// Opérations en file d'écriture d'un terminal ; pleine, la frappe est refusée (`busy`).
const OPS: usize = 256;
/// Octets de frappe en file d'écriture d'un terminal (son programme peut ne pas lire) ; au-delà,
/// `busy`, comme `MAX_REPLIES`.
const MAX_INPUT: usize = 1024 * 1024;

/// Opération sur le PTY, faite dans l'ordre par la tâche d'écriture du terminal.
pub(super) enum Op {
    Write(Vec<u8>),
    /// Réponse de l'émulateur, comptée dans `MAX_REPLIES`.
    Reply(Vec<u8>),
    Resize((u16, u16)),
    /// Émulateur en panne : le shell n'a plus d'écran.
    Kill,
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
    /// Octets du PTY et offset de leur fin.
    Data(Vec<u8>, u64),
    /// `Exit` lu après toutes les données : l'accuser avec la fin du flux.
    Exited,
    Resize(u16, u16),
    Palette(ReplyPalette, (u16, u16)),
    /// Lectures en attente (`Read`).
    Wake,
    Close,
    #[cfg(test)]
    Panic,
}

/// Lecture de l'état de l'émulateur : servie après le bloc d'octets en cours, sans attendre ceux
/// déjà en file (jusqu'à 8 Mio quand le PTY inonde).
enum Read {
    Attach(oneshot::Sender<(Vec<Vec<u8>>, Arc<View>)>),
    View(oneshot::Sender<Arc<View>>),
    Scrollback(Range<usize>, oneshot::Sender<Vec<Row>>),
}

type Reads = Arc<Mutex<Vec<Read>>>;

fn take(reads: &Reads) -> Vec<Read> {
    std::mem::take(&mut *reads.lock().unwrap_or_else(|e| e.into_inner()))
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
    reads: Reads,
    /// Octets confiés au thread, pas encore traités.
    pending: Arc<AtomicUsize>,
    generation: watch::Receiver<u64>,
    /// File d'écriture propre au terminal : un PTY qui ne lit plus ne retarde pas les autres.
    ops: mpsc::Sender<Op>,
    /// Octets de frappe dans cette file.
    input: Arc<AtomicUsize>,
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
        let reads = Reads::default();
        let replies = Arc::new(AtomicUsize::new(0));
        let input = Arc::new(AtomicUsize::new(0));
        let (ops, ops_rx) = mpsc::channel(OPS);
        let (acks_tx, acks_rx) = watch::channel((accepted, false));
        tokio::spawn(write_ops(
            id.clone(),
            ops_rx,
            out.host.clone(),
            replies.clone(),
            input.clone(),
        ));
        tokio::spawn(acks(id.clone(), acks_rx, out.host.clone()));
        let session = Session {
            id: id.clone(),
            cmds: Some(rx),
            emu: Emulator::new(cols, rows, DEFAULT_SCROLLBACK),
            meta: meta.clone(),
            reads: reads.clone(),
            pending: pending.clone(),
            acks: acks_tx,
            processed: accepted,
            paused: false,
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
            .spawn(move || session.run())?;
        Ok(Arc::new(Terminal {
            id,
            cwd,
            background,
            meta,
            cmd,
            reads,
            pending,
            generation,
            ops,
            input,
        }))
    }

    /// `n` places dans la file d'écriture et `input` octets de frappe, pris d'un coup ; `busy` si
    /// la file est pleine. Les octets sont rendus par la tâche d'écriture (`Op::Write`).
    pub fn reserve(
        &self,
        n: usize,
        input: usize,
    ) -> Result<mpsc::PermitIterator<'_, Op>, v1::Error> {
        let busy = || error("busy", "file d'écriture du terminal pleine");
        // Une frappe seule passe toujours, même plus grande que la borne (une trame au plus).
        self.input
            .try_update(Ordering::AcqRel, Ordering::Acquire, |queued| {
                (queued == 0 || queued + input <= MAX_INPUT).then_some(queued + input)
            })
            .map_err(|_| busy())?;
        self.ops.try_reserve_many(n).map_err(|_| {
            self.input.fetch_sub(input, Ordering::AcqRel);
            busy()
        })
    }

    pub fn meta(&self) -> MutexGuard<'_, Meta> {
        // Aucune section critique ne panique ; un poison ne laisse rien d'incohérent.
        self.meta.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Faux une fois le thread arrêté.
    pub fn send(&self, cmd: Cmd) -> bool {
        self.cmd.send(cmd).is_ok()
    }

    /// Confie à l'émulateur les octets du PTY qui finissent à `end`.
    pub fn feed(&self, data: Vec<u8>, end: u64) {
        let len = data.len();
        self.pending.fetch_add(len, Ordering::AcqRel);
        if !self.send(Cmd::Data(data, end)) {
            self.pending.fetch_sub(len, Ordering::AcqRel);
        }
    }

    #[cfg(test)]
    pub fn pending(&self) -> usize {
        self.pending.load(Ordering::Acquire)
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

    async fn ask<T>(&self, read: impl FnOnce(oneshot::Sender<T>) -> Read) -> Option<T> {
        let (tx, rx) = oneshot::channel();
        self.reads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(read(tx));
        if !self.send(Cmd::Wake) {
            // Thread arrêté : les attentes échouent.
            take(&self.reads);
        }
        rx.await.ok()
    }

    /// Instantané en morceaux et vue au même instant ; `None` si le terminal est fermé.
    pub async fn attach(&self) -> Option<(Vec<Vec<u8>>, Arc<View>)> {
        self.ask(Read::Attach).await
    }

    pub async fn view(&self) -> Option<Arc<View>> {
        self.ask(Read::View).await
    }

    pub async fn scrollback(&self, range: Range<usize>) -> Option<Vec<Row>> {
        self.ask(|tx| Read::Scrollback(range, tx)).await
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
    /// Lâché avant de vider `reads` : une lecture ajoutée ensuite voit le thread arrêté.
    cmds: Option<std_mpsc::Receiver<Cmd>>,
    emu: Emulator,
    meta: Arc<Mutex<Meta>>,
    reads: Reads,
    pending: Arc<AtomicUsize>,
    /// Accusé à envoyer au pty-host (offset, `exit_seen`), lu par la tâche `acks`.
    acks: watch::Sender<(u64, bool)>,
    /// Fin des octets traités.
    processed: u64,
    /// Plus d'accusé : trop d'octets en attente.
    paused: bool,
    generation: watch::Sender<u64>,
    events: broadcast::Sender<v1::Event>,
    ops: mpsc::Sender<Op>,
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
    fn run(mut self) {
        while let Some(cmd) = self.cmds.as_ref().and_then(|rx| rx.recv().ok()) {
            match cmd {
                Cmd::Data(data, end) => self.feed(&data, end),
                Cmd::Exited => {
                    self.acks.send_replace((self.processed, true));
                }
                Cmd::Resize(cols, rows) => {
                    self.emu.resize(cols, rows);
                    self.epoch += 1;
                    self.changed();
                }
                Cmd::Palette(palette, (width, height)) => {
                    self.emu.set_reply_palette(palette);
                    self.emu.set_cell_size(width, height);
                }
                Cmd::Wake => {}
                Cmd::Close => break,
                #[cfg(test)]
                Cmd::Panic => panic!("panne d'émulateur provoquée"),
            }
            for read in take(&self.reads) {
                self.read(read);
            }
        }
    }

    fn read(&mut self, read: Read) {
        match read {
            Read::Attach(reply) => {
                let chunks = self.emu.snapshot().chunks(CHUNK);
                let _ = reply.send((chunks, self.view()));
            }
            Read::View(reply) => {
                let _ = reply.send(self.view());
            }
            Read::Scrollback(range, reply) => {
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
        }
    }

    fn feed(&mut self, data: &[u8], end: u64) {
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
            let len = replies.len();
            let room = self.replies.load(Ordering::Acquire) + len <= MAX_REPLIES;
            let queued = room && {
                self.replies.fetch_add(len, Ordering::AcqRel);
                self.ops.try_send(Op::Reply(replies)).is_ok() || {
                    self.replies.fetch_sub(len, Ordering::AcqRel);
                    false
                }
            };
            if !queued && !self.replies_dropped {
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

        self.processed = end;
        let left = self.pending.fetch_sub(data.len(), Ordering::AcqRel) - data.len();
        if left > HIGH {
            self.paused = true;
        } else if left < LOW {
            self.paused = false;
        }
        if !self.paused {
            self.acks.send_if_modified(|ack| {
                let new = ack.0 != end;
                ack.0 = end;
                new
            });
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

/// Fin de la session, normale ou par panique : une panne ferme le terminal (sortie au code inconnu,
/// shell tué, flux finis) sans toucher aux autres.
impl Drop for Session {
    fn drop(&mut self) {
        // Lectures demandées avant l'arrêt : leurs attentes échouent.
        self.cmds = None;
        take(&self.reads);
        if !std::thread::panicking() {
            return;
        }
        tracing::error!(pty_id = self.id, "émulateur en panne : terminal fermé");
        let first = {
            let mut meta = self.meta.lock().unwrap_or_else(|e| e.into_inner());
            meta.exit.is_none() && {
                meta.exit = Some(None);
                true
            }
        };
        if first {
            let exited = v1::TerminalExited {
                terminal_id: self.id.clone(),
                code: None,
            };
            let _ = self.events.send(event(event::Kind::TerminalExited(exited)));
        }
        let _ = self.ops.try_send(Op::Kill);
    }
}

/// Écrit dans le PTY, dans l'ordre, les opérations d'un terminal, sur la connexion du moment.
/// N'attend que les réponses du pty-host : jamais la tâche qui vide ses événements.
async fn write_ops(
    pty_id: String,
    mut ops: mpsc::Receiver<Op>,
    host: watch::Receiver<Host>,
    replies: Arc<AtomicUsize>,
    input: Arc<AtomicUsize>,
) {
    while let Some(op) = ops.recv().await {
        let client = host.borrow().clone();
        let (reply_len, input_len) = match &op {
            Op::Reply(data) => (data.len(), 0),
            Op::Write(data) => (0, data.len()),
            _ => (0, 0),
        };
        let result = match (client, op) {
            (None, _) => Err(unavailable()),
            (Some(c), Op::Write(data) | Op::Reply(data)) => {
                c.write(&pty_id, data).await.map_err(pty_host_error)
            }
            (Some(c), Op::Resize((cols, rows))) => c
                .resize(&pty_id, cols.into(), rows.into())
                .await
                .map_err(pty_host_error),
            (Some(c), Op::Kill) => c.kill(&pty_id, 0).await.map_err(pty_host_error),
        };
        replies.fetch_sub(reply_len, Ordering::AcqRel);
        input.fetch_sub(input_len, Ordering::AcqRel);
        if let Err(e) = result {
            tracing::debug!(pty_id, error = e.message, "écriture perdue");
        }
    }
}

/// Accuse au pty-host les octets traités par l'émulateur, sur la connexion du moment (de nouveau à
/// chaque reconnexion). Un terminal en retard n'accuse plus : seul son PTY est mis en pause par
/// l'hôte, à `CAP` (8 Mio) non accusés.
// ponytail: jusqu'à 8 Mio en attente dans le démon par PTY qui inonde ; borne de l'hôte, pas d'ici.
async fn acks(
    pty_id: String,
    mut acks: watch::Receiver<(u64, bool)>,
    mut host: watch::Receiver<Host>,
) {
    loop {
        tokio::select! {
            changed = acks.changed() => if changed.is_err() { return },
            changed = host.changed() => if changed.is_err() { return },
        }
        // Tâche 7 : l'offset accusé deviendra min(journalisé, traité).
        let (offset, exit_seen) = *acks.borrow_and_update();
        let client = host.borrow_and_update().clone();
        if let Some(client) = client {
            let _ = client.ack(&pty_id, offset, exit_seen).await;
        }
    }
}
