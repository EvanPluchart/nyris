//! Contrat de rendu d'un terminal, partagé par le démon et l'application : bits de `StyleRun.flags` et de
//! `modes`, couleurs empaquetées (voir `terminal.proto`), cellules et lignes logiques d'une `Row`.

use crate::v1;

/// Bits de `StyleRun.flags` (et `TerminalCursor.flags`) : `Flags` d'alacritty 0.26.
pub mod flags {
    pub const INVERSE: u32 = 1;
    pub const BOLD: u32 = 1 << 1;
    pub const ITALIC: u32 = 1 << 2;
    pub const UNDERLINE: u32 = 1 << 3;
    pub const DIM: u32 = 1 << 7;
    pub const HIDDEN: u32 = 1 << 8;
    pub const STRIKEOUT: u32 = 1 << 9;
    pub const DOUBLE_UNDERLINE: u32 = 1 << 11;
    pub const UNDERCURL: u32 = 1 << 12;
    pub const DOTTED_UNDERLINE: u32 = 1 << 13;
    pub const DASHED_UNDERLINE: u32 = 1 << 14;
}

/// Bits de `modes` (instantané, images) : `TermMode` d'alacritty 0.26.
pub mod modes {
    pub const SHOW_CURSOR: u32 = 1;
    pub const APP_CURSOR: u32 = 1 << 1;
    pub const APP_KEYPAD: u32 = 1 << 2;
    pub const MOUSE_REPORT_CLICK: u32 = 1 << 3;
    pub const BRACKETED_PASTE: u32 = 1 << 4;
    pub const SGR_MOUSE: u32 = 1 << 5;
    pub const MOUSE_MOTION: u32 = 1 << 6;
    pub const LINE_WRAP: u32 = 1 << 7;
    pub const FOCUS_IN_OUT: u32 = 1 << 11;
    pub const ALT_SCREEN: u32 = 1 << 12;
    pub const MOUSE_DRAG: u32 = 1 << 13;
    pub const UTF8_MOUSE: u32 = 1 << 14;
    pub const ALTERNATE_SCROLL: u32 = 1 << 15;
    /// Protocole clavier kitty : drapeaux 1, 2, 4, 8, 16 du mode courant, dans cet ordre.
    pub const DISAMBIGUATE_ESC_CODES: u32 = 1 << 18;
    pub const REPORT_EVENT_TYPES: u32 = 1 << 19;
    pub const REPORT_ALTERNATE_KEYS: u32 = 1 << 20;
    pub const REPORT_ALL_KEYS_AS_ESC: u32 = 1 << 21;
    pub const REPORT_ASSOCIATED_TEXT: u32 = 1 << 22;
}

/// Cible OSC 8 la plus longue gardée par le démon ; au-delà, la cellule n'a pas de lien.
pub const MAX_LINK: usize = 2048;

/// Couleur dépaquetée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// Couleur nommée alacritty : 0–15 ANSI, 256 premier plan, 257 fond, 258 curseur, 259–266 atténuées,
    /// 267 premier plan vif, 268 premier plan atténué.
    Named(u16),
    Indexed(u8),
    Rgb([u8; 3]),
}

/// Dépaquète une couleur de `StyleRun`, `TerminalCursor` (octet de poids fort = genre).
pub fn unpack_color(packed: u32) -> Color {
    let [kind, r, g, b] = packed.to_be_bytes();
    match kind {
        1 => Color::Indexed(b),
        2 => Color::Rgb([r, g, b]),
        _ => Color::Named(packed as u16),
    }
}

/// Une colonne de la grille.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell<'a> {
    /// Caractère suivi de ses caractères de largeur nulle.
    pub text: &'a str,
    /// 1 simple, 2 caractère large, 0 espacement (après un caractère large, ou en fin de ligne avant un
    /// caractère large renvoyé à la ligne) : rien à dessiner.
    pub width: u8,
    pub fg: u32,
    pub bg: u32,
    pub flags: u32,
    /// Couleur du soulignement (SGR 58) ; `None` : celle du texte.
    pub underline: Option<u32>,
    /// Cible du lien OSC 8 de la cellule.
    pub link: Option<&'a str>,
}

/// Une entrée par colonne présente dans `row` (les cellules vides de fin sont omises). Une ligne mal
/// formée (largeurs et texte discordants) est tronquée, sans panique.
pub fn cells(row: &v1::Row) -> Vec<Cell<'_>> {
    let mut out = Vec::new();
    for run in &row.runs {
        // Index hors de `links` ou cible trop longue (image d'un démon hostile) : pas de lien.
        let link = run
            .link
            .and_then(|i| row.links.get(i as usize))
            .map(String::as_str)
            .filter(|u| u.len() <= MAX_LINK);
        let mut chars = run.text.char_indices().peekable();
        let mut widths = run.widths.iter().copied();
        loop {
            let w = if run.widths.is_empty() {
                0
            } else {
                match widths.next() {
                    Some(w) => w,
                    None => break,
                }
            };
            let Some((start, _)) = chars.next() else {
                break;
            };
            for _ in 0..w >> 2 {
                chars.next();
            }
            let end = chars.peek().map_or(run.text.len(), |&(i, _)| i);
            out.push(Cell {
                text: &run.text[start..end],
                width: match w & 3 {
                    0 => 1,
                    1 => 2,
                    _ => 0,
                },
                fg: run.fg,
                bg: run.bg,
                flags: run.flags,
                underline: run.underline,
                link,
            });
        }
    }
    out
}

