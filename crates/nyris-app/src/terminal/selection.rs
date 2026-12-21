//! Sélection du terminal, sur le modèle du client (l'app n'a pas d'émulateur) : points de grille,
//! extension aux mots et aux lignes, colonnes peintes et texte copié.

use std::ops::Range;

use nyris_protocol::term::cells;

use super::model::{FrameEffect, ScreenModel};

/// Séparateurs de mots par défaut d'alacritty (`semantic_escape_chars`).
pub const WORD_SEPARATORS: &str = ",│`|:\"' ()[]{}<>\t";

/// Moitié de la cellule sous le pointeur. `Left` avant `Right` : l'ordre des points suit la lecture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// Point de la grille : `line` 0.. l'écran, < 0 l'historique (-1 juste au-dessus) ; `side` : moitié
/// de la cellule (la sélection simple n'inclut une cellule que si le glissé en passe la moitié ; les
/// autres genres l'ignorent).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GridPoint {
    pub line: i64,
    pub col: u16,
    pub side: Side,
}

impl GridPoint {
    /// Point sur la moitié gauche de sa cellule.
    pub fn new(line: i64, col: u16) -> Self {
        Self {
            line,
            col,
            side: Side::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionKind {
    Simple,
    Word,
    Line,
    Block,
    /// Tout sélectionner : tout l'historique chargé et l'écran, bornes relues sur le modèle à chaque
    /// lecture ; survit aux lignes qui changent (un agent redessine son état sans cesse).
    All,
}

/// Ancre (le clic) et tête (le glissé) ; mots et lignes s'étendent à la lecture, sur le modèle du
/// moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    anchor: GridPoint,
    head: GridPoint,
    pub kind: SelectionKind,
}

/// Bornes étendues d'une sélection, à calculer une fois par image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: GridPoint,
    pub end: GridPoint,
    block: bool,
}

impl Span {
    /// Colonnes sélectionnées de la ligne `line` (`cols` : largeur de la grille).
    pub fn columns(&self, line: i64, cols: u16) -> Option<Range<u16>> {
        if line < self.start.line || line > self.end.line {
            return None;
        }
        if self.block {
            return Some(self.start.col..self.end.col + 1);
        }
        let from = if line == self.start.line {
            self.start.col
        } else {
            0
        };
        let to = if line == self.end.line {
            self.end.col + 1
        } else {
            cols
        };
        Some(from..to.max(from))
    }
}

impl Selection {
    pub fn new(at: GridPoint, kind: SelectionKind) -> Self {
        Self {
            anchor: at,
            head: at,
            kind,
        }
    }

    pub fn extend(&mut self, to: GridPoint) {
        // Maj-clic après « Tout sélectionner » : une sélection ordinaire depuis le haut.
        if self.kind == SelectionKind::All {
            self.kind = SelectionKind::Simple;
        }
        self.head = to;
    }

    /// Point du glissé.
    pub fn head(&self) -> GridPoint {
        self.head
    }

    /// `lines` lignes passées dans l'historique : la sélection les suit.
    pub fn shift(&mut self, lines: i64) {
        self.anchor.line -= lines;
        self.head.line -= lines;
    }

    /// Bornes étendues ; `None` si rien n'est sélectionné (simple clic, glissé qui ne passe la moitié
    /// d'aucune cellule).
    pub fn span(&self, model: &ScreenModel) -> Option<Span> {
        let (lo, hi) = (self.anchor.min(self.head), self.anchor.max(self.head));
        let last_col = model.cols.saturating_sub(1);
        let (start, end) = match self.kind {
            SelectionKind::Simple => {
                // Moitié droite au début : sa cellule n'est pas passée, la sélection commence à la
                // suivante ; moitié gauche à la fin : elle s'arrête à la précédente.
                let start = match lo.side {
                    Side::Right if lo.col >= last_col => GridPoint::new(lo.line + 1, 0),
                    Side::Right => GridPoint::new(lo.line, lo.col + 1),
                    Side::Left => lo,
                };
                let end = match hi.side {
                    Side::Left if hi.col == 0 => GridPoint::new(hi.line - 1, last_col),
                    Side::Left => GridPoint::new(hi.line, hi.col - 1),
                    Side::Right => hi,
                };
                if (start.line, start.col) > (end.line, end.col) {
                    return None;
                }
                (wide_edge(model, start, -1), wide_edge(model, end, 1))
            }
            SelectionKind::Word => (word_edge(model, lo, -1), word_edge(model, hi, 1)),
            SelectionKind::Line => (
                GridPoint::new(logical_start(model, lo.line), 0),
                GridPoint::new(logical_end(model, hi.line), last_col),
            ),
            SelectionKind::All => (
                GridPoint::new(-(model.loaded_history() as i64), 0),
                GridPoint::new(i64::from(model.lines) - 1, last_col),
            ),
            SelectionKind::Block => (
                GridPoint::new(lo.line, lo.col.min(hi.col)),
                GridPoint::new(hi.line, lo.col.max(hi.col)),
            ),
        };
        Some(Span {
            start,
            end,
            block: self.kind == SelectionKind::Block,
        })
    }

