//! Repères de l'intégration au shell (spec §5.3, §5.7 point 5), lus dans les octets bruts du PTY avant
//! l'émulateur, qui les reçoit inchangés : OSC 7 (`file://hôte/chemin`, dossier courant, que `vte` ne
//! traite pas) et OSC 133 (A invite, B saisie, C commande lancée, D commande finie avec son code).
//! Une séquence peut être coupée entre deux blocs d'octets : l'état reste d'un bloc à l'autre.

use nyris_protocol::v1::CommandPhase;

/// Au-delà, la séquence est ignorée (jamais de mémoire sans borne sur un flux hostile).
const MAX_OSC: usize = 4096;
const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Mark {
    Cwd(String),
    Command(CommandPhase, Option<i32>),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum State {
    #[default]
    Ground,
    Esc,
    Osc,
}

#[derive(Default)]
pub(super) struct Scanner {
    state: State,
    buf: Vec<u8>,
}

impl Scanner {
    /// Repères complets dans `data`, à la suite des blocs précédents.
    pub fn scan(&mut self, data: &[u8]) -> Vec<Mark> {
        let mut marks = Vec::new();
        for &b in data {
            self.state = match (self.state, b) {
                (State::Osc, BEL) => {
                    marks.extend(self.finish());
                    State::Ground
                }
                // ESC termine l'OSC (ST = ESC \, comme `vte`) ; la suite est une séquence d'échappement.
                (State::Osc, ESC) => {
                    marks.extend(self.finish());
                    State::Esc
                }
                // CAN, SUB : séquence abandonnée.
                (State::Osc, 0x18 | 0x1a) => State::Ground,
                (State::Osc, _) => {
                    if self.buf.len() <= MAX_OSC {
                        self.buf.push(b);
                    }
                    State::Osc
                }
                (State::Esc, b']') => {
                    self.buf.clear();
                    State::Osc
                }
                (_, ESC) => State::Esc,
                _ => State::Ground,
            };
        }
        marks
    }

    fn finish(&mut self) -> Option<Mark> {
        let osc = std::mem::take(&mut self.buf);
        if osc.len() > MAX_OSC {
            return None;
        }
        if let Some(url) = osc.strip_prefix(b"7;") {
            return file_url_path(url).map(Mark::Cwd);
        }
        let mark = osc.strip_prefix(b"133;")?;
        let phase = match mark.first()? {
            b'A' => CommandPhase::Prompt,
            b'B' => CommandPhase::Input,
            b'C' => CommandPhase::Running,
            b'D' => CommandPhase::Finished,
            _ => return None,
        };
        // `D;<code>`, puis d'éventuels paramètres `;clé=valeur`.
        let code = (phase == CommandPhase::Finished)
            .then(|| mark.get(2..)?.split(|&b| b == b';').next())
            .flatten()
            .and_then(|code| std::str::from_utf8(code).ok()?.parse().ok());
        Some(Mark::Command(phase, code))
    }
}

/// Chemin de `file://hôte/chemin`, décodé (les shells encodent les octets hors ASCII sûr). L'hôte
/// n'est pas vérifié. Sous Windows, `/C:/x` devient `C:/x`.
fn file_url_path(url: &[u8]) -> Option<String> {
    let rest = url.strip_prefix(b"file://")?;
    let path = &rest[rest.iter().position(|&b| b == b'/')?..];
    let mut bytes = Vec::with_capacity(path.len());
    let mut i = 0;
    while i < path.len() {
        let hex = path
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (path[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => {
                bytes.push(byte);
                i += 3;
            }
            (byte, _) => {
                bytes.push(byte);
                i += 1;
            }
        }
    }
    let path = String::from_utf8(bytes).ok()?;
    if cfg!(windows) && path.as_bytes().get(2) == Some(&b':') {
        return Some(path[1..].to_owned());
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STREAM: &[u8] = b"avant\x1b]7;file://localhost/tmp/sous%20dossier%20%C3%A9\x07\
        \x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x1b\\sortie\x1b]133;D;42\x07\
        \x1b]0;titre\x07\x1b]133;D\x07\x1b[31mrouge";

    fn expected() -> Vec<Mark> {
        vec![
            Mark::Cwd("/tmp/sous dossier é".into()),
            Mark::Command(CommandPhase::Prompt, None),
            Mark::Command(CommandPhase::Input, None),
            Mark::Command(CommandPhase::Running, None),
            Mark::Command(CommandPhase::Finished, Some(42)),
            Mark::Command(CommandPhase::Finished, None),
        ]
    }

    /// Le même flux, coupé à chaque position possible (et octet par octet), donne les mêmes repères.
    #[test]
    fn osc_split_across_chunks() {
        assert_eq!(Scanner::default().scan(STREAM), expected());
        for at in 0..=STREAM.len() {
            let mut scanner = Scanner::default();
            let mut marks = scanner.scan(&STREAM[..at]);
            marks.extend(scanner.scan(&STREAM[at..]));
            assert_eq!(marks, expected(), "coupé à {at}");
        }
        let mut scanner = Scanner::default();
        let marks: Vec<Mark> = STREAM.iter().flat_map(|b| scanner.scan(&[*b])).collect();
        assert_eq!(marks, expected());
    }

    /// Une séquence trop longue est ignorée, sans empêcher la suivante ; un hôte quelconque est accepté
    /// et un chemin Windows perd sa barre initiale.
    #[test]
    fn oversized_and_windows_paths() {
        let mut scanner = Scanner::default();
        let mut data = b"\x1b]7;file://h/".to_vec();
        data.extend(std::iter::repeat_n(b'a', MAX_OSC * 2));
        data.extend_from_slice(b"\x07\x1b]7;file://machine/C:/Users/x%20y\x07");
        let want = if cfg!(windows) {
            "C:/Users/x y"
        } else {
            "/C:/Users/x y"
        };
        assert_eq!(scanner.scan(&data), [Mark::Cwd(want.into())]);
    }
}