/// Lignes logiques : rangées `wrapped` recollées à la suivante (leurs cellules vides de fin, omises,
/// rendues en espaces jusqu'à `cols`), espacements sautés, blancs de fin coupés.
// Sans `logical_lines_with_cols` : appelée sur le thread de l'émulateur à chaque commande finie, elle ne
// paie pas la place des cellules.
pub fn logical_lines(rows: &[v1::Row], cols: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for row in rows {
        let cells = cells(row);
        line.extend(cells.iter().filter(|c| c.width > 0).map(|c| c.text));
        if row.wrapped {
            line.extend(std::iter::repeat_n(' ', cols.saturating_sub(cells.len())));
        } else {
            lines.push(line.trim_end().to_owned());
            line.clear();
        }
    }
    if !line.is_empty() {
        lines.push(line.trim_end().to_owned());
    }
    lines
}

/// Ligne logique et la place, dans la grille, de chaque cellule de son texte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogicalLine {
    pub text: String,
    /// Une par cellule dessinée de `text`, dans l'ordre.
    pub cells: Vec<CellPos>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellPos {
    /// Début de la cellule dans `text` (son caractère et ses caractères de largeur nulle).
    pub byte: usize,
    /// Index de la rangée dans les `rows` données.
    pub row: usize,
    pub col: u32,
    /// 1 ou 2.
    pub width: u8,
}

impl LogicalLine {
    /// Cellule qui contient l'octet `byte` de `text`.
    pub fn cell_at(&self, byte: usize) -> Option<CellPos> {
        if byte >= self.text.len() {
            return None;
        }
        let i = self.cells.partition_point(|c| c.byte <= byte);
        i.checked_sub(1).map(|i| self.cells[i])
    }

    /// Rangée et colonne du début des octets `bytes` de `text`, puis de leur fin (exclusive : après la
    /// dernière cellule touchée). `None` si `bytes` est vide ou hors du texte.
    pub fn span(&self, bytes: std::ops::Range<usize>) -> Option<((usize, u32), (usize, u32))> {
        let start = self
            .cell_at(bytes.start)
            .filter(|_| bytes.start < bytes.end)?;
        let last = self.cell_at(bytes.end - 1)?;
        Some((
            (start.row, start.col),
            (last.row, last.col + u32::from(last.width)),
        ))
    }
}

/// [`logical_lines`] sans couper les blancs de fin, avec la rangée et la colonne de chaque cellule :
/// un caractère large tient deux colonnes, ses caractères de largeur nulle restent dans sa cellule.
pub fn logical_lines_with_cols(rows: &[v1::Row], cols: usize) -> Vec<LogicalLine> {
    let mut lines = Vec::new();
    let mut line = LogicalLine::default();
    for (r, row) in rows.iter().enumerate() {
        let cells = cells(row);
        let mut push = |col: usize, width: u8, text: &str| {
            line.cells.push(CellPos {
                byte: line.text.len(),
                row: r,
                col: col as u32,
                width,
            });
            line.text.push_str(text);
        };
        for (col, c) in cells.iter().enumerate().filter(|(_, c)| c.width > 0) {
            push(col, c.width, c.text);
        }
        if row.wrapped {
            for col in cells.len()..cols {
                push(col, 1, " ");
            }
        } else {
            lines.push(std::mem::take(&mut line));
        }
    }
    if !line.text.is_empty() {
        lines.push(line);
    }
    lines
}

