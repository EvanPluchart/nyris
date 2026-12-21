//! Frappe → octets pour le PTY (encodage xterm). `None` : la frappe continue vers le gestionnaire de
//! texte (caractères, touches mortes, IME).
//!
//! Option-Gauche / Option-Droite → `\eb` / `\ef` et ⌘-Gauche / ⌘-Droite → `\x01` / `\x05` sous macOS :
//! habitudes d'Orca (Copyright (c) 2026 Lovecast Inc., MIT), valeurs reprises de
//! `terminal-shortcut-policy.ts` et `terminal-command-arrow.ts`
//! (`src/renderer/src/components/terminal-pane/input/keyboard/`, commit `aa011193`). Maj-Entrée → `\e\r` :
//! valeur de `encodeTerminalShiftEnter` sans protocole clavier kitty
//! (`src/shared/terminal/protocol/input-modes/terminal-modified-enter-encoding.ts`, même commit).
//!
//! Protocole clavier kitty (https://sw.kovidgoyal.net/kitty/keyboard-protocol/) : forme `CSI code ;
//! mods [: type] u` (`;1:t` sans modificateur, texte associé filtré des caractères de contrôle) reprise
//! d'`encodeTerminalKittyCsiU` d'Orca (`terminal-kitty-csi-u-encoding.ts`, même commit), Maj-Entrée
//! `\e[13;2u` comme `TERMINAL_KITTY_SHIFT_ENTER_INPUT`.

use gpui::Keystroke;

use super::clipboard::paste_bytes;

pub struct KeyEncodeCtx {
    /// Mode curseur applicatif (`DECCKM`) : flèches, Début et Fin en `\eO…`.
    pub app_cursor: bool,
    /// macOS : Option envoie Alt (`\e` + touche) au lieu de composer un caractère.
    pub option_as_alt: bool,
    pub macos: bool,
    /// Drapeaux du protocole clavier kitty du mode courant ([`kitty`]) ; 0 : codage xterm.
    pub kitty: u8,
}

/// Drapeaux du protocole clavier kitty (`CSI > flags u`). Le premier (1, désambiguïser) n'a pas de
/// nom : tout drapeau non nul l'implique ici.
pub mod kitty {
    pub const EVENT_TYPES: u8 = 2;
    pub const ALTERNATE_KEYS: u8 = 4;
    pub const ALL_KEYS: u8 = 8;
    pub const ASSOCIATED_TEXT: u8 = 16;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyEventKind {
    Press,
    /// Touche maintenue (`KeyDownEvent::is_held`).
    Repeat,
    /// Touche relâchée : envoyée seulement avec `kitty::EVENT_TYPES`.
    Release,
}

/// Touches sans caractère : Option ne compose rien, Alt compte toujours. Touches à caractère : Alt
/// seulement hors macOS ou avec `option_as_alt` (sinon Option compose, `None`). Avec ⌘ (Super hors
/// macOS) : codage xterm même sous kitty, les raccourcis de l'app passent avant.
pub fn encode(ks: &Keystroke, ctx: &KeyEncodeCtx, kind: KeyEventKind) -> Option<Vec<u8>> {
    if ctx.kitty == 0 || ks.modifiers.platform {
        return match kind {
            KeyEventKind::Release => None,
            _ => legacy(ks, ctx),
        };
    }
    encode_kitty(ks, ctx, kind)
}

/// Protocole kitty. Sans `ALL_KEYS`, les touches à texte restent au gestionnaire de texte et Entrée,
/// Tab, Retour arrière sans modificateur gardent leurs octets (pour taper `reset`) ; les touches de
/// fonction sans modificateur, pressées, gardent leur forme xterm (DECCKM compris).
fn encode_kitty(ks: &Keystroke, ctx: &KeyEncodeCtx, kind: KeyEventKind) -> Option<Vec<u8>> {
    let m = &ks.modifiers;
    let all = ctx.kitty & kitty::ALL_KEYS != 0;
    let events = ctx.kitty & kitty::EVENT_TYPES != 0;
    let ty = match kind {
        KeyEventKind::Release if !events => return None,
        KeyEventKind::Release => 3,
        KeyEventKind::Repeat if events => 2,
        _ => 1,
    };
    // Option compose un caractère sous macOS sans `option_as_alt` : ce n'est pas Alt.
    let alt_counts = !ctx.macos || ctx.option_as_alt;
    let mods = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.control);
    let key = ks.key.as_str();
    let legacy_or_none = || (ty != 3).then(|| legacy(ks, ctx)).flatten();
    let code = match key {
        "escape" => 27,
        // Pas de relâchement sans `ALL_KEYS` (spécification).
        "enter" | "tab" | "backspace" if !all && ty == 3 => return None,
        "enter" | "tab" | "backspace" => {
            if mods == 1 && !all {
                return legacy(ks, ctx);
            }
            match key {
                "enter" => 13,
                "tab" => 9,
                _ => 127,
            }
        }
        _ => {
            if let Some((n, end)) = functional(key) {
                if mods == 1 && ty == 1 && !all {
                    return legacy(ks, ctx);
                }
                let n = if end == '~' || mods > 1 || ty > 1 {
                    n.to_string()
                } else {
                    String::new()
                };
                return Some(csi(&n, mods, ty, None, end));
            }
            // F13–F35 : 57376–57398.
            if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<u32>().ok())
                && (13..=35).contains(&n)
            {
                return Some(csi(&(57363 + n).to_string(), mods, ty, None, 'u'));
            }
            let ch = match key {
                "space" => ' ',
                _ => {
                    let mut chars = key.chars();
                    match (chars.next(), chars.next()) {
                        (Some(c), None) => c.to_lowercase().next().unwrap_or(c),
                        // Touche inconnue : forme xterm s'il y en a une.
                        _ => return legacy_or_none(),
                    }
                }
            };
            if m.alt && !alt_counts && !m.control {
                return None;
            }
            let text = !m.control && !m.alt;
            // Sans caractère produit (touche morte) : la composition reste au gestionnaire de texte.
            if text && (!all || (ks.key_char.is_none() && ty != 3)) {
                return None;
            }
            let mut code = u32::from(ch).to_string();
            if ctx.kitty & kitty::ALTERNATE_KEYS != 0 && m.shift {
                let shifted = ks.key_char.as_deref().and_then(single).filter(|&s| s != ch);
                if let Some(shifted) = shifted {
                    code = format!("{code}:{}", u32::from(shifted));
                }
            }
            let assoc = (all && ctx.kitty & kitty::ASSOCIATED_TEXT != 0 && ty != 3 && !m.control)
                .then_some(ks.key_char.as_deref())
                .flatten()
                .map(|t| {
                    t.chars()
                        .filter(|c| !c.is_control())
                        .map(|c| u32::from(c).to_string())
                        .collect::<Vec<_>>()
                        .join(":")
                })
                .filter(|t| !t.is_empty());
            return Some(csi(&code, mods, ty, assoc, 'u'));
        }
    };
    Some(csi(&code.to_string(), mods, ty, None, 'u'))
}

