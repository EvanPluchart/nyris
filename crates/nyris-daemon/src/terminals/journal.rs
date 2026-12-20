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

use std::fs::{File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;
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
    /// Écrit depuis le dernier `fsync`.
    dirty: bool,
    synced: Instant,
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
        Ok(Journal {
            file,
            len,
            next_seq,
            dirty: false,
            synced: Instant::now(),
        })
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

    /// Échéance du prochain `fsync`, s'il y a du neuf.
    pub fn sync_due(&self) -> Option<Instant> {
        self.dirty.then_some(self.synced + SYNC_EVERY)
    }

    /// `fsync` ; en échec, nouvel essai à l'échéance suivante.
    pub fn sync(&mut self) -> io::Result<()> {
        self.synced = Instant::now();
        self.file.sync_data()?;
        self.dirty = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