/// Titre affichable : sans contrôles C0, C1, DEL ni contrôles bidi, coupé aux blancs, 256 caractères au
/// plus (le dernier devient « … »).
pub fn sanitize_title(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|&c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    let clean = clean.trim();
    if clean.chars().count() <= 256 {
        clean.to_owned()
    } else {
        clean.chars().take(255).chain(['…']).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, widths: &[u8]) -> v1::StyleRun {
        v1::StyleRun {
            text: text.into(),
            widths: widths.to_vec(),
            ..Default::default()
        }
    }

    fn row(runs: Vec<v1::StyleRun>, wrapped: bool) -> v1::Row {
        v1::Row {
            runs,
            wrapped,
            ..Default::default()
        }
    }

    /// Lien d'une suite : sa cible dans `links` ; index hors de `links` ou cible trop longue : aucun.
    #[test]
    fn cells_resolve_links() {
        let mut a = run("ab", &[]);
        a.link = Some(1);
        let mut b = run("c", &[]);
        b.link = Some(7);
        let mut long = run("d", &[]);
        long.link = Some(2);
        let r = v1::Row {
            runs: vec![a, b, long, run("e", &[])],
            links: vec!["x".into(), "https://a.b".into(), "y".repeat(MAX_LINK + 1)],
            ..Default::default()
        };
        let got: Vec<_> = cells(&r).iter().map(|c| c.link).collect();
        assert_eq!(
            got,
            [Some("https://a.b"), Some("https://a.b"), None, None, None]
        );
    }

    #[test]
    fn unpack_color_kinds() {
        assert_eq!(unpack_color(0x0000_0101), Color::Named(257));
        assert_eq!(unpack_color(0x0100_00ff), Color::Indexed(255));
        assert_eq!(unpack_color(0x0212_3456), Color::Rgb([0x12, 0x34, 0x56]));
    }

    #[test]
    fn cells_expand_wide_and_zerowidth() {
        let mut accent = run("e\u{301}", &[1 << 2]);
        accent.fg = 0x0200_0000;
        let r = row(vec![run("a日 ", &[0, 1, 2]), accent], false);
        let cells = cells(&r);
        let got: Vec<(&str, u8)> = cells.iter().map(|c| (c.text, c.width)).collect();
        assert_eq!(got, [("a", 1), ("日", 2), (" ", 0), ("e\u{301}", 1)]);
        assert_eq!(cells[3].fg, 0x0200_0000);
        // Largeurs absentes : une cellule simple par caractère ; largeurs trop courtes : tronqué.
        let plain = row(vec![run("ok", &[]), run("xyz", &[0])], false);
        let got: Vec<&str> = super::cells(&plain).iter().map(|c| c.text).collect();
        assert_eq!(got, ["o", "k", "x"]);
    }

    #[test]
    fn logical_lines_join_wrapped_and_trim() {
        let rows = [
            row(vec![run("abc", &[])], true),
            row(vec![run("def   ", &[])], false),
        ];
        assert_eq!(logical_lines(&rows, 3), ["abcdef"]);
        // Cellules vides de fin d'une rangée repliée : des espaces de la ligne.
        let rows = [
            row(vec![run("un mot", &[])], true),
            row(vec![run("coupé", &[])], false),
        ];
        assert_eq!(logical_lines(&rows, 9), ["un mot   coupé"]);
        // Espacements sautés, dernière rangée repliée gardée.
        let rows = [
            row(vec![run("日 本  e\u{301}", &[1, 2, 1, 2, 0, 4])], false),
            row(vec![], false),
            row(vec![run("fin", &[])], true),
        ];
        assert_eq!(logical_lines(&rows, 3), ["日本 e\u{301}", "", "fin"]);
    }

    #[test]
    fn logical_lines_with_cols_maps_wide_and_zero_width() {
        // a | 日 (2 colonnes) | e + accent combinant | x
        let rows = [row(
            vec![run("a日 e\u{301}x", &[0, 1, 2, 1 << 2, 0])],
            false,
        )];
        let lines = logical_lines_with_cols(&rows, 10);
        let line = &lines[0];
        assert_eq!(line.text, "a日e\u{301}x");
        let at = |s: &str| line.text.find(s).unwrap();
        assert_eq!(line.span(at("日")..at("e")), Some(((0, 1), (0, 3))));
        assert_eq!(line.span(at("e")..at("x")), Some(((0, 3), (0, 4))));
        // Octet au milieu d'un caractère de largeur nulle : sa cellule.
        assert_eq!(line.cell_at(at("e") + 2).unwrap().col, 3);
        assert_eq!(line.span(at("x")..line.text.len()), Some(((0, 4), (0, 5))));
        assert_eq!(line.span(1..1), None);
        // Rangée repliée : blancs de fin aux colonnes 2 et 3, puis la rangée suivante.
        let rows = [
            row(vec![run("ab", &[])], true),
            row(vec![run("cd", &[])], false),
        ];
        let lines = logical_lines_with_cols(&rows, 4);
        assert_eq!(lines[0].text, "ab  cd");
        assert_eq!(lines[0].span(3..5), Some(((0, 3), (1, 1))));
    }
    #[test]
    fn title_sanitized() {
        assert_eq!(sanitize_title("ti\u{1b}[31mtle\u{202e}\u{7}"), "ti[31mtle");
        assert_eq!(sanitize_title(" \u{2066}a\u{9b}b\u{7f}\u{2069} "), "ab");
        let long = sanitize_title(&"é".repeat(300));
        assert_eq!(long.chars().count(), 256);
        assert!(long.ends_with('…'));
        assert_eq!(sanitize_title(&"x".repeat(256)), "x".repeat(256));
    }
}
