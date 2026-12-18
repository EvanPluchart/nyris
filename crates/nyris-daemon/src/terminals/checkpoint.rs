//! Point de reprise d'un terminal (spec §5.4) : l'instantané de son émulateur, pris à un point sûr.
//!
//! Fichier `checkpoint.bin`, petit-boutiste : `[u64 offset][u64 next_seq][instantané]`.
//! - `offset` : fin des octets du PTY inclus dans l'instantané ; le journal repart de là ;
//! - `next_seq` : `seq` de la première trame du journal qui suit ; les trames plus anciennes (journal pas
//!   encore vidé quand le démon s'est arrêté) sont ignorées ;
//! - l'instantané : `nyris.v1.TerminalSnapshot` (`nyris_term::Snapshot::encode`).
//!
//! Écrit dans `checkpoint.bin.tmp`, `fsync`, puis `rename` : un `.tmp` à moitié écrit n'est jamais lu, le
//! point de reprise précédent reste. Un seul point de reprise par terminal, remplacé à chaque fois.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use nyris_term::Snapshot;

pub(super) const FILE: &str = "checkpoint.bin";
const TMP: &str = "checkpoint.bin.tmp";

pub(super) struct Checkpoint {
    pub snapshot: Snapshot,
    pub offset: u64,
    pub next_seq: u64,
}

/// Remplace le point de reprise de `dir` ; `snapshot` : instantané encodé.
pub(super) fn write(dir: &Path, snapshot: &[u8], offset: u64, next_seq: u64) -> io::Result<()> {
    let tmp = dir.join(TMP);
    let mut options = fs::OpenOptions::new();
    options.create(true).write(true).truncate(true);
    let mut file = crate::private::open(&tmp, &mut options)?;
    let mut bytes = Vec::with_capacity(16 + snapshot.len());
    bytes.extend_from_slice(&offset.to_le_bytes());
    bytes.extend_from_slice(&next_seq.to_le_bytes());
    bytes.extend_from_slice(snapshot);
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, dir.join(FILE))?;
    // Le `rename` lui-même survit à une coupure.
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    Ok(())
}

/// Point de reprise de `dir` ; `None` s'il manque ou s'il est illisible.
pub(super) fn read(dir: &Path) -> Option<Checkpoint> {
    let bytes = match fs::read(dir.join(FILE)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => {
            tracing::warn!(dir = %dir.display(), error = %e, "point de reprise illisible");
            return None;
        }
    };
    let (Some(offset), Some(next_seq), Some(snapshot)) =
        (bytes.get(..8), bytes.get(8..16), bytes.get(16..))
    else {
        tracing::warn!(dir = %dir.display(), "point de reprise tronqué");
        return None;
    };
    match Snapshot::decode(snapshot) {
        Ok(snapshot) => Some(Checkpoint {
            snapshot,
            offset: u64::from_le_bytes(offset.try_into().expect("8 octets")),
            next_seq: u64::from_le_bytes(next_seq.try_into().expect("8 octets")),
        }),
        Err(e) => {
            tracing::warn!(dir = %dir.display(), error = %e, "point de reprise illisible");
            None
        }
    }
}
