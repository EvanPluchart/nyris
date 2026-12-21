//! Restauration d'un terminal au démarrage du démon : point de reprise, puis journal (spec §5.4, §5.7).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nyris_term::{Emulator, EmulatorOptions};

use super::journal::{self, Mark, Record};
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

/// Au-delà, une restauration est tenue pour bloquée.
const RESTORE_TIMEOUT: Duration = Duration::from_secs(30);

/// Données de journal qui font paniquer la relecture : test de la quarantaine.
#[cfg(test)]
pub(super) const POISON: &[u8] = b"\0nyris-test-panic";

/// Écrit dans un terminal dont l'historique n'a pas pu être relu (dossier mis en quarantaine).
const LOST: &str = "\r\n\x1b[2m── Historique illisible, mis de côté ──\x1b[0m\r\n";

/// `restore` sur un thread à part : `None` s'il panique ou dépasse `RESTORE_TIMEOUT`. Un fichier
/// empoisonné ne fait jamais tomber ni bloquer le démon.
// ponytail: un thread bloqué est abandonné (il ne peut pas être tué) ; une borne de travail dans
// l'émulateur au besoin.
pub(super) fn guarded<T: Send + 'static>(
    restore: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("restauration".into())
        .spawn(move || {
            let _ = tx.send(restore());
        })
        .ok()?;
    rx.recv_timeout(RESTORE_TIMEOUT).ok()
}

#[cfg(test)]
thread_local! {
    /// Fait échouer `quarantine` (renommage refusé) sur ce thread : test.
    pub(super) static QUARANTINE_FAILS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Met `dir` de côté sous `<id>.quarantine-<ms>` (jamais supprimé) ; rend le nouveau chemin.
pub(super) fn quarantine(dir: &Path) -> Option<PathBuf> {
    #[cfg(test)]
    if QUARANTINE_FAILS.get() {
        tracing::error!(dir = %dir.display(), "quarantaine impossible (test)");
        return None;
    }
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let mut name = dir.file_name()?.to_owned();
    name.push(format!(".quarantine-{ms}"));
    let to = dir.with_file_name(name);
    match fs::rename(dir, &to) {
        Ok(()) => Some(to),
        Err(e) => {
            tracing::error!(dir = %dir.display(), error = %e, "quarantaine impossible");
            None
        }
    }
}

/// Repli après une relecture en échec : le point de reprise seul de `from`, sinon un émulateur vide ;
/// puis une ligne qui dit l'historique perdu. Journal neuf. `opts` : réglages de l'émulateur.
pub(super) fn fallback(from: Option<PathBuf>, opts: &EmulatorOptions) -> Restored {
    let opts = *opts;
    let checkpoint = from.and_then(|from| {
        guarded(move || {
            let c = checkpoint::read(&from).ok()??;
            Some((Emulator::restore_with_options(&c.snapshot, &opts), c.offset))
        })
        .flatten()
    });
    let (mut emu, end) = checkpoint.unwrap_or_else(|| {
        let (cols, rows) = ADOPTED_SIZE;
        (Emulator::with_options(cols, rows, &opts), 0)
    });
    emu.force_safe_point();
    emu.feed(LOST.as_bytes());
    emu.take_replies();
    emu.take_bell();
    emu.take_clipboard();
    Restored {
        emu,
        end,
        next_seq: 0,
        journal_len: 0,
    }
}

/// Point de reprise de `dir` (sinon un émulateur vide), puis les trames du journal qui le suivent,
/// dans l'ordre de `seq`. Un trou de `seq` ou un recouvrement d'offsets arrête la relecture :
/// l'écran est celui du point de reprise et des trames d'avant. Ne répond à rien (réponses,
/// sonnerie et presse-papiers jetés). `None` : point de reprise illisible, le dossier va en
/// quarantaine. `opts` : réglages de l'émulateur (ceux du moment : la limite d'historique peut
/// différer de celle du point de reprise).
pub(super) fn load(dir: &Path, opts: &EmulatorOptions) -> Option<Restored> {
    let checkpoint = checkpoint::read(dir)
        .inspect_err(
            |e| tracing::error!(dir = %dir.display(), error = %e, "point de reprise illisible"),
        )
        .ok()?;
    let (mut emu, mut end, mut seq) = match checkpoint {
        Some(c) => (
            Emulator::restore_with_options(&c.snapshot, opts),
            c.offset,
            c.next_seq,
        ),
        None => (
            Emulator::with_options(ADOPTED_SIZE.0, ADOPTED_SIZE.1, opts),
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
                #[cfg(test)]
                assert!(!data.starts_with(POISON), "journal empoisonné (test)");
                emu.feed(data);
                end = offset + data.len() as u64;
            }
            Record::Resize(cols, rows) => emu.resize(cols, rows),
            Record::Mark(mark) => apply_mark(&mut emu, mark),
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
    emu.take_clipboard();
    Some(Restored {
        emu,
        end,
        next_seq: seq,
        journal_len: journal_len as u64,
    })
}

/// Applique une transition journalisée, en direct comme en relecture. Effacer et réinitialiser
/// arrivent hors du flux du PTY : la séquence entamée est d'abord abandonnée, pour que leurs octets
/// n'y tombent jamais.
pub(super) fn apply_mark(emu: &mut Emulator, mark: Mark) {
    match mark {
        Mark::FlushSync => emu.flush_sync(),
        Mark::ForceSafePoint => emu.force_safe_point(),
        Mark::Clear => {
            emu.force_safe_point();
            emu.feed(CLEAR);
        }
        Mark::Reset => {
            emu.force_safe_point();
            emu.feed(b"\x1bc");
        }
    }
}

/// Effacement : curseur en haut, écran, puis historique.
const CLEAR: &[u8] = b"\x1b[H\x1b[2J\x1b[3J";

/// Remise en état avant le séparateur : le programme d'avant (vim, less…) a disparu avec son PTY. Région
/// entière (DECSTBM ramène le curseur en haut : il est gardé autour), style, curseur visible, modes
/// clavier, souris, collage et suivi du focus, jeu ASCII, forme du curseur par défaut (DECSCUSR 0),
/// couleurs posées par OSC 4 / 10 / 11 / 12 rendues (OSC 104 / 110 / 111 / 112). L'écran principal est
/// rétabli à part, seulement depuis l'écran alternatif (`?1049l` replace aussi le curseur).
pub(super) const RESET: &str = "\x1b7\x1b[r\x1b8\x1b[0m\x1b[?25h\x1b[?1l\x1b>\x1b[?1000l\x1b[?1002l\
                                \x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?1004l\x1b(B\x0f\x1b[0 q\
                                \x1b]104\x07\x1b]110\x07\x1b]111\x07\x1b]112\x07";

/// Écrit entre l'historique d'un terminal et le shell relancé après un redémarrage de la machine.
pub(super) fn separator() -> String {
    let date = jiff::Zoned::now().strftime("%d/%m/%Y %H:%M");
    format!("\r\n\x1b[2m── Session précédente — {date} ──\x1b[0m\r\n")
}
