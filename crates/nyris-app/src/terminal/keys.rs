//! Frappe → octets pour le PTY (encodage xterm). `None` : la frappe continue vers le gestionnaire de
//! texte (caractères, touches mortes, IME).
//!
//! Option-Gauche / Option-Droite → `\eb` / `\ef` et ⌘-Gauche / ⌘-Droite → `\x01` / `\x05` sous macOS :
//! habitudes d'Orca (Copyright (c) 2026 Lovecast Inc., MIT), valeurs reprises de
//! `terminal-shortcut-policy.ts` et `terminal-command-arrow.ts`
//! (`src/renderer/src/components/terminal-pane/input/keyboard/`, commit `aa011193`).

use gpui::Keystroke;

pub struct KeyEncodeCtx {
    /// Mode curseur applicatif (`DECCKM`) : flèches, Début et Fin en `\eO…`.
    pub app_cursor: bool,
    /// macOS : Option envoie Alt (`\e` + touche) au lieu de composer un caractère.
    pub option_as_alt: bool,
    pub macos: bool,
}

/// Touches sans caractère : Option ne compose rien, Alt compte toujours. Touches à caractère : Alt
/// seulement hors macOS ou avec `option_as_alt` (sinon Option compose, `None`).
pub fn encode(ks: &Keystroke, ctx: &KeyEncodeCtx) -> Option<Vec<u8>> {
    let m = &ks.modifiers;
    let key = ks.key.as_str();
    if m.platform {
        return match key {
            "left" if ctx.macos => Some(vec![0x01]),
            "right" if ctx.macos => Some(vec![0x05]),
            _ => None,
        };
    }
    // xterm : 1 + Maj + 2·Alt + 4·Ctrl, 1 = sans modificateur.
    let code = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.control);
    if ctx.macos && !ctx.option_as_alt && code == 3 {
        match key {
            "left" => return Some(b"\x1bb".to_vec()),
            "right" => return Some(b"\x1bf".to_vec()),
            _ => {}
        }
    }
    if let Some(seq) = special(key, code, ctx.app_cursor) {
        return Some(seq.into_bytes());
    }
    let alt = |bytes: Vec<u8>| {
        if m.alt {
            [vec![0x1b], bytes].concat()
        } else {
            bytes
        }
    };
    let plain = match key {
        "enter" => Some(vec![b'\r']),
        "tab" if m.shift => Some(b"\x1b[Z".to_vec()),
        "tab" => Some(vec![b'\t']),
        "backspace" if m.control => Some(vec![0x08]),
        "backspace" => Some(vec![0x7f]),
        "escape" => Some(vec![0x1b]),
        _ if m.control => ctrl_byte(key).map(|b| vec![b]),
        _ => None,
    };
    if let Some(bytes) = plain {
        return Some(alt(bytes));
    }
    // Alt + touche à caractère : `\e` puis le caractère de la touche, Maj appliquée.
    if m.alt && (!ctx.macos || ctx.option_as_alt) {
        let ch = if key == "space" { " " } else { key };
        if ch.chars().count() == 1 {
            let ch = if m.shift {
                ch.to_uppercase()
            } else {
                ch.to_owned()
            };
            return Some(alt(ch.into_bytes()));
        }
    }
    None
}

/// Flèches, Début, Fin, pavé d'édition, F1–F12 ; `code` > 1 : forme modifiée.
fn special(key: &str, code: u8, app_cursor: bool) -> Option<String> {
    // Forme `CSI 1;m X` (SS3 X sans modificateur) ou `CSI n~` (`CSI n;m~`).
    let letter = match key {
        "up" => Some('A'),
        "down" => Some('B'),
        "right" => Some('C'),
        "left" => Some('D'),
        "home" => Some('H'),
        "end" => Some('F'),
        "f1" => Some('P'),
        "f2" => Some('Q'),
        "f3" => Some('R'),
        "f4" => Some('S'),
        _ => None,
    };
    if let Some(letter) = letter {
        let ss3 = matches!(letter, 'P'..='S') || app_cursor;
        return Some(match (code, ss3) {
            (1, true) => format!("\x1bO{letter}"),
            (1, false) => format!("\x1b[{letter}"),
            _ => format!("\x1b[1;{code}{letter}"),
        });
    }
    let n = match key {
        "insert" => 2,
        "delete" => 3,
        "pageup" => 5,
        "pagedown" => 6,
        "f5" => 15,
        "f6" => 17,
        "f7" => 18,
        "f8" => 19,
        "f9" => 20,
        "f10" => 21,
        "f11" => 23,
        "f12" => 24,
        _ => return None,
    };
    Some(if code == 1 {
        format!("\x1b[{n}~")
    } else {
        format!("\x1b[{n};{code}~")
    })
}

