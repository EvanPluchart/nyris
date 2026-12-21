//! Journal d'un terminal (spec §5.4) : les octets bruts de son PTY, en ajout seul, depuis le dernier point
//! de reprise.
//!
//! Fichier `journal.bin`, trames petit-boutistes `[u32 len][u64 seq][u64 offset][data]` :
//! - `seq` : numéro de la trame, contigu, qui ne repart jamais de zéro (le point de reprise note le
//!   suivant) ; un trou arrête la relecture ;
//! - `offset` : position dans le flux du PTY du premier octet de `data` ;
//! - `len` avec le bit de poids fort : redimensionnement de l'émulateur, `data` = `[u16 cols][u16 rows]`
//!   et `offset` = fin du flux à cet instant. Rejouer les octets à la bonne taille rend l'écran exact ;
//! - `len` avec le bit 30 : transition de l'émulateur venue d'ailleurs que des octets (horloge, demande
//!   d'un client), `data` = `[u8 sorte]` (`Mark`) et `offset` = fin du flux à cet instant. Rejouée au
//!   même endroit.
//!
//! Une trame incomplète en fin de fichier (queue déchirée par un arrêt brutal) est ignorée, puis coupée
//! avant le prochain ajout.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak, mpsc};
use std::time::{Duration, Instant};

pub(super) const FILE: &str = "journal.bin";
const HEADER: usize = 4 + 8 + 8;
const RESIZE: u32 = 1 << 31;
const MARK: u32 = 1 << 30;
/// Au-delà, une trame est illisible : le démon n'en écrit jamais d'aussi grosse (morceaux de 64 Kio).
const MAX_DATA: usize = 16 << 20;
/// `fsync` groupé (contrainte globale) : au plus un par seconde.
const SYNC_EVERY: Duration = Duration::from_secs(1);

#[derive(Debug, PartialEq)]
pub(super) enum Record<'a> {
    Data { offset: u64, data: &'a [u8] },
    Resize(u16, u16),
    Mark(Mark),
}

/// Transitions de l'émulateur hors du flux du PTY (échéance, demande d'un client) : sans elles, la
/// relecture diverge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mark {
    /// `Emulator::flush_sync` : mise à jour synchronisée vidée après 1 s.
    FlushSync = 1,
    /// `Emulator::force_safe_point` : séquence sans fin abandonnée.
    ForceSafePoint = 2,
    /// `TerminalClear` : écran et historique effacés.
    Clear = 3,
    /// `TerminalReset` : RIS.
    Reset = 4,
}

#[derive(Debug, PartialEq)]
pub(super) struct Frame<'a> {
    pub seq: u64,
    pub record: Record<'a>,
    /// Position dans le fichier juste après la trame.
    pub end: usize,
}

/// Trames lisibles de `bytes`, dans l'ordre ; s'arrête à la première trame incomplète ou illisible.
pub(super) fn parse(bytes: &[u8]) -> Vec<Frame<'_>> {
    let mut frames = Vec::new();
    let mut at = 0;
    while let Some(header) = bytes.get(at..at + HEADER) {
        let len = u32::from_le_bytes(header[..4].try_into().expect("4 octets"));
        let seq = u64::from_le_bytes(header[4..12].try_into().expect("8 octets"));
        let offset = u64::from_le_bytes(header[12..].try_into().expect("8 octets"));
        let size = (len & !(RESIZE | MARK)) as usize;
        if size > MAX_DATA {
            break;
        }
        let Some(data) = bytes.get(at + HEADER..at + HEADER + size) else {
            break;
        };
        let record = match (len & (RESIZE | MARK), data) {
            (0, _) => Record::Data { offset, data },
            (RESIZE, &[c0, c1, r0, r1]) => {
                Record::Resize(u16::from_le_bytes([c0, c1]), u16::from_le_bytes([r0, r1]))
            }
            (MARK, [1]) => Record::Mark(Mark::FlushSync),
            (MARK, [2]) => Record::Mark(Mark::ForceSafePoint),
            (MARK, [3]) => Record::Mark(Mark::Clear),
            (MARK, [4]) => Record::Mark(Mark::Reset),
            _ => break,
        };
        at += HEADER + size;
        frames.push(Frame {
            seq,
            record,
            end: at,
        });
    }
    frames
}

pub(super) struct Journal {
    file: File,
    len: u64,
    next_seq: u64,
    /// Écrit depuis le dernier `fsync` demandé.
    dirty: bool,
    synced: Instant,
    /// Le même fichier pour `Syncer`, et l'état de son `fsync`.
    sync: Arc<SyncTarget>,
    syncer: Syncer,
}