    #[cfg(test)]
    pub fn contains(&self, p: GridPoint, model: &ScreenModel) -> bool {
        self.span(model)
            .and_then(|s| s.columns(p.line, model.cols))
            .is_some_and(|r| r.contains(&p.col))
    }

    /// Texte copié : rangées `wrapped` recollées (leurs cellules omises de fin en espaces), espacements
    /// des caractères larges sautés, blancs de fin coupés ; `Block` : les colonnes de chaque ligne.
    pub fn text(&self, model: &ScreenModel) -> String {
        let Some(span) = self.span(model) else {
            return String::new();
        };
        let mut out = String::new();
        // Début de la ligne logique en cours : les blancs de fin se coupent sans remonter au-delà
        // (une ligne vide garde son saut de ligne).
        let mut seg = 0;
        for line in span.start.line..=span.end.line {
            let Some(cols) = span.columns(line, model.cols) else {
                continue;
            };
            let row = model.row_at(line);
            let cells = row.map(cells).unwrap_or_default();
            let (from, to) = (usize::from(cols.start), usize::from(cols.end));
            out.extend(
                cells
                    .iter()
                    .take(to)
                    .skip(from)
                    .filter(|c| c.width > 0)
                    .map(|c| c.text),
            );
            let last = line == span.end.line;
            if !span.block && !last && row.is_some_and(|r| r.wrapped) {
                let missing = to.saturating_sub(cells.len().max(from));
                out.extend(std::iter::repeat_n(' ', missing));
            } else {
                out.truncate(seg + out[seg..].trim_end().len());
                if !last {
                    out.push('\n');
                    seg = out.len();
                }
            }
        }
        out
    }

