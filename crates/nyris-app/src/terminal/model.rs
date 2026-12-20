//! Modèle d'écran du client : l'instantané d'attache, puis les images du démon appliquées dans l'ordre du
//! proto (`Frame` dans `terminal.proto`), et l'historique chargé à la demande (`TerminalScrollback`).

use std::collections::{HashMap, VecDeque};

use std::sync::atomic::{AtomicU64, Ordering};

use nyris_protocol::term::{logical_lines, modes};
use nyris_protocol::v1;

/// Historique gardé si le démon ne donne pas de limite.
const DEFAULT_SCROLLBACK: usize = 5000;
/// Lignes demandées par requête d'historique (borne du démon).
const FETCH_PAGE: u32 = 500;

/// Ce qu'une image a changé, pour la vue (sélection, cache).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FrameEffect {
    pub history_reset: bool,
    /// Lignes passées du haut de l'écran à l'historique.
    pub scrolled: u32,
    /// Lignes de l'écran remplacées.
    pub changed_rows: Vec<u32>,
}

/// Requête d'historique à envoyer au démon : lignes `start..start + count`, index 0 juste au-dessus de
/// l'écran.
#[derive(Debug, PartialEq, Eq)]
pub struct FetchRequest {
    pub ticket: u64,
    pub start: u32,
    pub count: u32,
}

pub struct ScreenModel {
    pub cols: u16,
    pub lines: u16,
    pub cursor: v1::TerminalCursor,
    pub modes: u32,
    pub cursor_shape: u32,
    pub cursor_blinking: bool,
    pub title: Option<String>,
    pub colors: HashMap<u16, [u8; 3]>,
    /// Lignes d'historique au-dessus de la vue ; 0 : en bas.
    pub display_offset: usize,
    /// `Some(code)` : processus sorti (`code` absent s'il est inconnu).
    pub exited: Option<Option<i32>>,
    /// Lignes visibles, `lines` exactement.
    screen: Vec<Line>,
    /// Historique connu, du plus récent (juste au-dessus de l'écran) au plus ancien : toujours une suite
    /// sans trou depuis l'index 0, le reste se demande au démon.
    history: VecDeque<Line>,
    /// Tout l'historique du démon est dans `history`.
    history_complete: bool,
    /// Limite de l'écran primaire.
    limit: usize,
    /// Requête d'historique en vol, encore valable.
    pending: Option<u64>,
}

/// Ligne et sa révision : neuve à chaque remplacement, gardée quand la ligne passe à l'historique.
struct Line {
    rev: u64,
    row: v1::Row,
}

/// Révisions et tickets : uniques pour tout le processus, un modèle neuf (réattache) ne reprend jamais
/// ceux d'un ancien.
fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn line(row: v1::Row) -> Line {
    Line {
        rev: next_id(),
        row,
    }
}

fn empty_line() -> Line {
    line(v1::Row::default())
}

fn to_u16(n: u32) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

fn clean_title(raw: &str) -> Option<String> {
    Some(sanitize_title(raw)).filter(|t| !t.is_empty())
}

fn color_map(colors: &[v1::ColorOverride]) -> HashMap<u16, [u8; 3]> {
    colors
        .iter()
        .map(|c| {
            let [_, r, g, b] = c.rgb.to_be_bytes();
            (c.index as u16, [r, g, b])
        })
        .collect()
}

impl ScreenModel {
    /// Écran actif (`alt` si `ALT_SCREEN`) et son historique, complet dans l'instantané.
    pub fn from_snapshot(s: &v1::TerminalSnapshot) -> Self {
        let grid = if s.modes & modes::ALT_SCREEN != 0 {
            &s.alt
        } else {
            &s.primary
        };
        let grid = grid.clone().unwrap_or_default();
        let mut m = ScreenModel {
            cols: to_u16(s.cols),
            lines: to_u16(s.rows),
            cursor: grid.cursor.unwrap_or_default(),
            modes: s.modes,
            cursor_shape: s.cursor_shape,
            cursor_blinking: s.cursor_blinking,
            title: s.title.as_deref().and_then(clean_title),
            colors: color_map(&s.colors),
            display_offset: 0,
            exited: None,
            screen: grid.rows.into_iter().map(line).collect(),
            history: grid.scrollback.into_iter().map(line).collect(),
            history_complete: true,
            limit: s
                .scrollback_limit
                .map_or(DEFAULT_SCROLLBACK, |n| n as usize),
            pending: None,
        };
        m.screen.resize_with(m.lines.into(), empty_line);
        m.cap_history();
        m
    }

