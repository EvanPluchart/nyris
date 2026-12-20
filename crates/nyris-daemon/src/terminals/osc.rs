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
    /// Repères complets dans `data`, à la suite des blocs précédents, chacun avec la position de sa fin
    /// dans `data` (juste après l'octet qui le termine) : l'émulateur nourri jusque-là a son curseur au
    /// repère.
    pub fn scan(&mut self, data: &[u8]) -> Vec<(Mark, usize)> {
        let mut marks = Vec::new();
        for (i, &b) in data.iter().enumerate() {
            self.state = match (self.state, b) {
                (State::Osc, BEL) => {
                    marks.extend(self.finish().map(|m| (m, i + 1)));
                    State::Ground
                }
                // ESC termine l'OSC (ST = ESC \, comme `vte`) ; la suite est une séquence d'échappement.
                (State::Osc, ESC) => {
                    marks.extend(self.finish().map(|m| (m, i + 1)));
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

/// Chemin de `file://hôte/chemin`, décodé (les shells encodent les octets hors ASCII sûr). N'importe
/// quel programme peut écrire un OSC 7 : l'hôte doit être cette machine (vide, `localhost` ou son nom)
/// et le chemin passer [`valid_cwd`]. Sous Windows, `/C:/x` devient `C:/x`.
fn file_url_path(url: &[u8]) -> Option<String> {
    let rest = url.strip_prefix(b"file://")?;
    let slash = rest.iter().position(|&b| b == b'/')?;
    if !local_host(std::str::from_utf8(&rest[..slash]).ok()?) {
        return None;
    }
    let path = &rest[slash..];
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
    let mut path = String::from_utf8(bytes).ok()?;
    if cfg!(windows) && path.as_bytes().get(2) == Some(&b':') {
        path.remove(0);
    }
    valid_cwd(&path).then_some(path)
}

/// Titre (OSC 0/2) sans caractère de contrôle : l'analyseur jette les C0, mais DEL et les C1 en UTF-8
/// passent ; un client qui l'affiche (liste, barre de titre) ne doit rien en exécuter.
pub(super) fn clean_title(title: &str) -> String {
    title.chars().filter(|c| !c.is_control()).collect()
}

/// Dossier courant acceptable venant du flux d'un terminal (OSC 7) ou de la base : aucun caractère de
/// contrôle ; chemin absolu (`/…` sous Unix) ; sous Windows, lecteur et chemin absolu (`X:\…`,
/// `X:/…`) seulement : jamais un chemin réseau (`\\serveur\partage`, `//serveur`) ni de périphérique
/// (`\\?\`, `\\.\`), qu'un `is_dir()` ou un lancement irait ouvrir (fuite NTLM).
pub(super) fn valid_cwd(path: &str) -> bool {
    if path.chars().any(char::is_control) {
        return false;
    }
    if cfg!(windows) {
        let b = path.as_bytes();
        b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\')
    } else {
        path.starts_with('/')
    }
}

/// `host` désigne cette machine : vide, `localhost`, ou son nom (complet ou court), sans casse.
fn local_host(host: &str) -> bool {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let name = NAME.get_or_init(hostname);
    let short = name.split('.').next().unwrap_or_default();
    !name.is_empty() && (host.eq_ignore_ascii_case(name) || host.eq_ignore_ascii_case(short))
}

#[cfg(unix)]
fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: `gethostname` écrit au plus `buf.len()` octets dans `buf`.
    if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } != 0 {
        return String::new();
    }
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..len]).into_owned()
}

