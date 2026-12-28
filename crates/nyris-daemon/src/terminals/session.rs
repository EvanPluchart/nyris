//! Un terminal : son émulateur sur un thread dédié (le parseur ne bloque jamais l'exécuteur tokio),
//! ses métadonnées, et les demandes que le reste du démon lui adresse. Le même thread tient sa
//! persistance (spec §5.4) : chaque bloc d'octets est écrit au journal avant d'être traité, et un point
//! de reprise remplace le journal toutes les 5 Mio ou 60 s d'activité, à un point sûr de l'analyseur.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc as std_mpsc};
use std::time::{Duration, Instant};

use nyris_protocol::term::{cells, logical_lines};
use nyris_protocol::v1::{self, event};
use nyris_term::{Cursor, Emulator, ReplyPalette, Row};
use prost::Message;
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use super::journal::{Journal, Mark};
use super::osc;
use super::search;
use super::{Host, MESSAGE_BUDGET, checkpoint, error, logged, pty_host_error, unavailable};

/// Morceaux de l'instantané envoyé à l'attachement.
const CHUNK: usize = 64 * 1024;
/// Une URL locale signalée au plus une fois par terminal à ce rythme (`Outputs::local_url`).
const LOCAL_URL_EVERY: Duration = Duration::from_secs(5);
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
/// Point de reprise dès que le journal atteint cette taille (contrainte globale)…
const CHECKPOINT_BYTES: u64 = 5 * 1024 * 1024;
/// … ou après cette durée d'activité.
#[cfg(not(test))]
const CHECKPOINT_EVERY: Duration = Duration::from_secs(60);
#[cfg(test)]
const CHECKPOINT_EVERY: Duration = Duration::from_millis(300);
/// Toujours pas de point sûr à cette taille (séquence sans fin, flux hostile) : il est forcé, pour que
/// le journal reste borné sur le disque.
const FORCE_BYTES: u64 = 2 * CHECKPOINT_BYTES;
/// Nouvel essai après un point de reprise en échec (disque plein…).
const RETRY: Duration = Duration::from_secs(1);
/// Repères de l'intégration au shell : au plus un lot d'événements par terminal à ce rythme…
const MARKS_EVERY: Duration = Duration::from_millis(50);
/// … et au plus une écriture du dossier courant et des repères en base (plus au point de reprise et à
/// la sortie).
const CWD_SAVE_EVERY: Duration = Duration::from_secs(1);
/// Sortie de la dernière commande gardée au plus, en fin (spec §5.6).
pub(super) const MAX_OUTPUT: usize = 1024 * 1024;
/// Lignes d'historique lues à la fois pour cette sortie.
const OUTPUT_BLOCK: usize = 256;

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
    /// Dossier courant : celui du lancement, puis celui que suivent OSC 7 ou l'inspection.
    pub cwd: String,
    /// Un OSC 7 est arrivé : le dossier courant vient de l'intégration, sans inspection.
    pub cwd_reported: bool,
    /// Premier repère OSC 133 A vu : le shell a affiché son invite. Persisté (un démon relancé le relit),
    /// remis à faux pour un shell relancé (`reborn`).
    pub shell_ready: bool,
    /// Dernier repère OSC 133 lu : A ou B, le shell est à son invite (`^L` la redessine). Persisté
    /// comme `shell_ready`.
    pub last_phase: Option<v1::CommandPhase>,
    /// Repères OSC 133 A lus depuis le lancement du démon (mémoire seulement) : situe une invite avant ou
    /// après l'écriture d'une commande d'agent (J6b).
    pub prompts: u64,
    /// Une frappe d'un client est arrivée depuis le dernier repère OSC 133 A ou B : l'utilisateur
    /// saisit peut-être une ligne, une commande d'agent ne doit pas s'y coller (J6b).
    pub typed: bool,
    /// Nom court du programme lancé par le démon dans ce PTY (le shell) ; `None` : inconnu (terminal
    /// retrouvé chez le pty-host après un redémarrage du démon seul).
    pub shell: Option<String>,
    /// Sortie de la dernière commande finie, entre ses repères C et D (`None` : inconnue ou perdue).
    pub last_output: Option<String>,
    /// Début de cette sortie perdu (historique tourné, ou plus de `MAX_OUTPUT`).
    pub last_truncated: bool,
    /// Code du dernier repère D.
    pub last_exit_code: Option<i32>,
    /// Dernière inspection du dossier par le pty-host (`TerminalList`), au plus une par seconde.
    pub inspected: Option<std::time::Instant>,
    /// Tours de la boucle du thread (un thread au repos n'en fait plus).
    #[cfg(test)]
    pub loops: u64,
    /// Écritures du dossier courant et des repères en base, par terminal : un compteur global verrait
    /// celles des autres tests.
    #[cfg(test)]
    pub saves: u64,
    /// Lignes d'historique lues par la dernière lecture de sortie (repère D).
    #[cfg(test)]
    pub rows_read: usize,
    pub title: Option<String>,
    /// Espace de travail du terminal (`TerminalCreate.workspace_id`), `None` hors espace.
    pub workspace_id: Option<String>,
    /// Titre et couleur de l'onglet qui l'adoptera (`TerminalCreate.tab_title`, `.tab_color`), nettoyés.
    pub tab_title: Option<String>,
    pub tab_color: Option<String>,
    /// `Some(code)` une fois sorti ; `code` `None` : inconnu.
    pub exit: Option<Option<i32>>,
    pub cols: u16,
    pub rows: u16,
    /// Connexion pilote : la dernière (hors CLI) qui a tapé ou redimensionné.
    pub pilot: Option<u64>,
    /// Flux ouverts (`frames::push`) par connexion : un pilote sans flux ne reçoit plus le
    /// presse-papiers d'un programme.
    pub streams: HashMap<u64, usize>,
    /// Taille de la vue de chaque connexion qui l'a donnée.
    pub views: HashMap<u64, (u16, u16)>,
    /// Fin des octets du PTY acceptés (le rejeu après reconnexion est dédoublonné).
    pub accepted: u64,
    /// Restauré au démarrage, pas encore vu dans la réponse à `List` : PTY vivant (handover) ou
    /// disparu (redémarrage de la machine).
    pub restored: bool,
    /// `TerminalKill` reçu : le terminal est oublié une fois sa sortie accusée (`acks`).
    pub kill_requested: bool,
    /// Shell relancé après un redémarrage (`reborn`), `Spawn` pas encore abouti : `kill` passe par
    /// la tâche de relance.
    pub reborning: bool,
    /// Son processus d'origine est perdu : ce qui y tourne depuis est un shell neuf (`reborn`).
    pub reborn: bool,
    /// Relance différée (`Spawn` refusé, pty-host injoignable) : aucun shell, aucun `Spawn` en vol.
    /// Seul cet état se relance tout de suite (`relaunch`) ; un pid 0 sans lui est une création ou une
    /// restauration en cours.
    pub spawn_deferred: bool,
}