/// `fsync` d'un fichier, remplaçable dans les tests (disque bloqué).
pub(super) type SyncFn = dyn Fn(&Path, &File) -> io::Result<()> + Send + Sync;

/// Fait les `fsync` des journaux sur un thread à lui, jamais sur celui d'un émulateur : aucun écran
/// n'attend le disque (un `fsync` lent sous une inondation retenait l'image d'un autre terminal).
///
/// Fenêtre de durabilité, à une panne du système seulement (le cache des pages survit à l'arrêt du
/// démon comme à un `kill -9`). Avant : au plus la dernière seconde d'octets journalisés, l'émulateur
/// arrêté pendant chaque `fsync`. Maintenant : les octets écrits depuis le début du dernier `fsync`
/// réussi du journal, soit au plus `SYNC_EVERY`, plus l'attente dans la file (au plus un `fsync` de
/// chacun des autres journaux qui attendent : un journal redemandé repasse en fin de file), plus son
/// propre `fsync`. Après un échec, jusqu'au nouvel essai réussi, armé à l'échéance suivante du terminal
/// (un terminal au repos le refait à son prochain événement). Les `fsync` encore en file à la sortie du
/// démon sont abandonnés. Les accusés suivent toujours l'écriture, pas le `fsync` (spec §5.4) : le
/// pty-host oublie déjà, avant comme après, les octets de cette fenêtre. Les `fsync` du point de reprise
/// restent sur le thread de l'émulateur, avant son `rename` et le vidage du journal.
#[derive(Clone)]
pub(super) struct Syncer {
    /// Faible : un journal lâché (terminal oublié) ne garde pas son fichier ouvert tant qu'il attend
    /// dans la file (un `fsync` déjà en cours, lui, le tient jusqu'à sa fin).
    jobs: mpsc::Sender<Weak<SyncTarget>>,
    sync: Arc<SyncFn>,
}

pub(super) struct SyncTarget {
    path: PathBuf,
    /// Descripteur dupliqué : son `fsync` couvre le fichier écrit par le journal.
    file: File,
    state: Mutex<SyncState>,
}

#[derive(Default)]
struct SyncState {
    /// Un `fsync` en file ou en cours.
    running: bool,
    /// Redemandé pendant qu'il tournait : refait, en fin de file.
    again: bool,
    /// Le dernier a échoué : nouvel essai à l'échéance suivante.
    failed: bool,
}

impl SyncTarget {
    fn state(&self) -> MutexGuard<'_, SyncState> {
        // Aucune section critique ne panique ; un poison ne laisse rien d'incohérent.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Syncer {
    /// Thread de `fsync` servi par `sync`. S'il ne démarre pas, les `fsync` se font sur place.
    pub fn spawn(sync: impl Fn(&Path, &File) -> io::Result<()> + Send + Sync + 'static) -> Syncer {
        let sync: Arc<SyncFn> = Arc::new(sync);
        let (jobs, rx) = mpsc::channel::<Weak<SyncTarget>>();
        let worker = sync.clone();
        let started = std::thread::Builder::new()
            .name("journal-sync".into())
            .spawn(move || {
                // File d'attente FIFO : un journal redemandé repasse derrière ceux qui attendent, jamais
                // une boucle sur un seul journal qui inonde.
                let mut queue = VecDeque::new();
                loop {
                    queue.extend(rx.try_iter());
                    let next = match queue.pop_front() {
                        Some(next) => next,
                        None => match rx.recv() {
                            Ok(next) => next,
                            Err(_) => return,
                        },
                    };
                    let Some(target) = next.upgrade() else {
                        continue;
                    };
                    if run(&*worker, &target) {
                        queue.extend(rx.try_iter());
                        queue.push_back(next);
                    }
                }
            });
        if let Err(e) = started {
            tracing::error!(error = %e, "pas de thread de fsync : fsync sur le thread de l'émulateur");
        }
        Syncer { jobs, sync }
    }

    /// Celui du démon : `sync_data`.
    pub fn shared() -> Syncer {
        static SHARED: OnceLock<Syncer> = OnceLock::new();
        SHARED
            .get_or_init(|| Syncer::spawn(|_, file| file.sync_data()))
            .clone()
    }
}

/// Un `fsync` de `target` ; vrai s'il a été redemandé pendant qu'il tournait (`running` reste vrai :
/// à refaire). Une panique de `sync` compte comme un échec : le thread et l'état restent sains.
fn run(sync: &SyncFn, target: &SyncTarget) -> bool {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        sync(&target.path, &target.file)
    }))
    .unwrap_or_else(|_| Err(io::Error::other("fsync : panique")));
    if let Err(e) = &result {
        tracing::warn!(path = %target.path.display(), error = %e, "journal : fsync en échec");
    }
    let mut state = target.state();
    state.failed = result.is_err();
    let again = std::mem::take(&mut state.again);
    state.running = again;
    again
}

