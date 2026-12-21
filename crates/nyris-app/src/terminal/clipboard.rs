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

/// Chemins déposés ou image collée, cités pour le shell et séparés par une espace ; le nombre
/// de chemins ignorés (non UTF-8, ou avec un caractère de contrôle que le collage retirerait).
/// Un mot de `A-Za-z0-9_./@:-` (et `\` sous Windows) part nu : Claude Code ou Codex y
/// reconnaissent une image. Sinon apostrophes (`'` → `'\''`), ou guillemets doubles sous Windows
/// (`"` → `""`). Règles d'Orca (`shell-path-quoting.ts`), selon l'OS du client.
pub fn quote_paths(paths: &[PathBuf], windows: bool) -> (String, usize) {
    let words: Vec<String> = paths
        .iter()
        .filter_map(|p| p.to_str())
        .filter(|p| !p.chars().any(char::is_control))
        .map(|p| quote_path(p, windows))
        .collect();
    (words.join(" "), paths.len() - words.len())
}

fn quote_path(path: &str, windows: bool) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_./@:-".contains(c) || windows && c == '\\';
    if !path.is_empty() && path.chars().all(plain) {
        path.to_owned()
    } else if windows {
        format!("\"{}\"", path.replace('"', "\"\""))
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

/// Image du presse-papiers écrite dans `temp_dir()/nyris-paste/<uuid v7>.<ext>` (dossier 0700,
/// fichier neuf 0600 sous Unix).
// ponytail: les anciennes images ne sont jamais effacées ; le nettoyage du dossier temporaire de
// l'OS s'en charge. Purge au lancement si le dossier grossit.
pub fn save_pasted_image(image: &gpui::Image) -> std::io::Result<PathBuf> {
    use std::io::Write as _;
    let dir = std::env::temp_dir().join("nyris-paste");
    std::fs::create_dir_all(&dir)?;
    // Un lien posé là par un autre (`/tmp` partagé) : jamais suivi.
    if std::fs::symlink_metadata(&dir)?.file_type().is_symlink() {
        return Err(std::io::Error::other("nyris-paste est un lien symbolique"));
    }
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
        // `/tmp` partagé (Linux) : échoue si le dossier est à un autre utilisateur.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        open.mode(0o600);
    }
    let name = format!("{}.{}", uuid::Uuid::now_v7(), image.format.extension());
    let path = dir.join(name);
    open.open(&path)?.write_all(&image.bytes)?;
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
            "/tmp/l'été",
            "/tmp/x\x01y",
            "/tmp/del\x7f",
            "/tmp/c1\u{85}",
            r#"C:\Users\a b\"q".txt"#,
            r"C:\x\y.png",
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
                    r"'/tmp/l'\''été'",
                    r#"'C:\Users\a b\"q".txt'"#,
                    r"'C:\x\y.png'",
                ]
                .join(" "),
                3
            )
        );
        assert_eq!(
            quote_paths(&paths, true),
            (
                [
                    "/tmp/a-b_c.d@e:f",
                    r#""/tmp/mon fichier""#,
                    r#""/tmp/l'été""#,
                    r#""C:\Users\a b\""q"".txt""#,
                    r"C:\x\y.png",
                ]
                .join(" "),
                3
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