pub(super) enum Cmd {
    /// Octets du PTY et offset de leur fin.
    Data(Vec<u8>, u64),
    /// `Exit` du PTY (code `None` : inconnu), derrière ses dernières données : noté en base, publié,
    /// puis accusé avec la fin du flux, une fois tout ce qui le précède traité et journalisé.
    Exited(Option<i32>),
    /// PTY disparu (redémarrage de la machine) : séparateur après l'historique, puis un flux neuf qui
    /// repart de l'offset 0 (point de reprise à 0, journal vidé), pour le shell relancé. Le second
    /// champ répond une fois l'accusé remis à zéro : plus aucun accusé de l'ancien flux n'est publié.
    Reborn(String, oneshot::Sender<()>),
    /// Avis du démon (shell réglé introuvable) : écrit dans l'émulateur comme le séparateur de
    /// `Reborn`, hors du flux du PTY, puis point de reprise, pour qu'il survive à un redémarrage.
    Notice(String),
    Resize(u16, u16),
    Palette(ReplyPalette, (u16, u16)),
    /// Effacer ou réinitialiser à la demande d'un client : journalisé, puis appliqué.
    Mark(Mark),
    /// Verdict de la sonde 7501 `seq` : `true` (agent du catalogue au premier plan) ajoute la réponse.
    StatusVerdict(u64, bool),
    /// Lectures en attente (`Read`).
    Wake,
    /// Terminal oublié : le thread s'arrête et supprime son dossier.
    Close,
    #[cfg(test)]
    Panic,
}

/// Lecture de l'état de l'émulateur : servie après le bloc d'octets en cours, sans attendre ceux
/// déjà en file (jusqu'à 8 Mio quand le PTY inonde).
enum Read {
    Attach(oneshot::Sender<(Vec<Vec<u8>>, Arc<View>)>),
    View(oneshot::Sender<Arc<View>>),
    Scrollback(Range<usize>, oneshot::Sender<v1::Rows>),
    Search(search::Query, oneshot::Sender<v1::SearchResult>),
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
    /// Forme, clignotement, posés par le programme (voir `Emulator::cursor_style`).
    pub style: (u8, bool, bool),
    pub title: Option<String>,
    /// Couleurs posées par l'application (index alacritty, 0xRRGGBB).
    pub colors: Vec<(u16, [u8; 3])>,
    /// Lignes entrées dans l'historique de l'écran actif (`Emulator::lines_pushed`).
    pub scrolled: u64,
    /// Change quand l'historique est remplacé : bascule d'écran, effacement, redimensionnement.
    pub epoch: u64,
    /// Dernière écriture OSC 52 vécue en direct, et son numéro (croissant, à partir de 1).
    pub clipboard: Option<(u64, Arc<str>)>,
}

pub(super) struct Terminal {
    pub id: String,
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
    /// Tenu par la tâche d'accusés de la lecture d'un accusé à son envoi : le prendre attend qu'un
    /// accusé déjà lu soit parti.
    pub acks_turn: Arc<tokio::sync::Mutex<()>>,
}

/// Ce qu'un terminal publie, et la connexion au pty-host du moment.
#[derive(Clone)]
pub(super) struct Outputs {
    pub events: broadcast::Sender<v1::Event>,
    pub host: watch::Receiver<Host>,
    /// Base, pour noter la sortie d'un émulateur en panne (absente des tests unitaires).
    pub db: Option<Arc<Mutex<crate::db::Db>>>,
    /// Terminaux tués à la demande à oublier, une fois leur sortie accusée.
    pub reap: mpsc::UnboundedSender<String>,
    /// Une URL `localhost:<port>` vient de paraître : le service des ports relit (J5e). Pas le canal
    /// `Activity`, qu'un serveur qui écrit son URL à chaque requête noierait.
    pub local_url: Arc<tokio::sync::Notify>,
    /// Repères d'agent (OSC 7501, 9, 777) vers `Agents` (J6a), qui décide selon le premier plan.
    pub agent: mpsc::UnboundedSender<AgentSignal>,
}

/// Repère d'agent lu dans le flux d'un terminal (J6a, spec §5.4), à juger côté asynchrone : seul un agent
/// du catalogue au premier plan est cru.
#[derive(Debug)]
pub(crate) enum AgentSignal {
    /// Sonde `OSC 7501 ; ?` numéro `seq` : réponse retenue jusqu'à `Cmd::StatusVerdict(seq, …)`.
    StatusQuery(String, u64),
    Status(String, osc::StatusReport),
    Notify(String, Option<String>, String),
    /// Un shell neuf vient d'être lancé sous cet identifiant (`reborn`), à la place d'un processus perdu ;
    /// vrai : son PTY avait disparu (redémarrage de la machine ou du pty-host), faux : terminal sorti
    /// relancé à la demande.
    Reborn(String, bool),
}

/// Réponses retenues derrière une sonde 7501 (spec §5.4 c) : la réponse à la sonde passe avant celles qui
/// la suivent dans le flux (DA1), et aucune ne part avant que le premier plan soit connu.
#[derive(Debug)]
enum Held {
    Bytes(Vec<u8>),
    /// Sonde numéro `seq`, tenue pour refusée passé l'échéance.
    Probe(u64, Instant),
}

/// Attente d'un verdict, au plus : passé ce délai, la sonde est tenue pour venue d'un simple shell.
const PROBE_WAIT: Duration = Duration::from_millis(250);
/// Éléments retenus au plus derrière les sondes : au-delà, une sonde n'est plus répondue.
const HELD_MAX: usize = 64;

