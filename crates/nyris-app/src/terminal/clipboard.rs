//! Presse-papiers du terminal : octets d'un collage, texte de « Copier le contexte du terminal ».

use std::path::PathBuf;

use nyris_protocol::v1;

/// Texte collé, ou validé avec un saut de ligne : `\e[200~` et `\e[201~` retirés où qu'ils soient
/// (le collé ne sort pas du mode collage), fins de ligne en `\r`, autres caractères de contrôle
/// retirés (Tab gardé), encadré par `\e[200~` … `\e[201~` en mode collage. Rien s'il ne reste rien
/// (collage de seuls caractères de contrôle).
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text
        .replace("\x1b[200~", "")
        .replace("\x1b[201~", "")
        .replace("\r\n", "\r")
        .replace('\n', "\r");
    // Le filtre retire aussi l'`\e` d'un marqueur reformé par les retraits (`\e[20\e[201~1~`).
    let body: String = text
        .chars()
        .filter(|&c| c == '\t' || c == '\r' || !c.is_control())
        .collect();
    if body.is_empty() {
        return Vec::new();
    }
    if bracketed {
        format!("\x1b[200~{body}\x1b[201~").into_bytes()
    } else {
        body.into_bytes()
    }
}

/// D'où vient le texte de « Copier le contexte du terminal ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextSource {
    Selection,
    LastOutput,
    Screen,
}

/// La sélection, sinon la sortie de la dernière commande (repères OSC 133), sinon l'écran visible.
pub fn context_text(
    selection: Option<String>,
    last: Option<v1::LastOutput>,
    screen: Vec<String>,
) -> (String, ContextSource) {
    if let Some(text) = selection.filter(|s| !s.is_empty()) {
        return (text, ContextSource::Selection);
    }
    if let Some(text) = last.and_then(|l| l.text).filter(|t| !t.trim().is_empty()) {
        return (text, ContextSource::LastOutput);
    }
    let screen = screen.join("\n");
    (screen.trim_end().to_owned(), ContextSource::Screen)
}

/// Chemins déposés ou collés, cités pour le shell et séparés par une espace ; le nombre de
/// chemins ignorés. Un mot de `A-Za-z0-9_./@:-` (et `\` sous Windows) part nu : Claude Code ou
/// Codex y reconnaissent une image. Sinon apostrophes (`'` → `'\''`), ou guillemets doubles sous
/// Windows. Règles d'Orca (`shell-path-quoting.ts`), selon l'OS du client.
pub fn quote_paths(paths: &[PathBuf], windows: bool) -> (String, usize) {
    let words: Vec<String> = paths
        .iter()
        .filter_map(|p| quote_path(p.to_str()?, windows))
        .collect();
    (words.join(" "), paths.len() - words.len())
}