    /// Suit une image : `None` (effacée) si l'historique est remis à zéro, si ses lignes sont sorties
    /// de l'historique ou si une ligne remplacée la touche ; décalée des lignes passées à l'historique
    /// sinon, même plus d'un écran d'un coup (une rafale).
    pub fn after_frame(mut self, effect: &FrameEffect, model: &ScreenModel) -> Option<Self> {
        if effect.history_reset {
            return None;
        }
        self.shift(effect.scrolled.into());
        if self.kind == SelectionKind::All {
            return Some(self);
        }
        if self.anchor.min(self.head).line < -(model.history_limit() as i64) {
            return None;
        }
        if let Some(span) = self.span(model) {
            let lines = span.start.line..=span.end.line;
            if effect
                .changed_rows
                .iter()
                .any(|&r| lines.contains(&i64::from(r)))
            {
                return None;
            }
        }
        Some(self)
    }
}

/// Cellule d'un mot : ni séparateur ni vide (au-delà de la ligne) ; l'espacement d'un caractère large
/// appartient à son caractère.
fn in_word(model: &ScreenModel, p: GridPoint) -> bool {
    let Some(row) = model.row_at(p.line) else {
        return false;
    };
    cells(row).get(usize::from(p.col)).is_some_and(|c| {
        c.width == 0
            || c.text
                .chars()
                .next()
                .is_some_and(|ch| !WORD_SEPARATORS.contains(ch))
    })
}

/// Bord d'une sélection simple posé sur une moitié de caractère large : étendu au caractère entier
/// (`dir` -1 : début sur l'espacement ; +1 : fin sur le caractère).
fn wide_edge(model: &ScreenModel, p: GridPoint, dir: i64) -> GridPoint {
    let Some(row) = model.row_at(p.line) else {
        return p;
    };
    let cells = cells(row);
    let width = |col: u16| cells.get(usize::from(col)).map(|c| c.width);
    match dir {
        -1 if p.col > 0 && width(p.col) == Some(0) && width(p.col - 1) == Some(2) => GridPoint {
            col: p.col - 1,
            ..p
        },
        1 if width(p.col) == Some(2) => GridPoint {
            col: p.col + 1,
            ..p
        },
        _ => p,
    }
}

/// Point voisin dans le sens de lecture (`dir` ±1), à travers les rangées repliées.
fn step(model: &ScreenModel, p: GridPoint, dir: i64) -> Option<GridPoint> {
    let last_col = model.cols.saturating_sub(1);
    if dir < 0 {
        if p.col > 0 {
            return Some(GridPoint {
                col: p.col - 1,
                ..p
            });
        }
        let up = p.line - 1;
        model
            .row_at(up)?
            .wrapped
            .then_some(GridPoint::new(up, last_col))
    } else {
        if p.col < last_col {
            return Some(GridPoint {
                col: p.col + 1,
                ..p
            });
        }
        model
            .row_at(p.line)?
            .wrapped
            .then_some(GridPoint::new(p.line + 1, 0))
    }
}

/// Bord du mot qui porte `p` dans le sens `dir` ; un séparateur se sélectionne seul.
fn word_edge(model: &ScreenModel, mut p: GridPoint, dir: i64) -> GridPoint {
    if !in_word(model, p) {
        return p;
    }
    while let Some(q) = step(model, p, dir).filter(|&q| in_word(model, q)) {
        p = q;
    }
    p
}

/// Première rangée de la ligne logique qui porte `line`.
fn logical_start(model: &ScreenModel, mut line: i64) -> i64 {
    while model.row_at(line - 1).is_some_and(|r| r.wrapped) {
        line -= 1;
    }
    line
}

/// Dernière rangée de la ligne logique qui porte `line`.
fn logical_end(model: &ScreenModel, mut line: i64) -> i64 {
    while model.row_at(line).is_some_and(|r| r.wrapped) && model.row_at(line + 1).is_some() {
        line += 1;
    }
    line
}

#[cfg(test)]
mod tests {
    use nyris_protocol::v1;

    use super::*;

    fn row(text: &str, wrapped: bool) -> v1::Row {
        v1::Row {
            runs: vec![v1::StyleRun {
                text: text.into(),
                ..Default::default()
            }],
            wrapped,
        }
    }

    /// Écran de `cols` colonnes : rangées `(texte, repliée)`, historique au-dessus.
    fn model(cols: u32, screen: &[(&str, bool)], history: &[&str]) -> ScreenModel {
        ScreenModel::from_snapshot(&v1::TerminalSnapshot {
            cols,
            rows: screen.len() as u32,
            primary: Some(v1::TerminalGrid {
                rows: screen.iter().map(|&(t, w)| row(t, w)).collect(),
                scrollback: history.iter().map(|t| row(t, false)).collect(),
                ..Default::default()
            }),
            alt: Some(v1::TerminalGrid::default()),
            ..Default::default()
        })
    }

    /// Moitié gauche de la cellule.
    fn p(line: i64, col: u16) -> GridPoint {
        GridPoint::new(line, col)
    }

    /// Moitié droite de la cellule : fin d'un glissé qui l'inclut.
    fn r(line: i64, col: u16) -> GridPoint {
        GridPoint {
            side: Side::Right,
            ..p(line, col)
        }
    }

    #[test]
    fn word_selection_uses_separators() {
        let m = model(20, &[("ls /tmp/foo bar", false)], &[]);
        let sel = Selection::new(p(0, 8), SelectionKind::Word);
        assert_eq!(sel.text(&m), "/tmp/foo");
        assert!(sel.contains(p(0, 3), &m) && sel.contains(p(0, 10), &m));
        assert!(!sel.contains(p(0, 2), &m) && !sel.contains(p(0, 11), &m));
        // Double-clic glissé jusqu'à « bar » : mots entiers aux deux bouts.
        let mut sel = Selection::new(p(0, 5), SelectionKind::Word);
        sel.extend(p(0, 13));
        assert_eq!(sel.text(&m), "/tmp/foo bar");
        // Sur un séparateur : lui seul.
        assert_eq!(Selection::new(p(0, 2), SelectionKind::Word).text(&m), "");
        let m = model(20, &[("a(b)c", false)], &[]);
        assert_eq!(Selection::new(p(0, 1), SelectionKind::Word).text(&m), "(");
    }

