//! L'émulateur : un `Term` d'alacritty, son analyseur et les réponses à écrire dans le PTY.

use std::mem;
use std::ops::Range;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Line;
use alacritty_terminal::term::{Config, MIN_COLUMNS, MIN_SCREEN_LINES, Osc52, Term, TermMode};
use alacritty_terminal::vte::ansi::{NamedColor, Processor, Rgb};

use crate::snapshot::{self, Cursor, MAX_DIM, Row, Snapshot};

/// Délai d'une mise à jour synchronisée (`?2026h`) avant d'appliquer les octets retenus, comme xterm.
pub const SYNC_TIMEOUT: Duration = Duration::from_secs(1);
/// Délai que `vte` 0.15 arme à chaque `?2026h` (`SYNC_UPDATE_TIMEOUT`, privé).
const VTE_SYNC_TIMEOUT: Duration = Duration::from_millis(150);

/// Historique par défaut, en lignes (alacritty en garde 10 000).
pub const DEFAULT_SCROLLBACK: usize = 5000;

/// Texte d'une écriture OSC 52 au plus, en octets : 96 Kio, soit 128 Kio de base64 (valeur d'Orca,
/// `src/shared/terminal/clipboard/osc52-clipboard.ts`, MIT). Au-delà, l'écriture est jetée.
pub const OSC52_MAX: usize = 96 * 1024;

/// Réglages d'un émulateur, fixés à sa création ou à sa restauration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmulatorOptions {
    /// Limite d'historique de l'écran primaire, en lignes.
    pub scrollback: usize,
    /// Écritures OSC 52 dans le presse-papiers acceptées (les lectures ne sont jamais servies).
    pub allow_osc52: bool,
    /// `\r\n` reçu sur une ligne pleine, retour à la ligne en attente : rangée repliée, pas coupée.
    /// ConPTY coupe ainsi les lignes longues qu'il repeint ; vrai pour ses terminaux seulement.
    pub join_crlf_at_margin: bool,
}

impl Default for EmulatorOptions {
    fn default() -> Self {
        EmulatorOptions {
            scrollback: DEFAULT_SCROLLBACK,
            allow_osc52: true,
            join_crlf_at_margin: false,
        }
    }
}

/// Couleurs annoncées aux applications qui interrogent le terminal (OSC 10/11) : celles du client pilote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplyPalette {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
}

/// One Dark, tant qu'aucun client ne s'est attaché.
impl Default for ReplyPalette {
    fn default() -> Self {
        ReplyPalette {
            foreground: [0xab, 0xb2, 0xbf],
            background: [0x28, 0x2c, 0x34],
        }
    }
}

/// Événements du `Term` qui appellent une réponse, dans l'ordre. Partagés par `Arc<Mutex>` : l'émulateur
/// doit rester `Send` (un thread par terminal).
#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<Event>>>);

impl Events {
    fn take(&self) -> Vec<Event> {
        mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl EventListener for Events {
    fn send_event(&self, event: Event) {
        if matches!(
            event,
            Event::PtyWrite(_)
                | Event::ColorRequest(..)
                | Event::TextAreaSizeRequest(_)
                | Event::Bell
                | Event::ClipboardStore(..)
        ) {
            self.0.lock().unwrap_or_else(|e| e.into_inner()).push(event);
        }
    }
}

struct Size(usize, usize);

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.1
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn columns(&self) -> usize {
        self.0
    }
}

/// Dimensions bornées : sous les minimums d'alacritty il panique, au-delà de `MAX_DIM` un client
/// ferait allouer des milliards de cellules (et l'instantané ne se décoderait plus).
fn size(cols: u16, rows: u16) -> Size {
    let max = usize::from(MAX_DIM);
    Size(
        usize::from(cols).clamp(MIN_COLUMNS, max),
        usize::from(rows).clamp(MIN_SCREEN_LINES, max),
    )
}

const FOREGROUND: usize = NamedColor::Foreground as usize;
const BACKGROUND: usize = NamedColor::Background as usize;

pub struct Emulator {
    term: Term<Events>,
    parser: Processor,
    events: Events,
    replies: Vec<u8>,
    palette: ReplyPalette,
    cell: (u16, u16),
    bell: bool,
    /// Dernière écriture OSC 52 pas encore prise.
    clipboard: Option<String>,
    /// Limite d'historique de l'écran primaire.
    scrollback: usize,
}

const _: () = {
    const fn send<T: Send>() {}
    send::<Emulator>();
};

impl Emulator {
    pub fn new(cols: u16, rows: u16, scrollback: usize) -> Emulator {
        let opts = EmulatorOptions {
            scrollback,
            ..EmulatorOptions::default()
        };
        Emulator::with_options(cols, rows, &opts)
    }

