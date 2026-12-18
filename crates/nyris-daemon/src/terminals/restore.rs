//! Restauration d'un terminal au démarrage du démon : point de reprise, puis journal (spec §5.4, §5.7).

use std::fs;
use std::io;
use std::path::Path;

use nyris_term::{DEFAULT_SCROLLBACK, Emulator};

use super::journal::{self, Record};
use super::{ADOPTED_SIZE, checkpoint};

pub(super) struct Restored {
    pub emu: Emulator,
    /// Fin des octets du PTY rejoués : le prochain attendu.
    pub end: u64,
    /// `seq` de la prochaine trame du journal.
    pub next_seq: u64,
    /// Octets du journal relus ; la suite (queue déchirée, trames après un trou) est coupée.
    pub journal_len: u64,
}

/// Point de reprise de `dir` (sinon un émulateur vide), puis les trames du journal qui le suivent, dans
/// l'ordre de `seq`. Un trou de `seq` ou un recouvrement d'offsets arrête la relecture : l'écran est celui
/// du point de reprise et des trames d'avant. Ne répond à rien (les réponses sont jetées).
pub(super) fn load(dir: &Path) -> Restored {
    let (mut emu, mut end, mut seq) = match checkpoint::read(dir) {
        Some(c) => (
            Emulator::restore(&c.snapshot, DEFAULT_SCROLLBACK),
            c.offset,
            c.next_seq,
        ),
        None => (
            Emulator::new(ADOPTED_SIZE.0, ADOPTED_SIZE.1, DEFAULT_SCROLLBACK),
            0,
            0,
        ),
    };
    let bytes = fs::read(dir.join(journal::FILE)).unwrap_or_default();
    let mut journal_len = 0;
    for frame in journal::parse(&bytes) {
        // Trames d'avant le point de reprise : journal pas encore vidé à l'arrêt.
        if frame.seq < seq {
            journal_len = frame.end;
            continue;
        }
        if frame.seq > seq {
            tracing::warn!(dir = %dir.display(), seq, found = frame.seq, "trou dans le journal");
            break;
        }
        match frame.record {
            Record::Data { offset, .. } if offset < end => {
                tracing::warn!(dir = %dir.display(), offset, end, "journal incohérent");
                break;
            }
            // Un écart d'offsets est un trou du flux lui-même, déjà vécu par l'émulateur d'origine.
            Record::Data { offset, data } => {
                emu.feed(data);
                end = offset + data.len() as u64;
            }
            Record::Resize(cols, rows) => emu.resize(cols, rows),
        }
        seq += 1;
        journal_len = frame.end;
    }
    if journal_len < bytes.len() {
        tracing::warn!(
            dir = %dir.display(),
            kept = journal_len,
            len = bytes.len(),
            "fin du journal ignorée"
        );
    }
    emu.take_replies();
    emu.take_bell();
    Restored {
        emu,
        end,
        next_seq: seq,
        journal_len: journal_len as u64,
    }
}

/// Remise en état avant le séparateur : le programme d'avant (vim, less…) a disparu avec son PTY. Région
/// entière (DECSTBM ramène le curseur en haut : il est gardé autour), style, curseur visible, modes
/// clavier, souris et collage, jeu ASCII. L'écran principal est rétabli à part, seulement depuis l'écran
/// alternatif (`?1049l` replace aussi le curseur).
pub(super) const RESET: &str = "\x1b7\x1b[r\x1b8\x1b[0m\x1b[?25h\x1b[?1l\x1b>\x1b[?1000l\x1b[?1002l\
                                \x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b(B\x0f";

/// Écrit entre l'historique d'un terminal et le shell relancé après un redémarrage de la machine.
pub(super) fn separator() -> String {
    let date = jiff::Zoned::now().strftime("%d/%m/%Y %H:%M");
    format!("\r\n\x1b[2m── Session précédente — {date} ──\x1b[0m\r\n")
}

/// Crée `path` (et ses parents) ; sous Unix en 0700 : il garde ce qui s'est affiché dans les terminaux.
pub(super) fn private_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}