    #[test]
    fn word_crosses_wrapped_rows() {
        // « x abcd y » replié à 4 colonnes : le mot continue sur la rangée suivante.
        let m = model(4, &[("x ab", true), ("cd y", false)], &[]);
        assert_eq!(
            Selection::new(p(1, 0), SelectionKind::Word).text(&m),
            "abcd"
        );
        assert_eq!(
            Selection::new(p(0, 2), SelectionKind::Word).text(&m),
            "abcd"
        );
    }

    #[test]
    fn line_selection_joins_wrapped() {
        let m = model(
            6,
            &[
                ("avant", false),
                ("un mot", true),
                ("coupé", false),
                ("après", false),
            ],
            &[],
        );
        let sel = Selection::new(p(2, 1), SelectionKind::Line);
        assert_eq!(sel.text(&m), "un motcoupé");
        assert!(sel.contains(p(1, 0), &m) && sel.contains(p(2, 5), &m));
        assert!(!sel.contains(p(0, 0), &m) && !sel.contains(p(3, 0), &m));
        // Rangée repliée plus courte que la grille : ses cellules omises deviennent des espaces.
        let m = model(8, &[("un mot", true), ("coupé  ", false)], &[]);
        assert_eq!(
            Selection::new(p(0, 0), SelectionKind::Line).text(&m),
            "un mot  coupé"
        );
        // Deux lignes : séparées, blancs de fin coupés.
        let m = model(8, &[("a  ", false), ("b", false)], &[]);
        let mut sel = Selection::new(p(1, 0), SelectionKind::Line);
        sel.extend(p(0, 3));
        assert_eq!(sel.text(&m), "a\nb");
    }

    #[test]
    fn block_selection_columns() {
        let m = model(
            10,
            &[("0123456789", false), ("abcdefghij", false), ("ABC", false)],
            &[],
        );
        let mut sel = Selection::new(p(2, 5), SelectionKind::Block);
        sel.extend(p(0, 2));
        assert_eq!(sel.text(&m), "2345\ncdef\nC");
        assert!(sel.contains(p(1, 2), &m) && sel.contains(p(1, 5), &m));
        assert!(!sel.contains(p(1, 6), &m) && !sel.contains(p(1, 1), &m));
    }

    #[test]
    fn copy_skips_wide_spacers_and_trims() {
        let wide = v1::Row {
            runs: vec![v1::StyleRun {
                text: "日 本   ".into(),
                widths: vec![1, 2, 1, 2, 0, 0],
                ..Default::default()
            }],
            wrapped: false,
        };
        let mut m = model(10, &[("", false)], &[]);
        m.apply_frame(&v1::Frame {
            cols: 10,
            lines: 1,
            rows: vec![v1::FrameRow {
                index: 0,
                row: Some(wide),
            }],
            ..Default::default()
        });
        let mut sel = Selection::new(p(0, 0), SelectionKind::Simple);
        sel.extend(r(0, 9));
        assert_eq!(sel.text(&m), "日本");
        // Simple clic : rien.
        assert_eq!(Selection::new(p(0, 0), SelectionKind::Simple).text(&m), "");
        // Sélection dans l'historique, de bas en haut.
        let m = model(10, &[("écran", false)], &["vieux", "plus vieux"]);
        let mut sel = Selection::new(r(0, 2), SelectionKind::Simple);
        sel.extend(p(-2, 5));
        assert_eq!(sel.text(&m), "vieux\nvieux\nécr");
    }

    /// Une ligne vide au milieu garde son saut de ligne (simple, ligne, bloc).
    #[test]
    fn blank_middle_row_kept() {
        let m = model(10, &[("a", false), ("", false), ("b", false)], &[]);
        let mut simple = Selection::new(p(0, 0), SelectionKind::Simple);
        simple.extend(r(2, 0));
        assert_eq!(simple.text(&m), "a\n\nb");
        let mut line = Selection::new(p(0, 0), SelectionKind::Line);
        line.extend(p(2, 0));
        assert_eq!(line.text(&m), "a\n\nb");
        let m = model(10, &[("x  1", false), ("y", false), ("z  3", false)], &[]);
        let mut block = Selection::new(p(0, 3), SelectionKind::Block);
        block.extend(p(2, 3));
        assert_eq!(block.text(&m), "1\n\n3");
    }

