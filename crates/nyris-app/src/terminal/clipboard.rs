//! Presse-papiers du terminal : octets d'un collage, texte de « Copier le contexte du terminal ».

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
}