    /// Applique une image dans l'ordre du proto : taille, remise à zéro ou défilement vers l'historique,
    /// lignes remplacées.
    pub fn apply_frame(&mut self, f: &v1::Frame) -> FrameEffect {
        let mut effect = FrameEffect::default();
        self.modes = f.modes;
        if let Some(cursor) = f.cursor {
            self.cursor = cursor;
        }
        self.cursor_shape = f.cursor_shape;
        self.cursor_blinking = f.cursor_blinking;
        if let Some(title) = &f.title {
            self.title = clean_title(title);
        }
        if f.colors_changed {
            self.colors = color_map(&f.colors);
        }
        self.cols = to_u16(f.cols);
        self.lines = to_u16(f.lines);
        self.screen.resize_with(self.lines.into(), empty_line);
        if f.history_reset {
            self.history.clear();
            self.history_complete = self.history_limit() == 0;
            self.display_offset = 0;
            self.pending = None;
            effect.history_reset = true;
        } else if f.scrolled_into_history > 0 {
            let n = (f.scrolled_into_history as usize).min(self.screen.len());
            for l in self.screen.drain(..n) {
                self.history.push_front(l);
            }
            self.screen.resize_with(self.lines.into(), empty_line);
            self.cap_history();
            // Vue remontée : elle reste sur les mêmes lignes.
            if self.display_offset > 0 {
                self.display_offset += n;
            }
            self.clamp_offset();
            self.pending = None;
            effect.scrolled = n as u32;
        }
        for fr in &f.rows {
            if let Some(slot) = self.screen.get_mut(fr.index as usize) {
                *slot = line(fr.row.clone().unwrap_or_default());
                effect.changed_rows.push(fr.index);
            }
        }
        effect
    }

    pub fn set_exited(&mut self, code: Option<i32>) {
        self.exited = Some(code);
    }

    /// Ligne de la grille : 0.. l'écran, -1 juste au-dessus ; `None` hors grille ou pas encore chargée.
    pub fn row_at(&self, line: i64) -> Option<&v1::Row> {
        self.line_at(line).map(|l| &l.row)
    }

    /// Lignes affichées, de haut en bas ; `None` : historique pas encore chargé.
    pub fn viewport(&self) -> Vec<Option<&v1::Row>> {
        (0..self.lines)
            .map(|v| self.row_at(self.grid_line(v.into())))
            .collect()
    }

    /// Révision de la ligne affichée `viewport_row` (clé du cache de l'élément) ; 0 si pas chargée.
    pub fn row_rev(&self, viewport_row: usize) -> u64 {
        self.line_at(self.grid_line(viewport_row))
            .map_or(0, |l| l.rev)
    }

    /// Défile la vue de `delta` lignes (positif : vers l'historique), bornée. Rend la page d'historique à
    /// demander si la vue en manque.
    pub fn scroll_lines(&mut self, delta: i32) -> Option<FetchRequest> {
        let offset = self.display_offset as i64 + i64::from(delta);
        self.display_offset = offset.clamp(0, self.max_offset() as i64) as usize;
        let needed = self.display_offset > 0
            && self.display_offset + usize::from(self.lines) > self.history.len();
        if self.history_complete || self.pending.is_some() || !needed {
            return None;
        }
        // ponytail: sous un flot continu la page peut être redemandée plusieurs fois (chaque défilement
        // l'invalide) ; numérotation absolue des lignes dans `Rows` si cela gêne.
        let ticket = next_id();
        self.pending = Some(ticket);
        Some(FetchRequest {
            ticket,
            start: self.history.len() as u32,
            count: FETCH_PAGE,
        })
    }