/// Persistance d'un terminal : son dossier `terminals_dir()/<id>`, son journal et l'état de son point de
/// reprise. Tenue par le thread de l'émulateur.
pub(super) struct Store {
    dir: PathBuf,
    journal: Journal,
    /// Point de reprise initial à écrire (terminal neuf) : il porte la taille de départ.
    fresh: bool,
    checkpointed: Instant,
    /// Octets reçus depuis le dernier point de reprise.
    active: bool,
    /// Écriture du journal en échec : les octets suivants ne sont plus journalisés ni accusés, jusqu'au
    /// prochain point de reprise réussi (qui les contient tous).
    broken: bool,
    /// Point de reprise en échec : pas de nouvel essai avant.
    retry_at: Option<Instant>,
}

impl Store {
    /// Terminal neuf : journal vide, point de reprise initial au lancement du thread.
    pub fn create(dir: PathBuf) -> io::Result<Store> {
        Store::open(dir, 0, 0).map(|store| Store {
            fresh: true,
            ..store
        })
    }

    /// Terminal restauré : le journal garde ses `journal_len` octets relus.
    pub fn open(dir: PathBuf, journal_len: u64, next_seq: u64) -> io::Result<Store> {
        crate::private::dir(&dir)?;
        let journal = Journal::open(&dir.join(super::journal::FILE), journal_len, next_seq)?;
        Ok(Store {
            dir,
            journal,
            fresh: false,
            checkpointed: Instant::now(),
            active: false,
            broken: false,
            retry_at: None,
        })
    }

    /// `fsync` du journal par `syncer` (tests : disque bloqué).
    #[cfg(test)]
    pub fn set_syncer(&mut self, syncer: super::journal::Syncer) {
        self.journal.set_syncer(syncer);
    }
}