    /// Bord sur la moitié d'un caractère large : le caractère entier, peint et copié.
    #[test]
    fn simple_selection_snaps_to_wide_chars() {
        let wide = v1::Row {
            runs: vec![v1::StyleRun {
                text: "a日 本 b".into(),
                widths: vec![0, 1, 2, 1, 2, 0],
                ..Default::default()
            }],
            wrapped: false,
        };
        let mut m = model(10, &[("", false)], &[]);
        m.apply_frame(&v1::Frame {
            cols: 10,
            lines: 1,
            rows: vec![v1::FrameRow {
                index: 0,
                row: Some(wide),
            }],
            ..Default::default()
        });
        // Du milieu de 日 (espacement, col 2) au début de 本 (col 3) : 日本, colonnes 1..5.
        let mut sel = Selection::new(p(0, 2), SelectionKind::Simple);
        sel.extend(r(0, 3));
        assert_eq!(sel.text(&m), "日本");
        assert_eq!(sel.span(&m).unwrap().columns(0, 10), Some(1..5));
    }

    #[test]
    fn selection_shifts_with_scroll() {
        let mut m = model(10, &[("a", false), ("bonjour", false), ("c", false)], &[]);
        let mut sel = Selection::new(p(1, 0), SelectionKind::Simple);
        sel.extend(r(1, 6));
        let effect = m.apply_frame(&v1::Frame {
            cols: 10,
            lines: 3,
            scrolled_into_history: 2,
            lines_pushed: 2,
            ..Default::default()
        });
        let sel = sel.after_frame(&effect, &m).expect("gardée");
        assert_eq!(sel.text(&m), "bonjour");
        assert!(sel.contains(p(-1, 3), &m));
    }

    /// Une cellule n'est prise que si le glissé en passe la moitié, aux deux bouts, à travers les
    /// rangées.
    #[test]
    fn half_cell_edges() {
        let m = model(4, &[("abcd", false), ("efgh", false)], &[]);
        let sel = |a: GridPoint, b: GridPoint| {
            let mut s = Selection::new(a, SelectionKind::Simple);
            s.extend(b);
            s.text(&m)
        };
        // Une cellule, de sa moitié gauche à sa moitié droite, dans un sens ou dans l'autre.
        assert_eq!(sel(p(0, 1), r(0, 1)), "b");
        assert_eq!(sel(r(0, 1), p(0, 1)), "b");
        // De la moitié droite de b à la moitié gauche de c : aucune moitié passée.
        assert_eq!(sel(r(0, 1), p(0, 2)), "");
        assert_eq!(sel(r(0, 1), r(0, 2)), "c");
        // Fin de rangée à début de la suivante : rien ; au-delà, la rangée suivante seule.
        assert_eq!(sel(r(0, 3), p(1, 0)), "");
        assert_eq!(sel(r(0, 3), r(1, 1)), "ef");
        assert_eq!(sel(p(0, 3), p(1, 0)), "d");
        // Les autres genres ignorent la moitié.
        let mut block = Selection::new(r(0, 1), SelectionKind::Block);
        block.extend(p(1, 2));
        assert_eq!(block.text(&m), "bc\nfg");
    }

    /// Rafale plus haute que l'écran (remise à zéro de même époque) : la sélection suit les lignes
    /// poussées dans l'historique, et retrouve son texte une fois l'historique rechargé.
    #[test]
    fn selection_follows_burst_into_history() {
        let mut m = model(10, &[("a", false), ("bonjour", false), ("c", false)], &[]);
        // Première image : la numérotation absolue est connue (`lines_pushed` 7, époque 2).
        m.apply_frame(&v1::Frame {
            cols: 10,
            lines: 3,
            lines_pushed: 7,
            epoch: 2,
            ..Default::default()
        });
        let mut sel = Selection::new(p(1, 0), SelectionKind::Simple);
        sel.extend(r(1, 6));
        // Deux écrans d'un coup : le démon remet l'historique à zéro, même époque, 6 lignes de plus.
        let fresh = |t: &str| Some(row(t, false));
        let effect = m.apply_frame(&v1::Frame {
            cols: 10,
            lines: 3,
            history_reset: true,
            lines_pushed: 13,
            epoch: 2,
            rows: (0..3)
                .map(|index| v1::FrameRow {
                    index,
                    row: fresh("neuf"),
                })
                .collect(),
            ..Default::default()
        });
        assert_eq!((m.lines_pushed(), m.epoch()), (13, 2));
        let sel = sel.after_frame(&effect, &m).expect("suivie, pas effacée");
        assert_eq!(sel.head().line, 1 - 6);
        // L'historique rechargé (index 0 juste au-dessus de l'écran) : même texte.
        let fetch = m.fetch_more().expect("page demandée");
        let older = ["x", "x", "x", "c", "bonjour", "a"];
        m.apply_fetch(
            fetch.ticket,
            v1::Rows {
                rows: older.iter().map(|t| row(t, false)).collect(),
                lines_pushed: 13,
                epoch: 2,
            },
        );
        assert_eq!(sel.text(&m), "bonjour");
        // Nouvelle époque (redimensionnement, écran alterné) : effacée.
        let effect = m.apply_frame(&v1::Frame {
            cols: 10,
            lines: 3,
            history_reset: true,
            lines_pushed: 13,
            epoch: 3,
            ..Default::default()
        });
        assert_eq!(sel.clone().after_frame(&effect, &m), None);
    }

