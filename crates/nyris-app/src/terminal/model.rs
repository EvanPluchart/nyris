//! Modèle d'écran du client : l'instantané d'attache, puis les images du démon appliquées dans l'ordre du
//! proto (`Frame` dans `terminal.proto`), et l'historique chargé à la demande (`TerminalScrollback`).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use nyris_protocol::term::{logical_lines, modes};
use nyris_protocol::v1;

/// Historique gardé si le démon ne donne pas de limite.
const DEFAULT_SCROLLBACK: usize = 5000;
/// Lignes demandées par requête d'historique (borne du démon).
const FETCH_PAGE: u32 = 500;
/// Page en échec : délai avant qu'un défilement vers le haut, au sommet chargé, la redemande.
pub const FAILED_RETRY_AFTER: Duration = Duration::from_secs(5);

/// Ce qu'une image a changé, pour la vue (sélection, cache).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FrameEffect {
    /// Historique remplacé (nouvelle époque : effacé, redimensionné, écran changé) ; une rafale plus
    /// haute que l'écran vide aussi l'historique chargé, mais se dit par `scrolled`.
    pub history_reset: bool,
    /// Lignes passées du haut de l'écran à l'historique, rafale comprise (même au-delà de l'écran).
    pub scrolled: u32,
    /// Lignes de l'écran remplacées.
    pub changed_rows: Vec<u32>,
    /// Page d'historique que la vue réclame désormais, à envoyer au démon.
    pub fetch: Option<FetchRequest>,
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
    /// Forme posée par le programme ; faux : le client applique ses réglages.
    pub cursor_style_set: bool,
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
    /// Instant du dernier échec d'une page (le lien a déjà réessayé) : historique incomplet, la vue
    /// s'arrête au sommet chargé et rien n'est demandé de soi-même (voir `scroll_lines`). Effacé par
    /// une page reçue, une remise à zéro ou un instantané neuf.
    failed_at: Option<Instant>,
    /// Limite de l'écran primaire.
    limit: usize,
    /// Requête d'historique en vol, encore valable : ticket et `start` demandé.
    pending: Option<(u64, u32)>,
    /// `lines_pushed` et `epoch` de la dernière image : numérotation absolue de l'historique ;
    /// `synced` : une image les a donnés (l'instantané ne les porte pas).
    pushed: u64,
    epoch: u64,
    synced: bool,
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
        .filter_map(|c| {
            let [_, r, g, b] = c.rgb.to_be_bytes();
            Some((u16::try_from(c.index).ok()?, [r, g, b]))
        })
        .collect()
}

