//! Recherche dans l'historique et l'écran actif d'un terminal (`TerminalSearch`). Faite sur le thread de
//! l'émulateur entre deux blocs d'octets, de l'écran vers le haut, rangées encodées au fil de la lecture :
//! bornée en correspondances et en temps, elle ne retient jamais longtemps la sortie des clients.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use nyris_protocol::term::logical_lines_with_cols;
use nyris_protocol::v1;
use nyris_term::{Emulator, Row};
use regex::{Regex, RegexBuilder};

/// Correspondances au plus par recherche (`max` 0, ou plus grand).
const MAX_MATCHES: usize = 1000;
/// Temps de thread au plus par recherche ; au-delà, résultats partiels (les lignes les plus anciennes
/// manquent). Dépassé au plus d'un morceau de ligne (`MAX_LINE_CELLS`). Un build de debug, cinq à dix
/// fois plus lent, a droit à 100 ms : ses tests cherchent aussi loin qu'un build de release.
pub(super) const MAX_TIME: Duration =
    Duration::from_millis(if cfg!(debug_assertions) { 100 } else { 25 });
/// Cellules d'une ligne logique cherchées d'un coup : une ligne plus longue (sortie sans saut de ligne)
/// l'est par morceaux, qui bornent le coût d'un appel au moteur de regex.
const MAX_LINE_CELLS: usize = 4096;
/// Rangées d'historique encodées à la fois.
const BLOCK: usize = 64;
/// Taille d'un motif au plus, en octets : borne aussi le coût de sa compilation.
const MAX_QUERY: usize = 1024;

/// Recherche compilée, prête pour le thread de l'émulateur.
pub(super) struct Query {
    regex: Regex,
    max: usize,
}

/// Motif de `req` : texte échappé hors mode regex, sans casse si demandé. Motif invalide ou trop long :
/// `bad_request` (avec le message de `regex`).
pub(super) fn compile(req: &v1::TerminalSearch) -> Result<Query, v1::Error> {
    if req.query.len() > MAX_QUERY {
        return Err(super::error(
            "bad_request",
            format!("motif de plus de {MAX_QUERY} octets"),
        ));
    }
    let pattern = if req.regex {
        req.query.clone()
    } else {
        regex::escape(&req.query)
    };
    let regex = RegexBuilder::new(&pattern)
        .case_insensitive(!req.case_sensitive)
        .build()
        .map_err(|e| super::error("bad_request", e.to_string()))?;
    let max = match req.max as usize {
        0 => MAX_MATCHES,
        n => n.min(MAX_MATCHES),
    };
    Ok(Query { regex, max })
}

/// Correspondances non vides de `query` dans l'écran et l'historique, par ordre croissant. Lu de
/// l'écran vers le haut jusqu'à `query.max` correspondances (`truncated` s'il y en a d'autres) ou
/// `deadline` (`partial`).
pub(super) fn search(
    emu: &Emulator,
    epoch: u64,
    query: &Query,
    deadline: Instant,
) -> v1::SearchResult {
    let cols = usize::from(emu.size().0);
    let screen = emu.visible_rows();
    let pushed = emu.lines_pushed();
    // Jamais de panique sur ce thread : une rangée sans ligne absolue (compteur et historique toujours
    // cohérents à ce jour) n'est pas lue.
    let history = emu
        .history_size()
        .min(usize::try_from(pushed).unwrap_or(usize::MAX));
    // Ligne absolue de la rangée du bas ; la `n`-ième en remontant est `bottom - n`.
    let bottom = pushed + screen.len() as u64 - 1;
    // De bas en haut ; l'historique (index 0 juste au-dessus de l'écran) encodé par blocs, à la demande.
    let rows = screen.into_iter().rev().chain(
        (0..history)
            .step_by(BLOCK)
            .flat_map(|start| emu.scrollback_rows(start..(start + BLOCK).min(history))),
    );
    let mut found = Found {
        query,
        matches: Vec::new(),
        truncated: false,
        partial: false,
    };
    // Rangées d'une ligne logique, de bas en haut, et la ligne absolue de la plus haute.
    let mut group: Vec<Row> = Vec::new();
    let mut top = bottom;
    let mut stopped = false;
    for (n, row) in rows.enumerate() {
        // Une rangée repliée continue la ligne du dessous ; sinon, celle-ci est complète.
        let cut = group.len() * cols >= MAX_LINE_CELLS;
        if !group.is_empty() && (!row.wrapped || cut) {
            found.partial |= row.wrapped;
            if !found.line(&mut group, top, cols, deadline) {
                stopped = true;
                break;
            }
        }
        group.push(row);
        top = bottom - n as u64;
    }
    if !stopped && !group.is_empty() {
        found.line(&mut group, top, cols, deadline);
    }
    let mut matches = found.matches;
    matches.reverse();
    v1::SearchResult {
        matches,
        truncated: found.truncated,
        epoch,
        partial: found.partial,
    }
}