impl Journal {
    /// Ouvre (ou crée) `path` en ne gardant que ses `len` premiers octets (les trames relues) : une queue
    /// déchirée est coupée, les ajouts la suivent.
    pub fn open(path: &Path, len: u64, next_seq: u64) -> io::Result<Journal> {
        let mut options = OpenOptions::new();
        options.create(true).write(true).truncate(false);
        let mut file = crate::private::open(path, &mut options)?;
        file.set_len(len)?;
        file.seek(SeekFrom::Start(len))?;
        let sync = Arc::new(SyncTarget {
            path: path.to_path_buf(),
            file: file.try_clone()?,
            state: Mutex::default(),
        });
        Ok(Journal {
            file,
            len,
            next_seq,
            dirty: false,
            synced: Instant::now(),
            sync,
            syncer: Syncer::shared(),
        })
    }

    /// `fsync` par `syncer` (tests : disque bloqué).
    #[cfg(test)]
    pub fn set_syncer(&mut self, syncer: Syncer) {
        self.syncer = syncer;
    }

    /// Taille du journal, en octets.
    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }

    /// Ajoute les octets du PTY qui commencent à `offset` (un seul `write`).
    pub fn data(&mut self, offset: u64, data: &[u8]) -> io::Result<()> {
        self.append(data.len() as u32, offset, data)
    }

    /// Note un redimensionnement de l'émulateur à `offset` (fin du flux).
    pub fn resize(&mut self, offset: u64, (cols, rows): (u16, u16)) -> io::Result<()> {
        let mut data = [0; 4];
        data[..2].copy_from_slice(&cols.to_le_bytes());
        data[2..].copy_from_slice(&rows.to_le_bytes());
        self.append(RESIZE | 4, offset, &data)
    }

    /// Note une transition `mark` de l'émulateur à `offset` (fin du flux).
    pub fn mark(&mut self, offset: u64, mark: Mark) -> io::Result<()> {
        self.append(MARK | 1, offset, &[mark as u8])
    }

    fn append(&mut self, len: u32, offset: u64, data: &[u8]) -> io::Result<()> {
        let mut frame = Vec::with_capacity(HEADER + data.len());
        frame.extend_from_slice(&len.to_le_bytes());
        frame.extend_from_slice(&self.next_seq.to_le_bytes());
        frame.extend_from_slice(&offset.to_le_bytes());
        frame.extend_from_slice(data);
        self.dirty = true;
        self.file.write_all(&frame)?;
        self.len += frame.len() as u64;
        self.next_seq += 1;
        Ok(())
    }

    /// Vide le journal, juste après un point de reprise : il repart de son offset.
    pub fn reset(&mut self) -> io::Result<()> {
        self.file.set_len(0)?;
        self.file.seek(SeekFrom::Start(0))?;
        self.len = 0;
        Ok(())
    }

    /// Échéance du prochain `fsync`, s'il y a du neuf ou si le dernier a échoué.
    pub fn sync_due(&self) -> Option<Instant> {
        (self.dirty || self.sync.state().failed).then_some(self.synced + SYNC_EVERY)
    }

    /// Demande un `fsync` à `Syncer` ; un `fsync` déjà en cours est refait après lui, en fin de file.
    pub fn sync(&mut self) {
        self.synced = Instant::now();
        self.dirty = false;
        {
            let mut state = self.sync.state();
            state.failed = false;
            if state.running {
                state.again = true;
                return;
            }
            state.running = true;
        }
        // Thread absent : sur place, comme avant.
        if self.syncer.jobs.send(Arc::downgrade(&self.sync)).is_err() {
            while run(&*self.syncer.sync, &self.sync) {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un journal qui redemande son `fsync` pendant qu'il tourne (inondation, disque lent) repasse en fin
    /// de file : le `fsync` de B, demandé entre-temps, passe avant le second de A.
    #[test]
    fn redone_sync_goes_behind_waiting_journals() {
        let wait = Duration::from_secs(5);
        let dir = tempfile::tempdir().unwrap();
        let (entered_tx, entered) = mpsc::channel::<PathBuf>();
        let (release, released) = mpsc::channel::<()>();
        let released = Mutex::new(released);
        let syncer = Syncer::spawn(move |path, _| {
            let _ = entered_tx.send(path.to_path_buf());
            // Garde : jamais retenu au-delà de `wait`, même quand le test échoue.
            let _ = released.lock().unwrap().recv_timeout(wait);
            Ok(())
        });
        let open = |name: &str| {
            let path = dir.path().join(name);
            let mut journal = Journal::open(&path, 0, 0).unwrap();
            journal.set_syncer(syncer.clone());
            (journal, path)
        };
        let ((mut a, a_path), (mut b, b_path)) = (open("a"), open("b"));
        a.data(0, b"a").unwrap();
        a.sync();
        assert_eq!(entered.recv_timeout(wait).unwrap(), a_path);
        // A redemande pendant son `fsync` ; B demande le sien.
        a.data(1, b"a").unwrap();
        a.sync();
        b.data(0, b"b").unwrap();
        b.sync();
        release.send(()).unwrap();
        assert_eq!(entered.recv_timeout(wait).unwrap(), b_path, "B après A");
        release.send(()).unwrap();
        assert_eq!(entered.recv_timeout(wait).unwrap(), a_path, "A refait");
        release.send(()).unwrap();
    }

    /// `sync` rend la main avant la fin du `fsync` (jamais sur le thread appelant) ; redemandé pendant
    /// qu'il tourne, il est refait juste après lui, ce qui couvre les octets écrits entre-temps.
    #[test]
    fn sync_runs_off_the_caller_and_is_redone_if_asked_meanwhile() {
        let wait = Duration::from_secs(5);
        let dir = tempfile::tempdir().unwrap();
        let (entered_tx, entered) = mpsc::channel::<()>();
        let (done_tx, done) = mpsc::channel::<()>();
        let (release, released) = mpsc::channel::<()>();
        let released = Mutex::new(released);
        let syncer = Syncer::spawn(move |_, file| {
            let _ = entered_tx.send(());
            // Garde : jamais retenu au-delà de `wait`, même quand le test échoue.
            let _ = released.lock().unwrap().recv_timeout(wait);
            let _ = done_tx.send(());
            file.sync_data()
        });
        let mut journal = Journal::open(&dir.path().join(FILE), 0, 0).unwrap();
        journal.set_syncer(syncer);
        journal.data(0, b"a").unwrap();
        journal.sync();
        assert!(
            done.try_recv().is_err(),
            "fsync fait sur le thread appelant"
        );
        entered.recv_timeout(wait).unwrap();
        journal.data(1, b"b").unwrap();
        assert!(journal.sync_due().is_some());
        journal.sync();
        assert!(journal.sync_due().is_none());
        assert!(
            done.try_recv().is_err(),
            "fsync fait sur le thread appelant"
        );
        release.send(()).unwrap();
        done.recv_timeout(wait).unwrap();
        // Second `fsync`, pour « b ».
        entered.recv_timeout(wait).unwrap();
        release.send(()).unwrap();
        done.recv_timeout(wait).unwrap();
    }

    #[test]
    fn frames_roundtrip_and_torn_tail_is_cut() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let mut journal = Journal::open(&path, 0, 7).unwrap();
        journal.data(100, b"abc").unwrap();
        journal.resize(103, (120, 40)).unwrap();
        journal.data(103, b"").unwrap();
        journal.mark(103, Mark::FlushSync).unwrap();
        journal.mark(103, Mark::ForceSafePoint).unwrap();
        journal.mark(103, Mark::Clear).unwrap();
        journal.mark(103, Mark::Reset).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        let whole = bytes.len();
        assert_eq!(whole as u64, journal.len());
        // Queue déchirée : un en-tête qui annonce plus qu'il n'en reste.
        bytes.extend_from_slice(&[9, 0, 0, 0, 10, 0, 0]);
        std::fs::write(&path, &bytes).unwrap();
        let frames = parse(&bytes);
        let records: Vec<(u64, &Record)> = frames.iter().map(|f| (f.seq, &f.record)).collect();
        assert_eq!(
            records,
            [
                (
                    7,
                    &Record::Data {
                        offset: 100,
                        data: b"abc"
                    }
                ),
                (8, &Record::Resize(120, 40)),
                (
                    9,
                    &Record::Data {
                        offset: 103,
                        data: b""
                    }
                ),
                (10, &Record::Mark(Mark::FlushSync)),
                (11, &Record::Mark(Mark::ForceSafePoint)),
                (12, &Record::Mark(Mark::Clear)),
                (13, &Record::Mark(Mark::Reset)),
            ]
        );
        assert_eq!(frames.last().unwrap().end, whole);

        // Rouvert à la fin lisible : la queue est coupée et les ajouts suivent.
        let mut journal = Journal::open(&path, whole as u64, 14).unwrap();
        journal.data(103, b"d").unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let frames = parse(&bytes);
        assert_eq!(frames.len(), 8);
        assert_eq!(frames[7].seq, 14);
        assert_eq!(frames[7].end, bytes.len());
    }
}
