//! Recherche dans l'historique et l'écran actif d'un terminal (`TerminalSearch`). Faite sur le thread de
//! l'émulateur entre deux blocs d'octets, elle est bornée en correspondances et en rangées lues : elle ne
//! retient jamais longtemps la sortie des clients du terminal.

use std::collections::VecDeque;

use nyris_protocol::term::logical_lines_with_cols;
use nyris_protocol::v1;
use nyris_term::Emulator;
use regex::{Regex, RegexBuilder};

/// Correspondances au plus par recherche (`max` 0, ou plus grand).
const MAX_MATCHES: usize = 1000;
/// Rangées d'historique lues au plus, les plus récentes : tout l'historique par défaut
/// (`DEFAULT_SCROLLBACK`), environ 30 ms au pire en release (200 colonnes pleines d'accents combinants).
// ponytail: au-delà (historique jusqu'à 100 000 lignes), le début n'est pas cherché et `truncated` le dit ;
// une recherche par tranches entre deux blocs d'octets si l'on veut tout l'historique.
pub(super) const MAX_ROWS: usize = 5_000;

/// Recherche compilée, prête pour le thread de l'émulateur.
pub(super) struct Query {
    regex: Regex,
    max: usize,
}

/// Motif de `req` : texte échappé hors mode regex, sans casse si demandé. Motif invalide : `bad_request`
/// avec le message de `regex`.
pub(super) fn compile(req: &v1::TerminalSearch) -> Result<Query, v1::Error> {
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

/// Correspondances non vides de `query` dans les `budget` dernières rangées d'historique et l'écran, par
/// ordre croissant ; au-delà de `query.max`, les plus proches de l'écran.
pub(super) fn search(emu: &Emulator, epoch: u64, query: &Query, budget: usize) -> v1::SearchResult {
    let history = emu.history_size();
    let read = history.min(budget);
    // Du plus ancien au plus récent : la rangée `r` est la ligne absolue `first + r`.
    let mut rows = emu.scrollback_rows(0..read);
    rows.reverse();
    rows.extend(emu.visible_rows());
    // Jamais de panique sur ce thread (compteur et historique toujours cohérents à ce jour).
    let first = emu.lines_pushed().saturating_sub(read as u64);
    let mut truncated = read < history;
    // Du plus récent au plus ancien, puis retourné.
    let mut matches = Vec::new();
    let mut found = VecDeque::new();
    'lines: for line in logical_lines_with_cols(&rows, emu.size().0.into())
        .iter()
        .rev()
    {
        let room = query.max - matches.len();
        for m in query.regex.find_iter(&line.text) {
            // Vide : `None`, sautée.
            let Some(span) = line.span(m.range()) else {
                continue;
            };
            if room == 0 {
                truncated = true;
                break 'lines;
            }
            found.push_back(span);
            if found.len() > room {
                found.pop_front();
                truncated = true;
            }
        }
        let line = |(row, col): (usize, u32)| (first + row as u64, col);
        matches.extend(found.drain(..).rev().map(|(start, end)| {
            let (start_line, start_col) = line(start);
            let (end_line, end_col) = line(end);
            v1::SearchMatch {
                start_line,
                start_col,
                end_line,
                end_col,
            }
        }));
    }
    matches.reverse();
    v1::SearchResult {
        matches,
        truncated,
        epoch,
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
        search(emu, 7, q, MAX_ROWS)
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
        assert_eq!((got.truncated, got.epoch), (false, 7));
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
        assert!(got.truncated);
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
    fn search_stops_at_line_budget() {
        let e = emu(10, 1000, &format!("old\r\n{}", "x\r\n".repeat(300)));
        let q = query("old", false, true, 0);
        let got = search(&e, 0, &q, 100);
        assert!(got.matches.is_empty());
        assert!(got.truncated);
        let got = search(&e, 0, &q, 1000);
        assert_eq!(got.matches, [at((0, 0), (0, 3))]);
        assert!(!got.truncated);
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
        // Hors mode regex, le texte est cherché tel quel.
        let q = compile(&req(false)).unwrap();
        assert_eq!(find(&emu(10, 10, "xa(y"), &q).matches, [at((0, 1), (0, 3))]);
    }
}