#[cfg(windows)]
fn hostname() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_title_drops_controls() {
        assert_eq!(clean_title("a\u{7f}b\u{9b}31mc\u{1b}d é"), "ab31mcd é");
    }

    /// Chemin `/C:/…` : absolu sous Unix, et lecteur sous Windows (où `/tmp` serait refusé).
    const STREAM: &[u8] = b"avant\x1b]7;file://localhost/C:/tmp/sous%20dossier%20%C3%A9\x07\
        \x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x1b\\sortie\x1b]133;D;42\x07\
        \x1b]0;titre\x07\x1b]133;D\x07\x1b[31mrouge";

    fn expected() -> Vec<Mark> {
        vec![
            Mark::Cwd(
                if cfg!(windows) {
                    "C:/tmp/sous dossier é"
                } else {
                    "/C:/tmp/sous dossier é"
                }
                .into(),
            ),
            Mark::Command(CommandPhase::Prompt, None),
            Mark::Command(CommandPhase::Input, None),
            Mark::Command(CommandPhase::Running, None),
            Mark::Command(CommandPhase::Finished, Some(42)),
            Mark::Command(CommandPhase::Finished, None),
        ]
    }

    fn marks(found: Vec<(Mark, usize)>) -> Vec<Mark> {
        found.into_iter().map(|(mark, _)| mark).collect()
    }

    /// Le même flux, coupé à chaque position possible (et octet par octet), donne les mêmes repères,
    /// chacun à la fin de sa séquence (après BEL, ou après l'ESC de ST).
    #[test]
    fn osc_split_across_chunks() {
        let found = Scanner::default().scan(STREAM);
        let ends: Vec<usize> = found.iter().map(|&(_, end)| end).collect();
        assert_eq!(STREAM[ends[0] - 1], BEL);
        let running = &STREAM[..ends[3]];
        assert!(running.ends_with(b"\x1b]133;C\x1b"), "{running:?}");
        assert_eq!(marks(found), expected());
        for at in 0..=STREAM.len() {
            let mut scanner = Scanner::default();
            let mut found = scanner.scan(&STREAM[..at]);
            found.extend(
                scanner
                    .scan(&STREAM[at..])
                    .into_iter()
                    .map(|(m, end)| (m, at + end)),
            );
            assert_eq!(
                found.iter().map(|&(_, end)| end).collect::<Vec<_>>(),
                ends,
                "coupé à {at}"
            );
            assert_eq!(marks(found), expected(), "coupé à {at}");
        }
        let mut scanner = Scanner::default();
        let found: Vec<Mark> = STREAM
            .iter()
            .flat_map(|b| marks(scanner.scan(&[*b])))
            .collect();
        assert_eq!(found, expected());
    }

    /// Une séquence trop longue est ignorée, sans empêcher la suivante ; un chemin Windows perd sa
    /// barre initiale.
    #[test]
    fn oversized_and_windows_paths() {
        let mut scanner = Scanner::default();
        let mut data = b"\x1b]7;file://localhost/".to_vec();
        data.extend(std::iter::repeat_n(b'a', MAX_OSC * 2));
        data.extend_from_slice(b"\x07\x1b]7;file://localhost/C:/Users/x%20y\x07");
        let want = if cfg!(windows) {
            "C:/Users/x y"
        } else {
            "/C:/Users/x y"
        };
        assert_eq!(marks(scanner.scan(&data)), [Mark::Cwd(want.into())]);
    }

    fn cwd(url: &str) -> Option<String> {
        file_url_path(url.as_bytes())
    }

    /// OSC 7 venu de n'importe quel programme : hôte étranger, caractères de contrôle (NUL compris,
    /// décodés ou non), chemin absent ou relatif, chemins réseau et de périphérique sous Windows : refusés.
    #[test]
    fn untrusted_osc7_paths_are_rejected() {
        for url in [
            "file://serveur.example/tmp/x",
            "file://localhost/tmp/a%0Ab",
            "file://localhost/tmp/a%00b",
            "file://localhost/tmp/%1B]0;titre",
            "file://localhost/tmp/a\tb",
            "file://localhost",
            "http://localhost/tmp",
        ] {
            assert_eq!(cwd(url), None, "{url}");
        }
        assert!(!valid_cwd("tmp/relatif"));
        assert!(!valid_cwd(""));
        #[cfg(windows)]
        {
            for url in [
                "file:////serveur/partage",
                "file://localhost//serveur/partage",
                "file://localhost/%5C%5Cserveur%5Cpartage",
                "file://localhost/%5C%5C%3F%5CC:%5Cx",
                "file://localhost/%5C%5C.%5Cpipe%5Cx",
                "file:///tmp/x",
            ] {
                assert_eq!(cwd(url), None, "{url}");
            }
            for path in [
                "//serveur/partage",
                r"\\serveur\partage",
                r"/\serveur",
                r"\/serveur",
                r"\\?\C:\x",
                r"\\.\pipe\x",
                "C:relatif",
            ] {
                assert!(!valid_cwd(path), "{path}");
            }
        }
    }

    /// Accepté : hôte vide, `localhost` ou le nom de la machine ; chemin absolu de la plateforme.
    #[test]
    fn local_osc7_paths_are_accepted() {
        let name = hostname();
        if cfg!(windows) {
            assert_eq!(
                cwd("file:///C:/Users/x%20y").as_deref(),
                Some("C:/Users/x y")
            );
            assert!(valid_cwd(r"D:\projets"));
        } else {
            assert_eq!(cwd("file:///tmp/a%20b").as_deref(), Some("/tmp/a b"));
            assert_eq!(cwd("file://LOCALHOST/tmp").as_deref(), Some("/tmp"));
        }
        if !name.is_empty() {
            let path = if cfg!(windows) { "/C:/x" } else { "/x" };
            assert!(cwd(&format!("file://{name}{path}")).is_some(), "{name}");
        }
    }
}
