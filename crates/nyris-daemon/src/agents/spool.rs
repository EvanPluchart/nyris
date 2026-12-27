//! Dossier d'attente des hooks (J6a, spec §5.3) : `$NYRIS_HOME/agents/spool/<terminal>.jsonl`, écrit par
//! `nyris hook` quand le démon ne répond pas en 300 ms. Vidé au démarrage du démon, à chaque
//! `AgentHookEvent` accepté du même terminal, et toutes les 5 s tant qu'il n'est pas vide ; chaque
//! événement relu repasse par `Agents::accept` (jeton, âge, ordre).

use std::path::{Path, PathBuf};

use nyris_protocol::v1;

/// Fichier d'un terminal, au plus : au-delà, effacé sans lecture.
const FILE_MAX: u64 = 1 << 20;

/// `name` est un UUID canonique (minuscules, tirets).
pub(crate) fn valid_terminal(name: &str) -> bool {
    uuid::Uuid::try_parse(name).is_ok_and(|u| u.hyphenated().to_string() == name)
}

/// Suffixe d'un fichier pris pour être relu : effacé seulement une fois ses événements appliqués
/// (`done`) ; un reste (démon arrêté pendant la relecture) est relu au passage suivant.
const TAKEN: &str = ".jsonl.lu";

/// Événements d'un fichier pris, dans l'ordre du fichier ; `done` l'efface une fois appliqués.
#[derive(Debug)]
pub(crate) struct Batch {
    taken: PathBuf,
    /// Octets lus : un hook qui avait ouvert le fichier avant son renommage peut y ajouter après.
    read: u64,
    pub events: Vec<v1::AgentHookEvent>,
}

/// Événements ajoutés au fichier de `batch` depuis sa lecture (un hook qui l'avait ouvert juste avant
/// le renommage), à appliquer avant `done`.
pub(crate) fn rest(batch: &mut Batch) -> Vec<v1::AgentHookEvent> {
    let Ok(text) = read_bounded(&batch.taken) else {
        return Vec::new();
    };
    let start = usize::try_from(batch.read)
        .unwrap_or(usize::MAX)
        .min(text.len());
    batch.read = text.len() as u64;
    let stem = batch
        .taken
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(TAKEN))
        .unwrap_or_default()
        .to_owned();
    parse(&text[start..], &stem)
}

/// Lignes de `text` du terminal `stem`, les illisibles sautées.
fn parse(text: &[u8], stem: &str) -> Vec<v1::AgentHookEvent> {
    String::from_utf8_lossy(text)
        .lines()
        .filter_map(nyris_runtime::agents::parse_spool_line)
        .filter(|ev| ev.terminal_id == stem)
        .collect()
}

/// Efface le fichier de `batch` : ses événements sont appliqués.
pub(crate) fn done(batch: &Batch) {
    if let Err(e) = std::fs::remove_file(&batch.taken) {
        tracing::debug!(path = %batch.taken.display(), error = %e, "dossier d'attente : effacement");
    }
}

/// Efface `path` ; une erreur (fichier déjà parti) est journalisée seulement.
fn discard(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        tracing::debug!(path = %path.display(), error = %e, "dossier d'attente : effacement");
    }
}

/// Prend chaque `<uuid>.jsonl` de `dir` (seulement celui de `only` s'il est donné) en le renommant en
/// `<uuid>.jsonl.lu`, et rend ses événements dans l'ordre du fichier, avec les restes `.jsonl.lu` d'une
/// relecture interrompue ; les fichiers pris ne sont effacés que par `done`. Un `.jsonl` dont le `.lu`
/// existe encore attend le passage suivant. Un nom qui n'est pas un UUID, un lien ou un fichier de plus
/// de 1 Mio est effacé sans être lu ; une ligne illisible est sautée. Un dossier `dir` qui est un lien
/// n'est pas parcouru.
pub(crate) fn drain(dir: &Path, only: Option<&str>) -> Vec<Batch> {
    let mut out = Vec::new();
    if std::fs::symlink_metadata(dir).map_or(true, |m| !m.is_dir()) {
        return out;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let (stem, taken) = match (name.strip_suffix(TAKEN), name.strip_suffix(".jsonl")) {
            (Some(stem), _) => (stem, true),
            (None, Some(stem)) => (stem, false),
            _ => {
                // Intrus : effacé, le dossier ne reste pas « en attente ».
                if only.is_none() {
                    discard(&path);
                }
                continue;
            }
        };
        if only.is_some_and(|o| o != stem) {
            continue;
        }
        let readable = valid_terminal(stem)
            && std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= FILE_MAX);
        if !readable {
            discard(&path);
            continue;
        }
        let path = if taken {
            path
        } else {
            // Renommé d'abord : un hook qui écrit ensuite crée un fichier neuf, relu au passage suivant.
            let to = dir.join(format!("{stem}{TAKEN}"));
            if std::fs::symlink_metadata(&to).is_ok() {
                continue;
            }
            if std::fs::rename(&path, &to).is_err() {
                discard(&path);
                continue;
            }
            to
        };
        let Ok(text) = read_bounded(&path) else {
            discard(&path);
            continue;
        };
        let events = parse(&text, stem);
        out.push(Batch {
            taken: path,
            read: text.len() as u64,
            events,
        });
    }
    out
}