    pub fn scroll_to_bottom(&mut self) {
        self.display_offset = 0;
    }

    /// Réponse à la requête `ticket` ; jetée (`false`) si une remise à zéro ou un défilement est arrivé
    /// depuis. Réponse vide : historique complet.
    pub fn apply_fetch(&mut self, ticket: u64, rows: Vec<v1::Row>) -> bool {
        if self.pending != Some(ticket) {
            return false;
        }
        self.pending = None;
        if rows.is_empty() {
            self.history_complete = true;
        } else {
            self.history.extend(rows.into_iter().map(line));
            self.cap_history();
        }
        self.clamp_offset();
        true
    }

    /// Lignes logiques affichées (copie, accessibilité).
    pub fn visible_text(&self) -> Vec<String> {
        let rows: Vec<v1::Row> = self
            .viewport()
            .into_iter()
            .map(|r| r.cloned().unwrap_or_default())
            .collect();
        logical_lines(&rows, self.cols.into())
    }

    /// Ligne logique (rangées repliées recollées) qui porte le curseur.
    pub fn cursor_line_text(&self) -> String {
        let Some(last) = self.screen.len().checked_sub(1) else {
            return String::new();
        };
        let cur = (self.cursor.line as usize).min(last);
        let mut start = cur;
        while start > 0 && self.screen[start - 1].row.wrapped {
            start -= 1;
        }
        let mut end = cur;
        while end < last && self.screen[end].row.wrapped {
            end += 1;
        }
        let rows: Vec<v1::Row> = self.screen[start..=end]
            .iter()
            .map(|l| l.row.clone())
            .collect();
        logical_lines(&rows, self.cols.into())
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    fn line_at(&self, line: i64) -> Option<&Line> {
        if line >= 0 {
            self.screen.get(usize::try_from(line).ok()?)
        } else {
            self.history.get(usize::try_from(-(line + 1)).ok()?)
        }
    }

    fn grid_line(&self, viewport_row: usize) -> i64 {
        viewport_row as i64 - self.display_offset as i64
    }

    /// L'écran alternatif n'a pas d'historique.
    fn history_limit(&self) -> usize {
        if self.modes & modes::ALT_SCREEN != 0 {
            0
        } else {
            self.limit
        }
    }

    /// Les plus anciennes tombent ; un historique plein est complet (le démon a la même limite).
    fn cap_history(&mut self) {
        let limit = self.history_limit();
        self.history.truncate(limit);
        if self.history.len() >= limit {
            self.history_complete = true;
        }
    }

    /// Historique incomplet : la vue peut monter jusqu'à la limite, les lignes arrivent ensuite.
    fn max_offset(&self) -> usize {
        if self.history_complete {
            self.history.len()
        } else {
            self.history_limit()
        }
    }

    fn clamp_offset(&mut self) {
        self.display_offset = self.display_offset.min(self.max_offset());
    }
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

    fn row(text: &str) -> v1::Row {
        v1::Row {
            runs: vec![v1::StyleRun {
                text: text.into(),
                ..Default::default()
            }],
            wrapped: false,
        }
    }

    fn rows(texts: &[&str]) -> Vec<v1::Row> {
        texts.iter().map(|t| row(t)).collect()
    }

    fn text(r: Option<&v1::Row>) -> Option<String> {
        r.map(|r| r.runs.iter().map(|run| run.text.as_str()).collect())
    }

    fn grid(screen: &[&str], history: &[&str]) -> v1::TerminalGrid {
        v1::TerminalGrid {
            rows: rows(screen),
            scrollback: rows(history),
            ..Default::default()
        }
    }

    /// Écran primaire `screen` (10 colonnes) et son historique, limite `limit`.
    fn model(screen: &[&str], history: &[&str], limit: Option<u32>) -> ScreenModel {
        ScreenModel::from_snapshot(&v1::TerminalSnapshot {
            cols: 10,
            rows: screen.len() as u32,
            primary: Some(grid(screen, history)),
            alt: Some(grid(&[], &[])),
            scrollback_limit: limit,
            ..Default::default()
        })
    }

    /// Image sans changement de taille ni de titre.
    fn frame(m: &ScreenModel, scrolled: u32, changed: &[(u32, &str)]) -> v1::Frame {
        v1::Frame {
            cols: m.cols.into(),
            lines: m.lines.into(),
            modes: m.modes,
            scrolled_into_history: scrolled,
            rows: changed
                .iter()
                .map(|&(index, t)| v1::FrameRow {
                    index,
                    row: Some(row(t)),
                })
                .collect(),
            ..Default::default()
        }
    }

    fn screen(m: &ScreenModel) -> Vec<Option<String>> {
        (0..i64::from(m.lines)).map(|l| text(m.row_at(l))).collect()
    }

    fn s(t: &str) -> Option<String> {
        Some(t.into())
    }

    #[test]
    fn snapshot_picks_active_grid() {
        let mut snap = v1::TerminalSnapshot {
            cols: 10,
            rows: 1,
            primary: Some(v1::TerminalGrid {
                cursor: Some(v1::TerminalCursor {
                    col: 3,
                    ..Default::default()
                }),
                ..grid(&["prim"], &["h"])
            }),
            alt: Some(v1::TerminalGrid {
                cursor: Some(v1::TerminalCursor {
                    col: 5,
                    ..Default::default()
                }),
                ..grid(&["alt"], &[])
            }),
            title: Some("\u{7}mon titre ".into()),
            ..Default::default()
        };
        let m = ScreenModel::from_snapshot(&snap);
        assert_eq!(screen(&m), [s("prim")]);
        assert_eq!(text(m.row_at(-1)), s("h"));
        assert_eq!(m.cursor.col, 3);
        assert_eq!(m.title.as_deref(), Some("mon titre"));
        assert_eq!(
            (m.cols, m.lines, m.display_offset, m.exited),
            (10, 1, 0, None)
        );

        snap.modes = modes::ALT_SCREEN;
        let m = ScreenModel::from_snapshot(&snap);
        assert_eq!(screen(&m), [s("alt")]);
        assert_eq!(m.row_at(-1), None);
        assert_eq!(m.cursor.col, 5);
    }

    #[test]
    fn frame_scrolls_rows_into_history() {
        let mut m = model(&["a", "b", "c"], &[], None);
        let rev_c = m.row_rev(2);
        let effect = m.apply_frame(&frame(&m, 2, &[(1, "d"), (2, "e")]));
        assert_eq!(
            effect,
            FrameEffect {
                history_reset: false,
                scrolled: 2,
                changed_rows: vec![1, 2],
            }
        );
        assert_eq!(screen(&m), [s("c"), s("d"), s("e")]);
        assert_eq!(text(m.row_at(-1)), s("b"));
        assert_eq!(text(m.row_at(-2)), s("a"));
        assert_eq!(m.row_at(-3), None);
        // Une ligne déplacée garde sa révision ; une ligne remplacée en change.
        assert_eq!(m.row_rev(0), rev_c);
        assert_ne!(m.row_rev(1), m.row_rev(2));
    }

    #[test]
    fn history_capped_at_limit() {
        let mut m = model(&["0"], &[], Some(3));
        for i in 1..=5 {
            let f = frame(&m, 1, &[(0, &i.to_string())]);
            m.apply_frame(&f);
        }
        let history: Vec<_> = (1..=4).map(|i| text(m.row_at(-i))).collect();
        assert_eq!(history, [s("4"), s("3"), s("2"), None]);
        // Historique complet : borné, aucune requête.
        assert_eq!(m.scroll_lines(10), None);
        assert_eq!(m.display_offset, 3);

        // Limite 0 : aucun historique.
        let mut m = model(&["a", "b"], &[], Some(0));
        m.apply_frame(&frame(&m, 1, &[(1, "c")]));
        assert_eq!(m.row_at(-1), None);
        assert_eq!(m.scroll_lines(5), None);
        assert_eq!(m.display_offset, 0);
    }

    #[test]
    fn alt_screen_keeps_no_history() {
        let mut m = model(&["a", "b"], &[], None);
        let mut f = frame(&m, 0, &[(0, "x"), (1, "y")]);
        f.modes = modes::ALT_SCREEN;
        f.history_reset = true;
        m.apply_frame(&f);
        m.apply_frame(&frame(&m, 1, &[(1, "z")]));
        assert_eq!(screen(&m), [s("y"), s("z")]);
        assert_eq!(m.row_at(-1), None);
        assert_eq!(m.scroll_lines(5), None);
    }

    #[test]
    fn history_reset_fetches_on_scroll() {
        let mut m = model(&["a", "b"], &["h"], None);
        let mut f = frame(&m, 0, &[(0, "x"), (1, "y")]);
        f.history_reset = true;
        let effect = m.apply_frame(&f);
        assert!(effect.history_reset);
        assert_eq!(m.row_at(-1), None);

        let req = m.scroll_lines(10).expect("historique à charger");
        assert_eq!((req.start, req.count), (0, 500));
        assert_eq!(m.display_offset, 10);
        assert_eq!(m.viewport(), [None, None]);
        // Une requête en vol à la fois.
        assert_eq!(m.scroll_lines(1), None);
        m.scroll_lines(-1);

        let page: Vec<String> = (0..12).map(|i| format!("h{i}")).collect();
        let page: Vec<&str> = page.iter().map(String::as_str).collect();
        assert!(m.apply_fetch(req.ticket, rows(&page)));
        let view: Vec<_> = m.viewport().into_iter().map(text).collect();
        assert_eq!(view, [s("h9"), s("h8")]);

        // Suite : réponse vide = historique complet, vue bornée, plus de requête.
        let req = m.scroll_lines(5).expect("suite de l'historique");
        assert_eq!((req.start, req.count), (12, 500));
        assert!(m.apply_fetch(req.ticket, Vec::new()));
        assert_eq!(m.display_offset, 12);
        assert_eq!(m.scroll_lines(5), None);
        assert_eq!(m.display_offset, 12);
    }

    #[test]
    fn stale_fetch_discarded() {
        let mut m = model(&["a", "b"], &[], None);
        let mut f = frame(&m, 0, &[]);
        f.history_reset = true;
        m.apply_frame(&f);
        let req = m.scroll_lines(10).unwrap();
        m.apply_frame(&frame(&m, 1, &[(1, "c")]));
        assert!(!m.apply_fetch(req.ticket, rows(&["vieux"])));
        assert_eq!(text(m.row_at(-1)), s("a"));
        assert_eq!(m.row_at(-2), None);
        // La page se redemande depuis la nouvelle fin connue.
        let again = m.scroll_lines(0).unwrap();
        assert_eq!(again.start, 1);
        assert_ne!(again.ticket, req.ticket);

        // Remise à zéro pendant le vol : jeté aussi.
        let mut f = frame(&m, 0, &[]);
        f.history_reset = true;
        m.apply_frame(&f);
        assert!(!m.apply_fetch(again.ticket, rows(&["vieux"])));
        assert_eq!(m.row_at(-1), None);
    }

    #[test]
    fn scrolled_back_view_stays_put() {
        let history: Vec<String> = (0..10).map(|i| format!("h{i}")).collect();
        let history: Vec<&str> = history.iter().map(String::as_str).collect();
        let mut m = model(&["a", "b"], &history, None);
        assert_eq!(m.scroll_lines(5), None);
        assert_eq!(m.display_offset, 5);
        let top = text(m.viewport()[0]);
        m.apply_frame(&frame(&m, 2, &[(0, "c"), (1, "d")]));
        assert_eq!(m.display_offset, 7);
        assert_eq!(text(m.viewport()[0]), top);

        // En bas, la vue suit la sortie.
        m.scroll_to_bottom();
        m.apply_frame(&frame(&m, 1, &[(1, "e")]));
        assert_eq!(m.display_offset, 0);
        let view: Vec<_> = m.viewport().into_iter().map(text).collect();
        assert_eq!(view, [s("d"), s("e")]);
        // Vers le bas au-delà de 0 : borné.
        m.scroll_lines(-3);
        assert_eq!(m.display_offset, 0);
    }

    #[test]
    fn resize_frame_resizes_grid() {
        let mut m = model(&["a", "b", "c"], &["h"], None);
        let mut f = frame(&m, 0, &[(4, "z")]);
        (f.cols, f.lines, f.history_reset) = (20, 5, true);
        let effect = m.apply_frame(&f);
        assert_eq!((m.cols, m.lines), (20, 5));
        assert_eq!(m.viewport().len(), 5);
        assert_eq!(text(m.row_at(4)), s("z"));
        assert_eq!(effect.changed_rows, [4]);

        let mut f = frame(&m, 0, &[(9, "hors grille")]);
        f.lines = 2;
        let effect = m.apply_frame(&f);
        assert_eq!(m.viewport().len(), 2);
        assert_eq!(m.row_at(2), None);
        assert!(effect.changed_rows.is_empty());
    }

    #[test]
    fn color_overrides_replaced_on_change() {
        let mut m = ScreenModel::from_snapshot(&v1::TerminalSnapshot {
            cols: 10,
            rows: 1,
            colors: vec![v1::ColorOverride {
                index: 1,
                rgb: 0x11_22_33,
            }],
            ..Default::default()
        });
        assert_eq!(m.colors, HashMap::from([(1, [0x11, 0x22, 0x33])]));
        m.apply_frame(&frame(&m, 0, &[]));
        assert_eq!(m.colors.len(), 1);

        let mut f = frame(&m, 0, &[]);
        f.colors_changed = true;
        f.colors = vec![v1::ColorOverride {
            index: 257,
            rgb: 0xff_ff_ff,
        }];
        m.apply_frame(&f);
        assert_eq!(m.colors, HashMap::from([(257, [0xff; 3])]));

        let mut f = frame(&m, 0, &[]);
        f.colors_changed = true;
        m.apply_frame(&f);
        assert!(m.colors.is_empty());
    }

    #[test]
    fn title_sanitized() {
        assert_eq!(sanitize_title("ti\u{1b}[31mtle\u{202e}\u{7}"), "ti[31mtle");
        assert_eq!(sanitize_title(" \u{2066}a\u{9b}b\u{7f}\u{2069} "), "ab");
        let long = sanitize_title(&"é".repeat(300));
        assert_eq!(long.chars().count(), 256);
        assert!(long.ends_with('…'));
        assert_eq!(sanitize_title(&"x".repeat(256)), "x".repeat(256));

        let mut m = model(&["a"], &[], None);
        let mut f = frame(&m, 0, &[]);
        f.title = Some("\u{1b}]0;vim\u{7}".into());
        m.apply_frame(&f);
        assert_eq!(m.title.as_deref(), Some("]0;vim"));
        // Absent : inchangé ; vide (ou rien que des contrôles) : plus de titre.
        m.apply_frame(&frame(&m, 0, &[]));
        assert_eq!(m.title.as_deref(), Some("]0;vim"));
        let mut f = frame(&m, 0, &[]);
        f.title = Some("\u{7} ".into());
        m.apply_frame(&f);
        assert_eq!(m.title, None);
    }

    #[test]
    fn text_follows_view_and_joins_wrapped() {
        let mut m = model(&["pre", "", ""], &["h0"], None);
        let wrapped = v1::Row {
            wrapped: true,
            ..row("0123456789")
        };
        let mut f = frame(&m, 0, &[(2, "ab")]);
        f.rows[0].index = 2;
        f.rows.insert(
            0,
            v1::FrameRow {
                index: 1,
                row: Some(wrapped),
            },
        );
        f.cursor = Some(v1::TerminalCursor {
            line: 2,
            ..Default::default()
        });
        m.apply_frame(&f);
        assert_eq!(m.visible_text(), ["pre", "0123456789ab"]);
        assert_eq!(m.cursor_line_text(), "0123456789ab");
        m.scroll_lines(1);
        assert_eq!(m.visible_text(), ["h0", "pre", "0123456789"]);

        m.set_exited(Some(2));
        assert_eq!(m.exited, Some(Some(2)));
    }
}