impl ScreenModel {
    /// Écran actif (`alt` si `ALT_SCREEN`) et son historique, complet dans l'instantané : aucune requête
    /// d'historique avant une image `history_reset`, qui porte `lines_pushed` et `epoch`.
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
            cursor_style_set: s.cursor_style_set,
            title: s.title.as_deref().and_then(clean_title),
            colors: color_map(&s.colors),
            display_offset: 0,
            exited: None,
            screen: grid.rows.into_iter().map(line).collect(),
            history: grid.scrollback.into_iter().map(line).collect(),
            history_complete: true,
            failed_at: None,
            limit: s
                .scrollback_limit
                .map_or(DEFAULT_SCROLLBACK, |n| n as usize),
            pending: None,
            pushed: 0,
            epoch: 0,
            synced: false,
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
        self.cursor_style_set = f.cursor_style_set;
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
            // Rafale plus haute que l'écran : le démon remet à zéro sans changer d'époque, les lignes
            // ont défilé de la différence des compteurs ; l'historique chargé, troué, se redemande.
            let burst = (self.synced && f.epoch == self.epoch)
                .then(|| f.lines_pushed.saturating_sub(self.pushed))
                .filter(|&n| n > 0);
            match burst {
                // Même époque : un échec de page tient toujours (voir `scroll_lines`).
                Some(n) => effect.scrolled = u32::try_from(n).unwrap_or(u32::MAX),
                None => {
                    effect.history_reset = true;
                    self.failed_at = None;
                }
            }
            self.history.clear();
            self.history_complete = self.history_limit() == 0;
            self.display_offset = 0;
            self.pending = None;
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
            effect.scrolled = n as u32;
        }
        self.pushed = f.lines_pushed;
        self.epoch = f.epoch;
        self.synced = true;
        for fr in &f.rows {
            if let Some(slot) = self.screen.get_mut(fr.index as usize) {
                *slot = line(fr.row.clone().unwrap_or_default());
                effect.changed_rows.push(fr.index);
            }
        }
        effect.fetch = self.next_fetch();
        effect
    }

    /// Lignes d'historique chargées (les plus anciennes se demandent au démon en remontant).
    pub fn loaded_history(&self) -> usize {
        self.history.len()
    }

    /// Compteur absolu des lignes entrées dans l'historique, tel que la dernière image le donne
    /// (`Frame.lines_pushed`) ; 0 avant la première image.
    pub fn lines_pushed(&self) -> u64 {
        self.pushed
    }

    /// Époque de l'historique, celle de la dernière image ; 0 avant la première image.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// `lines_pushed` et `epoch` connus (une image ou `sync_request`) : les lignes absolues du démon
    /// se placent.
    pub fn synced(&self) -> bool {
        self.synced
    }

    /// Instantané sans image depuis (terminal inactif : le démon n'envoie rien) : une page vide de
    /// l'historique rapporte `lines_pushed` et `epoch`. `None` si déjà connus ou une requête en vol.
    /// Une image arrivée après la réponse les remplace : elle seule dit ce que l'écran montre.
    pub fn sync_request(&mut self) -> Option<FetchRequest> {
        if self.synced || self.pending.is_some() {
            return None;
        }
        let ticket = next_id();
        self.pending = Some((ticket, 0));
        Some(FetchRequest {
            ticket,
            start: 0,
            count: 0,
        })
    }

    /// Amène la ligne absolue `abs` (numérotation de `lines_pushed`) au centre de la vue, sauf si
    /// elle y est déjà ; bornée comme `scroll_lines` (historique en échec : la vue s'arrête au
    /// sommet chargé, jamais sur des rangées vides). Rend la page d'historique à demander.
    pub fn scroll_to_line(&mut self, abs: u64) -> Option<FetchRequest> {
        let line = i128::from(abs) - i128::from(self.pushed);
        let (offset, lines) = (self.display_offset as i128, i128::from(self.lines));
        if !(-offset..lines - offset).contains(&line) {
            let centered = lines / 2 - line;
            self.display_offset = centered.clamp(0, self.max_offset() as i128) as usize;
        }
        self.next_fetch()
    }

    /// Tout l'historique du démon est chargé.
    pub fn history_complete(&self) -> bool {
        self.history_complete
    }

    /// Page d'historique suivante, où que soit la vue (copie de « Tout sélectionner ») ; `None` si
    /// tout est chargé ou si une requête est déjà en vol (sa réponse fera suivre).
    pub fn fetch_more(&mut self) -> Option<FetchRequest> {
        if self.failed_at.is_some() {
            return None;
        }
        self.request_page()
    }

    /// Page suivante, sans regarder un échec passé ; `None` si tout est chargé ou une requête en vol.
    fn request_page(&mut self) -> Option<FetchRequest> {
        if self.history_complete || self.pending.is_some() {
            return None;
        }
        let ticket = next_id();
        let start = self.history.len() as u32;
        self.pending = Some((ticket, start));
        Some(FetchRequest {
            ticket,
            start,
            count: FETCH_PAGE,
        })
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
    /// demander si la vue en manque. `now` : horloge de l'exécuteur (factice en test).
    ///
    /// Après un échec, la vue s'arrête au sommet chargé, et la page n'est redemandée que si les trois
    /// conditions tiennent : défilement vers le haut, vue déjà au sommet chargé, `FAILED_RETRY_AFTER`
    /// écoulé depuis l'échec. Le défilement automatique d'un glisser (toutes les 50 ms) ou une molette
    /// continue font donc au plus un cycle d'essais (4 essais du lien) par 5 s, sans jamais montrer de
    /// rangée vide : la vue reste au sommet chargé jusqu'à ce que la page arrive.
    pub fn scroll_lines(&mut self, delta: i32, now: Instant) -> Option<FetchRequest> {
        let retry = self.failed_at.is_some_and(|at| {
            delta > 0
                && self.display_offset >= self.history.len()
                && now.saturating_duration_since(at) >= FAILED_RETRY_AFTER
        });
        let offset = self.display_offset as i64 + i64::from(delta);
        self.display_offset = offset.clamp(0, self.max_offset() as i64) as usize;
        if retry {
            return self.request_page();
        }
        self.next_fetch()
    }

    pub fn scroll_to_bottom(&mut self) {
        self.display_offset = 0;
    }

    /// Réponse à la requête `ticket` (jetée si une remise à zéro l'a périmée) ; rend la page suivante à
    /// demander. Les lignes se placent par numérotation absolue : l'index `i` de la réponse est la ligne
    /// `reply.lines_pushed - 1 - i`, la prochaine qui manque au modèle `pushed - history.len() - 1`. Une
    /// réponse servie avant ou après les images qui ont défilé entre-temps se place donc sans doublon ni
    /// trou ; ce qui ne se place pas se redemande.
    pub fn apply_fetch(&mut self, ticket: u64, reply: v1::Rows) -> Option<FetchRequest> {
        let (pending, start) = self.pending?;
        if pending != ticket {
            return None;
        }
        self.pending = None;
        // Réponse à `sync_request` : seule une image aurait pu les donner entre-temps.
        if !self.synced {
            (self.pushed, self.epoch, self.synced) = (reply.lines_pushed, reply.epoch, true);
            return None;
        }
        // Autre époque : l'image de remise à zéro arrive (la nôtre aurait jeté le ticket).
        if reply.epoch != self.epoch || self.history_complete {
            return None;
        }
        // Page reçue : le démon répond de nouveau.
        self.failed_at = None;
        // Index, dans la réponse, de la prochaine ligne qui manque.
        let skip = i128::from(reply.lines_pushed) - i128::from(self.pushed)
            + self.history.len() as i128
            - i128::from(start);
        match usize::try_from(skip) {
            // Elle n'existe pas chez le démon : historique complet.
            Ok(_) if reply.rows.is_empty() => self.history_complete = true,
            Ok(skip) if skip < reply.rows.len() => {
                self.history
                    .extend(reply.rows.into_iter().skip(skip).map(line));
                self.cap_history();
            }
            // Trou ou page dépassée : redemandée.
            _ => {}
        }
        self.clamp_offset();
        self.next_fetch()
    }

    /// Page `ticket` en échec à `now` après les nouveaux essais du lien (jetée si périmée) : l'attente
    /// est libérée et l'historique marqué incomplet ; une vue montée au-delà du chargé pendant
    /// l'attente revient au sommet chargé (une fois). Rien n'est redemandé d'ici.
    pub fn fetch_failed(&mut self, ticket: u64, now: Instant) {
        if self.pending.is_none_or(|(pending, _)| pending != ticket) {
            return;
        }
        self.pending = None;
        // `sync_request` : aucune page d'historique en jeu, rien n'est marqué en échec.
        if !self.synced {
            return;
        }
        self.failed_at = Some(now);
        self.clamp_offset();
    }

    /// La dernière page d'historique a échoué : ce qui est chargé est tout ce qu'on a pour l'instant.
    pub fn history_failed(&self) -> bool {
        self.failed_at.is_some()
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

    /// Rangées de l'écran (repliées recollées) de la ligne logique qui porte le curseur.
    fn cursor_rows(&self) -> &[Line] {
        let Some(last) = self.screen.len().checked_sub(1) else {
            return &[];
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
        &self.screen[start..=end]
    }

    /// Révisions des rangées de la ligne du curseur : `cursor_line_text` change avec elles.
    pub fn cursor_line_revs(&self) -> Vec<u64> {
        self.cursor_rows().iter().map(|l| l.rev).collect()
    }

    /// Ligne logique (rangées repliées recollées) qui porte le curseur.
    pub fn cursor_line_text(&self) -> String {
        let rows: Vec<v1::Row> = self.cursor_rows().iter().map(|l| l.row.clone()).collect();
        logical_lines(&rows, self.cols.into())
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    /// Page d'historique à demander si la vue (et un écran au-dessus) en manque, une à la fois.
    fn next_fetch(&mut self) -> Option<FetchRequest> {
        let needed = self.display_offset > 0
            && self.display_offset + usize::from(self.lines) > self.history.len();
        if !needed {
            return None;
        }
        self.fetch_more()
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

    /// Lignes d'historique gardées au plus ; l'écran alternatif n'en a pas.
    pub fn history_limit(&self) -> usize {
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
        if self.history_complete || self.failed_at.is_some() {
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
            ..Default::default()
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
            lines_pushed: m.pushed + u64::from(scrolled),
            epoch: m.epoch,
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

    /// Réponse d'historique servie au compteur `pushed` de l'époque du modèle.
    fn reply(m: &ScreenModel, pushed: u64, texts: &[&str]) -> v1::Rows {
        v1::Rows {
            rows: rows(texts),
            lines_pushed: pushed,
            epoch: m.epoch,
        }
    }

    /// Image de remise à zéro : écran `screen`, `pushed` lignes entrées dans l'historique.
    fn reset(m: &mut ScreenModel, pushed: u64, screen: &[&str]) {
        let changed: Vec<(u32, &str)> = (0..).zip(screen.iter().copied()).collect();
        let mut f = frame(m, 0, &changed);
        (f.history_reset, f.lines_pushed) = (true, pushed);
        m.apply_frame(&f);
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
                fetch: None,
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
        assert_eq!(m.scroll_lines(10, Instant::now()), None);
        assert_eq!(m.display_offset, 3);

        // Limite 0 : aucun historique.
        let mut m = model(&["a", "b"], &[], Some(0));
        m.apply_frame(&frame(&m, 1, &[(1, "c")]));
        assert_eq!(m.row_at(-1), None);
        assert_eq!(m.scroll_lines(5, Instant::now()), None);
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
        assert_eq!(m.scroll_lines(5, Instant::now()), None);
    }

    #[test]
    fn history_reset_fetches_on_scroll() {
        let mut m = model(&["a", "b"], &["h"], None);
        let mut f = frame(&m, 0, &[(0, "x"), (1, "y")]);
        f.history_reset = true;
        let effect = m.apply_frame(&f);
        assert!(effect.history_reset);
        assert_eq!(effect.fetch, None);
        assert_eq!(m.row_at(-1), None);

        let req = m
            .scroll_lines(10, Instant::now())
            .expect("historique à charger");
        assert_eq!((req.start, req.count), (0, 500));
        assert_eq!(m.display_offset, 10);
        assert_eq!(m.viewport(), [None, None]);
        // Une requête en vol à la fois.
        assert_eq!(m.scroll_lines(1, Instant::now()), None);
        m.scroll_lines(-1, Instant::now());

        let page: Vec<String> = (0..12).map(|i| format!("h{i}")).collect();
        let page: Vec<&str> = page.iter().map(String::as_str).collect();
        assert_eq!(m.apply_fetch(req.ticket, reply(&m, m.pushed, &page)), None);
        let view: Vec<_> = m.viewport().into_iter().map(text).collect();
        assert_eq!(view, [s("h9"), s("h8")]);

        // Suite : réponse vide = historique complet, vue bornée, plus de requête.
        let req = m
            .scroll_lines(5, Instant::now())
            .expect("suite de l'historique");
        assert_eq!((req.start, req.count), (12, 500));
        assert_eq!(m.apply_fetch(req.ticket, reply(&m, m.pushed, &[])), None);
        assert_eq!(m.display_offset, 12);
        assert_eq!(m.scroll_lines(5, Instant::now()), None);
        assert_eq!(m.display_offset, 12);
    }

    #[test]
    fn short_page_and_grown_view_request_more() {
        let mut m = model(&["a", "b"], &[], None);
        reset(&mut m, 100, &["r100", "r101"]);
        let req = m.scroll_lines(1, Instant::now()).unwrap();
        // Page courte (budget du démon) : la suite est demandée aussitôt.
        let next = m.apply_fetch(req.ticket, reply(&m, 100, &["r99", "r98"]));
        let next = next.expect("suite de la page courte");
        assert_eq!(next.start, 2);
        assert_eq!(
            m.apply_fetch(next.ticket, reply(&m, 100, &["r97", "r96", "r95"])),
            None
        );
        // Image qui défile et agrandit la vue remontée : la page qui manque part avec l'effet.
        let mut f = frame(&m, 1, &[]);
        f.lines = 6;
        let effect = m.apply_frame(&f);
        assert_eq!(m.display_offset, 2);
        assert_eq!(effect.fetch.map(|r| r.start), Some(6));
    }

    /// Réponse servie avant ou après l'image qui a défilé : aucun doublon, aucun trou.
    #[test]
    fn reply_ahead_places_without_duplicate_or_gap() {
        let page = ["r101", "r100", "r99", "r98", "r97"];
        let expected: Vec<_> = ["r101", "r100", "r99", "r98", "r97"].map(s).to_vec();
        let history = |m: &ScreenModel| -> Vec<_> { (1..=5).map(|i| text(m.row_at(-i))).collect() };
        for frame_first in [false, true] {
            let mut m = model(&["a", "b"], &[], None);
            reset(&mut m, 100, &["r100", "r101"]);
            let req = m.scroll_lines(1, Instant::now()).unwrap();
            // Servie à 102 : deux lignes sont entrées dans l'historique depuis la requête.
            let scroll = frame(&m, 2, &[(0, "r102"), (1, "r103")]);
            if frame_first {
                m.apply_frame(&scroll);
            }
            m.apply_fetch(req.ticket, reply(&m, 102, &page));
            if !frame_first {
                m.apply_frame(&scroll);
            }
            assert_eq!(history(&m), expected, "image d'abord : {frame_first}");
            assert_eq!(m.row_at(-6), None);
        }

        // Réponse qui ne se raccorde pas (en retard sur le modèle) : rien de placé, redemandée.
        let mut m = model(&["a", "b"], &[], None);
        reset(&mut m, 100, &["r100", "r101"]);
        let req = m.scroll_lines(1, Instant::now()).unwrap();
        let again = m.apply_fetch(req.ticket, reply(&m, 99, &["r98"]));
        assert_eq!(m.row_at(-1), None);
        assert_eq!(again.map(|r| r.start), Some(0));
    }

    #[test]
    fn stale_fetch_discarded() {
        let mut m = model(&["a", "b"], &[], None);
        reset(&mut m, 10, &[]);
        let req = m.scroll_lines(10, Instant::now()).unwrap();
        // Remise à zéro pendant le vol : jetée.
        reset(&mut m, 20, &[]);
        assert_eq!(m.apply_fetch(req.ticket, reply(&m, 20, &["vieux"])), None);
        assert_eq!(m.row_at(-1), None);

        // Autre époque (remise à zéro pas encore reçue) ou ticket inconnu : jetées.
        let req = m.scroll_lines(10, Instant::now()).unwrap();
        assert_eq!(m.apply_fetch(req.ticket + 1, reply(&m, 20, &["x"])), None);
        let mut other = reply(&m, 20, &["autre époque"]);
        other.epoch += 1;
        assert_eq!(m.apply_fetch(req.ticket, other), None);
        assert_eq!(m.row_at(-1), None);
    }

    /// Page en échec (le lien a déjà réessayé) : l'attente est libérée, la vue montée au-delà du
    /// chargé pendant l'attente revient au sommet chargé ; ni les images ni la copie ne redemandent ;
    /// une page reçue ou une nouvelle époque efface l'échec, pas une rafale (report 15, F16).
    #[test]
    fn failed_page_releases_pending() {
        let t0 = Instant::now();
        let mut m = model(&["a", "b"], &[], None);
        reset(&mut m, 100, &["r100", "r101"]);
        let first = m.scroll_lines(2, t0).unwrap();
        // Page courte : deux lignes placées ; la vue monte encore, dans le vide, pendant la suite.
        let req = m
            .apply_fetch(first.ticket, reply(&m, 100, &["r99", "r98"]))
            .expect("suite demandée");
        assert_eq!(m.scroll_lines(3, t0), None, "une requête en vol");
        assert_eq!(m.display_offset, 5);
        assert_eq!(m.viewport(), [None, None], "au-delà du chargé");
        // Ticket inconnu : ignoré.
        m.fetch_failed(req.ticket + 1000, t0);
        assert!(!m.history_failed());
        m.fetch_failed(req.ticket, t0);
        assert!(m.history_failed() && !m.history_complete());
        assert_eq!(m.display_offset, 2, "ramenée au sommet chargé");
        assert!(m.viewport().iter().all(Option::is_some));
        // Vue au sommet qui manque de lignes : ni les images ni la copie ne redemandent.
        assert_eq!(m.apply_frame(&frame(&m, 0, &[(1, "x")])).fetch, None);
        assert_eq!(m.fetch_more(), None);
        // Rafale plus haute que l'écran (même époque) : l'échec tient, rien n'est redemandé.
        reset(&mut m, 200, &["r200", "r201"]);
        assert!(m.history_failed());
        assert_eq!(m.fetch_more(), None);
        // Nouvelle époque : l'échec est oublié.
        let mut f = frame(&m, 0, &[]);
        (f.history_reset, f.epoch) = (true, m.epoch + 1);
        m.apply_frame(&f);
        assert!(!m.history_failed());
        assert!(m.fetch_more().is_some());
    }

    /// Défilement continu vers le haut (molette, glisser automatique toutes les 50 ms) sur une page
    /// qui échoue toujours : un cycle d'essais au plus par 5 s, jamais de rangée vide ; une page qui
    /// arrive enfin rend la suite.
    #[test]
    fn failing_page_retried_at_most_every_five_seconds() {
        let t0 = Instant::now();
        let mut m = model(&["a", "b"], &[], None);
        reset(&mut m, 100, &["r100", "r101"]);
        let first = m.scroll_lines(2, t0).unwrap();
        let req = m
            .apply_fetch(first.ticket, reply(&m, 100, &["r99", "r98"]))
            .unwrap();
        m.fetch_failed(req.ticket, t0);
        // Le lien met 1,5 s (4 essais) à renoncer.
        let link = Duration::from_millis(1500);
        let mut sent = Vec::new();
        let mut in_flight: Option<(u64, Instant)> = None;
        for step in 1..=240 {
            let now = t0 + Duration::from_millis(50) * step;
            if let Some((ticket, fails_at)) = in_flight
                && now >= fails_at
            {
                m.fetch_failed(ticket, now);
                in_flight = None;
            }
            if let Some(r) = m.scroll_lines(1, now) {
                assert!(in_flight.is_none(), "une requête à la fois");
                sent.push(now - t0);
                in_flight = Some((r.ticket, now + link));
            }
            assert!(
                m.viewport().iter().all(Option::is_some),
                "rangée vide à {:?}",
                now - t0
            );
            assert_eq!(m.display_offset, 2);
        }
        // Échecs à 0, 6,5 s : nouvel essai à 5 s puis à 11,5 s (12 s parcourues).
        assert_eq!(
            sent,
            [Duration::from_millis(5000), Duration::from_millis(11500)]
        );
        // Au sommet, plus de 5 s après l'échec, la page arrive : la vue repart vers le haut.
        let (ticket, _) = in_flight.unwrap();
        assert_eq!(m.apply_fetch(ticket, reply(&m, 100, &["r97", "r96"])), None);
        assert!(!m.history_failed());
        let more = m.scroll_lines(1, t0 + Duration::from_secs(13));
        assert_eq!(m.display_offset, 3);
        assert_eq!(more.map(|r| r.start), Some(4), "la suite, aussitôt");
    }

    /// Ligne absolue amenée au centre de la vue (rien ne bouge si elle est déjà affichée) ; dans
    /// l'historique pas encore chargé, la page part ; historique en échec : la vue s'arrête au
    /// sommet chargé, sans rangée vide ni requête (règle de la tâche 4).
    #[test]
    fn scroll_to_line_centers_and_respects_failed_history() {
        let t0 = Instant::now();
        let mut m = model(&["a", "b", "c", "d"], &[], None);
        reset(&mut m, 100, &["r100", "r101", "r102", "r103"]);
        // À l'écran : rien ne bouge.
        assert_eq!(m.scroll_to_line(102), None);
        assert_eq!(m.display_offset, 0);
        // Ligne 90 (index 9 de l'historique) au centre : rangée 2 de 4.
        let req = m.scroll_to_line(90).expect("page demandée");
        assert_eq!(m.display_offset, 12);
        let page: Vec<String> = (0..20).map(|i| format!("r{}", 99 - i)).collect();
        let page: Vec<&str> = page.iter().map(String::as_str).collect();
        assert_eq!(m.apply_fetch(req.ticket, reply(&m, 100, &page)), None);
        assert_eq!(text(m.viewport()[2]), s("r90"));
        // Déjà affichée : rien ne bouge.
        assert_eq!(m.scroll_to_line(91), None);
        assert_eq!(m.display_offset, 12);

        // Historique en échec : la vue s'arrête au sommet chargé (2 lignes), sans requête.
        let mut m = model(&["a", "b"], &[], None);
        reset(&mut m, 100, &["r100", "r101"]);
        let first = m.scroll_lines(1, t0).unwrap();
        let req = m
            .apply_fetch(first.ticket, reply(&m, 100, &["r99", "r98"]))
            .unwrap();
        m.fetch_failed(req.ticket, t0);
        m.scroll_to_bottom();
        assert_eq!(m.scroll_to_line(10), None);
        assert_eq!(m.display_offset, 2);
        assert!(
            m.viewport().iter().all(Option::is_some),
            "aucune rangée vide"
        );
    }

    /// Instantané sans image (terminal inactif) : une page vide donne `lines_pushed` et `epoch` ;
    /// une seule requête, et plus aucune une fois synchronisé.
    #[test]
    fn sync_request_learns_counters_from_an_empty_page() {
        let mut m = model(&["a", "b"], &["h"], None);
        assert!(!m.synced());
        let req = m.sync_request().expect("requête de synchronisation");
        assert_eq!((req.start, req.count), (0, 0));
        assert_eq!(m.sync_request(), None, "une en vol");
        let reply = v1::Rows {
            rows: Vec::new(),
            lines_pushed: 42,
            epoch: 7,
        };
        assert_eq!(m.apply_fetch(req.ticket, reply), None);
        assert!(m.synced());
        assert_eq!((m.lines_pushed(), m.epoch()), (42, 7));
        assert_eq!(text(m.row_at(-1)), s("h"), "historique gardé");
        assert_eq!(m.sync_request(), None);

        // En échec : l'attente est libérée, l'historique n'est pas marqué en échec.
        let mut m = model(&["a"], &[], None);
        let req = m.sync_request().unwrap();
        m.fetch_failed(req.ticket, Instant::now());
        assert!(!m.history_failed() && !m.synced());
        assert!(m.sync_request().is_some(), "redemandable");
    }

    #[test]
    fn scrolled_back_view_stays_put() {
        let history: Vec<String> = (0..10).map(|i| format!("h{i}")).collect();
        let history: Vec<&str> = history.iter().map(String::as_str).collect();
        let mut m = model(&["a", "b"], &history, None);
        assert_eq!(m.scroll_lines(5, Instant::now()), None);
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
        m.scroll_lines(-3, Instant::now());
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
        m.scroll_lines(1, Instant::now());
        assert_eq!(m.visible_text(), ["h0", "pre", "0123456789"]);

        m.set_exited(Some(2));
        assert_eq!(m.exited, Some(Some(2)));
    }
}