/// Correspondances trouvées, de la plus récente à la plus ancienne.
struct Found<'a> {
    query: &'a Query,
    matches: Vec<v1::SearchMatch>,
    truncated: bool,
    partial: bool,
}

impl Found<'_> {
    /// Cherche dans la ligne faite des rangées `group` (de bas en haut, vidées), la plus haute à la ligne
    /// absolue `top`. Faux : arrêter là (plafond atteint et dépassé, ou délai écoulé).
    fn line(&mut self, group: &mut Vec<Row>, top: u64, cols: usize, deadline: Instant) -> bool {
        if Instant::now() >= deadline {
            self.partial = true;
            return false;
        }
        group.reverse();
        let lines = logical_lines_with_cols(group, cols);
        group.clear();
        let room = self.query.max - self.matches.len();
        let mut kept = VecDeque::new();
        let mut more = true;
        'lines: for line in lines.iter().rev() {
            for m in self.query.regex.find_iter(&line.text) {
                // Vide : `None`, sautée.
                let Some(span) = line.span(m.range()) else {
                    continue;
                };
                if room == 0 {
                    self.truncated = true;
                    more = false;
                    break 'lines;
                }
                kept.push_back(span);
                if kept.len() > room {
                    kept.pop_front();
                    self.truncated = true;
                }
            }
        }
        let at = |(row, col): (usize, u32)| (top + row as u64, col);
        self.matches
            .extend(kept.into_iter().rev().map(|(start, end)| {
                let (start_line, start_col) = at(start);
                let (end_line, end_col) = at(end);
                v1::SearchMatch {
                    start_line,
                    start_col,
                    end_line,
                    end_col,
                }
            }));
        more
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emu(cols: u16, scrollback: usize, bytes: &str) -> Emulator {
        let mut emu = Emulator::new(cols, 5, scrollback);
        emu.feed(bytes.as_bytes());
        emu
    }

    fn query(text: &str, regex: bool, case_sensitive: bool, max: u32) -> Query {
        compile(&v1::TerminalSearch {
            query: text.into(),
            regex,
            case_sensitive,
            max,
            ..Default::default()
        })
        .unwrap()
    }

    fn find(emu: &Emulator, q: &Query) -> v1::SearchResult {
        search(emu, 7, q, Instant::now() + Duration::from_secs(60))
    }

    fn at(start: (u64, u32), end: (u64, u32)) -> v1::SearchMatch {
        v1::SearchMatch {
            start_line: start.0,
            start_col: start.1,
            end_line: end.0,
            end_col: end.1,
        }
    }

    #[test]
    fn search_spans_wrapped_rows() {
        // 10 colonnes : « 0123456789 » replié sur « abcdef », puis un caractère large avant « xy ».
        let mut e = emu(10, 100, "0123456789abcdef\r\n日本xy\r\n");
        let q = query("89AB", false, false, 0);
        let got = find(&e, &q);
        assert_eq!(got.matches, [at((0, 8), (1, 2))]);
        assert_eq!((got.truncated, got.partial, got.epoch), (false, false, 7));
        assert_eq!(
            find(&e, &query("xy", false, true, 0)).matches,
            [at((2, 4), (2, 6))]
        );
        // Poussées dans l'historique, les lignes gardent leur numéro absolu.
        e.feed("-\r\n".repeat(20).as_bytes());
        assert!(e.lines_pushed() > 3);
        assert_eq!(find(&e, &q).matches, [at((0, 8), (1, 2))]);
        // Avec la casse : rien.
        assert!(find(&e, &query("89AB", false, true, 0)).matches.is_empty());
        // Caractère large renvoyé à la ligne : espacement en fin de rangée (colonne 3), puis 日 en
        // colonnes 0–1 de la suivante.
        let e = emu(4, 100, "abc日x");
        assert_eq!(
            find(&e, &query("c日", false, true, 0)).matches,
            [at((0, 2), (1, 2))]
        );
        assert_eq!(
            find(&e, &query("日x", false, true, 0)).matches,
            [at((1, 0), (1, 3))]
        );
        // Correspondances vides sautées.
        let e = emu(10, 100, "baaa");
        assert_eq!(
            find(&e, &query("a*", true, true, 0)).matches,
            [at((0, 1), (0, 4))]
        );
    }

    #[test]
    fn search_caps_at_max() {
        let e = emu(10, 2000, &"hit\r\n".repeat(1500));
        // Ligne `l` : le `l`-ième « hit » (à partir de 0) ; le dernier, juste au-dessus du curseur.
        let last = 1499;
        // `max` 0 : 1000, les plus proches de l'écran, par ordre croissant.
        let got = find(&e, &query("hit", false, true, 0));
        assert_eq!(got.matches.len(), 1000);
        // Le plafond, pas le délai.
        assert!(got.truncated && !got.partial);
        assert_eq!(got.matches[0], at((last - 999, 0), (last - 999, 3)));
        assert_eq!(got.matches[999], at((last, 0), (last, 3)));
        // Plus de 1000 demandés : 1000.
        assert_eq!(
            find(&e, &query("hit", false, true, 5000)).matches.len(),
            1000
        );
        // Plusieurs par ligne : les dernières de la ligne gardées.
        let e = emu(20, 100, "a a a\r\nb a a a");
        let got = find(&e, &query("a", false, true, 2));
        assert_eq!(got.matches, [at((1, 4), (1, 5)), at((1, 6), (1, 7))]);
        assert!(got.truncated);
        // Juste `max` correspondances : rien de tronqué.
        let got = find(&e, &query("a", false, true, 6));
        assert_eq!(got.matches.len(), 6);
        assert!(!got.truncated);
    }

    #[test]
    fn search_stops_at_deadline() {
        let e = emu(10, 1000, &format!("old\r\n{}", "x\r\n".repeat(300)));
        let q = query("old", false, true, 0);
        // Délai déjà passé : rien de lu, résultats partiels, pas le plafond.
        let got = search(&e, 0, &q, Instant::now());
        assert!(got.matches.is_empty());
        assert!(got.partial && !got.truncated);
        let got = find(&e, &q);
        assert_eq!(got.matches, [at((0, 0), (0, 3))]);
        assert!(!got.partial && !got.truncated);
    }

    /// Motif coûteux sur 5 000 rangées de 200 colonnes : rendu bien avant 200 ms (build de debug),
    /// partiel.
    #[test]
    fn pathological_regex_stops_in_time() {
        let mut e = Emulator::new(200, 50, 10_000);
        let line = format!("{}\r\n", "lorem ipsum dolor ".repeat(11));
        e.feed(line.repeat(5_000).as_bytes());
        let q = query(r"((\w|\s){20}){9}x", true, true, 0);
        let start = Instant::now();
        let got = search(&e, 0, &q, start + Duration::from_millis(25));
        let took = start.elapsed();
        assert!(took < Duration::from_millis(200), "{took:?}");
        assert!(got.partial);
    }

    /// Ligne logique plus longue que `MAX_LINE_CELLS` : lue par morceaux, partielle, la fin trouvée.
    #[test]
    fn long_line_read_in_pieces() {
        let e = emu(100, 1000, &format!("{}fin\r\n", "x".repeat(10_000)));
        let got = find(&e, &query("fin", false, true, 0));
        assert_eq!(got.matches, [at((100, 0), (100, 3))]);
        assert!(got.partial);
    }

    #[test]
    fn invalid_regex_is_bad_request() {
        let req = |regex| v1::TerminalSearch {
            query: "a(".into(),
            regex,
            ..Default::default()
        };
        let Err(e) = compile(&req(true)) else {
            panic!("motif invalide accepté")
        };
        assert_eq!(e.code, "bad_request");
        assert!(e.message.contains("unclosed group"), "{}", e.message);
        // Plus de 1 Kio : refusé avant compilation.
        let long = v1::TerminalSearch {
            query: "a".repeat(MAX_QUERY + 1),
            ..Default::default()
        };
        assert_eq!(compile(&long).err().unwrap().code, "bad_request");
        // Hors mode regex, le texte est cherché tel quel.
        let q = compile(&req(false)).unwrap();
        assert_eq!(find(&emu(10, 10, "xa(y"), &q).matches, [at((0, 1), (0, 3))]);
    }
}