/// Ctrl + touche : lettre (Maj ou non) → `0x01..0x1a`, et les signes de la table C0 avec leurs alias.
fn ctrl_byte(key: &str) -> Option<u8> {
    match key.as_bytes() {
        [c] if c.is_ascii_alphabetic() => Some(c.to_ascii_lowercase() & 0x1f),
        // Alias xterm : Ctrl-2, Ctrl-6 et Ctrl-- comme Ctrl-@, Ctrl-^ et Ctrl-_ (touches US).
        b"space" | b"@" | b"2" => Some(0x00),
        b"[" => Some(0x1b),
        b"\\" => Some(0x1c),
        b"]" => Some(0x1d),
        b"^" | b"6" => Some(0x1e),
        b"/" | b"_" | b"-" => Some(0x1f),
        _ => None,
    }
}

/// Texte collé, ou validé avec un saut de ligne : fins de ligne en `\r`, `\e[201~` et autres
/// caractères de contrôle retirés (Tab gardé), encadré par `\e[200~` … `\e[201~` en mode collage.
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text
        .replace("\x1b[201~", "")
        .replace("\r\n", "\r")
        .replace('\n', "\r");
    let body: String = text
        .chars()
        .filter(|&c| c == '\t' || c == '\r' || !c.is_control())
        .collect();
    if bracketed {
        format!("\x1b[200~{body}\x1b[201~").into_bytes()
    } else {
        body.into_bytes()
    }
}