impl Terminal {
    /// Lance le thread de l'émulateur `emu` (neuf ou restauré). `accepted` : décalage du prochain octet
    /// attendu du PTY ; `store` : sa persistance (aucune dans les tests unitaires).
    pub fn start(
        id: String,
        cwd: String,
        background: bool,
        emu: Emulator,
        accepted: u64,
        store: Option<Store>,
        out: Outputs,
    ) -> io::Result<Arc<Terminal>> {
        let (cmd, rx) = std_mpsc::channel();
        let (generation_tx, generation) = watch::channel(0);
        let (cols, rows) = emu.size();
        let title = emu.title().map(osc::clean_title);
        let meta = Arc::new(Mutex::new(Meta {
            pid: 0,
            cwd,
            cwd_reported: false,
            shell_ready: false,
            last_phase: None,
            prompts: 0,
            typed: false,
            shell: None,
            last_output: None,
            last_truncated: false,
            last_exit_code: None,
            inspected: None,
            #[cfg(test)]
            loops: 0,
            #[cfg(test)]
            saves: 0,
            #[cfg(test)]
            rows_read: 0,
            title: title.clone(),
            workspace_id: None,
            tab_title: None,
            tab_color: None,
            exit: None,
            cols,
            rows,
            pilot: None,
            streams: HashMap::new(),
            views: HashMap::new(),
            accepted,
            restored: false,
            kill_requested: false,
            reborning: false,
            reborn: false,
            spawn_deferred: false,
        }));
        let pending = Arc::new(AtomicUsize::new(0));
        let reads = Reads::default();
        let replies = Arc::new(AtomicUsize::new(0));
        let input = Arc::new(AtomicUsize::new(0));
        let (ops, ops_rx) = mpsc::channel(OPS);
        let (acks_tx, acks_rx) = watch::channel((accepted, false));
        let acks_turn = Arc::new(tokio::sync::Mutex::new(()));
        tokio::spawn(write_ops(
            id.clone(),
            ops_rx,
            out.host.clone(),
            replies.clone(),
            input.clone(),
        ));
        tokio::spawn(acks(
            id.clone(),
            acks_rx,
            out.host.clone(),
            meta.clone(),
            out.reap,
            acks_turn.clone(),
        ));
        let session = Session {
            id: id.clone(),
            cmds: Some(rx),
            emu,
            meta: meta.clone(),
            reads: reads.clone(),
            pending: pending.clone(),
            acks: acks_tx,
            processed: accepted,
            journaled: accepted,
            exited: false,
            store,
            paused: false,
            generation: generation_tx,
            events: out.events,
            db: out.db,
            ops: ops.clone(),
            replies,
            replies_dropped: false,
            view: None,
            title,
            epoch: 0,
            clipboard: None,
            marks: Marks::default(),
            local_url: out.local_url,
            local_url_at: None,
            agent: out.agent,
            held: std::collections::VecDeque::new(),
            probe_seq: 0,
        };
        std::thread::Builder::new()
            .name(format!("terminal-{id}"))
            .spawn(move || session.run())?;
        Ok(Arc::new(Terminal {
            id,
            background,
            meta,
            cmd,
            reads,
            pending,
            generation,
            ops,
            input,
            acks_turn,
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
        // Une frappe seule passe toujours, même plus grande que la borne (une trame au plus), et un
        // redimensionnement (aucun octet) n'est jamais refusé pour les octets en file.
        self.input
            .try_update(Ordering::AcqRel, Ordering::Acquire, |queued| {
                (input == 0 || queued == 0 || queued + input <= MAX_INPUT).then_some(queued + input)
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

    /// Nouveau dossier courant (inspection) : noté et publié s'il a changé.
    pub fn set_cwd(&self, cwd: String, out: &Outputs) {
        note_cwd(&self.meta, &self.id, cwd, out.db.as_deref(), &out.events);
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

    /// Verrou des métadonnées tenu par quelqu'un d'autre.
    #[cfg(test)]
    pub fn meta_busy(&self) -> bool {
        matches!(
            self.meta.try_lock(),
            Err(std::sync::TryLockError::WouldBlock)
        )
    }

    /// Change à chaque modification de l'écran ; fermé quand le thread s'arrête.
    pub fn generation(&self) -> watch::Receiver<u64> {
        self.generation.clone()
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

    /// Lignes d'historique, avec le compteur et l'époque du moment (`v1::Rows`).
    pub async fn scrollback(&self, range: Range<usize>) -> Option<v1::Rows> {
        self.ask(|tx| Read::Scrollback(range, tx)).await
    }

    /// Correspondances dans l'écran et l'historique, avec l'époque du moment.
    pub async fn search(&self, query: search::Query) -> Option<v1::SearchResult> {
        self.ask(|tx| Read::Search(query, tx)).await
    }
}

/// `localhost:`, `127.0.0.1:` ou `[::1]:` suivi d'un chiffre. Une URL coupée entre deux tranches est
/// manquée : le scan de 30 s la rattrape.
pub(super) fn mentions_local_port(data: &[u8]) -> bool {
    [&b"localhost:"[..], b"127.0.0.1:", b"[::1]:"]
        .iter()
        .any(|needle| {
            data.windows(needle.len() + 1)
                .any(|w| w.starts_with(needle) && w[needle.len()].is_ascii_digit())
        })
}

fn event(kind: event::Kind) -> v1::Event {
    v1::Event { kind: Some(kind) }
}

/// Dossier courant de `id` : s'il change, noté (métadonnées, puis base pour un shell relancé après un
/// redémarrage) et publié.
fn note_cwd(
    meta: &Mutex<Meta>,
    id: &str,
    cwd: String,
    db: Option<&Mutex<crate::db::Db>>,
    events: &broadcast::Sender<v1::Event>,
) {
    {
        let mut meta = meta.lock().unwrap_or_else(|e| e.into_inner());
        if meta.cwd == cwd {
            return;
        }
        meta.cwd.clone_from(&cwd);
    }
    if let Some(db) = db {
        let db = db.lock().unwrap_or_else(|e| e.into_inner());
        logged("dossier courant", id, db.terminal_set_cwd(id, &cwd));
    }
    let cwd = v1::TerminalCwd {
        terminal_id: id.into(),
        cwd,
    };
    let _ = events.send(event(event::Kind::TerminalCwd(cwd)));
}

fn hash_row(row: &Row) -> u64 {
    let mut hasher = DefaultHasher::new();
    row.encode_to_vec().hash(&mut hasher);
    hasher.finish()
}

/// `row` réduite à ses `cols` premières colonnes, texte seul.
fn cut_row(row: &Row, cols: usize) -> Row {
    let text = cells(row)
        .iter()
        .take(cols)
        .filter(|c| c.width > 0)
        .map(|c| c.text)
        .collect();
    let run = v1::StyleRun {
        text,
        ..Default::default()
    };
    Row {
        runs: vec![run],
        wrapped: false,
        ..Default::default()
    }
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
    /// Fin des octets écrits au journal (ou dans un point de reprise).
    journaled: u64,
    /// `Exit` reçu : à accuser avec la fin du flux.
    exited: bool,
    store: Option<Store>,
    /// Plus d'accusé : trop d'octets en attente.
    paused: bool,
    generation: watch::Sender<u64>,
    events: broadcast::Sender<v1::Event>,
    db: Option<Arc<Mutex<crate::db::Db>>>,
    ops: mpsc::Sender<Op>,
    /// Octets de réponse en file d'écriture.
    replies: Arc<AtomicUsize>,
    replies_dropped: bool,
    /// Vue de l'écran courant, calculée à la première demande.
    view: Option<Arc<View>>,
    title: Option<String>,
    epoch: u64,
    /// Voir `View::clipboard`.
    clipboard: Option<(u64, Arc<str>)>,
    marks: Marks,
    local_url: Arc<tokio::sync::Notify>,
    /// Dernier signal d'URL locale de ce terminal.
    local_url_at: Option<Instant>,
    agent: mpsc::UnboundedSender<AgentSignal>,
    /// Réponses retenues derrière des sondes 7501 ; vide : rien de retenu.
    held: std::collections::VecDeque<Held>,
    /// Numéro de la prochaine sonde.
    probe_seq: u64,
}

/// Repères de l'intégration au shell lus dans les octets du PTY. N'importe quel programme peut en écrire,
/// en boucle : seul le dernier état part, au plus toutes les `MARKS_EVERY` (événements) et
/// `CWD_SAVE_EVERY` (base) ; les métadonnées, elles, suivent aussitôt.
#[derive(Default)]
struct Marks {
    scanner: osc::Scanner,
    /// Dossier à publier.
    cwd: Option<String>,
    /// Dernier repère de chaque phase à publier, dans l'ordre de leur dernière arrivée.
    commands: Vec<(v1::CommandPhase, Option<i32>)>,
    published: Option<Instant>,
    /// Ligne du dernier repère C (`Session::line`), pas encore suivi de son D.
    started: Option<(u64, u64)>,
    /// `Meta.cwd` ou les repères pas encore écrits en base.
    unsaved: bool,
    /// Dont la dernière sortie (repère D) : seule elle la fait réécrire.
    output_unsaved: bool,
    saved: Option<Instant>,
}

impl Marks {
    /// Échéance de la prochaine publication ; `now`, l'horloge de l'appelant, si rien n'est encore
    /// parti (jamais une seconde lecture de l'horloge, qui serait toujours en avance sur la sienne).
    fn publish_due(&self, now: Instant) -> Option<Instant> {
        let pending = self.cwd.is_some() || !self.commands.is_empty();
        pending.then(|| self.published.map_or(now, |at| at + MARKS_EVERY))
    }

    fn save_due(&self, now: Instant) -> Option<Instant> {
        self.unsaved
            .then(|| self.saved.map_or(now, |at| at + CWD_SAVE_EVERY))
    }
}

impl Session {
    fn run(mut self) {
        if self.store.as_ref().is_some_and(|s| s.fresh) {
            self.checkpoint();
        }
        while let Some(rx) = self.cmds.as_ref() {
            #[cfg(test)]
            {
                self.meta.lock().unwrap_or_else(|e| e.into_inner()).loops += 1;
            }
            let cmd = match self.deadline() {
                Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                    Ok(cmd) => Some(cmd),
                    Err(std_mpsc::RecvTimeoutError::Timeout) => None,
                    Err(std_mpsc::RecvTimeoutError::Disconnected) => break,
                },
                None => match rx.recv() {
                    Ok(cmd) => Some(cmd),
                    Err(_) => break,
                },
            };
            match cmd {
                Some(Cmd::Data(data, end)) => {
                    self.journal(|j| j.data(end - data.len() as u64, &data));
                    self.feed(&data, end);
                }
                Some(Cmd::Exited(code)) => {
                    self.save(true);
                    self.note_exit(code);
                    self.exited = true;
                    self.publish_ack();
                }
                Some(Cmd::Reborn(separator, reset)) => {
                    // Un shell neuf : rien de l'ancien ne lui répond.
                    self.held.clear();
                    self.reborn(&separator);
                    let _ = reset.send(());
                }
                Some(Cmd::Notice(text)) => {
                    self.apply(|emu| emu.feed(text.as_bytes()));
                    self.checkpoint();
                }
                Some(Cmd::Resize(cols, rows)) => {
                    self.emu.resize(cols, rows);
                    let size = self.emu.size();
                    let end = self.processed;
                    self.journal(|j| j.resize(end, size));
                    self.epoch += 1;
                    self.changed();
                }
                Some(Cmd::Palette(palette, (width, height))) => {
                    self.emu.set_reply_palette(palette);
                    self.emu.set_cell_size(width, height);
                }
                Some(Cmd::Mark(mark)) => self.transition(mark),
                Some(Cmd::StatusVerdict(seq, agent)) => self.verdict(seq, agent),
                Some(Cmd::Wake) | None => {}
                Some(Cmd::Close) => {
                    self.forget();
                    break;
                }
                #[cfg(test)]
                Some(Cmd::Panic) => panic!("panne d'émulateur provoquée"),
            }
            self.housekeeping();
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
                let _ = reply.send(v1::Rows {
                    rows,
                    lines_pushed: self.emu.lines_pushed(),
                    epoch: self.epoch,
                });
            }
            Read::Search(query, reply) => {
                let found = search::search(
                    &self.emu,
                    self.epoch,
                    &query,
                    Instant::now() + search::MAX_TIME,
                );
                let _ = reply.send(found);
            }
        }
    }

    /// Écrit au journal, sauf s'il est en échec ; une erreur le met en échec.
    fn journal(&mut self, write: impl FnOnce(&mut Journal) -> io::Result<()>) {
        let Some(store) = &mut self.store else { return };
        store.active = true;
        if store.broken {
            return;
        }
        if let Err(e) = write(&mut store.journal) {
            tracing::error!(pty_id = self.id, error = %e, "journal du terminal : écriture en échec");
            store.broken = true;
        }
    }

    /// Transition venue d'ailleurs que des octets (échéance, demande d'un client) : journalisée pour que
    /// la relecture la rejoue au même endroit.
    fn transition(&mut self, mark: Mark) {
        let end = self.processed;
        self.journal(|j| j.mark(end, mark));
        self.apply(|emu| super::restore::apply_mark(emu, mark));
    }

    /// Octets du PTY à l'émulateur, par tranches entre les repères de l'intégration au shell : chacun est
    /// noté l'émulateur nourri jusqu'à lui (curseur à sa place). Métadonnées à jour aussitôt, publication
    /// et base au plus à leur rythme.
    fn feed(&mut self, data: &[u8], end: u64) {
        // Le délai d'abord : pendant le silence, aucune tranche n'est balayée.
        if self
            .local_url_at
            .is_none_or(|at| at.elapsed() >= LOCAL_URL_EVERY)
            && mentions_local_port(data)
        {
            self.local_url_at = Some(Instant::now());
            self.local_url.notify_one();
        }
        if self.store.as_ref().is_none_or(|s| !s.broken) {
            self.journaled = end;
        }
        let marks = self.marks.scanner.scan(data);
        let mut fed = 0;
        for (mark, at) in &marks {
            self.apply(|emu| emu.feed(&data[fed..*at]));
            fed = *at;
            self.note_mark(mark);
        }
        if fed < data.len() {
            self.apply(|emu| emu.feed(&data[fed..]));
        }
        if !marks.is_empty() {
            self.publish_marks();
        }
        self.processed = end;
        let left = self.pending.fetch_sub(data.len(), Ordering::AcqRel) - data.len();
        if left > HIGH {
            self.paused = true;
        } else if left < LOW {
            self.paused = false;
        }
        if !self.paused {
            self.publish_ack();
        }
    }

    /// Un repère, l'émulateur nourri jusqu'à lui. C : début de la sortie (ligne du curseur) ; D : texte
    /// de cette sortie, et son code.
    fn note_mark(&mut self, mark: &osc::Mark) {
        // Repères d'agent : jugés côté asynchrone, d'après le premier plan (spec §5.4).
        match mark {
            osc::Mark::StatusQuery => {
                // Un flot de sondes (`cat` d'un fichier) : au-delà de `HELD_MAX` éléments retenus, plus
                // aucune réponse ; une sonde qui suit une sonde sans verdict partage son verdict (un seul
                // signal, une seule lecture du premier plan).
                if self.held.len() >= HELD_MAX {
                    return;
                }
                let pending = self.held.iter().rev().find_map(|h| match h {
                    Held::Probe(seq, at) => Some((*seq, *at)),
                    Held::Bytes(_) => None,
                });
                if let Some((seq, at)) = pending {
                    self.held.push_back(Held::Probe(seq, at));
                    return;
                }
                let seq = self.probe_seq;
                self.probe_seq += 1;
                self.held
                    .push_back(Held::Probe(seq, Instant::now() + PROBE_WAIT));
                if self
                    .agent
                    .send(AgentSignal::StatusQuery(self.id.clone(), seq))
                    .is_err()
                {
                    self.verdict(seq, false);
                }
                return;
            }
            osc::Mark::Status(report) => {
                let _ = self
                    .agent
                    .send(AgentSignal::Status(self.id.clone(), report.clone()));
                return;
            }
            osc::Mark::Notify { title, body } => {
                let signal = AgentSignal::Notify(self.id.clone(), title.clone(), body.clone());
                let _ = self.agent.send(signal);
                return;
            }
            _ => {}
        }
        let finished = match mark {
            osc::Mark::Command(v1::CommandPhase::Running, _) => {
                self.marks.started = Some(self.line());
                None
            }
            // Une seule lecture de l'historique par commande, jamais pour un D sans C.
            osc::Mark::Command(v1::CommandPhase::Finished, _) => Some(
                self.marks
                    .started
                    .take()
                    .and_then(|start| self.output(start)),
            ),
            _ => None,
        };
        let mut meta = self.meta.lock().unwrap_or_else(|e| e.into_inner());
        match mark {
            osc::Mark::Cwd(cwd) => {
                meta.cwd_reported = true;
                if meta.cwd != *cwd {
                    meta.cwd.clone_from(cwd);
                    self.marks.cwd = Some(cwd.clone());
                    self.marks.unsaved = true;
                }
            }
            osc::Mark::StatusQuery | osc::Mark::Status(_) | osc::Mark::Notify { .. } => {}
            &osc::Mark::Command(phase, exit_code) => {
                meta.shell_ready |= phase == v1::CommandPhase::Prompt;
                meta.prompts += u64::from(phase == v1::CommandPhase::Prompt);
                if matches!(phase, v1::CommandPhase::Prompt | v1::CommandPhase::Input) {
                    meta.typed = false;
                }
                meta.last_phase = Some(phase);
                if let Some(output) = finished {
                    meta.last_truncated = output.as_ref().is_some_and(|(_, cut)| *cut);
                    meta.last_output = output.map(|(text, _)| text);
                    meta.last_exit_code = exit_code;
                    self.marks.output_unsaved = true;
                }
                self.marks.unsaved = true;
                self.marks.commands.retain(|(p, _)| *p != phase);
                self.marks.commands.push((phase, exit_code));
            }
        }
    }

    /// Ligne du curseur : époque de l'historique, et lignes entrées dans l'historique avant elle.
    fn line(&self) -> (u64, u64) {
        let line = self.emu.cursor().line;
        (self.epoch, self.emu.lines_pushed() + u64::from(line))
    }

    /// Texte des lignes de `start` à celle du curseur, celle-ci jusqu'au curseur, et vrai si son début
    /// est perdu : sorti de l'historique, ou au-delà de `MAX_OUTPUT` (gardé en fin). `None` si les
    /// lignes ont changé de place depuis (époque changée) ou si le curseur est remonté avant `start`.
    fn output(&self, (epoch, start): (u64, u64)) -> Option<(String, bool)> {
        let (epoch_now, end) = self.line();
        if epoch != epoch_now || start > end {
            return None;
        }
        let pushed = self.emu.lines_pushed();
        let oldest = pushed.saturating_sub(self.emu.history_size() as u64);
        let mut truncated = start < oldest;
        let start = start.max(oldest);
        // Historique : index 0 juste au-dessus de l'écran, la ligne `l` à l'index `pushed - 1 - l`.
        let history = usize::try_from(pushed.saturating_sub(start)).unwrap_or(usize::MAX);
        let cols = self.emu.size().0.into();
        let cursor = self.emu.cursor();
        // ponytail: écran entier encodé à chaque D (un flot de C/D le paie) ; seules les lignes utiles
        // si ça se voit au profilage.
        let screen = self.emu.visible_rows();
        let first = usize::try_from(start.saturating_sub(pushed)).unwrap_or(usize::MAX);
        let line = cursor.line as usize;
        let mut tail = screen.get(first..line).unwrap_or_default().to_vec();
        let cut = cursor.col as usize + usize::from(cursor.wrap_pending);
        if let Some(row) = screen.get(line).filter(|_| cut > 0) {
            tail.push(cut_row(row, cut));
        }
        // Historique lu par blocs, du plus récent au plus ancien, jusqu'à `MAX_OUTPUT` octets sûrs : les
        // lignes logiques d'un bloc pris seul (sans sauts de ligne, lignes coupées aux bords) ne sont
        // jamais plus longues que sa part du texte entier. Le texte des rangées lues est une fin du texte
        // entier (la plus ancienne peut continuer une ligne repliée : seul son début manque).
        let bound =
            |rows: &[Row]| -> usize { logical_lines(rows, cols).iter().map(String::len).sum() };
        let mut known = bound(&tail);
        let mut blocks = Vec::new();
        let mut read = 0;
        while read < history && known < MAX_OUTPUT {
            let mut block = self
                .emu
                .scrollback_rows(read..(read + OUTPUT_BLOCK).min(history));
            if block.is_empty() {
                break;
            }
            read += block.len();
            block.reverse();
            known += bound(&block);
            blocks.push(block);
        }
        #[cfg(test)]
        {
            self.meta
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .rows_read = read;
        }
        // Lignes de la sortie non lues : perdues pour le texte rendu.
        truncated |= read < history;
        let mut rows: Vec<Row> = blocks.into_iter().rev().flatten().collect();
        rows.extend(tail);
        let mut text = logical_lines(&rows, cols).join("\n");
        if text.len() > MAX_OUTPUT {
            let mut at = text.len() - MAX_OUTPUT;
            while !text.is_char_boundary(at) {
                at += 1;
            }
            text.drain(..at);
            truncated = true;
        }
        Some((text, truncated))
    }

    /// Publie les repères en attente si leur échéance est passée, et écrit le dossier en base de même.
    fn publish_marks(&mut self) {
        let now = Instant::now();
        if self.marks.publish_due(now).is_some_and(|at| now >= at) {
            self.marks.published = Some(now);
            if let Some(cwd) = self.marks.cwd.take() {
                let cwd = v1::TerminalCwd {
                    terminal_id: self.id.clone(),
                    cwd,
                };
                let _ = self.events.send(event(event::Kind::TerminalCwd(cwd)));
            }
            for (phase, exit_code) in std::mem::take(&mut self.marks.commands) {
                let command = v1::TerminalCommand {
                    terminal_id: self.id.clone(),
                    phase: phase.into(),
                    exit_code,
                };
                let _ = self
                    .events
                    .send(event(event::Kind::TerminalCommand(command)));
            }
        }
        self.save(false);
    }

    /// Écrit en base le dossier courant et les repères s'ils ont changé : à leur échéance, ou tout de
    /// suite (`now`).
    fn save(&mut self, now: bool) {
        let clock = Instant::now();
        let due = self
            .marks
            .save_due(clock)
            .is_some_and(|at| now || clock >= at);
        if !due {
            return;
        }
        self.marks.unsaved = false;
        self.marks.saved = Some(clock);
        let output = std::mem::take(&mut self.marks.output_unsaved);
        let Some(db) = &self.db else { return };
        #[cfg(test)]
        {
            self.meta.lock().unwrap_or_else(|e| e.into_inner()).saves += 1;
        }
        let (cwd, shell) = {
            let meta = self.meta.lock().unwrap_or_else(|e| e.into_inner());
            let shell = crate::db::ShellState {
                shell_ready: meta.shell_ready,
                // Copiée seulement pour être écrite.
                last_output: meta.last_output.clone().filter(|_| output),
                last_truncated: meta.last_truncated,
                last_exit_code: meta.last_exit_code,
                last_phase: meta.last_phase.map(Into::into),
            };
            (meta.cwd.clone(), shell)
        };
        let result = {
            let db = db.lock().unwrap_or_else(|e| e.into_inner());
            db.terminal_save(&self.id, &cwd, &shell, output)
        };
        // Écriture refusée : tout reste à écrire, nouvel essai à l'échéance suivante.
        if result.is_err() {
            self.marks.unsaved = true;
            self.marks.output_unsaved |= output;
        }
        logged("dossier courant et repères", &self.id, result);
    }

    /// Premier code de sortie : noté (métadonnées, puis base : un démon relancé ne relancera jamais un
    /// terminal sorti), puis publié. Base écrite sous le verrou des métadonnées, dans l'ordre de
    /// `relaunch` : une relance ne passe pas entre les deux pour voir son « plus sorti » écrasé.
    fn note_exit(&self, code: Option<i32>) {
        {
            let mut meta = self.meta.lock().unwrap_or_else(|e| e.into_inner());
            if meta.exit.is_some() {
                return;
            }
            meta.exit = Some(code);
            if let Some(db) = &self.db {
                let db = db.lock().unwrap_or_else(|e| e.into_inner());
                logged("sortie", &self.id, db.terminal_exited(&self.id, code));
            }
        }
        let exited = v1::TerminalExited {
            terminal_id: self.id.clone(),
            code,
        };
        let _ = self.events.send(event(event::Kind::TerminalExited(exited)));
    }

    /// Accusé au pty-host : seulement ce qui est à la fois journalisé et traité ; `exit_seen` une fois
    /// tous les octets dans ce cas.
    fn publish_ack(&mut self) {
        let offset = self.processed.min(self.journaled);
        let ack = (offset, self.exited && offset == self.processed);
        self.acks.send_if_modified(|sent| {
            let new = *sent != ack;
            *sent = ack;
            new
        });
    }

    /// Fait avancer l'émulateur par `step`, puis publie ce qui en découle : réponses, sonnerie,
    /// presse-papiers, titre, défilement, nouvelle génération.
    fn apply(&mut self, step: impl FnOnce(&mut Emulator)) {
        let alt = self.emu.alt_screen();
        let (history, pushed) = (self.emu.history_size(), self.emu.lines_pushed());
        step(&mut self.emu);
        // Moins de lignes que celles d'avant plus les entrées (bornées par la limite) : l'historique a
        // été effacé, même s'il s'est rempli à nouveau depuis. Écran changé : l'autre historique.
        let entered =
            usize::try_from(self.emu.lines_pushed().saturating_sub(pushed)).unwrap_or(usize::MAX);
        let expected = history
            .saturating_add(entered)
            .min(self.emu.scrollback_limit());
        if alt != self.emu.alt_screen() || self.emu.history_size() < expected {
            self.epoch += 1;
        }

        let replies = self.emu.take_replies();
        if !replies.is_empty() {
            if self.held.is_empty() {
                self.send_replies(replies);
            } else {
                // Retenues sous le même plafond que les réponses en route : au-delà, jetées.
                let held: usize = self
                    .held
                    .iter()
                    .map(|h| match h {
                        Held::Bytes(b) => b.len(),
                        Held::Probe(..) => 0,
                    })
                    .sum();
                if held + replies.len() <= MAX_REPLIES {
                    self.held.push_back(Held::Bytes(replies));
                } else if !self.replies_dropped {
                    self.replies_dropped = true;
                    tracing::warn!(
                        pty_id = self.id,
                        "réponses retenues jetées : plafond atteint"
                    );
                }
            }
        }
        self.after_step();
    }

    /// Verdict de la sonde `seq` : sa réponse prend sa place parmi les réponses retenues si un agent est au
    /// premier plan ; puis ce qui n'attend plus aucune sonde part, dans l'ordre.
    fn verdict(&mut self, seq: u64, agent: bool) {
        for h in self.held.iter_mut() {
            if matches!(h, Held::Probe(s, _) if *s == seq) {
                *h = Held::Bytes(if agent {
                    crate::agents::status_osc::PROBE_REPLY.to_vec()
                } else {
                    Vec::new()
                });
            }
        }
        self.release_held();
    }

    /// Réponses retenues qui ne suivent plus aucune sonde sans verdict : envoyées.
    fn release_held(&mut self) {
        while let Some(Held::Bytes(_)) = self.held.front() {
            if let Some(Held::Bytes(bytes)) = self.held.pop_front()
                && !bytes.is_empty()
            {
                self.send_replies(bytes);
            }
        }
    }

    /// Sondes sans verdict à leur échéance : tenues pour refusées. Les échéances croissent dans la file :
    /// seule la première sonde est regardée.
    fn expire_probes(&mut self, now: Instant) {
        loop {
            let first = self.held.iter().find_map(|h| match h {
                Held::Probe(seq, at) => Some((*seq, *at)),
                Held::Bytes(_) => None,
            });
            match first {
                Some((seq, at)) if at <= now => self.verdict(seq, false),
                _ => return,
            }
        }
    }

    /// Réponses de l'émulateur vers le PTY, comptées dans `MAX_REPLIES`.
    fn send_replies(&mut self, replies: Vec<u8>) {
        {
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
    }

    /// Ce qui découle d'un pas de l'émulateur, hors réponses : sonnerie, presse-papiers, titre, nouvelle
    /// génération.
    fn after_step(&mut self) {
        if self.emu.take_bell() {
            let bell = v1::TerminalBell {
                terminal_id: self.id.clone(),
            };
            let _ = self.events.send(event(event::Kind::TerminalBell(bell)));
        }
        if let Some(text) = self.emu.take_clipboard() {
            let n = self.clipboard.as_ref().map_or(1, |(n, _)| n + 1);
            self.clipboard = Some((n, text.into()));
        }
        let title = self.emu.title().map(osc::clean_title);
        if title != self.title {
            self.title = title;
            self.meta.lock().unwrap_or_else(|e| e.into_inner()).title = self.title.clone();
            let title = v1::TerminalTitle {
                terminal_id: self.id.clone(),
                title: self.title.clone(),
            };
            let _ = self.events.send(event(event::Kind::TerminalTitle(title)));
        }
        self.changed();
    }

    /// Prochaine échéance du thread : fin d'une mise à jour synchronisée, `fsync` groupé, point de
    /// reprise (60 s d'activité, ou nouvel essai).
    fn deadline(&self) -> Option<Instant> {
        let now = Instant::now();
        let store = self.store.as_ref();
        let checkpoint = store.and_then(|s| {
            if s.broken {
                Some(s.retry_at.unwrap_or_else(Instant::now))
            } else if s.active && self.emu.at_safe_point() {
                // Pas de point sûr : l'octet suivant en apportera un (ou le forcera), pas l'horloge.
                Some((s.checkpointed + CHECKPOINT_EVERY).max(s.retry_at.unwrap_or(s.checkpointed)))
            } else {
                None
            }
        });
        [
            self.emu.sync_deadline(),
            store.and_then(|s| s.journal.sync_due()),
            checkpoint,
            self.marks.publish_due(now),
            self.marks.save_due(now),
            self.held.iter().find_map(|h| match h {
                Held::Probe(_, at) => Some(*at),
                Held::Bytes(_) => None,
            }),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Ce qui est échu : fin de la mise à jour synchronisée, `fsync`, point de reprise.
    fn housekeeping(&mut self) {
        let now = Instant::now();
        self.expire_probes(now);
        if self.emu.sync_deadline().is_some_and(|at| now >= at) {
            self.transition(Mark::FlushSync);
        }
        self.publish_marks();
        let Some(store) = &mut self.store else { return };
        // Demandé seulement : le `fsync` se fait hors de ce thread (`journal::Syncer`).
        if store.journal.sync_due().is_some_and(|at| now >= at) {
            store.journal.sync();
        }
        let due = store.broken
            || store.journal.len() >= CHECKPOINT_BYTES
            || (store.active && now >= store.checkpointed + CHECKPOINT_EVERY);
        if !due || store.retry_at.is_some_and(|at| now < at) {
            return;
        }
        let broken = store.broken;
        let forced = !self.emu.at_safe_point() && (broken || store.journal.len() >= FORCE_BYTES);
        if forced {
            tracing::warn!(
                pty_id = self.id,
                "pas de point sûr : séquence en cours abandonnée"
            );
            self.transition(Mark::ForceSafePoint);
        }
        if self.emu.at_safe_point() {
            self.checkpoint();
            // Pas de point de reprise derrière une séquence abandonnée : plus rien au journal tant qu'il
            // manque (le PTY attend, rien n'est perdu).
            if forced
                && let Some(store) = &mut self.store
                && store.retry_at.is_some()
            {
                store.broken = true;
            }
        } else if broken && let Some(store) = &mut self.store {
            // Pas de boucle serrée sur l'échéance (`deadline`) : nouvel essai plus tard.
            store.retry_at = Some(now + RETRY);
        }
    }

    /// Écrit un point de reprise à `processed` (à un point sûr), puis vide le journal.
    fn checkpoint(&mut self) {
        self.save(true);
        let Some(store) = &mut self.store else { return };
        let snapshot = self.emu.snapshot().encode();
        let next_seq = store.journal.next_seq();
        let written = checkpoint::write(&store.dir, &snapshot, self.processed, next_seq)
            .and_then(|()| store.journal.reset());
        match written {
            Ok(()) => {
                store.fresh = false;
                store.active = false;
                store.broken = false;
                store.retry_at = None;
                store.checkpointed = Instant::now();
                self.journaled = self.processed;
            }
            Err(e) => {
                tracing::error!(pty_id = self.id, error = %e, "point de reprise en échec");
                store.retry_at = Some(Instant::now() + RETRY);
                return;
            }
        }
        if !self.paused {
            self.publish_ack();
        }
    }

    /// Le PTY a disparu (redémarrage de la machine) : séparateur après l'historique, puis un flux neuf à
    /// l'offset 0, avec un point de reprise qui le marque.
    fn reborn(&mut self, separator: &str) {
        self.apply(|emu| {
            emu.force_safe_point();
            if emu.alt_screen() {
                emu.feed(b"\x1b[?1049l");
            }
            emu.feed(super::restore::RESET.as_bytes());
            emu.reset_keyboard_modes();
            emu.feed(separator.as_bytes());
        });
        self.processed = 0;
        self.journaled = 0;
        self.exited = false;
        // Shell neuf (`shell_ready` remis à faux) : écrit en base au point de reprise qui suit.
        self.marks.started = None;
        self.marks.unsaved = true;
        self.acks.send_replace((0, false));
        // Le journal appartient à l'ancien flux : rien n'y est ajouté avant ce point de reprise (essais
        // répétés s'il échoue).
        if let Some(store) = &mut self.store {
            store.broken = true;
        }
        self.checkpoint();
    }

    /// Terminal oublié : son dossier est supprimé, fichiers fermés d'abord (Windows le refuserait).
    fn forget(&mut self) {
        let Some(store) = self.store.take() else {
            return;
        };
        let dir = store.dir.clone();
        drop(store);
        if let Err(e) = std::fs::remove_dir_all(&dir)
            && e.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(pty_id = self.id, error = %e, "dossier du terminal non supprimé");
        }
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
            colors: self.emu.color_overrides(),
            scrolled: self.emu.lines_pushed(),
            epoch: self.epoch,
            clipboard: self.clipboard.clone(),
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
        // En base : le terminal en panne n'est pas restauré (et rejoué) au démarrage suivant.
        self.note_exit(None);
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
/// l'hôte, à `CAP` (8 Mio) non accusés. Un terminal tué à la demande est oublié (`reap`) une fois sa
/// sortie accusée : l'hôte oublie alors son PTY, qu'une reconnexion ne ramènera pas.
// ponytail: jusqu'à 8 Mio en attente dans le démon par PTY qui inonde ; borne de l'hôte, pas d'ici.
async fn acks(
    pty_id: String,
    mut acks: watch::Receiver<(u64, bool)>,
    mut host: watch::Receiver<Host>,
    meta: Arc<Mutex<Meta>>,
    reap: mpsc::UnboundedSender<String>,
    turn: Arc<tokio::sync::Mutex<()>>,
) {
    loop {
        tokio::select! {
            changed = acks.changed() => if changed.is_err() { return },
            changed = host.changed() => if changed.is_err() { return },
        }
        let _turn = turn.lock().await;
        // Déjà min(journalisé, traité) : calculé par le thread de l'émulateur (`publish_ack`).
        let (offset, exit_seen) = *acks.borrow_and_update();
        let client = host.borrow_and_update().clone();
        let Some(client) = client else { continue };
        if client.ack(&pty_id, offset, exit_seen).await.is_err() || !exit_seen {
            continue;
        }
        let killed = meta
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .kill_requested;
        if killed {
            let _ = reap.send(pty_id.clone());
        }
    }
}