/// Contenu d'un fichier ordinaire, `FILE_MAX` octets au plus, sans suivre de lien.
fn read_bounded(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut out = Vec::new();
    file.take(FILE_MAX).read_to_end(&mut out)?;
    Ok(out)
}

/// `dir` contient au moins un fichier (ou un lien, effacé au vidage).
pub(crate) fn pending(dir: &Path) -> bool {
    // Fichiers ordinaires seulement : un sous-dossier, qu'on n'efface pas, ne relance pas un vidage
    // toutes les 5 s.
    std::fs::read_dir(dir).is_ok_and(|d| {
        d.flatten()
            .any(|e| e.file_type().is_ok_and(|t| t.is_file() || t.is_symlink()))
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    const T: &str = "01890a5d-ac96-774b-bcce-b302099a8057";

    fn line(event: &str, terminal: &str) -> String {
        let ev = v1::AgentHookEvent {
            terminal_id: terminal.into(),
            token: vec![1; 16],
            event: event.into(),
            stamp_ms: 1,
            ..Default::default()
        };
        nyris_runtime::agents::spool_line(&ev) + "\n"
    }

    #[test]
    fn drain_reads_in_order_then_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let other = "01890a5d-ac96-774b-bcce-b302099a8058";
        let text =
            line("SessionStart", T) + "{illisible\n" + &line("Stop", T) + &line("Stop", other);
        std::fs::write(dir.path().join(format!("{T}.jsonl")), text).unwrap();
        std::fs::write(
            dir.path().join(format!("{other}.jsonl")),
            line("Stop", other),
        )
        .unwrap();
        let got = drain(dir.path(), Some(T));
        assert_eq!(got.len(), 1);
        let events: Vec<_> = got[0].events.iter().map(|e| e.event.as_str()).collect();
        assert_eq!(
            events,
            ["SessionStart", "Stop"],
            "ligne d'un autre terminal jetée"
        );
        assert!(!dir.path().join(format!("{T}.jsonl")).exists());
        assert!(
            dir.path().join(format!("{other}.jsonl")).exists(),
            "autre terminal gardé"
        );
        done(&got[0]);
        let rest = drain(dir.path(), None);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].events.len(), 1);
        rest.iter().for_each(done);
        assert!(!pending(dir.path()));
    }

    /// Relecture interrompue (démon arrêté avant `done`) : le fichier pris reste, relu au passage
    /// suivant avec ses événements ; un `.jsonl` écrit entre-temps attend que le `.lu` soit effacé.
    #[test]
    fn interrupted_drain_is_replayed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(format!("{T}.jsonl"));
        std::fs::write(&file, line("SessionStart", T)).unwrap();
        let first = drain(dir.path(), None);
        assert_eq!(first[0].events.len(), 1);
        drop(first);
        assert!(pending(dir.path()), "rien d'effacé avant d'être appliqué");
        std::fs::write(&file, line("Stop", T)).unwrap();
        let again = drain(dir.path(), None);
        assert_eq!(again.len(), 1, "le .jsonl attend son tour");
        assert_eq!(again[0].events[0].event, "SessionStart");
        // Ajout après la lecture (hook ouvert avant le renommage) : rendu par `rest`.
        let mut again = again;
        let taken = dir.path().join(format!("{T}{TAKEN}"));
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&taken)
            .unwrap();
        std::io::Write::write_all(&mut f, line("Notification", T).as_bytes()).unwrap();
        let late = rest(&mut again[0]);
        assert_eq!(late.len(), 1);
        assert_eq!(late[0].event, "Notification");
        assert!(rest(&mut again[0]).is_empty());
        again.iter().for_each(done);
        let last = drain(dir.path(), None);
        assert_eq!(last[0].events[0].event, "Stop");
        last.iter().for_each(done);
        assert!(!pending(dir.path()));
    }

    /// Nom `x.jsonl`, lien, fichier de 2 Mio : effacés, rien relu, la cible du lien intacte.
    #[test]
    fn drain_skips_bad_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("x.jsonl"), line("Stop", "x")).unwrap();
        let target = dir.path().join("cible.txt");
        std::fs::write(&target, line("Stop", T)).unwrap();
        let spool = dir.path().join("spool");
        std::fs::create_dir(&spool).unwrap();
        std::fs::rename(dir.path().join("x.jsonl"), spool.join("x.jsonl")).unwrap();
        std::os::unix::fs::symlink(&target, spool.join(format!("{T}.jsonl"))).unwrap();
        let big = "01890a5d-ac96-774b-bcce-b302099a8059";
        let mut text = line("Stop", big);
        text.push_str(&"x".repeat(2 << 20));
        std::fs::write(spool.join(format!("{big}.jsonl")), text).unwrap();
        assert!(drain(&spool, None).is_empty());
        assert!(!pending(&spool));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), line("Stop", T));
        // Un dossier d'attente qui est un lien n'est pas parcouru.
        let link = dir.path().join("lien");
        std::os::unix::fs::symlink(dir.path(), &link).unwrap();
        assert!(drain(&link, None).is_empty());
    }
}
