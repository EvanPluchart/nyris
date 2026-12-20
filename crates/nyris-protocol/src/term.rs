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
}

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
}

/// Une entrée par colonne présente dans `row` (les cellules vides de fin sont omises). Une ligne mal
/// formée (largeurs et texte discordants) est tronquée, sans panique.
pub fn cells(row: &v1::Row) -> Vec<Cell<'_>> {
    let mut out = Vec::new();
    for run in &row.runs {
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
            });
        }
    }
    out
}

/// Lignes logiques : rangées `wrapped` recollées à la suivante (leurs cellules vides de fin, omises,
/// rendues en espaces jusqu'à `cols`), espacements sautés, blancs de fin coupés.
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
        v1::Row { runs, wrapped }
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
}