    /// Lignes sorties de l'historique (au-delà de sa limite) : la sélection qui les portait part.
    #[test]
    fn selection_dropped_past_history_limit() {
        let mut m = ScreenModel::from_snapshot(&v1::TerminalSnapshot {
            cols: 10,
            rows: 2,
            primary: Some(v1::TerminalGrid {
                rows: vec![row("a", false), row("b", false)],
                ..Default::default()
            }),
            alt: Some(v1::TerminalGrid::default()),
            scrollback_limit: Some(3),
            ..Default::default()
        });
        let mut sel = Selection::new(p(0, 0), SelectionKind::Simple);
        sel.extend(r(0, 0));
        let scroll = |m: &mut ScreenModel, n: u32| {
            m.apply_frame(&v1::Frame {
                cols: 10,
                lines: 2,
                scrolled_into_history: n,
                lines_pushed: m.lines_pushed() + u64::from(n),
                ..Default::default()
            })
        };
        let effect = scroll(&mut m, 2);
        let sel = sel.after_frame(&effect, &m).expect("ligne -2, gardée");
        let effect = scroll(&mut m, 2);
        assert_eq!(sel.after_frame(&effect, &m), None, "ligne -4 : sortie");
    }

    #[test]
    fn selection_cleared_when_rows_change() {
        let frame = |changed: &[u32], reset: bool| v1::Frame {
            cols: 10,
            lines: 3,
            history_reset: reset,
            rows: changed
                .iter()
                .map(|&index| v1::FrameRow {
                    index,
                    row: Some(row("neuf", false)),
                })
                .collect(),
            ..Default::default()
        };
        let mut m = model(10, &[("a", false), ("bonjour", false), ("c", false)], &[]);
        let mut sel = Selection::new(p(1, 0), SelectionKind::Simple);
        sel.extend(r(1, 6));
        // Une autre ligne change : gardée.
        let effect = m.apply_frame(&frame(&[2], false));
        let sel = sel
            .after_frame(&effect, &m)
            .expect("ligne 2 hors sélection");
        // La sienne change : effacée.
        let effect = m.apply_frame(&frame(&[1], false));
        assert_eq!(sel.clone().after_frame(&effect, &m), None);
        // Remise à zéro de l'historique : effacée.
        let effect = m.apply_frame(&frame(&[], true));
        assert_eq!(sel.after_frame(&effect, &m), None);
    }

    /// Tout sélectionner : gardée quand des lignes changent (l'état d'un agent redessiné), texte relu
    /// à la copie ; effacée par une remise à zéro de l'historique, comme les autres.
    #[test]
    fn select_all_survives_row_changes() {
        let mut m = model(10, &[("a", false), ("b", false)], &["vieux"]);
        let sel = Selection::new(p(-1, 0), SelectionKind::All);
        assert_eq!(sel.text(&m), "vieux\na\nb");
        let effect = m.apply_frame(&v1::Frame {
            cols: 10,
            lines: 2,
            rows: vec![v1::FrameRow {
                index: 1,
                row: Some(row("neuf", false)),
            }],
            ..Default::default()
        });
        let sel = sel.after_frame(&effect, &m).expect("gardée");
        assert_eq!(sel.text(&m), "vieux\na\nneuf");
        let effect = m.apply_frame(&v1::Frame {
            cols: 10,
            lines: 2,
            history_reset: true,
            ..Default::default()
        });
        assert_eq!(sel.after_frame(&effect, &m), None);
    }
}