/// `CSI code [; mods [: type]] [; texte] end`, `mods` omis s'il vaut 1 sans type ni texte.
fn csi(code: &str, mods: u8, ty: u8, text: Option<String>, end: char) -> Vec<u8> {
    let mut s = format!("\x1b[{code}");
    if mods > 1 || ty > 1 || text.is_some() {
        s += ";";
        if mods > 1 || ty > 1 {
            s += &mods.to_string();
        }
        if ty > 1 {
            s += &format!(":{ty}");
        }
    }
    if let Some(text) = text {
        s += &format!(";{text}");
    }
    s.push(end);
    s.into_bytes()
}

fn single(s: &str) -> Option<char> {
    let mut chars = s.chars();
    chars.next().filter(|_| chars.next().is_none())
}

/// Touches de fonction kitty : `(n, fin)`, forme `CSI 1;m X` ou `CSI n;m ~`. F3 en `13~` : `CSI R`
/// est le rapport de position du curseur.
fn functional(key: &str) -> Option<(u8, char)> {
    Some(match key {
        "up" => (1, 'A'),
        "down" => (1, 'B'),
        "right" => (1, 'C'),
        "left" => (1, 'D'),
        "home" => (1, 'H'),
        "end" => (1, 'F'),
        "f1" => (1, 'P'),
        "f2" => (1, 'Q'),
        "f4" => (1, 'S'),
        "insert" => (2, '~'),
        "delete" => (3, '~'),
        "pageup" => (5, '~'),
        "pagedown" => (6, '~'),
        "f3" => (13, '~'),
        "f5" => (15, '~'),
        "f6" => (17, '~'),
        "f7" => (18, '~'),
        "f8" => (19, '~'),
        "f9" => (20, '~'),
        "f10" => (21, '~'),
        "f11" => (23, '~'),
        "f12" => (24, '~'),
        _ => return None,
    })
}

