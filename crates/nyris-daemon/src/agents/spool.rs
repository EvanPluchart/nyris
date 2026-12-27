//! Dossier d'attente des hooks (J6a, spec §5.3) : `$NYRIS_HOME/agents/spool/<terminal>.jsonl`, écrit par
//! `nyris hook` quand le démon ne répond pas en 300 ms. Vidé au démarrage du démon, à chaque
//! `AgentHookEvent` accepté du même terminal, et toutes les 5 s tant qu'il n'est pas vide ; chaque
//! événement relu repasse par `Agents::accept` (jeton, âge, ordre).

use std::path::Path;

use nyris_protocol::v1;

/// Fichier d'un terminal, au plus : au-delà, effacé sans lecture.
const FILE_MAX: u64 = 1 << 20;

/// `name` est un UUID canonique (minuscules, tirets).
pub(crate) fn valid_terminal(name: &str) -> bool {
    uuid::Uuid::try_parse(name).is_ok_and(|u| u.hyphenated().to_string() == name)
}

/// Lit puis efface chaque `<uuid>.jsonl` de `dir` (seulement celui de `only` s'il est donné) et rend ses
/// événements dans l'ordre du fichier. Un nom qui n'est pas un UUID, un lien ou un fichier de plus de
/// 1 Mio est effacé sans être lu ; une ligne illisible est sautée. Un dossier `dir` qui est un lien n'est
/// pas parcouru.
pub(crate) fn drain(dir: &Path, only: Option<&str>) -> Vec<v1::AgentHookEvent> {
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
        let Some(stem) = name.strip_suffix(".jsonl") else {
            // Reste d'un vidage interrompu, ou intrus : effacé, le dossier ne reste pas « en attente ».
            if only.is_none() {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        };
        if only.is_some_and(|o| o != stem) {
            continue;
        }
        let meta = std::fs::symlink_metadata(&path);
        let readable = valid_terminal(stem)
            && meta
                .as_ref()
                .is_ok_and(|m| m.is_file() && m.len() <= FILE_MAX);
        // Renommé d'abord : un hook qui écrit ensuite crée un fichier neuf, relu au passage suivant.
        let taken = dir.join(format!("{name}.lu"));
        if !readable || std::fs::rename(&path, &taken).is_err() {
            if let Err(e) = std::fs::remove_file(&path) {
                tracing::debug!(path = %path.display(), error = %e, "dossier d'attente : effacement");
            }
            continue;
        }
        let text = read_bounded(&taken);
        let _ = std::fs::remove_file(&taken);
        let Ok(text) = text else {
            continue;
        };
        let text = String::from_utf8_lossy(&text);
        out.extend(
            text.lines()
                .filter_map(nyris_runtime::agents::parse_spool_line)
                .filter(|ev| ev.terminal_id == stem),
        );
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

/// `dir` contient au moins un fichier.
pub(crate) fn pending(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some())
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
        let events: Vec<_> = got.iter().map(|e| e.event.as_str()).collect();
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
        assert_eq!(drain(dir.path(), None).len(), 1);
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