/// `None` pour un chemin qu'aucune citation ne protège dans tous les shells : un caractère de
/// contrôle (le collage le retirerait) ; sous Unix, `\` (fish le lit entre apostrophes) ; sous
/// Windows, ce que PowerShell (`$`, `` ` ``, guillemets typographiques lus comme `"`) ou cmd (`%`,
/// `!`, `^`) développent entre guillemets, et `"`. Sous Windows, un mot qui commence par `@` est
/// cité (PowerShell y lit une dispersion).
pub(crate) fn quote_path(path: &str, windows: bool) -> Option<String> {
    if path.chars().any(char::is_control) {
        return None;
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || "_./@:-".contains(c) || windows && c == '\\';
    let splat = windows && path.starts_with('@');
    if !path.is_empty() && !splat && path.chars().all(plain) {
        Some(path.to_owned())
    } else if windows {
        const UNSAFE: [char; 9] = [
            '$', '`', '%', '!', '^', '"', '\u{201C}', '\u{201D}', '\u{201E}',
        ];
        (!path.contains(UNSAFE)).then(|| format!("\"{path}\""))
    } else {
        (!path.contains('\\')).then(|| format!("'{}'", path.replace('\'', r"'\''")))
    }
}

/// Image du presse-papiers écrite dans un dossier neuf `temp_dir()/nyris-paste-*` (`mkdtemp` :
/// nom aléatoire, 0700 sous Unix, créé d'un coup ; jamais un dossier fixe d'un `/tmp` partagé),
/// fichier `<uuid v7>.<ext>`.
// ponytail: dossiers jamais effacés ; le nettoyage du dossier temporaire de l'OS s'en charge.
// Purge au lancement s'ils s'accumulent.
pub fn save_pasted_image(image: &gpui::Image) -> std::io::Result<PathBuf> {
    use std::io::Write as _;
    // Gardé seulement une fois le fichier écrit : en cas d'échec, le dossier part avec lui.
    let dir = tempfile::Builder::new().prefix("nyris-paste-").tempdir()?;
    let path = dir.path().join(format!(
        "{}.{}",
        uuid::Uuid::now_v7(),
        image.format.extension()
    ));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?
        .write_all(&image.bytes)?;
    let _ = dir.keep();
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_strips_bracket_markers() {
        assert_eq!(paste_bytes("a\x1b[201~b", true), b"\x1b[200~ab\x1b[201~");
        assert_eq!(paste_bytes("a\x1b[200~b", false), b"ab");
        // Marqueur reformé par le retrait : son `\e` part avec les caractères de contrôle.
        let nested = paste_bytes("x\x1b[20\x1b[201~1~y", true);
        let escapes = nested.iter().filter(|&&b| b == 0x1b).count();
        assert_eq!(escapes, 2, "seuls les marqueurs d'encadrement");
        assert!(nested.starts_with(b"\x1b[200~") && nested.ends_with(b"\x1b[201~"));
    }

    #[test]
    fn control_only_paste_is_empty() {
        for bracketed in [false, true] {
            assert!(paste_bytes("\x1b[201~\x03\x1b", bracketed).is_empty());
            assert!(paste_bytes("", bracketed).is_empty());
        }
    }

    #[test]
    fn paste_newlines_become_cr() {
        assert_eq!(paste_bytes("a\r\nb\nc", false), b"a\rb\rc");
        assert_eq!(paste_bytes("a\r\nb\nc", true), b"\x1b[200~a\rb\rc\x1b[201~");
    }

    #[test]
    fn context_falls_back() {
        let last = |text: Option<&str>| {
            Some(v1::LastOutput {
                text: text.map(str::to_owned),
                exit_code: Some(0),
                truncated: false,
            })
        };
        let screen = || vec!["$ ls".to_owned(), "a b".to_owned(), String::new()];
        assert_eq!(
            context_text(Some("sel".into()), last(Some("out")), screen()),
            ("sel".into(), ContextSource::Selection)
        );
        assert_eq!(
            context_text(Some(String::new()), last(Some("out\n")), screen()),
            ("out\n".into(), ContextSource::LastOutput)
        );
        for missing in [None, last(None), last(Some("  \n"))] {
            assert_eq!(
                context_text(None, missing, screen()),
                ("$ ls\na b".into(), ContextSource::Screen)
            );
        }
    }

    #[test]
    fn quote_paths_both_styles() {
        let paths: Vec<PathBuf> = [
            "/tmp/a-b_c.d@e:f",
            "/tmp/mon fichier",
            "/tmp/Capture d'écran.png",
            // Caractères de contrôle : ignorés partout.
            "/tmp/x\x01y",
            "/tmp/del\x7f",
            "/tmp/c1\u{85}",
            // Barre oblique inverse : fish la lit entre apostrophes.
            r"C:\x\y.png",
            r"/tmp/a\'b",
            r"C:\a b\x.txt",
            // Développés par PowerShell (`$`, `` ` ``, guillemets typographiques) ou cmd (`%`, `!`,
            // `^`), ou fin des guillemets.
            "/tmp/$HOME",
            "/tmp/a`b",
            "/tmp/50%",
            "/tmp/oui!",
            "/tmp/a^b",
            "/tmp/\"q\"",
            "/tmp/\u{201C}x",
            "/tmp/\u{201D}x",
            "/tmp/\u{201E}x",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        assert_eq!(
            quote_paths(&paths, false),
            (
                [
                    "/tmp/a-b_c.d@e:f",
                    "'/tmp/mon fichier'",
                    r"'/tmp/Capture d'\''écran.png'",
                    "'/tmp/$HOME'",
                    "'/tmp/a`b'",
                    "'/tmp/50%'",
                    "'/tmp/oui!'",
                    "'/tmp/a^b'",
                    "'/tmp/\"q\"'",
                    "'/tmp/\u{201C}x'",
                    "'/tmp/\u{201D}x'",
                    "'/tmp/\u{201E}x'",
                ]
                .join(" "),
                6
            )
        );
        assert_eq!(
            quote_paths(&paths, true),
            (
                [
                    "/tmp/a-b_c.d@e:f",
                    r#""/tmp/mon fichier""#,
                    r#""/tmp/Capture d'écran.png""#,
                    r"C:\x\y.png",
                    r#""/tmp/a\'b""#,
                    r#""C:\a b\x.txt""#,
                ]
                .join(" "),
                12
            )
        );
        assert_eq!(quote_paths(&[], false), (String::new(), 0));
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_path_skipped() {
        use std::os::unix::ffi::OsStrExt as _;
        let bad = PathBuf::from(std::ffi::OsStr::from_bytes(b"/tmp/\xff"));
        assert_eq!(quote_paths(&[bad, "/ok".into()], false), ("/ok".into(), 1));
    }
}