/// Codage xterm (J2b).
fn legacy(ks: &Keystroke, ctx: &KeyEncodeCtx) -> Option<Vec<u8>> {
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
        // Orca sans protocole clavier kitty : Claude Code lit `\e\r` comme un saut de ligne.
        "enter" if m.shift && !m.alt && !m.control => Some(b"\x1b\r".to_vec()),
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
        kitty: 0,
    };

    fn ctx(app_cursor: bool, option_as_alt: bool, macos: bool) -> KeyEncodeCtx {
        KeyEncodeCtx {
            app_cursor,
            option_as_alt,
            macos,
            kitty: 0,
        }
    }

    /// (frappe, app_cursor, option_as_alt, macos, octets).
    const TABLE: &[(&str, bool, bool, bool, &[u8])] = &[
        ("enter", false, false, true, b"\r"),
        // Maj-Entrée : `\e\r` (Orca, sans protocole clavier kitty) ; Claude Code y lit un saut de ligne.
        ("shift-enter", false, false, true, b"\x1b\r"),
        ("shift-enter", false, false, false, b"\x1b\r"),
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
                encode(
                    &ks,
                    &ctx(*app_cursor, *option_as_alt, *macos),
                    KeyEventKind::Press
                )
                .as_deref(),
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
            assert_eq!(encode(&ks, ctx, KeyEventKind::Press), None, "{keys}");
        }
    }

    use KeyEventKind::{Press, Release, Repeat};
    use kitty::{ALL_KEYS as K, ALTERNATE_KEYS as A, ASSOCIATED_TEXT as T, EVENT_TYPES as E};
    /// Désambiguïser (drapeau 1).
    const D: u8 = 1;

    /// Frappe telle que la plateforme la livre (texte produit dans `key_char` sans Ctrl, Alt ni ⌘).
    fn kitty_encode(
        keys: &'static str,
        flags: u8,
        app_cursor: bool,
        macos: bool,
        kind: KeyEventKind,
    ) -> Option<Vec<u8>> {
        let ks = Keystroke::parse(keys).unwrap().with_simulated_ime();
        let ctx = KeyEncodeCtx {
            kitty: flags,
            ..ctx(app_cursor, false, macos)
        };
        encode(&ks, &ctx, kind)
    }

    /// (frappe, drapeaux kitty, app_cursor, type, octets) ; Linux.
    const KITTY_TABLE: &[(&str, u8, bool, KeyEventKind, &[u8])] = &[
        ("escape", D, false, Press, b"\x1b[27u"),
        ("ctrl-a", D, false, Press, b"\x1b[97;5u"),
        ("ctrl-shift-a", D, false, Press, b"\x1b[97;6u"),
        ("alt-shift-a", D, false, Press, b"\x1b[97;4u"),
        ("ctrl-[", D, false, Press, b"\x1b[91;5u"),
        // Entrée, Tab, Retour arrière seuls : octets xterm (taper `reset`) ; modifiés : CSI u.
        ("enter", D, false, Press, b"\r"),
        ("tab", D, false, Press, b"\t"),
        ("backspace", D, false, Press, b"\x7f"),
        ("shift-enter", D, false, Press, b"\x1b[13;2u"),
        ("ctrl-enter", D, false, Press, b"\x1b[13;5u"),
        ("shift-tab", D, false, Press, b"\x1b[9;2u"),
        ("alt-backspace", D, false, Press, b"\x1b[127;3u"),
        // Touches de fonction : xterm sans modificateur, `CSI 1;m X` / `CSI n;m ~` sinon.
        ("f5", D, false, Press, b"\x1b[15~"),
        ("ctrl-f5", D, false, Press, b"\x1b[15;5~"),
        ("f1", D, false, Press, b"\x1bOP"),
        ("shift-f1", D, false, Press, b"\x1b[1;2P"),
        ("f3", D, false, Press, b"\x1bOR"),
        ("shift-f3", D, false, Press, b"\x1b[13;2~"),
        ("f13", D, false, Press, b"\x1b[57376u"),
        ("shift-f35", D, false, Press, b"\x1b[57398;2u"),
        ("up", D, false, Press, b"\x1b[A"),
        ("up", D, true, Press, b"\x1bOA"),
        ("ctrl-left", D, true, Press, b"\x1b[1;5D"),
        ("shift-home", D, false, Press, b"\x1b[1;2H"),
        ("ctrl-delete", D, false, Press, b"\x1b[3;5~"),
        // Pavé numérique : gpui 0.3 le livre comme les touches ordinaires (`5`, `enter`).
        ("ctrl-5", D, false, Press, b"\x1b[53;5u"),
        ("5", K, false, Press, b"\x1b[53u"),
        // Toutes les touches en séquences.
        ("a", K, false, Press, b"\x1b[97u"),
        ("shift-a", K, false, Press, b"\x1b[97;2u"),
        ("space", K, false, Press, b"\x1b[32u"),
        ("escape", K, false, Press, b"\x1b[27u"),
        ("enter", K, false, Press, b"\x1b[13u"),
        ("tab", K, false, Press, b"\x1b[9u"),
        ("backspace", K, false, Press, b"\x1b[127u"),
        ("up", K, true, Press, b"\x1b[A"),
        ("f5", K, false, Press, b"\x1b[15~"),
        ("f3", K, false, Press, b"\x1b[13~"),
        ("f1", K, false, Press, b"\x1b[P"),
        // Touche Maj (4) et texte associé (16).
        ("shift-a", K | A, false, Press, b"\x1b[97:65;2u"),
        ("shift-a", D | A, false, Press, b""),
        ("a", K | T, false, Press, b"\x1b[97;;97u"),
        ("shift-a", K | T, false, Press, b"\x1b[97;2;65u"),
        ("ctrl-a", K | T, false, Press, b"\x1b[97;5u"),
        // Répétition : type 2 avec les types d'événement, comme un appui sans eux.
        ("up", D | E, false, Repeat, b"\x1b[1;1:2A"),
        ("a", K | E, false, Repeat, b"\x1b[97;1:2u"),
        ("ctrl-a", D | E, false, Repeat, b"\x1b[97;5:2u"),
        ("ctrl-a", D, false, Repeat, b"\x1b[97;5u"),
        ("up", D, false, Repeat, b"\x1b[A"),
    ];

    #[test]
    fn kitty_encode_table() {
        for &(keys, flags, app_cursor, kind, bytes) in KITTY_TABLE {
            let want = (!bytes.is_empty()).then_some(bytes);
            assert_eq!(
                kitty_encode(keys, flags, app_cursor, false, kind).as_deref(),
                want,
                "{keys} (drapeaux {flags}, app_cursor {app_cursor}, {kind:?})"
            );
        }
        // Texte sans `ALL_KEYS`, Option qui compose, ⌘ de l'app, touche morte : pas d'octets.
        for (keys, flags, macos) in [
            ("a", D, false),
            ("shift-a", D | E | A | T, false),
            ("5", D, false),
            ("space", D, false),
            ("alt-e", D, true),
            ("alt-e", K, true),
            ("cmd-k", K, true),
            ("cmd-c", K | E, true),
            ("cmd-up", K, true),
        ] {
            assert_eq!(
                kitty_encode(keys, flags, false, macos, Press),
                None,
                "{keys}"
            );
        }
        let dead = Keystroke::parse("^").unwrap();
        let ctx = KeyEncodeCtx { kitty: K, ..LINUX };
        assert_eq!(encode(&dead, &ctx, Press), None, "touche morte");
        // ⌘-Gauche garde l'habitude d'Orca sous kitty.
        assert_eq!(
            kitty_encode("cmd-left", K, false, true, Press).as_deref(),
            Some(&b"\x01"[..])
        );
    }

    /// Sans drapeau kitty : le codage xterm, appui ou répétition ; un relâchement n'envoie rien.
    #[test]
    fn kitty_off_keeps_legacy() {
        for (keys, app_cursor, option_as_alt, macos, bytes) in TABLE {
            let ks = Keystroke::parse(keys).unwrap();
            let ctx = ctx(*app_cursor, *option_as_alt, *macos);
            assert_eq!(encode(&ks, &ctx, Repeat).as_deref(), Some(*bytes), "{keys}");
            assert_eq!(encode(&ks, &ctx, Release), None, "{keys}");
        }
    }

    #[test]
    fn kitty_release_only_with_event_types() {
        let release = |keys, flags| kitty_encode(keys, flags, false, false, Release);
        for (keys, flags) in [
            ("up", D),
            ("ctrl-a", D | A | T),
            ("escape", D),
            ("a", K),
            // Entrée, Tab, Retour arrière, texte : relâchés seulement avec `ALL_KEYS`.
            ("enter", D | E),
            ("tab", D | E),
            ("backspace", D | E),
            ("shift-enter", D | E),
            ("a", D | E),
            ("shift-a", D | E),
        ] {
            assert_eq!(release(keys, flags), None, "{keys} ({flags})");
        }
        for (keys, flags, bytes) in [
            ("up", D | E, &b"\x1b[1;1:3A"[..]),
            ("f5", D | E, b"\x1b[15;1:3~"),
            ("ctrl-a", D | E, b"\x1b[97;5:3u"),
            ("escape", D | E, b"\x1b[27;1:3u"),
            ("enter", E | K, b"\x1b[13;1:3u"),
            ("a", E | K, b"\x1b[97;1:3u"),
            ("a", E | K | T, b"\x1b[97;1:3u"),
        ] {
            assert_eq!(
                release(keys, flags).as_deref(),
                Some(bytes),
                "{keys} ({flags})"
            );
        }
        assert_eq!(kitty_encode("cmd-left", D | E, false, true, Release), None);
    }
}
