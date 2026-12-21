//! Instantané d'un émulateur : format à nous, encodé en protobuf (`nyris.v1.TerminalSnapshot`).
//!
//! Lignes en suites de styles (`Row`, `StyleRun`, partagées avec les images envoyées aux clients). Capture
//! par les accesseurs du correctif vendu (`third_party/alacritty_terminal/PATCHES.md`), restauration par
//! l'API publique d'alacritty et ces mêmes accesseurs.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{
    Cursor as TermCursor, Dimensions, Grid as TermGrid, Row as TermRow,
};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags, Hyperlink};
use alacritty_terminal::term::color::COUNT as COLORS;
use alacritty_terminal::term::{MIN_COLUMNS, MIN_SCREEN_LINES, Term, TermMode};
use alacritty_terminal::vte::ansi::{
    CharsetIndex, Color, CursorShape, CursorStyle, Handler, KeyboardModes,
    KeyboardModesApplyBehavior, NamedColor, Processor, Rgb, StandardCharset, TabulationClearMode,
};
use nyris_protocol::term::MAX_LINK;
use nyris_protocol::v1::{ColorOverride, TerminalGrid, TerminalSnapshot, TitleEntry};
use prost::Message;

pub use nyris_protocol::v1::{Row, StyleRun, TerminalCursor as Cursor};

/// Une grille : lignes visibles (de haut en bas), historique (de la plus récente à la plus ancienne),
/// curseur et curseur sauvegardé (DECSC).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    pub rows: Vec<Row>,
    pub scrollback: Vec<Row>,
    pub cursor: Cursor,
    pub saved_cursor: Cursor,
}