    pub fn with_options(cols: u16, rows: u16, opts: &EmulatorOptions) -> Emulator {
        let events = Events::default();
        let scrollback = opts.scrollback;
        let config = Config {
            scrolling_history: scrollback,
            // Lecture (`?`) jamais servie : un programme ne lit pas le presse-papiers de
            // l'utilisateur.
            osc52: if opts.allow_osc52 {
                Osc52::OnlyCopy
            } else {
                Osc52::Disabled
            },
            // Protocole clavier kitty : `CSI > u`, `CSI < u`, `CSI = u`, `CSI ? u` servis ; l'app
            // encode les touches d'après les bits du mode (`nyris_protocol::term::modes`).
            kitty_keyboard: true,
            join_crlf_at_margin: opts.join_crlf_at_margin,
            ..Config::default()
        };
        Emulator {
            term: Term::new(config, &size(cols, rows), events.clone()),
            parser: Processor::new(),
            events,
            replies: Vec::new(),
            palette: ReplyPalette::default(),
            cell: (8, 17),
            bell: false,
            clipboard: None,
            scrollback,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
        self.collect_replies();
    }

    /// Analyseur au repos (aucune séquence ni caractère UTF-8 entamé) et aucune mise à jour
    /// synchronisée (`?2026h`) qui retient des octets : l'instantané dit alors tout, et la suite du flux
    /// se rejoue exactement dessus (point de reprise puis journal du démon).
    pub fn at_safe_point(&self) -> bool {
        self.parser.is_ground() && !self.sync_pending()
    }

    /// Mise à jour synchronisée en cours : les octets sont retenus, l'écran n'avance pas.
    fn sync_pending(&self) -> bool {
        self.parser.sync_timeout().sync_timeout().is_some()
    }

    /// Échéance de la mise à jour synchronisée en cours : 1 s après le dernier `?2026h`, comme xterm
    /// (`flush_sync` à appeler alors) ; `None` s'il n'y en a pas.
    pub fn sync_deadline(&self) -> Option<Instant> {
        // vte arme son délai (150 ms) à chaque `?2026h`.
        let vte = self.parser.sync_timeout().sync_timeout()?;
        Some(vte + SYNC_TIMEOUT - VTE_SYNC_TIMEOUT)
    }

    /// Termine la mise à jour synchronisée en cours et applique les octets retenus, comme xterm à
    /// l'expiration de son délai (personne n'appelle `stop_sync` sinon : l'écran resterait figé).
    pub fn flush_sync(&mut self) {
        if self.sync_pending() {
            self.parser.stop_sync(&mut self.term);
            self.collect_replies();
        }
    }

    /// Amène l'émulateur à un point sûr : fin de la mise à jour synchronisée, puis CAN (`0x18`), qui
    /// abandonne toute séquence entamée comme si le programme l'avait envoyé. Pour un flux qui n'offre
    /// jamais de point sûr (OSC sans fin) : le journal resterait sans borne.
    pub fn force_safe_point(&mut self) {
        self.flush_sync();
        if !self.parser.is_ground() {
            self.feed(b"\x18");
        }
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.term.resize(size(cols, rows));
    }

    /// Réponses aux requêtes (DA, DSR, OSC 10/11, `CSI 14t`…), dans l'ordre, à écrire dans le PTY.
    pub fn take_replies(&mut self) -> Vec<u8> {
        mem::take(&mut self.replies)
    }

    pub fn set_reply_palette(&mut self, palette: ReplyPalette) {
        self.palette = palette;
    }

    /// Taille d'une cellule en pixels, pour `CSI 14t`.
    pub fn set_cell_size(&mut self, width: u16, height: u16) {
        self.cell = (width, height);
    }

    /// L'état de l'analyseur (séquence entamée, mise à jour synchronisée en attente) n'est pas dans
    /// l'instantané : pour reprendre le flux dessus, le prendre à un point sûr (`at_safe_point`).
    pub fn snapshot(&self) -> Snapshot {
        snapshot::capture(&self.term, self.scrollback)
    }

    /// Reconstruit un émulateur depuis `snapshot()` ou `Snapshot::decode`, sans rien répondre.
    pub fn restore(snapshot: &Snapshot, scrollback: usize) -> Emulator {
        let opts = EmulatorOptions {
            scrollback,
            ..EmulatorOptions::default()
        };
        Emulator::restore_with_options(snapshot, &opts)
    }

    /// Comme [`Emulator::restore`], avec tous les réglages.
    pub fn restore_with_options(snapshot: &Snapshot, opts: &EmulatorOptions) -> Emulator {
        let mut emu = Emulator::with_options(snapshot.cols, snapshot.rows, opts);
        snapshot::apply(snapshot, &mut emu.term, &mut emu.parser, opts.scrollback);
        emu.events.take();
        emu
    }

    pub fn visible_rows(&self) -> Vec<Row> {
        let grid = self.term.grid();
        (0..grid.screen_lines() as i32)
            .map(|l| snapshot::encode_row(&grid[Line(l)]))
            .collect()
    }

    /// Lignes d'historique de l'écran actif ; index 0 = la ligne juste au-dessus de l'écran.
    pub fn scrollback_rows(&self, range: Range<usize>) -> Vec<Row> {
        let grid = self.term.grid();
        let end = range.end.min(grid.history_size());
        (range.start.min(end)..end)
            .map(|i| snapshot::encode_row(&grid[Line(-1 - i as i32)]))
            .collect()
    }

    /// Vrai si une sonnerie (BEL) a retenti depuis le dernier appel.
    pub fn take_bell(&mut self) -> bool {
        mem::take(&mut self.bell)
    }

    /// Dernière écriture OSC 52 (presse-papiers ou sélection) depuis le dernier appel.
    pub fn take_clipboard(&mut self) -> Option<String> {
        self.clipboard.take()
    }

    /// `(colonnes, lignes)`.
    pub fn size(&self) -> (u16, u16) {
        (self.term.columns() as u16, self.term.screen_lines() as u16)
    }

    /// Curseur de l'écran actif.
    pub fn cursor(&self) -> Cursor {
        snapshot::cursor_of(&self.term.grid().cursor)
    }

    /// Vide les piles des modes du protocole clavier kitty (écran courant et autre écran) et le mode
    /// courant : un programme tombé sans les retirer ne les laisse pas au shell relancé.
    pub fn reset_keyboard_modes(&mut self) {
        self.term.set_keyboard_mode_stacks(&[], &[]);
    }

    /// `TermMode` d'alacritty.
    pub fn modes(&self) -> u32 {
        self.term.mode().bits()
    }

    /// Forme (0 bloc, 1 souligné, 2 barre, 3 bloc creux, 4 caché), clignotement du curseur, et vrai si
    /// le programme les a posés (DECSCUSR) plutôt que de suivre le défaut.
    pub fn cursor_style(&self) -> (u8, bool, bool) {
        snapshot::cursor_style(&self.term)
    }

    /// Lignes d'historique de l'écran actif.
    pub fn history_size(&self) -> usize {
        self.term.grid().history_size()
    }

    /// Limite d'historique de l'écran primaire (l'alternatif n'en a pas).
    pub fn scrollback_limit(&self) -> usize {
        self.scrollback
    }

    /// Lignes entrées dans l'historique de l'écran actif depuis sa création, historique plein compris
    /// (les plus anciennes en sont alors sorties) ; toujours 0 sur l'écran alternatif, sans historique.
    pub fn lines_pushed(&self) -> u64 {
        self.term.grid().history_pushed()
    }

    /// Couleurs posées par l'application (OSC 4, 10, 11…) : index alacritty, par ordre croissant.
    pub fn color_overrides(&self) -> Vec<(u16, [u8; 3])> {
        snapshot::color_overrides(&self.term)
    }

    pub fn title(&self) -> Option<&str> {
        self.term.title()
    }

    pub fn alt_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    /// Le `Term` lui-même, pour les tests (oracle de comparaison).
    #[doc(hidden)]
    pub fn term(&self) -> &Term<impl EventListener> {
        &self.term
    }

    fn collect_replies(&mut self) {
        for event in self.events.take() {
            match event {
                Event::PtyWrite(text) => self.replies.extend_from_slice(text.as_bytes()),
                Event::ColorRequest(index, format) => {
                    // Couleur posée par l'application (OSC 10/11 avec valeur), sinon la palette.
                    // ponytail: OSC 4 et 12 sans couleur posée restent muets ; palette complète au besoin.
                    let palette = match index {
                        FOREGROUND => Some(self.palette.foreground),
                        BACKGROUND => Some(self.palette.background),
                        _ => None,
                    };
                    let palette = palette.map(|[r, g, b]| Rgb { r, g, b });
                    if let Some(color) = self.term.colors()[index].or(palette) {
                        self.replies.extend_from_slice(format(color).as_bytes());
                    }
                }
                Event::TextAreaSizeRequest(format) => {
                    let (cols, rows) =
                        (self.term.columns() as u16, self.term.screen_lines() as u16);
                    // alacritty multiplie en u16 : borner la cellule pour ne jamais déborder.
                    let size = WindowSize {
                        num_lines: rows,
                        num_cols: cols,
                        cell_width: self.cell.0.min(u16::MAX / cols),
                        cell_height: self.cell.1.min(u16::MAX / rows),
                    };
                    self.replies.extend_from_slice(format(size).as_bytes());
                }
                Event::Bell => self.bell = true,
                // Jamais le texte au journal (ni l'`Event` en `Debug`, qui le contient). La
                // dernière écriture du bloc l'emporte, même jetée : celle d'avant n'est pas
                // ressortie.
                Event::ClipboardStore(_, text) if text.len() > OSC52_MAX => {
                    tracing::warn!(len = text.len(), "écriture OSC 52 trop grande : jetée");
                    self.clipboard = None;
                }
                Event::ClipboardStore(_, text) => self.clipboard = Some(text),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` fois « A » en base64 (`n` multiple de 3, plus un « A » si `extra`).
    fn a_base64(n: usize, extra: bool) -> String {
        "QUFB".repeat(n / 3) + if extra { "QQ==" } else { "" }
    }

    /// OSC 52 écrit : capté par défaut, la dernière écriture d'un bloc seulement, une fois ; base64
    /// invalide ignoré.
    #[test]
    fn osc52_store_captured() {
        let mut emu = Emulator::new(80, 24, DEFAULT_SCROLLBACK);
        emu.feed(b"\x1b]52;c;aGVsbG8=\x07");
        assert_eq!(emu.take_clipboard().as_deref(), Some("hello"));
        assert_eq!(emu.take_clipboard(), None);
        emu.feed(b"\x1b]52;c;dW4=\x07\x1b]52;p;ZGV1eA==\x1b\\");
        assert_eq!(emu.take_clipboard().as_deref(), Some("deux"));
        emu.feed(b"\x1b]52;c;!!pas du base64!!\x07");
        assert_eq!(emu.take_clipboard(), None);
        assert!(emu.take_replies().is_empty());
    }

    /// Plus de 96 Kio de texte (128 Kio de base64) : jeté ; 96 Kio pile : gardé.
    #[test]
    fn osc52_over_cap_dropped() {
        let mut emu = Emulator::new(80, 24, DEFAULT_SCROLLBACK);
        let at_cap = format!("\x1b]52;c;{}\x07", a_base64(OSC52_MAX, false));
        emu.feed(at_cap.as_bytes());
        assert_eq!(emu.take_clipboard().map(|t| t.len()), Some(OSC52_MAX));
        let over = format!("\x1b]52;c;{}\x07", a_base64(OSC52_MAX, true));
        emu.feed(over.as_bytes());
        assert_eq!(emu.take_clipboard(), None);
        // Dans un même bloc, la dernière écriture l'emporte, même jetée.
        emu.feed(format!("\x1b]52;c;aGVsbG8=\x07{over}").as_bytes());
        assert_eq!(emu.take_clipboard(), None);
    }

    /// Lecture (`?`) : jamais servie, ni réponse ni écriture ; réglage coupé : écriture ignorée.
    #[test]
    fn osc52_query_ignored() {
        let mut emu = Emulator::new(80, 24, DEFAULT_SCROLLBACK);
        emu.feed(b"\x1b]52;c;?\x07\x1b]52;p;?\x1b\\");
        assert!(emu.take_replies().is_empty());
        assert_eq!(emu.take_clipboard(), None);
        let off = EmulatorOptions {
            allow_osc52: false,
            ..EmulatorOptions::default()
        };
        let mut emu = Emulator::with_options(80, 24, &off);
        emu.feed(b"\x1b]52;c;aGVsbG8=\x07");
        assert_eq!(emu.take_clipboard(), None);
    }

    /// Restauration depuis un instantané : options appliquées, rien en attente.
    #[test]
    fn restore_with_options_keeps_them() {
        let snapshot = Emulator::new(80, 24, DEFAULT_SCROLLBACK).snapshot();
        let off = EmulatorOptions {
            scrollback: 7,
            allow_osc52: false,
            join_crlf_at_margin: true,
        };
        let mut emu = Emulator::restore_with_options(&snapshot, &off);
        assert_eq!(emu.scrollback_limit(), 7);
        emu.feed(b"\x1b]52;c;aGVsbG8=\x07");
        assert_eq!(emu.take_clipboard(), None);
        emu.feed(&[b'a'; 80]);
        emu.feed(b"\r\nb");
        assert!(emu.visible_rows()[0].wrapped);
        assert_eq!(EmulatorOptions::default().scrollback, DEFAULT_SCROLLBACK);
    }

    /// Shell relancé : aucun mode kitty laissé par le programme d'avant, dans aucun des deux écrans.
    #[test]
    fn reset_keyboard_modes_clears_both_stacks() {
        let mut emu = Emulator::new(80, 24, DEFAULT_SCROLLBACK);
        emu.feed(b"\x1b[>1u\x1b[?1049h\x1b[>11u\x1b[?1049l\x1b[=3u");
        emu.reset_keyboard_modes();
        assert_eq!(emu.term().keyboard_mode_stacks(), (vec![], vec![]));
        assert_eq!(emu.modes() & TermMode::KITTY_KEYBOARD_PROTOCOL.bits(), 0);
    }
}