/// Texte validé par le gestionnaire de texte (IME, dictée, services) → octets : sans saut de ligne,
/// tel quel moins les caractères de contrôle (Tab gardé) ; avec, comme un collage.
pub fn committed_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    if text.contains(['\n', '\r']) {
        return paste_bytes(text, bracketed);
    }
    text.chars()
        .filter(|&c| c == '\t' || !c.is_control())
        .collect::<String>()
        .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: KeyEncodeCtx = KeyEncodeCtx {
        app_cursor: false,
        option_as_alt: false,
        macos: false,
    };

    fn ctx(app_cursor: bool, option_as_alt: bool, macos: bool) -> KeyEncodeCtx {
        KeyEncodeCtx {
            app_cursor,
            option_as_alt,
            macos,
        }
    }

    /// (frappe, app_cursor, option_as_alt, macos, octets).
    const TABLE: &[(&str, bool, bool, bool, &[u8])] = &[
        ("enter", false, false, true, b"\r"),
        ("tab", false, false, true, b"\t"),
        ("shift-tab", false, false, true, b"\x1b[Z"),
        ("backspace", false, false, true, b"\x7f"),
        ("ctrl-backspace", false, false, false, b"\x08"),
        ("escape", false, false, true, b"\x1b"),
        ("up", false, false, false, b"\x1b[A"),
        ("down", false, false, false, b"\x1b[B"),
        ("right", false, false, false, b"\x1b[C"),
        ("left", false, false, false, b"\x1b[D"),
        ("up", true, false, false, b"\x1bOA"),
        ("left", true, false, true, b"\x1bOD"),
        ("shift-up", false, false, false, b"\x1b[1;2A"),
        ("alt-up", false, false, false, b"\x1b[1;3A"),
        ("ctrl-right", false, false, false, b"\x1b[1;5C"),
        ("ctrl-shift-left", true, false, false, b"\x1b[1;6D"),
        ("home", false, false, false, b"\x1b[H"),
        ("end", false, false, false, b"\x1b[F"),
        ("home", true, false, false, b"\x1bOH"),
        ("end", true, false, false, b"\x1bOF"),
        ("ctrl-end", false, false, false, b"\x1b[1;5F"),
        ("insert", false, false, false, b"\x1b[2~"),
        ("delete", false, false, true, b"\x1b[3~"),
        ("pageup", false, false, false, b"\x1b[5~"),
        ("pagedown", false, false, false, b"\x1b[6~"),
        ("ctrl-delete", false, false, false, b"\x1b[3;5~"),
        ("f1", false, false, false, b"\x1bOP"),
        ("f4", false, false, false, b"\x1bOS"),
        ("shift-f1", false, false, false, b"\x1b[1;2P"),
        ("f5", false, false, false, b"\x1b[15~"),
        ("f6", false, false, false, b"\x1b[17~"),
        ("f7", false, false, false, b"\x1b[18~"),
        ("f8", false, false, false, b"\x1b[19~"),
        ("f9", false, false, false, b"\x1b[20~"),
        ("f10", false, false, false, b"\x1b[21~"),
        ("f11", false, false, false, b"\x1b[23~"),
        ("f12", false, false, false, b"\x1b[24~"),
        ("shift-f10", false, false, true, b"\x1b[21;2~"),
        ("ctrl-a", false, false, true, b"\x01"),
        ("ctrl-c", false, false, false, b"\x03"),
        ("ctrl-z", false, false, false, b"\x1a"),
        ("ctrl-shift-x", false, false, false, b"\x18"),
        ("ctrl-space", false, false, true, b"\x00"),
        ("ctrl-@", false, false, false, b"\x00"),
        ("ctrl-[", false, false, false, b"\x1b"),
        ("ctrl-\\", false, false, false, b"\x1c"),
        ("ctrl-]", false, false, false, b"\x1d"),
        ("ctrl-/", false, false, false, b"\x1f"),
        ("ctrl-^", false, false, false, b"\x1e"),
        ("ctrl-6", false, false, false, b"\x1e"),
        ("ctrl-_", false, false, false, b"\x1f"),
        ("ctrl--", false, false, false, b"\x1f"),
        ("ctrl-2", false, false, true, b"\x00"),
        // Alt : Linux, Windows, macOS avec Option-comme-Alt.
        ("alt-b", false, false, false, b"\x1bb"),
        ("alt-shift-b", false, false, false, b"\x1bB"),
        ("alt-.", false, true, true, b"\x1b."),
        ("alt-space", false, false, false, b"\x1b "),
        ("ctrl-alt-a", false, false, false, b"\x1b\x01"),
        ("alt-backspace", false, false, true, b"\x1b\x7f"),
        ("alt-left", false, true, true, b"\x1b[1;3D"),
        // macOS sans Option-comme-Alt (Orca).
        ("alt-left", false, false, true, b"\x1bb"),
        ("alt-right", false, false, true, b"\x1bf"),
        ("cmd-left", false, false, true, b"\x01"),
        ("cmd-right", false, false, true, b"\x05"),
    ];

    #[test]
    fn encode_table() {
        for (keys, app_cursor, option_as_alt, macos, bytes) in TABLE {
            let ks = Keystroke::parse(keys).unwrap();
            assert_eq!(
                encode(&ks, &ctx(*app_cursor, *option_as_alt, *macos)).as_deref(),
                Some(*bytes),
                "{keys} (app_cursor {app_cursor}, option_as_alt {option_as_alt}, macos {macos})"
            );
        }
    }

    #[test]
    fn paste_strips_controls_and_brackets() {
        assert_eq!(paste_bytes("a\r\nb\nc\x1b[201~\x03", false), b"a\rb\rc");
        assert_eq!(paste_bytes("x\ty", true), b"\x1b[200~x\ty\x1b[201~");
        assert_eq!(committed_bytes("é\x1bà\u{9b}", false), "éà".as_bytes());
    }

    /// Texte, Option qui compose, ⌘ de l'app : au gestionnaire de texte ou aux raccourcis.
    #[test]
    fn printable_goes_to_input_handler() {
        let mac = ctx(false, false, true);
        for (keys, ctx) in [
            ("a", &mac),
            ("shift-a", &mac),
            ("space", &mac),
            ("é", &LINUX),
            ("alt-e", &mac),
            ("alt-shift-n", &mac),
            ("cmd-k", &mac),
            ("cmd-c", &mac),
            ("cmd-up", &mac),
            ("cmd-left", &LINUX),
            ("ctrl-é", &LINUX),
        ] {
            let ks = Keystroke::parse(keys).unwrap();
            assert_eq!(encode(&ks, ctx), None, "{keys}");
        }
    }
}