/// État complet d'un émulateur. L'écran alternatif est toujours présent (son curseur sauvegardé survit
/// d'une session alt à l'autre) ; il est actif si `modes` contient `ALT_SCREEN`.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub cols: u16,
    pub rows: u16,
    pub primary: Grid,
    pub alt: Grid,
    /// `TermMode` d'alacritty.
    pub modes: u32,
    /// Lignes `[début, fin)`.
    pub scroll_region: (u16, u16),
    pub tabs: Vec<u16>,
    /// Jeu actif : 0–3 pour G0–G3.
    pub charset: u8,
    /// 0 bloc, 1 souligné, 2 barre, 3 bloc creux, 4 caché.
    pub cursor_shape: u8,
    pub cursor_blinking: bool,
    /// Forme posée par le programme (DECSCUSR) ; faux : défaut de la configuration.
    pub cursor_style_set: bool,
    pub title: Option<String>,
    pub title_stack: Vec<Option<String>>,
    /// Couleurs posées par l'application (OSC 4, 10, 11…) : index alacritty, par ordre croissant.
    pub colors: Vec<(u16, [u8; 3])>,
    /// Lignes d'historique gardées au plus par l'écran primaire ; 0 : aucune.
    pub scrollback_limit: u32,
    /// Piles des modes du protocole clavier kitty (du bas vers le haut) : écran courant, autre écran.
    pub keyboard_modes: Vec<u8>,
    pub inactive_keyboard_modes: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("instantané illisible : {0}")]
    Decode(#[from] prost::DecodeError),
    #[error("instantané incohérent : {0}")]
    Invalid(&'static str),
}

/// Plafond des dimensions de l'émulateur (et du décodage : un point de reprise lu sur disque n'est pas
/// sûr) ; au-delà, un client hostile ferait allouer des milliards de cellules.
pub(crate) const MAX_DIM: u16 = 1000;
/// Titres tronqués à l'instantané et au décodage : vte ne borne pas un OSC. Le `Term` vendu borne
/// aussi le titre vivant à 1 Kio (`third_party/alacritty_terminal/PATCHES.md`).
const MAX_TITLE: usize = 1024;
/// Profondeur de la pile des titres, la même que celle du `Term` vendu.
const MAX_TITLE_STACK: usize = 64;
/// Profondeur des piles des modes kitty, la même que celle du `Term`.
const MAX_KEYBOARD_STACK: usize = 4096;

impl Snapshot {
    pub fn encode(&self) -> Vec<u8> {
        let grid = |g: &Grid| TerminalGrid {
            rows: g.rows.clone(),
            scrollback: g.scrollback.clone(),
            cursor: Some(g.cursor),
            saved_cursor: Some(g.saved_cursor),
        };
        TerminalSnapshot {
            cols: self.cols.into(),
            rows: self.rows.into(),
            primary: Some(grid(&self.primary)),
            alt: Some(grid(&self.alt)),
            modes: self.modes,
            scroll_top: self.scroll_region.0.into(),
            scroll_bottom: self.scroll_region.1.into(),
            tabs: self.tabs.iter().map(|&t| t.into()).collect(),
            charset: self.charset.into(),
            cursor_shape: self.cursor_shape.into(),
            cursor_blinking: self.cursor_blinking,
            cursor_style_set: self.cursor_style_set,
            title: self.title.clone(),
            title_stack: self
                .title_stack
                .iter()
                .map(|t| TitleEntry { title: t.clone() })
                .collect(),
            colors: self
                .colors
                .iter()
                .map(|&(index, [r, g, b])| ColorOverride {
                    index: index.into(),
                    rgb: u32::from_be_bytes([0, r, g, b]),
                })
                .collect(),
            scrollback_limit: Some(self.scrollback_limit),
            keyboard_modes: self.keyboard_modes.iter().map(|&m| m.into()).collect(),
            inactive_keyboard_modes: self
                .inactive_keyboard_modes
                .iter()
                .map(|&m| m.into())
                .collect(),
        }
        .encode_to_vec()
    }

    /// Décode un instantané. Seuls des octets illisibles ou des dimensions impossibles sont refusés ;
    /// tout le reste est ramené dans la grille (curseurs, tabulations, région, jeu, forme), pour qu'un
    /// point de reprise abîmé ne fasse jamais perdre le terminal. Un instantané décodé se restaure sans
    /// panique.
    pub fn decode(bytes: &[u8]) -> Result<Snapshot, SnapshotError> {
        use SnapshotError::Invalid;
        let p = TerminalSnapshot::decode(bytes)?;
        let dim = |v: u32, min: usize| {
            (min as u32..=MAX_DIM.into())
                .contains(&v)
                .then_some(v as u16)
        };
        let cols = dim(p.cols, MIN_COLUMNS).ok_or(Invalid("nombre de colonnes"))?;
        let rows = dim(p.rows, MIN_SCREEN_LINES).ok_or(Invalid("nombre de lignes"))?;
        let clamp = |mut c: Cursor| {
            c.line = c.line.min(u32::from(rows) - 1);
            c.col = c.col.min(u32::from(cols) - 1);
            c
        };
        let grid = |g: Option<TerminalGrid>| {
            let g = g.unwrap_or_default();
            Grid {
                rows: g.rows,
                scrollback: g.scrollback,
                cursor: clamp(g.cursor.unwrap_or_default()),
                saved_cursor: clamp(g.saved_cursor.unwrap_or_default()),
            }
        };
        // Région vide `rows..rows` : alacritty la produit (DECSTBM au-delà de l'écran), on la garde.
        let (top, bottom) = (p.scroll_top, p.scroll_bottom);
        let region_ok = (top < bottom && bottom <= p.rows) || (top == p.rows && bottom == p.rows);
        // Les entrées les plus récentes, drapeaux connus seulement (5 bits).
        let stack = |s: &[u32]| -> Vec<u8> {
            s[s.len().saturating_sub(MAX_KEYBOARD_STACK)..]
                .iter()
                .map(|&m| (m & 0x1f) as u8)
                .collect()
        };
        let scroll_region = if region_ok {
            (top as u16, bottom as u16)
        } else {
            (0, rows)
        };
        Ok(Snapshot {
            cols,
            rows,
            primary: grid(p.primary),
            alt: grid(p.alt),
            modes: p.modes,
            scroll_region,
            tabs: p
                .tabs
                .iter()
                .filter(|&&t| t < p.cols)
                .map(|&t| t as u16)
                .collect(),
            charset: p.charset.min(3) as u8,
            cursor_shape: p.cursor_shape.min(4) as u8,
            cursor_blinking: p.cursor_blinking,
            // Instantané antérieur au bit : une forme autre que le défaut (bloc fixe) a été posée.
            cursor_style_set: p.cursor_style_set || p.cursor_shape != 0 || p.cursor_blinking,
            title: p.title.as_deref().map(truncate),
            // Les entrées les plus récentes, comme la pile du `Term`.
            title_stack: p.title_stack[p.title_stack.len().saturating_sub(MAX_TITLE_STACK)..]
                .iter()
                .map(|t| t.title.as_deref().map(truncate))
                .collect(),
            // Un index hors palette ferait paniquer la restauration.
            colors: p
                .colors
                .iter()
                .filter(|c| c.index < COLORS as u32)
                .map(|c| {
                    let [_, r, g, b] = c.rgb.to_be_bytes();
                    (c.index as u16, [r, g, b])
                })
                .collect(),
            // Absente (point de reprise antérieur) : la limite par défaut.
            scrollback_limit: p
                .scrollback_limit
                .unwrap_or(crate::DEFAULT_SCROLLBACK as u32),
            keyboard_modes: stack(&p.keyboard_modes),
            inactive_keyboard_modes: stack(&p.inactive_keyboard_modes),
        })
    }

    /// L'encodage découpé en morceaux d'au plus `max` octets, à recoller avant `decode`.
    pub fn chunks(&self, max: usize) -> Vec<Vec<u8>> {
        self.encode()
            .chunks(max.max(1))
            .map(<[u8]>::to_vec)
            .collect()
    }
}

/// Forme (index de `Snapshot::cursor_shape`), clignotement du curseur, et vrai si le programme les a
/// posés.
pub(crate) fn cursor_style<T>(term: &Term<T>) -> (u8, bool, bool) {
    let style = term.cursor_style();
    let shape = SHAPES.iter().position(|&s| s == style.shape).unwrap_or(0);
    (shape as u8, style.blinking, term.cursor_style_set())
}

/// Couleurs posées par l'application, par index croissant.
pub(crate) fn color_overrides<T>(term: &Term<T>) -> Vec<(u16, [u8; 3])> {
    (0..COLORS)
        .filter_map(|i| term.colors()[i].map(|Rgb { r, g, b }| (i as u16, [r, g, b])))
        .collect()
}

/// `scrollback` : la limite d'historique de l'émulateur, qu'alacritty ne dit pas.
pub(crate) fn capture<T>(term: &Term<T>, scrollback: usize) -> Snapshot {
    let alt = term.mode().contains(TermMode::ALT_SCREEN);
    let (primary, alt_grid) = if alt {
        (term.inactive_grid(), term.grid())
    } else {
        (term.grid(), term.inactive_grid())
    };
    let style = term.cursor_style();
    let region = term.scroll_region();
    let (keyboard_modes, inactive_keyboard_modes) = term.keyboard_mode_stacks();
    Snapshot {
        cols: term.columns() as u16,
        rows: term.screen_lines() as u16,
        primary: grid_of(primary),
        alt: grid_of(alt_grid),
        modes: term.mode().bits(),
        scroll_region: (region.start.0 as u16, region.end.0 as u16),
        tabs: term.tab_stops().into_iter().map(|t| t as u16).collect(),
        charset: CHARSETS
            .iter()
            .position(|&c| c == term.active_charset())
            .unwrap_or(0) as u8,
        cursor_shape: SHAPES.iter().position(|&s| s == style.shape).unwrap_or(0) as u8,
        cursor_blinking: style.blinking,
        cursor_style_set: term.cursor_style_set(),
        title: term.title().map(truncate),
        title_stack: term
            .title_stack()
            .iter()
            .map(|t| t.as_deref().map(truncate))
            .collect(),
        colors: color_overrides(term),
        scrollback_limit: u32::try_from(scrollback).unwrap_or(u32::MAX),
        keyboard_modes,
        inactive_keyboard_modes,
    }
}

/// Modes rétablis par leur séquence (marche, arrêt). `ALT_SCREEN` passe par `swap_alt`.
const MODES: &[(TermMode, &str, &str)] = &[
    (TermMode::SHOW_CURSOR, "\x1b[?25h", "\x1b[?25l"),
    (TermMode::APP_CURSOR, "\x1b[?1h", "\x1b[?1l"),
    (TermMode::APP_KEYPAD, "\x1b=", "\x1b>"),
    (TermMode::MOUSE_REPORT_CLICK, "\x1b[?1000h", "\x1b[?1000l"),
    (TermMode::MOUSE_DRAG, "\x1b[?1002h", "\x1b[?1002l"),
    (TermMode::MOUSE_MOTION, "\x1b[?1003h", "\x1b[?1003l"),
    (TermMode::FOCUS_IN_OUT, "\x1b[?1004h", "\x1b[?1004l"),
    (TermMode::UTF8_MOUSE, "\x1b[?1005h", "\x1b[?1005l"),
    (TermMode::SGR_MOUSE, "\x1b[?1006h", "\x1b[?1006l"),
    (TermMode::ALTERNATE_SCROLL, "\x1b[?1007h", "\x1b[?1007l"),
    (TermMode::URGENCY_HINTS, "\x1b[?1042h", "\x1b[?1042l"),
    (TermMode::BRACKETED_PASTE, "\x1b[?2004h", "\x1b[?2004l"),
    (TermMode::LINE_WRAP, "\x1b[?7h", "\x1b[?7l"),
    (TermMode::ORIGIN, "\x1b[?6h", "\x1b[?6l"),
    (TermMode::INSERT, "\x1b[4h", "\x1b[4l"),
    (TermMode::LINE_FEED_NEW_LINE, "\x1b[20h", "\x1b[20l"),
];

/// Remet `snapshot` (issu de `capture` ou de `Snapshot::decode`) dans `term`, neuf et aux mêmes
/// dimensions. Les événements émis au passage (titres) sont à jeter.
pub(crate) fn apply<T: EventListener>(
    snapshot: &Snapshot,
    term: &mut Term<T>,
    parser: &mut Processor,
    scrollback: usize,
) {
    let mode = TermMode::from_bits_truncate(snapshot.modes);
    let mut seq = String::new();
    for &(m, on, off) in MODES {
        if mode.contains(m) != term.mode().contains(m) {
            seq += if mode.contains(m) { on } else { off };
        }
    }
    parser.advance(term, seq.as_bytes());
    let alt = mode.contains(TermMode::ALT_SCREEN);
    if alt {
        term.swap_alt();
    }
    // Après `swap_alt`, qui échange les deux piles.
    term.set_keyboard_mode_stacks(&snapshot.keyboard_modes, &snapshot.inactive_keyboard_modes);
    // Puis le mode lui-même : `CSI = flags u` le change sans toucher la pile.
    let kitty = (snapshot.modes / TermMode::DISAMBIGUATE_ESC_CODES.bits()) as u8;
    term.set_keyboard_mode(
        KeyboardModes::from_bits_truncate(kitty),
        KeyboardModesApplyBehavior::Replace,
    );

    term.clear_tabs(TabulationClearMode::All);
    for &t in &snapshot.tabs {
        term.grid_mut().cursor.point.column = Column(t.into());
        term.set_horizontal_tabstop();
    }
    // `rows..rows` se reconstruit en demandant une région hors de l'écran, qu'alacritty ramène au bord.
    let (top, bottom) = snapshot.scroll_region;
    let bottom = if top == bottom { top + 2 } else { bottom };
    term.set_scrolling_region(usize::from(top) + 1, Some(bottom.into()));
    term.set_active_charset(CHARSETS[usize::from(snapshot.charset)]);
    // `None` : le défaut de la configuration, comme un terminal où le programme n'a rien posé.
    let shape = SHAPES[usize::from(snapshot.cursor_shape)];
    term.set_cursor_style(snapshot.cursor_style_set.then_some(CursorStyle {
        shape,
        blinking: snapshot.cursor_blinking,
    }));
    for title in &snapshot.title_stack {
        term.set_title(title.clone());
        term.push_title();
    }
    term.set_title(snapshot.title.clone());
    for &(index, [r, g, b]) in &snapshot.colors {
        term.set_color(index.into(), Rgb { r, g, b });
    }

    // Grilles en dernier, curseurs compris : tout ce qui précède déplace le curseur. Écrire la grille
    // inactive directement évite `swap_alt`, qui écrase le curseur sauvegardé du primaire.
    let (active, inactive) = if alt {
        (&snapshot.alt, &snapshot.primary)
    } else {
        (&snapshot.primary, &snapshot.alt)
    };
    let (active_history, inactive_history) = if alt {
        (0, scrollback)
    } else {
        (scrollback, 0)
    };
    write_grid(term.grid_mut(), active, active_history);
    write_grid(term.inactive_grid_mut(), inactive, inactive_history);
}

// ponytail: titre exact jusqu'à 1 Kio, tronqué au-delà.
fn truncate(title: &str) -> String {
    let end = (0..=title.len().min(MAX_TITLE))
        .rev()
        .find(|&i| title.is_char_boundary(i))
        .unwrap_or(0);
    title[..end].to_owned()
}

fn grid_of(g: &TermGrid<Cell>) -> Grid {
    Grid {
        rows: (0..g.screen_lines() as i32)
            .map(|l| encode_row(&g[Line(l)]))
            .collect(),
        scrollback: (0..g.history_size() as i32)
            .map(|i| encode_row(&g[Line(-1 - i)]))
            .collect(),
        cursor: cursor_of(&g.cursor),
        saved_cursor: cursor_of(&g.saved_cursor),
    }
}

/// Remplit une grille vierge ; garde au plus `max_history` lignes d'historique, les plus récentes.
fn write_grid(g: &mut TermGrid<Cell>, s: &Grid, max_history: usize) {
    let lines = g.screen_lines();
    let history = s.scrollback.len().min(max_history);
    g.scroll_up(&(Line(0)..Line(lines as i32)), history);
    for (l, row) in s.rows.iter().take(lines).enumerate() {
        decode_row(row, &mut g[Line(l as i32)]);
    }
    for (i, row) in s.scrollback.iter().take(history).enumerate() {
        decode_row(row, &mut g[Line(-1 - i as i32)]);
    }
    g.cursor = cursor_from(&s.cursor);
    g.saved_cursor = cursor_from(&s.saved_cursor);
}

/// Bits de largeur, portés par `StyleRun::widths` (index = genre de la cellule).
const WIDTH_KINDS: [Flags; 4] = [
    Flags::empty(),
    Flags::WIDE_CHAR,
    Flags::WIDE_CHAR_SPACER,
    Flags::LEADING_WIDE_CHAR_SPACER,
];
/// Au-delà, les caractères de largeur nulle d'une cellule sont perdus : borne la taille d'une ligne
/// encodée (instantanés, images, historique). `widths` en porterait 63.
const MAX_ZEROWIDTH: usize = 15;

/// Encode une ligne en suites de styles ; les cellules vides de fin sont omises.
pub(crate) fn encode_row(row: &TermRow<Cell>) -> Row {
    let cols = row.len();
    let wrapped = cols > 0 && row[Column(cols - 1)].flags.contains(Flags::WRAPLINE);
    // WRAPLINE de la dernière colonne passe par `wrapped` ; ailleurs (après un redimensionnement sans
    // reflow, une insertion…) il reste dans les drapeaux.
    let flags_at = |c: usize| {
        let flags = row[Column(c)].flags;
        if c + 1 == cols {
            flags - Flags::WRAPLINE
        } else {
            flags
        }
    };
    let blank = |c: usize| {
        let cell = &row[Column(c)];
        cell.c == ' '
            && cell.fg == Color::Named(NamedColor::Foreground)
            && cell.bg == Color::Named(NamedColor::Background)
            && flags_at(c).is_empty()
            && cell.zerowidth().is_none_or(<[char]>::is_empty)
            && cell.underline_color().is_none()
            && cell.hyperlink().is_none()
    };
    let len = (0..cols).rposition(|c| !blank(c)).map_or(0, |c| c + 1);
    let width_flags = WIDTH_KINDS.iter().fold(Flags::empty(), |a, &f| a | f);
    let mut runs: Vec<StyleRun> = Vec::new();
    let mut links: Vec<String> = Vec::new();
    for (c, cell) in (0..len).map(|c| (c, &row[Column(c)])) {
        let (fg, bg) = (pack(cell.fg), pack(cell.bg));
        let flags = u32::from((flags_at(c) - width_flags).bits());
        let underline = cell.underline_color().map(pack);
        // Cible trop longue : la cellule n'a pas de lien.
        // Même cible que la cellule précédente (le cas courant) : son index, sans parcourir `links`.
        let prev = runs.last().and_then(|r| r.link);
        let link = cell
            .hyperlink()
            .filter(|h| h.uri().len() <= MAX_LINK)
            .map(|h| {
                let uri = h.uri();
                match prev.filter(|&i| links[i as usize] == uri) {
                    Some(i) => i,
                    None => match links.iter().position(|u| u == uri) {
                        Some(i) => i as u32,
                        None => {
                            links.push(uri.to_owned());
                            links.len() as u32 - 1
                        }
                    },
                }
            });
        let same = |r: &StyleRun| {
            (r.fg, r.bg, r.flags, r.underline, r.link) == (fg, bg, flags, underline, link)
        };
        if !runs.last().is_some_and(same) {
            runs.push(StyleRun {
                fg,
                bg,
                flags,
                underline,
                link,
                ..StyleRun::default()
            });
        }
        let run = runs.last_mut().expect("suite poussée ci-dessus");
        let zerowidth = cell.zerowidth().unwrap_or(&[]);
        let zerowidth = &zerowidth[..zerowidth.len().min(MAX_ZEROWIDTH)];
        let kind = WIDTH_KINDS
            .iter()
            .rposition(|&f| cell.flags.contains(f))
            .unwrap_or(0);
        run.text.push(cell.c);
        run.text.extend(zerowidth);
        run.widths.push(kind as u8 | (zerowidth.len() as u8) << 2);
    }
    for run in &mut runs {
        if run.widths.iter().all(|&w| w == 0) {
            run.widths.clear();
        }
    }
    Row {
        runs,
        wrapped,
        links,
    }
}

/// Écrit une ligne encodée dans une ligne vierge ; une ligne mal formée est tronquée, sans panique.
fn decode_row(row: &Row, dst: &mut TermRow<Cell>) {
    let cols = dst.len();
    let mut col = 0;
    for run in &row.runs {
        let flags = Flags::from_bits_truncate(run.flags as u16);
        let (fg, bg) = (unpack(run.fg), unpack(run.bg));
        // Une cible par suite, partagée par ses cellules, comme entre `ESC ] 8 ; ; uri ST` et
        // `ESC ] 8 ; ; ST`. Index hors de `links`, cible trop longue : pas de lien.
        let link = run
            .link
            .and_then(|i| row.links.get(i as usize))
            .filter(|u| u.len() <= MAX_LINK)
            .map(|u| Hyperlink::new(None::<String>, u.clone()));
        let mut chars = run.text.chars();
        let mut widths = run.widths.iter().copied();
        while col < cols {
            let width = if run.widths.is_empty() {
                Some(0)
            } else {
                widths.next()
            };
            let (Some(width), Some(c)) = (width, chars.next()) else {
                break;
            };
            let mut cell = Cell {
                c,
                fg,
                bg,
                flags: flags | WIDTH_KINDS[usize::from(width & 3)],
                extra: None,
            };
            for z in chars.by_ref().take(usize::from(width >> 2)) {
                cell.push_zerowidth(z);
            }
            if let Some(u) = run.underline {
                cell.set_underline_color(Some(unpack(u)));
            }
            if link.is_some() {
                cell.set_hyperlink(link.clone());
            }
            dst[Column(col)] = cell;
            col += 1;
        }
    }
    if row.wrapped && cols > 0 {
        dst[Column(cols - 1)].flags.insert(Flags::WRAPLINE);
    }
}

const CHARSETS: [CharsetIndex; 4] = [
    CharsetIndex::G0,
    CharsetIndex::G1,
    CharsetIndex::G2,
    CharsetIndex::G3,
];
const SHAPES: [CursorShape; 5] = [
    CursorShape::Block,
    CursorShape::Underline,
    CursorShape::Beam,
    CursorShape::HollowBlock,
    CursorShape::Hidden,
];

pub(crate) fn cursor_of(c: &TermCursor<Cell>) -> Cursor {
    let t = &c.template;
    Cursor {
        line: c.point.line.0 as u32,
        col: c.point.column.0 as u32,
        fg: pack(t.fg),
        bg: pack(t.bg),
        flags: t.flags.bits().into(),
        underline: t.underline_color().map(pack),
        charsets: (0..4)
            .filter(|&i| c.charsets[CHARSETS[i]] == StandardCharset::SpecialCharacterAndLineDrawing)
            .fold(0, |m, i| m | 1 << i),
        wrap_pending: c.input_needs_wrap,
    }
}

fn cursor_from(c: &Cursor) -> TermCursor<Cell> {
    let mut cursor: TermCursor<Cell> = TermCursor {
        point: Point::new(Line(c.line as i32), Column(c.col as usize)),
        input_needs_wrap: c.wrap_pending,
        ..TermCursor::default()
    };
    let t = &mut cursor.template;
    (t.fg, t.bg, t.flags) = (
        unpack(c.fg),
        unpack(c.bg),
        Flags::from_bits_truncate(c.flags as u16),
    );
    t.set_underline_color(c.underline.map(unpack));
    for (i, &index) in CHARSETS.iter().enumerate() {
        if c.charsets & 1 << i != 0 {
            cursor.charsets[index] = StandardCharset::SpecialCharacterAndLineDrawing;
        }
    }
    cursor
}

const NAMED: [NamedColor; 29] = {
    use NamedColor::*;
    [
        Black,
        Red,
        Green,
        Yellow,
        Blue,
        Magenta,
        Cyan,
        White,
        BrightBlack,
        BrightRed,
        BrightGreen,
        BrightYellow,
        BrightBlue,
        BrightMagenta,
        BrightCyan,
        BrightWhite,
        Foreground,
        Background,
        Cursor,
        DimBlack,
        DimRed,
        DimGreen,
        DimYellow,
        DimBlue,
        DimMagenta,
        DimCyan,
        DimWhite,
        BrightForeground,
        DimForeground,
    ]
};

/// Couleur empaquetée (voir `terminal.proto`).
fn pack(c: Color) -> u32 {
    match c {
        Color::Named(n) => n as u32,
        Color::Indexed(i) => 1 << 24 | u32::from(i),
        Color::Spec(Rgb { r, g, b }) => {
            2 << 24 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
        }
    }
}

fn unpack(v: u32) -> Color {
    let p = v & 0xff_ffff;
    match v >> 24 {
        1 => Color::Indexed(p as u8),
        2 => Color::Spec(Rgb {
            r: (p >> 16) as u8,
            g: (p >> 8) as u8,
            b: p as u8,
        }),
        _ => Color::Named(
            NAMED
                .into_iter()
                .find(|&n| n as u32 == p)
                .unwrap_or(NamedColor::Foreground),
        ),
    }
}
