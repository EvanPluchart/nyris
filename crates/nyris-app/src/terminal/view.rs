//! Vue d'un terminal : modèle d'écran nourri par le lien, focus, taille envoyée au démon, palette du
//! thème de l'app et bandeau de sortie.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, Bounds, ClipboardEntry, ClipboardItem, Context, EntityInputHandler,
    EventEmitter, ExternalPaths, FocusHandle, Font, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, KeyUpEvent, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Render, ScrollEvent, Styled, Subscription, Task, UTF16Selection,
    Window, div, font,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme, Sizable as _, Theme, h_flex};
use nyris_protocol::term::modes;
use nyris_protocol::v1;
use nyris_runtime::client::TerminalUpdate;

use super::clipboard::{paste_bytes, quote_paths, save_pasted_image};
use super::element::{A11yRow, LineInput, TerminalElement, italic_fonts};
use super::header::{AgentBar, Bell, Rename};
use super::hyperlink::{self, LinkHit, LinkMenu, link_at};
use super::keys::{KeyEncodeCtx, KeyEventKind, committed_bytes, encode};
use super::link::{INBOUND_CAPACITY, Inbound, Link, Outbound};
use super::metrics::{CellMetrics, cell_metrics, pick_family};
use super::model::{FrameEffect, ScreenModel};
use super::mouse::{
    MouseAction, MouseMode, ReportButton, ScrollAccumulator, autoscroll_lines, cell_at,
    encode_mouse, mouse_mode, side_at,
};
use super::quick_commands::menu_commands;
use super::search::SearchBar;
use super::selection::{GridPoint, MarkMove, Selection, SelectionKind, Side, mark_move};
use super::theme::{Rgb, TermPalette, TermThemes, effective_cursor, term_palette};
use crate::menus::show_toast;
use crate::settings::TerminalSettings;

/// Pourquoi un envoi (`send_bracketed`) n'est pas parti.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SendRefused {
    /// Mode sélection : aucune frappe n'atteint le shell.
    MarkMode,
    /// Le programme n'a pas demandé le collage encadré (mode 2004).
    NotBracketed,
    /// Connexion perdue : rien ne peut partir.
    Offline,
    /// Écran du programme pas encore connu (relié, relancé, sorti) : son mode 2004 non plus.
    NotReady,
    /// Programme terminé.
    Exited,
}

/// Un redimensionnement au plus par période.
const RESIZE_DEBOUNCE: Duration = Duration::from_millis(50);
const BLINK: Duration = Duration::from_millis(530);
/// Lignes par cran de molette (Orca) : défilement local, avec Alt, et quand le programme la reçoit.
const SCROLL_SENSITIVITY: f32 = 1.15;
const FAST_SCROLL_SENSITIVITY: f32 = 5.0;
const APP_SCROLL_SENSITIVITY: f32 = 1.0;
/// Copie de « Tout sélectionner » sur un historique incomplet : pages demandées au plus (500 lignes
/// chacune, bornées aussi par la limite d'historique), puis délai au terme duquel ce qui est chargé
/// part au presse-papiers.
const COPY_ALL_PAGES: u32 = 10;
const COPY_ALL_TIMEOUT: Duration = Duration::from_secs(2);
/// Glissé de sélection hors de la grille : un pas de défilement par période.
const AUTOSCROLL_EVERY: Duration = Duration::from_millis(50);

/// Ce que la vue dit à son espace de travail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    /// Un clic a donné le focus à ce panneau : il devient le panneau actif.
    Focused,
    /// Le démon ne connaît plus ce terminal : le panneau se ferme.
    Forgotten,
    /// Renommage validé : titre choisi, ou `None` pour le retirer.
    Renamed(Option<String>),
    /// Survolé, focus qui suit la souris : il veut le focus si aucun champ de texte ne l'a.
    Hovered,
    /// Commande rapide d'invite (J6b) : un onglet d'agent dans la zone du panneau.
    LaunchAgent(v1::AgentLaunch),
    /// Bouton du bandeau d'agent (J6b) : la requête du démon pour ce terminal.
    Banner(super::header::BannerAction),
}

/// Avis « presse-papiers rempli » au plus une fois par intervalle, « copie ignorée » par panneau.
const COPY_TOAST_EVERY: Duration = Duration::from_secs(2);
const IGNORED_TOAST_EVERY: Duration = Duration::from_secs(10);

pub struct TerminalView {
    pub terminal_id: String,
    /// Espace du démon dont le panneau fait partie (`""` : hors projet, flottant) : ses commandes
    /// rapides de projet.
    pub workspace_id: String,
    pub model: ScreenModel,
    pub cwd: Option<String>,
    /// Titre choisi pour ce panneau (disposition), posé par l'espace de travail.
    pub pane_title: Option<String>,
    /// L'arbre a au moins deux panneaux : l'en-tête se montre.
    pub multi_pane: bool,
    /// Sa zone a une barre d'onglets : le panneau peut en sortir en onglet (pas le flottant).
    pub tabbed: bool,
    /// Panneau agrandi (zoom de son onglet) : son menu propose « Revenir ».
    pub zoomed: bool,
    /// Appui partagé de sa zone (`DragState::pressed`) : l'en-tête y écrit l'origine de son
    /// glisser ; `None` hors d'une zone, sans glisser.
    pub(crate) drag_press: Option<crate::tab_drag::Pressed>,
    pub(super) rename: Option<Rename>,
    pub(super) bell: Bell,
    /// Bandeau d'agent et lancement en attente de ce terminal (J6b), lus d'`AgentStates`.
    pub(super) agent_bar: AgentBar,
    /// `None` : connexion perdue, l'écran reste affiché jusqu'à la réattache.
    link: Option<Link>,
    focus_handle: FocusHandle,
    /// Fenêtre de la vue : le presse-papiers d'un programme ne s'écrit que si elle est active.
    window: AnyWindowHandle,
    /// Derniers avis du presse-papiers écrit par un programme : rempli, ignoré (`program_copy`).
    copy_toast: Option<Instant>,
    ignored_toast: Option<Instant>,
    pub(super) focused: bool,
    pub(super) settings: TerminalSettings,
    pub(super) metrics: CellMetrics,
    pub(super) font: Font,
    /// Italique et gras italique de `font` (`element::italic_fonts`).
    pub(super) italic_fonts: [Font; 2],
    pub(super) palette: Arc<TermPalette>,
    /// Lignes affichées à la dernière image, par révision : une ligne qui défile garde la sienne.
    /// Vidé quand palette, police ou couleurs du programme changent.
    pub(super) line_cache: HashMap<u64, LineInput>,
    /// Texte des lignes affichées pour le lecteur d'écran, par révision.
    pub(super) a11y_rows: HashMap<u64, A11yRow>,
    /// Ligne du curseur pour le lecteur d'écran, et sa clé (colonnes, révisions de ses rangées).
    pub(super) a11y_cursor_line: Option<((u16, Vec<u64>), String)>,
    /// Grille mesurée par l'élément, et la dernière envoyée au démon.
    measured: Option<(u16, u16)>,
    sent: Option<(u16, u16)>,
    resize_timer: Option<Task<()>>,
    pub(super) blink_on: bool,
    blink_task: Option<Task<()>>,
    /// Pré-édition de l'IME (touche morte, composition) : affichée au curseur, jamais envoyée.
    pub(super) marked: Option<String>,
    /// Touches dont l'appui est parti au shell : seul leur relâchement y part (protocole kitty), pas
    /// celui d'un raccourci de l'app ou d'une touche pressée ailleurs.
    pressed: HashSet<String>,
    /// Relance demandée, pas encore acceptée : Entrée va au shell (derrière la relance, dans la
    /// file), pas en seconde relance.
    relaunching: bool,
    /// Dernière relance refusée, ou shell jamais démarré : affiché dans le bandeau.
    relaunch_error: Option<String>,
    /// Flux fini, réattache en cours (`Inbound::Reattaching`) jusqu'à l'instantané neuf : bandeau
    /// « reconnexion », comme sans lien.
    reattaching: bool,
    /// Un instantané est arrivé : `model.modes` est celui du programme.
    synced: bool,
    /// Attentes de `when_synced`.
    on_synced: Vec<SyncedFn>,
    /// Envois en route (`send_bracketed`), par marque : leur suite à l'accusé (`Inbound::Delivered`).
    delivering: std::collections::HashMap<u64, DoneFn>,
    next_mark: u64,
    pub(crate) selection: Option<Selection>,
    /// Mode marque (`TerminalSelectMode`) : cellule de la marque, partie du curseur du shell. Les
    /// touches sont au mode, rien ne part au shell ; l'ancre est celle de `selection`.
    pub(crate) marking: Option<GridPoint>,
    /// Glissé de sélection commencé dans cette vue.
    selecting: bool,
    /// Glissé de sélection hors de la grille, en hauteur : la vue défile tant qu'il y reste.
    autoscroll: Option<Autoscroll>,
    /// Bouton dont l'appui est parti au programme : son relâché suivra, même hors de la vue.
    reported: Option<ReportButton>,
    /// Dernière cellule rapportée en mouvement : un rapport par cellule, pas par pixel.
    last_motion: Option<(u16, u16)>,
    scroll: ScrollAccumulator,
    /// Copie en attente de l'historique manquant (« Tout sélectionner », sélection passée dans un
    /// historique pas encore rechargé).
    pending_copy: Option<PendingCopy>,
    /// Barre de recherche, créée à la première ouverture (requête et bascules gardées fermée).
    pub(super) search: Option<SearchBar>,
    /// Pointeur sur la grille : position et coin de l'élément (le lien survolé s'en déduit).
    mouse_pos: Option<(Point<Pixels>, Point<Pixels>)>,
    /// Lien sous le pointeur ; souligné, main et clic qui ouvre seulement avec ⌘ (Ctrl ailleurs).
    pub(super) hover: Option<LinkHit>,
    /// Clic simple sur un lien : sa cible, sa cellule et la place du menu d'actions, qui s'ouvre
    /// au relâché dans la même cellule, sans rien de sélectionné.
    pending_link: Option<(String, (u16, u16), Bounds<Pixels>)>,
    pub(super) link_menu: Option<LinkMenu>,
    pub(super) menu_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
    _inbound: Task<()>,
    #[cfg(test)]
    pub painted_lines: Vec<gpui::SharedString>,
    /// Couleur du premier passage de texte de chaque ligne peinte.
    #[cfg(test)]
    pub painted_fg: Vec<Option<gpui::Hsla>>,
    /// Colonnes surlignées par ligne peinte.
    #[cfg(test)]
    pub painted_selection: Vec<(usize, Range<u16>)>,
    /// Soulignés peints par l'élément : genre, colonnes de début et de fin.
    #[cfg(test)]
    pub painted_underlines: Vec<(super::theme::UnderlineKind, u16, u16)>,
    /// Rangées (et lignes du curseur) dont le texte du lecteur d'écran a été recalculé.
    #[cfg(test)]
    pub a11y_rows_built: usize,
    /// Pointeur posé au dernier rendu.
    #[cfg(test)]
    pub painted_pointer: Option<gpui::CursorStyle>,
    /// Appuis de souris reçus par la vue, tout bouton.
    #[cfg(test)]
    pub mouse_downs: usize,
    /// Marque peinte : ligne affichée, colonne, couleur.
    #[cfg(test)]
    pub painted_mark: Option<(usize, u16, gpui::Hsla)>,
    /// Correspondances peintes : ligne affichée, colonnes, active.
    #[cfg(test)]
    pub painted_matches: Vec<(usize, Range<u16>, bool)>,
}

impl EventEmitter<TerminalEvent> for TerminalView {}

type SyncedFn = Box<dyn FnOnce(&mut TerminalView, &mut Context<TerminalView>)>;
type DoneFn = Box<dyn FnOnce(bool, &mut App)>;

/// Dernière position du glissé hors de la grille, et la tâche qui fait défiler.
struct Autoscroll {
    pos: Point<Pixels>,
    origin: Point<Pixels>,
    _task: Task<()>,
}

/// Pages demandées par la copie en cours ; sa tâche la termine au terme du délai. `all` : « Tout
/// sélectionner » (ce qui est chargé part quand même) ; sinon `selection`, celle du moment de la
/// copie (suivie au fil des images, pas des gestes de l'utilisateur), entière ou rien.
struct PendingCopy {
    all: bool,
    selection: Option<Selection>,
    pages: u32,
    _deadline: Task<()>,
}

fn pack(c: Rgb) -> u32 {
    u32::from_be_bytes([0, c[0], c[1], c[2]])
}

fn terminal_font(settings: &TerminalSettings, cx: &App) -> Font {
    let names = cx.text_system().all_font_names();
    let mut f = font(pick_family(&names, settings.font_family.as_deref()));
    f.weight = FontWeight::MEDIUM;
    f
}

/// Cellule mesurée sur la police, `FALLBACK` si une mesure manque.
fn measure(f: &Font, settings: &TerminalSettings, window: &Window) -> CellMetrics {
    let ts = window.text_system();
    let id = ts.resolve_font(f);
    let size = gpui::px(settings.font_size);
    ts.advance(id, size, 'm')
        .ok()
        .and_then(|adv| {
            cell_metrics(
                adv.width.into(),
                ts.ascent(id, size).into(),
                ts.descent(id, size).into(),
                settings.line_height,
                window.scale_factor(),
            )
        })
        .unwrap_or(CellMetrics::FALLBACK)
}

impl TerminalView {
    pub fn new(
        terminal_id: String,
        link: Link,
        settings: &TerminalSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let font = terminal_font(settings, cx);
        let metrics = measure(&font, settings, window);
        Self::with_metrics(terminal_id, link, settings, font, metrics, window, cx)
    }

    /// `new` avec une police et une cellule données (les tests injectent la cellule : leur système de
    /// texte est factice).
    pub(super) fn with_metrics(
        terminal_id: String,
        link: Link,
        settings: &TerminalSettings,
        font: Font,
        metrics: CellMetrics,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let mut subscriptions = vec![
            cx.on_focus_in(&focus_handle, window, |v, _, cx| v.focus_in(cx)),
            cx.on_focus_out(&focus_handle, window, |v, _, _, cx| v.focus_out(cx)),
            cx.observe_global::<Theme>(|v, cx| v.theme_changed(cx)),
            // Fichier de `terminal-themes/` changé : la palette choisie a pu changer.
            cx.observe_global::<TermThemes>(|v, cx| v.theme_changed(cx)),
        ];
        subscriptions.extend(AgentBar::watch(cx));
        let inbound = listen(&link, cx);
        let mut view = Self {
            terminal_id,
            workspace_id: String::new(),
            model: ScreenModel::from_snapshot(&v1::TerminalSnapshot::default()),
            cwd: None,
            pane_title: None,
            multi_pane: false,
            tabbed: false,
            zoomed: false,
            drag_press: None,
            rename: None,
            bell: Bell::default(),
            agent_bar: AgentBar::default(),
            link: Some(link),
            focus_handle,
            window: window.window_handle(),
            copy_toast: None,
            ignored_toast: None,
            focused: false,
            settings: settings.clone(),
            metrics,
            italic_fonts: italic_fonts(&font, cx),
            font,
            palette: term_palette(settings, cx),
            line_cache: HashMap::new(),
            a11y_rows: HashMap::new(),
            a11y_cursor_line: None,
            measured: None,
            sent: None,
            resize_timer: None,
            blink_on: true,
            blink_task: None,
            marked: None,
            pressed: HashSet::new(),
            relaunching: false,
            relaunch_error: None,
            reattaching: false,
            synced: false,
            on_synced: Vec::new(),
            delivering: Default::default(),
            next_mark: 0,
            selection: None,
            marking: None,
            selecting: false,
            autoscroll: None,
            reported: None,
            last_motion: None,
            scroll: ScrollAccumulator::default(),
            pending_copy: None,
            search: None,
            mouse_pos: None,
            hover: None,
            pending_link: None,
            link_menu: None,
            menu_focus: cx.focus_handle(),
            _subscriptions: subscriptions,
            _inbound: inbound,
            #[cfg(test)]
            painted_lines: Vec::new(),
            #[cfg(test)]
            painted_fg: Vec::new(),
            #[cfg(test)]
            painted_selection: Vec::new(),
            #[cfg(test)]
            painted_underlines: Vec::new(),
            #[cfg(test)]
            a11y_rows_built: 0,
            #[cfg(test)]
            painted_pointer: None,
            #[cfg(test)]
            mouse_downs: 0,
            #[cfg(test)]
            painted_mark: None,
            #[cfg(test)]
            painted_matches: Vec::new(),
        };
        view.agent_changed(cx);
        view
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Nouveau lien (reconnexion) ou aucun (connexion perdue : écran gardé). Chaque panneau renvoie
    /// sa taille, par le même délai que les autres ; le panneau focalisé, sa palette.
    pub fn relink(&mut self, link: Option<Link>, cx: &mut Context<Self>) {
        self._inbound = link.as_ref().map_or(Task::ready(()), |l| listen(l, cx));
        let attached = link.is_some();
        self.link = link;
        // Une relance en route est partie avec l'ancien lien : Entrée la redemandera.
        self.relaunching = false;
        // Sans lien, le bandeau « reconnexion » vient de l'absence de lien ; avec, il part.
        self.reattaching = false;
        // Écran à relire : le mode 2004 de l'ancien lien ne vaut plus.
        self.synced = false;
        // Les envois en route sont partis (ou non) avec l'ancien lien : aucun accusé ne viendra.
        self.undelivered(cx);
        if attached {
            self.sent = None;
            self.schedule_resize(cx);
            if self.focused {
                self.out(Outbound::ClientInfo(self.client_info()));
            }
        }
        self.search_relinked();
        cx.notify();
    }

    pub fn is_linked(&self) -> bool {
        self.link.is_some()
    }

    /// Relance demandée, pas encore aboutie : le lien attend déjà le shell.
    pub fn is_relaunching(&self) -> bool {
        self.relaunching
    }

    /// Grille de la vue : mesurée, sinon celle de l'écran reçu.
    pub fn grid_size(&self) -> (u16, u16) {
        self.measured.unwrap_or((self.model.cols, self.model.lines))
    }

    /// Octets tapés : la vue revient en bas, le curseur se rallume.
    pub fn send(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        // Mode marque : aucune frappe n'atteint le shell, d'où qu'elle vienne (texte, IME, collage).
        if self.marking.is_some() {
            return;
        }
        if self.link.is_none() {
            offline_hint(cx);
            return;
        }
        self.model.scroll_to_bottom();
        self.out(Outbound::Input(bytes));
        self.restart_blink(cx);
        cx.notify();
    }

    /// Texte d'un envoi (notes, sélection d'un diff) : collé encadré, en un seul envoi, sans Entrée.
    /// Refusé en mode sélection, sans lien, écran pas encore relu (relié, relancé, sorti), ou si le programme n'a pas demandé le collage encadré
    /// (mode 2004 du dernier instantané) : un texte non fiable n'est jamais tapé nu. `paste_bytes`
    /// retire de `text` les marqueurs du collage et tout caractère de contrôle (fins de ligne en `\r`
    /// à l'intérieur du collage).
    pub(crate) fn send_bracketed(
        &mut self,
        text: &str,
        done: impl FnOnce(bool, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Result<(), SendRefused> {
        if self.marking.is_some() {
            return Err(SendRefused::MarkMode);
        }
        if self.link.is_none() {
            return Err(SendRefused::Offline);
        }
        if self.model.exited.is_some() {
            return Err(SendRefused::Exited);
        }
        if !self.synced || self.reattaching || self.relaunching {
            return Err(SendRefused::NotReady);
        }
        if self.model.modes & modes::BRACKETED_PASTE == 0 {
            return Err(SendRefused::NotBracketed);
        }
        self.send(paste_bytes(text, true), cx);
        // Livré à l'accusé des octets d'avant la marque, jamais à la mise en file.
        self.next_mark += 1;
        self.delivering.insert(self.next_mark, Box::new(done));
        self.out(Outbound::Mark(self.next_mark));
        Ok(())
    }

    /// Envois en route finis en échec : lien changé ou terminal oublié.
    fn undelivered(&mut self, cx: &mut Context<Self>) {
        for (_, done) in std::mem::take(&mut self.delivering) {
            done(false, cx);
        }
    }

    /// Écran connu : `model.modes` est celui du programme ; les attentes de `when_synced` partent.
    fn mark_synced(&mut self, cx: &mut Context<Self>) {
        self.synced = true;
        for f in std::mem::take(&mut self.on_synced) {
            f(self, cx);
        }
    }

    /// `f` dès que l'écran du démon est connu (premier instantané reçu, pas de réattache en cours) :
    /// tout de suite s'il l'est. Lâchée avant, la vue lâche `f`.
    pub(crate) fn when_synced(
        &mut self,
        f: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.synced && !self.reattaching {
            f(self, cx);
        } else {
            self.on_synced.push(Box::new(f));
        }
    }

    /// Texte sélectionné ; `None` sans sélection.
    pub fn selected_text(&self) -> Option<String> {
        let text = self.selection.as_ref()?.text(&self.model);
        (!text.is_empty()).then_some(text)
    }

    /// Sélection au presse-papiers ; sans sélection, rien (pas de `^C` non plus). Historique
    /// incomplet (remis à zéro par un redimensionnement, l'écran alterné, une rafale) : les pages
    /// manquantes d'abord, sans bloquer l'interface, puis une seule écriture. Une copie plus récente
    /// remplace celle en attente.
    pub fn copy(&mut self, cx: &mut Context<Self>) {
        // Copie du mode marque : il se quitte, la sélection reste (la copie en attente en garde une
        // copie).
        self.leave_mark(cx);
        self.pending_copy = None;
        let all = matches!(&self.selection, Some(s) if s.kind == SelectionKind::All);
        let ready = if all {
            self.link.is_none() || self.model.history_complete()
        } else {
            self.selection_loaded(self.selection.as_ref())
        };
        if ready {
            self.write_selection(cx);
            return;
        }
        let deadline = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPY_ALL_TIMEOUT).await;
            this.update(cx, |v, cx| v.finish_copy(cx)).ok();
        });
        self.pending_copy = Some(PendingCopy {
            all,
            selection: self.selection.clone().filter(|_| !all),
            pages: 0,
            _deadline: deadline,
        });
        self.copy_more(cx);
    }

    /// Les lignes de `selection` sont toutes chargées (vrai sans sélection).
    fn selection_loaded(&self, selection: Option<&Selection>) -> bool {
        let top = selection
            .and_then(|s| s.span(&self.model))
            .map_or(0, |span| span.start.line);
        -top <= self.model.loaded_history() as i64
    }

    fn write_selection(&self, cx: &mut App) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Copie en cours : page d'historique suivante, ou fin (ce qu'il lui faut est chargé,
    /// historique complet ou en échec, `COPY_ALL_PAGES` demandées, plus de lien). Une requête déjà en
    /// vol (défilement) fera suivre à sa réponse.
    fn copy_more(&mut self, cx: &mut Context<Self>) {
        let Some(job) = &self.pending_copy else {
            return;
        };
        let loaded = !job.all && self.selection_loaded(job.selection.as_ref());
        if loaded
            || self.link.is_none()
            || self.model.history_complete()
            || self.model.history_failed()
            || job.pages >= COPY_ALL_PAGES
        {
            self.finish_copy(cx);
            return;
        }
        if let Some(fetch) = self.model.fetch_more() {
            if let Some(job) = &mut self.pending_copy {
                job.pages += 1;
            }
            self.out(Outbound::Scrollback(fetch));
        }
    }

    /// Fin de la copie en attente. « Tout sélectionner » : tout ce qui est chargé, même si une remise
    /// à zéro a effacé la sélection entre-temps, avec un avis si l'historique n'a pas pu être chargé
    /// en entier. Une sélection : son texte si toutes ses lignes sont chargées ; sinon rien n'est
    /// écrit (jamais de lignes vides à la place du texte), un avis le dit.
    fn finish_copy(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.pending_copy.take() else {
            return;
        };
        if !job.all {
            let selection = job.selection.as_ref();
            let text = selection
                .filter(|s| self.selection_loaded(Some(s)))
                .map(|s| s.text(&self.model))
                .filter(|t| !t.is_empty());
            match text {
                Some(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
                None => {
                    struct NotCopied;
                    show_toast(
                        Notification::warning("L'historique n'a pas pu être rechargé.")
                            .title("Sélection non copiée")
                            .id::<NotCopied>(),
                        cx,
                    );
                }
            }
            return;
        }
        let top = GridPoint::new(-(self.model.loaded_history() as i64), 0);
        let text = Selection::new(top, SelectionKind::All).text(&self.model);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        if !self.model.history_complete() {
            struct Incomplete;
            show_toast(
                Notification::warning("Seules les lignes chargées sont au presse-papiers.")
                    .title("Historique incomplet copié")
                    .id::<Incomplete>(),
                cx,
            );
        }
    }

    /// Presse-papiers écrit par un programme (OSC 52) : seulement si ce panneau a le focus dans une
    /// fenêtre active, avec un avis discret (un par `COPY_TOAST_EVERY` au plus) ; sinon jeté, avec
    /// un avis par `IGNORED_TOAST_EVERY` au plus. Un panneau en arrière-plan ne remplace jamais en
    /// silence ce que l'utilisateur a copié.
    fn program_copy(&mut self, text: String, cx: &mut Context<Self>) {
        let focus = self.focus_handle.clone();
        // Fenêtre déjà prise (jamais ici : appelé par la tâche du lien) : traitée comme inactive.
        let focused = self
            .window
            .update(cx, |_, window, _| {
                window.is_window_active() && focus.is_focused(window)
            })
            .unwrap_or(false);
        let now = cx.background_executor().now();
        let due = |last: Option<Instant>, every| last.is_none_or(|at| now >= at + every);
        if focused {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            if due(self.copy_toast, COPY_TOAST_EVERY) {
                self.copy_toast = Some(now);
                show_toast(
                    Notification::info("Presse-papiers rempli par le terminal"),
                    cx,
                );
            }
        } else if due(self.ignored_toast, IGNORED_TOAST_EVERY) {
            self.ignored_toast = Some(now);
            show_toast(
                Notification::warning("Copie du terminal ignorée (terminal sans le focus)"),
                cx,
            );
        }
    }

    /// Presse-papiers → file d'entrée, en un bloc (la file le découpe en morceaux de 64 KiB, sans
    /// frappe intercalée) ; encadré en mode collage, sélection effacée, vue en bas.
    /// Une image sans texte : écrite dans un fichier temporaire (hors du fil de l'interface), son
    /// chemin collé.
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        // Fichiers copiés (Finder ajoute leur seul nom en texte, l'Explorateur aucun texte) :
        // comme un dépôt.
        let paths: Vec<PathBuf> = item
            .entries()
            .iter()
            .filter_map(|e| match e {
                ClipboardEntry::ExternalPaths(p) => Some(p.paths()),
                _ => None,
            })
            .flatten()
            .cloned()
            .collect();
        if !paths.is_empty() {
            self.paste_paths(&paths, cx);
            return;
        }
        if let Some(text) = item.text() {
            self.paste_text(&text, cx);
            return;
        }
        let image = item.entries().iter().find_map(|e| match e {
            ClipboardEntry::Image(image) => Some(image.clone()),
            _ => None,
        });
        let Some(image) = image else {
            return;
        };
        if self.refused_in_mark_mode("Collage ignoré (mode sélection)", cx) {
            return;
        }
        let saved = cx
            .background_executor()
            .spawn(async move { save_pasted_image(&image) });
        cx.spawn(async move |this, cx| {
            let saved = saved.await;
            this.update(cx, |v, cx| match saved {
                Ok(path) => v.paste_paths(&[path], cx),
                Err(e) => {
                    tracing::warn!("image collée non écrite : {e}");
                    struct NotPasted;
                    show_toast(
                        Notification::warning("Le fichier temporaire n'a pas pu être écrit.")
                            .title("Image non collée")
                            .id::<NotPasted>(),
                        cx,
                    );
                }
            })
            .ok();
        })
        .detach();
    }

    /// Chemins (fichiers déposés ou copiés, image collée) collés, cités pour le shell ; un avis si
    /// certains sont ignorés.
    fn paste_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let (text, skipped) = quote_paths(paths, cfg!(windows));
        if skipped > 0 {
            struct Skipped;
            show_toast(
                Notification::warning("Nom illisible ou avec un caractère risqué pour le shell.")
                    .title("Fichier ignoré")
                    .id::<Skipped>(),
                cx,
            );
        }
        if !text.is_empty() {
            self.paste_text(&text, cx);
        }
    }

    /// Texte collé (presse-papiers, sélection primaire) : un seul chemin, `paste_bytes`.
    fn paste_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.refused_in_mark_mode("Collage ignoré (mode sélection)", cx) {
            return;
        }
        let bracketed = self.model.modes & modes::BRACKETED_PASTE != 0;
        let bytes = paste_bytes(text, bracketed);
        if bytes.is_empty() {
            return;
        }
        if self.link.is_some() {
            self.selection = None;
        }
        self.send(bytes, cx);
    }

    /// Mode sélection (marque) : un collage ou une commande rapide est jeté, un avis le dit
    /// (`message`, remplacé, pas empilé).
    pub(super) fn refused_in_mark_mode(&self, message: &'static str, cx: &mut App) -> bool {
        if self.marking.is_none() {
            return false;
        }
        struct PasteIgnored;
        show_toast(Notification::warning(message).id::<PasteIgnored>(), cx);
        true
    }

    /// De la plus ancienne ligne chargée à la dernière ligne de l'écran (la sélection au clavier de
    /// J2b).
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.marking = None;
        let top = GridPoint::new(-(self.model.loaded_history() as i64), 0);
        self.selection = Some(Selection::new(top, SelectionKind::All));
        cx.notify();
    }

    /// Mode marque (Windows Terminal) : la marque part du curseur du shell, les flèches la
    /// déplacent, Maj étend la sélection (ancre et marque comprises), Entrée ou ⌘C copient et
    /// sortent, Échap sort. Déjà en mode marque : le quitte, sélection effacée.
    pub fn select_mode(&mut self, cx: &mut Context<Self>) {
        self.selection = None;
        if self.marking.is_some() {
            self.leave_mark(cx);
            return;
        }
        // Une pré-édition d'IME ne survivrait pas au mode : les touches ne lui vont plus.
        self.marked = None;
        let c = self.model.cursor;
        let col = u16::try_from(c.col).unwrap_or(u16::MAX);
        self.marking = Some(GridPoint::new(
            i64::from(c.line).min(i64::from(self.model.lines) - 1),
            col.min(self.model.cols.saturating_sub(1)),
        ));
        self.follow_mark(cx);
        cx.notify();
    }

    /// Sort du mode marque ; la sélection reste.
    fn leave_mark(&mut self, cx: &mut Context<Self>) {
        if self.marking.take().is_some() {
            cx.notify();
        }
    }

    /// Touche du mode marque (la propagation est déjà arrêtée : rien n'en part au shell).
    fn mark_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) {
        let m = ks.modifiers;
        let word = m.alt || m.control;
        let mv = match ks.key.as_str() {
            "enter" => {
                self.copy(cx);
                return;
            }
            "escape" => {
                self.selection = None;
                self.leave_mark(cx);
                return;
            }
            // ⌘← et ⌘→ : début et fin de rangée, comme au shell sous macOS.
            "left" if m.platform => MarkMove::LineStart,
            "right" if m.platform => MarkMove::LineEnd,
            "left" if word => MarkMove::WordLeft,
            "right" if word => MarkMove::WordRight,
            "left" => MarkMove::Left,
            "right" => MarkMove::Right,
            "up" => MarkMove::Up,
            "down" => MarkMove::Down,
            "home" => MarkMove::LineStart,
            "end" => MarkMove::LineEnd,
            "pageup" => MarkMove::PageUp,
            "pagedown" => MarkMove::PageDown,
            _ => return,
        };
        let Some(at) = self.marking else {
            return;
        };
        // Ancre : celle de la sélection en cours, sinon la marque avant ce déplacement.
        let anchor = self.selection.as_ref().map_or(at, Selection::anchor);
        self.marking = Some(mark_move(&self.model, at, mv));
        self.follow_mark(cx);
        self.selection = self
            .marking
            .filter(|_| m.shift)
            .map(|to| Selection::marked(anchor, to));
        cx.notify();
    }

    /// La vue suit la marque : elle défile d'autant que la marque en sort (page d'historique
    /// demandée au besoin). `scroll_lines` garde ses bornes, notamment sur un historique en échec :
    /// la vue s'arrête au sommet chargé et la marque y reste.
    fn follow_mark(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.marking else {
            return;
        };
        let (lines, offset) = (
            i64::from(self.model.lines),
            self.model.display_offset as i64,
        );
        let by = if at.line < -offset {
            -offset - at.line
        } else if at.line >= lines - offset {
            lines - offset - 1 - at.line
        } else {
            0
        };
        if by != 0 {
            let now = cx.background_executor().now();
            let by = by.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            if let Some(fetch) = self.model.scroll_lines(by, now) {
                self.out(Outbound::Scrollback(fetch));
            }
            let top = -(self.model.display_offset as i64);
            self.marking = Some(GridPoint::new(at.line.max(top), at.col));
        }
    }

    /// Efface écran et historique (`reset` : réinitialise le terminal), dans la file d'entrée : à sa
    /// place parmi les frappes.
    pub fn clear(&mut self, reset: bool, cx: &mut Context<Self>) {
        if self.link.is_none() {
            offline_hint(cx);
            return;
        }
        self.out(if reset {
            Outbound::Reset
        } else {
            Outbound::Clear
        });
    }

    pub fn set_exited(&mut self, code: Option<i32>, cx: &mut Context<Self>) {
        self.model.set_exited(code);
        self.relaunching = false;
        self.relaunch_error = None;
        cx.notify();
    }

    /// Shell jamais lancé (lancement refusé, ou différé sans suite) : bandeau, Entrée relance.
    pub fn set_start_failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.model.set_exited(None);
        self.relaunching = false;
        self.relaunch_error = Some(error);
        cx.notify();
    }

    /// Vivant d'après le démon (relancé par un autre client pendant une coupure) : bandeau retiré.
    pub fn set_alive(&mut self, cx: &mut Context<Self>) {
        // Nouveau programme, relancé ailleurs : son écran (et son mode 2004) reste à recevoir.
        if self.model.exited.is_some() {
            self.synced = false;
            self.model.modes &= !modes::BRACKETED_PASTE;
        }
        self.model.exited = None;
        self.relaunching = false;
        self.relaunch_error = None;
        cx.notify();
    }

    /// Police ou cellule changées : cellule remesurée, cache vidé, palette et cellule renvoyées.
    pub fn set_settings(
        &mut self,
        settings: TerminalSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.font = terminal_font(&settings, cx);
        self.italic_fonts = italic_fonts(&self.font, cx);
        self.metrics = measure(&self.font, &settings, window);
        self.settings = settings;
        // `terminal.theme_dark` / `theme_light` ont pu changer.
        self.palette = term_palette(&self.settings, cx);
        self.style_changed(cx);
    }

    pub(super) fn out(&self, msg: Outbound) {
        // Sans lien (connexion perdue) ou lien fini : rien à faire, l'écran est atténué.
        if let Some(link) = &self.link {
            let _ = link.tx.send(msg);
        }
    }

    /// Appelant : `cx.notify()` après une rafale.
    fn on_inbound(&mut self, msg: Inbound, cx: &mut Context<Self>) {
        match msg {
            Inbound::Update(TerminalUpdate::Snapshot(s)) => {
                // La sortie vient des événements du démon, pas de l'instantané.
                let exited = self.model.exited;
                self.model = ScreenModel::from_snapshot(&s);
                self.model.exited = exited;
                self.line_cache.clear();
                self.selection = None;
                // Lignes renumérotées : la sélection d'une copie en attente ne désigne plus rien.
                if let Some(job) = &mut self.pending_copy {
                    job.selection = None;
                }
                self.marking = None;
                self.reattaching = false;
                self.mark_synced(cx);
                // Lignes absolues inconnues jusqu'à la synchronisation : correspondances jetées.
                let reset = FrameEffect {
                    history_reset: true,
                    ..Default::default()
                };
                self.search_after_frame(&reset, cx);
            }
            Inbound::Update(TerminalUpdate::Frame(f)) => {
                // OSC 52 : le démon ne l'envoie qu'au client pilote, selon `terminal.allow_osc52`.
                if let Some(text) = &f.clipboard {
                    self.program_copy(text.clone(), cx);
                }
                // OSC 4/10/11 : les lignes inchangées se résolvent à nouveau.
                if f.colors_changed {
                    self.line_cache.clear();
                }
                let mut effect = self.model.apply_frame(&f);
                self.selection = self
                    .selection
                    .take()
                    .and_then(|sel| sel.after_frame(&effect, &self.model));
                // La marque suit les lignes comme la sélection ; l'historique remis à zéro la
                // retire (les numéros de ligne ne sont plus les siens).
                if effect.history_reset {
                    self.marking = None;
                }
                let (cols, lines) = (self.model.cols, i64::from(self.model.lines));
                let limit = -(self.model.history_limit() as i64);
                if let Some(m) = &mut self.marking {
                    m.line = (m.line - i64::from(effect.scrolled))
                        .max(limit)
                        .min(lines - 1);
                    m.col = m.col.min(cols.saturating_sub(1));
                }
                if let Some(fetch) = effect.fetch.take() {
                    self.out(Outbound::Scrollback(fetch));
                }
                // Copie en cours : sa sélection suit les lignes comme l'autre ; l'historique
                // remplacé se recharge aussitôt, pages recomptées.
                if let Some(job) = &mut self.pending_copy {
                    job.selection = job
                        .selection
                        .take()
                        .and_then(|sel| sel.after_frame(&effect, &self.model));
                    if effect.history_reset {
                        job.pages = 0;
                    }
                    self.copy_more(cx);
                }
                self.search_after_frame(&effect, cx);
                // Relancé : chaque image porte les modes entiers du nouveau programme, appliqués
                // ci-dessus avant que les envois attendus ne partent.
                if !self.synced && !self.relaunching && !self.reattaching {
                    self.mark_synced(cx);
                }
            }
            Inbound::Rows { ticket, rows } => {
                // ponytail: une réponse en avance sur nos images se redemande aussitôt ; la rafale
                // cesse à l'arrivée de l'image qui a défilé (8 ms au plus).
                if let Some(next) = self.model.apply_fetch(ticket, rows) {
                    self.out(Outbound::Scrollback(next));
                }
                self.follow_mark(cx);
                self.copy_more(cx);
                // Compteurs appris (`sync_request`) : la recherche en attente part.
                self.pump_search();
            }
            Inbound::RowsFailed { ticket } => {
                self.model
                    .fetch_failed(ticket, cx.background_executor().now());
                // La vue est revenue au sommet chargé : la marque aussi.
                self.follow_mark(cx);
                self.copy_more(cx);
                self.search_sync_failed(cx);
            }
            Inbound::Reattaching => {
                tracing::debug!("{} : réattache", self.terminal_id);
                self.reattaching = true;
            }
            Inbound::Forgotten => {
                tracing::info!("{} : oublié du démon", self.terminal_id);
                self.undelivered(cx);
                cx.emit(TerminalEvent::Forgotten);
            }
            Inbound::Relaunched => {
                self.model.exited = None;
                self.relaunching = false;
                self.relaunch_error = None;
            }
            Inbound::RelaunchFailed(error) => {
                self.relaunching = false;
                self.relaunch_error = error;
            }
            Inbound::Search(result) => self.search_result(result, cx),
            Inbound::Delivered { ticket, ok } => {
                if let Some(done) = self.delivering.remove(&ticket) {
                    done(ok, cx);
                }
            }
        }
    }

    /// Relance du shell terminé (Entrée ou bouton du bandeau).
    fn relaunch(&mut self, cx: &mut Context<Self>) {
        if self.relaunching {
            return;
        }
        if self.link.is_none() {
            offline_hint(cx);
            return;
        }
        self.relaunching = true;
        self.synced = false;
        // Le collage encadré de l'ancien programme ne vaut pas pour le suivant.
        self.model.modes &= !modes::BRACKETED_PASTE;
        self.out(Outbound::Relaunch);
    }

    /// Touches encodées pour le shell (propagation arrêtée : ni le texte ni l'IME ne la reçoivent
    /// une seconde fois) ; le reste continue vers le gestionnaire de texte.
    fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Touche d'un champ du panneau (barre de recherche) : elle lui revient, jamais au shell.
        if !self.focus_handle.is_focused(window) {
            return;
        }
        // Mode marque : toutes les touches sont à lui, ni le shell ni le texte n'en reçoivent.
        if self.marking.is_some() {
            cx.stop_propagation();
            self.mark_key(&e.keystroke, cx);
            return;
        }
        // Composition en cours : l'IME décide. AltGr (Windows) : un caractère, pas Ctrl+Alt.
        if self.marked.is_some() || e.prefer_character_input {
            return;
        }
        let ks = &e.keystroke;
        let m = ks.modifiers;
        // Entrée seule : Maj-Entrée (saut de ligne d'un agent) ne relance pas un shell sorti.
        if ks.key == "enter" && !m.modified() && self.model.exited.is_some() && !self.relaunching {
            cx.stop_propagation();
            self.relaunch(cx);
            return;
        }
        if m.shift && !(m.control || m.alt || m.platform) {
            let page = i32::from(self.model.lines.max(1));
            let now = cx.background_executor().now();
            let fetch = match ks.key.as_str() {
                "pageup" => Some(self.model.scroll_lines(page, now)),
                "pagedown" => Some(self.model.scroll_lines(-page, now)),
                "home" => Some(self.model.scroll_lines(i32::MAX, now)),
                "end" => {
                    self.model.scroll_to_bottom();
                    Some(None)
                }
                _ => None,
            };
            if let Some(fetch) = fetch {
                if let Some(fetch) = fetch {
                    self.out(Outbound::Scrollback(fetch));
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
        }
        let kind = if e.is_held {
            KeyEventKind::Repeat
        } else {
            KeyEventKind::Press
        };
        if let Some(bytes) = encode(ks, &self.key_ctx(), kind) {
            self.pressed.insert(ks.key.clone());
            self.send(bytes, cx);
            cx.stop_propagation();
        }
    }

    /// Relâchement (protocole kitty, `REPORT_EVENT_TYPES`) d'une touche dont l'appui est parti au
    /// shell ; mêmes gardes que `key_down`.
    fn key_up(&mut self, e: &KeyUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus_handle.is_focused(window) || self.marking.is_some() || self.marked.is_some()
        {
            return;
        }
        if !self.pressed.remove(&e.keystroke.key) {
            return;
        }
        if let Some(bytes) = encode(&e.keystroke, &self.key_ctx(), KeyEventKind::Release) {
            self.send(bytes, cx);
            cx.stop_propagation();
        }
    }

    fn key_ctx(&self) -> KeyEncodeCtx {
        KeyEncodeCtx {
            app_cursor: self.model.modes & modes::APP_CURSOR != 0,
            option_as_alt: self.settings.option_as_alt,
            macos: cfg!(target_os = "macos"),
            // Drapeaux kitty 1, 2, 4, 8, 16 : bits contigus à partir de `DISAMBIGUATE_ESC_CODES`.
            kitty: ((self.model.modes / modes::DISAMBIGUATE_ESC_CODES) & 0x1f) as u8,
        }
    }

    fn client_info(&self) -> v1::TerminalSetClientInfo {
        v1::TerminalSetClientInfo {
            foreground: pack(self.palette.fg),
            background: pack(self.palette.bg),
            cell_width: f32::from(self.metrics.width).round() as u32,
            cell_height: f32::from(self.metrics.height).round() as u32,
        }
    }

    fn theme_changed(&mut self, cx: &mut Context<Self>) {
        let palette = term_palette(&self.settings, cx);
        if !Arc::ptr_eq(&palette, &self.palette) {
            self.palette = palette;
            self.style_changed(cx);
        }
    }

    fn style_changed(&mut self, cx: &mut Context<Self>) {
        self.line_cache.clear();
        self.out(Outbound::ClientInfo(self.client_info()));
        cx.notify();
    }

    /// Focus gagné : la vue redevient pilote (sa taille repart, même inchangée, par le même délai
    /// que les autres), donne sa palette, et le programme qui le demande reçoit `\e[I`.
    fn focus_in(&mut self, cx: &mut Context<Self>) {
        self.focused = true;
        self.sent = None;
        self.schedule_resize(cx);
        self.out(Outbound::ClientInfo(self.client_info()));
        if self.model.modes & modes::FOCUS_IN_OUT != 0 {
            self.out(Outbound::Input(b"\x1b[I".to_vec()));
        }
        self.restart_blink(cx);
        cx.notify();
    }

    fn focus_out(&mut self, cx: &mut Context<Self>) {
        self.focused = false;
        // Pré-édition abandonnée : l'élément focalisé ensuite ne la terminera pas, et restée là elle
        // garderait les touches à l'IME au retour.
        self.marked = None;
        self.pressed.clear();
        // Glissé interrompu (autre fenêtre, raccourci) : plus de défilement ni d'extension.
        self.selecting = false;
        self.autoscroll = None;
        // Les touches ne vont plus à ce panneau : pas de mode caché dans un panneau sans focus.
        self.marking = None;
        if self.model.modes & modes::FOCUS_IN_OUT != 0 {
            self.out(Outbound::Input(b"\x1b[O".to_vec()));
        }
        self.restart_blink(cx);
        cx.notify();
    }

    /// Grille mesurée par l'élément (`None` : vue trop petite, rien à envoyer) ; une taille neuve part
    /// après le délai.
    pub(super) fn measured(&mut self, size: Option<(u16, u16)>, cx: &mut Context<Self>) {
        if self.measured != size {
            self.measured = size;
            self.schedule_resize(cx);
        }
    }

    /// Délai fixe depuis le premier changement, la dernière taille part à son terme : un `Resize`
    /// au plus par période, de chaque panneau visible (focalisé ou non), seulement s'il a changé.
    fn schedule_resize(&mut self, cx: &mut Context<Self>) {
        if self.resize_timer.is_some() {
            return;
        }
        self.resize_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESIZE_DEBOUNCE).await;
            this.update(cx, |v, _| {
                v.resize_timer = None;
                if let Some((cols, rows)) = v.measured.filter(|_| v.measured != v.sent) {
                    v.sent = v.measured;
                    v.out(Outbound::Resize(cols, rows));
                }
            })
            .ok();
        }));
    }

    fn restart_blink(&mut self, cx: &mut Context<Self>) {
        self.blink_on = true;
        if !self.focused {
            self.blink_task = None;
            return;
        }
        self.blink_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let alive = this.update(cx, |v, cx| {
                    if v.cursor_blinks() {
                        v.blink_on = !v.blink_on;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    fn cursor_blinks(&self) -> bool {
        let m = &self.model;
        effective_cursor(
            self.settings.cursor_style,
            self.settings.cursor_blink,
            m.cursor_shape,
            m.cursor_blinking,
            m.cursor_style_set,
        )
        .1
    }

    /// Clic n'importe où dans le panneau (grille ou bandeau), avant tout autre écouteur : il prend
    /// le focus et l'espace de travail l'apprend.
    fn click_focus(&mut self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.take_focus(window, cx);
    }

    /// Fichiers déposés sur le panneau : il prend le focus, puis les chemins sont collés.
    fn drop_paths(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        self.take_focus(window, cx);
        self.paste_paths(paths.paths(), cx);
    }

    pub(crate) fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus_handle.is_focused(window) {
            self.focus_handle.focus(window, cx);
            cx.emit(TerminalEvent::Focused);
        }
    }

    /// Le programme reçoit la souris : Maj la garde pour la sélection locale, une vue remontée dans
    /// l'historique aussi (ses lignes ne sont pas celles du programme).
    pub(super) fn mouse_reported(&self, mods: gpui::Modifiers) -> bool {
        mouse_mode(self.model.modes) != MouseMode::Off
            && !mods.shift
            && self.model.display_offset == 0
    }

    /// Cellule sous `pos` ; `origin` : coin de l'élément.
    fn mouse_cell(&self, pos: Point<Pixels>, origin: Point<Pixels>) -> (u16, u16) {
        let m = &self.model;
        cell_at(
            pos,
            origin,
            self.settings.padding,
            &self.metrics,
            m.cols,
            m.lines,
        )
    }

    /// Le pointeur a quitté la fenêtre : plus de lien survolé.
    pub(super) fn mouse_exited(&mut self, cx: &mut Context<Self>) {
        self.mouse_pos = None;
        if self.hover.take().is_some() {
            cx.notify();
        }
    }

    /// Lien sous le pointeur, s'il est sur la grille.
    fn link_under_pointer(&self) -> Option<LinkHit> {
        let (pos, origin) = self.mouse_pos?;
        let at = self.grid_point(pos, origin);
        link_at(&self.model, at.line, at.col)
    }

    /// Point de la grille sous `pos`, moitié de cellule comprise ; bornée à la grille.
    fn grid_point(&self, pos: Point<Pixels>, origin: Point<Pixels>) -> GridPoint {
        let (col, row) = self.mouse_cell(pos, origin);
        let m = &self.model;
        GridPoint {
            line: i64::from(row) - m.display_offset as i64,
            col,
            side: side_at(pos, origin, self.settings.padding, &self.metrics, m.cols),
        }
    }

    fn report(
        &self,
        b: Option<ReportButton>,
        a: MouseAction,
        cell: (u16, u16),
        mods: gpui::Modifiers,
    ) {
        if let Some(bytes) = encode_mouse(b, a, cell, mods, self.model.modes) {
            self.out(Outbound::Input(bytes));
        }
    }

    /// Clic dans la grille (le focus est pris avant, par `click_focus`) : rapport au programme ou
    /// sélection locale (1 clic simple, Alt bloc, 2 clics mot, 3 clics ligne, Maj étend). Le clic qui
    /// active la fenêtre ne fait que prendre le focus.
    pub(super) fn mouse_down(
        &mut self,
        e: &MouseDownEvent,
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(test)]
        {
            self.mouse_downs += 1;
        }
        self.pending_link = None;
        // Tout appui sur la grille ferme le menu d'un lien (le double clic sélectionne le mot).
        if self.link_menu.take().is_some() {
            cx.notify();
        }
        if e.first_mouse {
            return;
        }
        // La souris prend la sélection : fin du mode marque.
        self.leave_mark(cx);
        let cell = self.mouse_cell(e.position, origin);
        let at = self.grid_point(e.position, origin);
        // ⌘-clic (Ctrl ailleurs) : le lien s'ouvre sans menu, même si le programme suit la souris.
        if e.button == MouseButton::Left
            && e.modifiers.secondary(cx)
            && let Some(hit) = link_at(&self.model, at.line, at.col)
        {
            hyperlink::open(&hit.uri, cx);
            return;
        }
        if self.mouse_reported(e.modifiers) {
            let b = match e.button {
                MouseButton::Left => ReportButton::Left,
                MouseButton::Middle => ReportButton::Middle,
                MouseButton::Right => ReportButton::Right,
                MouseButton::Navigate(_) => return,
            };
            self.reported = Some(b);
            self.last_motion = Some(cell);
            self.report(Some(b), MouseAction::Press, cell, e.modifiers);
            return;
        }
        // La rangée cliquée, à l'abscisse du clic : un menu s'ouvre dessous ou dessus, jamais sur
        // elle (le second appui d'un double clic tombe sur la grille).
        let top =
            origin.y + gpui::px(self.settings.padding.1) + self.metrics.height * f32::from(cell.1);
        let row = Bounds::new(
            Point::new(e.position.x, top),
            gpui::size(gpui::px(0.), self.metrics.height),
        );
        match e.button {
            MouseButton::Left => {}
            // Clic milieu : le lien s'ouvre ; ailleurs, la sélection primaire est collée (Linux).
            MouseButton::Middle => {
                if let Some(hit) = link_at(&self.model, at.line, at.col) {
                    hyperlink::open(&hit.uri, cx);
                } else if let Some(text) = read_primary(cx) {
                    self.paste_text(&text, cx);
                }
                return;
            }
            // Clic droit : collage (`right_click_paste`) ou menu du terminal, actions du lien
            // comprises ; la sélection reste (« Copier »).
            MouseButton::Right => {
                if self.settings.right_click_paste {
                    self.paste(cx);
                } else {
                    let uri = link_at(&self.model, at.line, at.col).map(|h| h.uri);
                    let (quick, review) = menu_commands(&self.workspace_id, cx);
                    let menu = LinkMenu {
                        uri,
                        context: true,
                        // Rien à montrer : pas de section (l'entrée « modifier » reste à la palette).
                        quick: Some(quick).filter(|l| !l.is_empty() || review.is_some()),
                        review,
                        row: Some(row),
                    };
                    self.open_link_menu(menu, window, cx);
                    // Le panneau, focalisable, reprendrait le focus à ce même appui.
                    window.prevent_default();
                }
                return;
            }
            MouseButton::Navigate(_) => return,
        }
        // Clic simple sur un lien : menu d'actions au relâché, s'il n'a rien sélectionné.
        if e.click_count <= 1 && !e.modifiers.modified() {
            self.pending_link = link_at(&self.model, at.line, at.col).map(|h| (h.uri, cell, row));
        }
        match &mut self.selection {
            Some(sel) if e.modifiers.shift && e.click_count == 1 => sel.extend(at),
            _ => {
                let kind = match e.click_count {
                    0 | 1 if e.modifiers.alt => SelectionKind::Block,
                    0 | 1 => SelectionKind::Simple,
                    2 => SelectionKind::Word,
                    _ => SelectionKind::Line,
                };
                self.selection = Some(Selection::new(at, kind));
            }
        }
        self.selecting = true;
        cx.notify();
    }

    /// Mouvement, dans la vue ou non (`hovered`) : glissé de sélection commencé ici, ou rapport
    /// (glissé d'un appui rapporté ; mode 1003 : tout mouvement sans bouton sur la vue), une fois par
    /// cellule. Un bouton tenu appartient au panneau où il a été pressé : les autres ne rapportent
    /// rien.
    pub(super) fn mouse_move(
        &mut self,
        e: &MouseMoveEvent,
        origin: Point<Pixels>,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        let cell = self.mouse_cell(e.position, origin);
        self.mouse_pos = hovered.then_some((e.position, origin));
        let hover = self.link_under_pointer();
        if hover != self.hover {
            self.hover = hover;
            cx.notify();
        }
        // Relâché perdu (hors de la fenêtre) : le bouton n'est plus tenu.
        if e.pressed_button.is_none() {
            self.selecting = false;
            self.reported = None;
            self.autoscroll = None;
        }
        if self.selecting {
            self.drag_to(e.position, origin, cx);
            return;
        }
        let report = match mouse_mode(self.model.modes) {
            MouseMode::Off | MouseMode::Click => false,
            MouseMode::Drag => self.reported.is_some(),
            MouseMode::Motion => {
                self.reported.is_some()
                    || (hovered && e.pressed_button.is_none() && self.mouse_reported(e.modifiers))
            }
        };
        if report && self.last_motion != Some(cell) {
            self.last_motion = Some(cell);
            self.report(self.reported, MouseAction::Move, cell, e.modifiers);
        }
    }

    /// Glissé de sélection jusqu'à `pos` ; au-dessus ou au-dessous de la grille, la vue défile d'un
    /// pas toutes les `AUTOSCROLL_EVERY` tant qu'il y reste, la sélection suivant le bord.
    fn drag_to(&mut self, pos: Point<Pixels>, origin: Point<Pixels>, cx: &mut Context<Self>) {
        let m = &self.metrics;
        let outside = autoscroll_lines(pos, origin, self.settings.padding, m, self.model.lines);
        if outside == 0 {
            self.autoscroll = None;
        } else if let Some(a) = &mut self.autoscroll {
            (a.pos, a.origin) = (pos, origin);
        } else {
            let task = cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(AUTOSCROLL_EVERY).await;
                    if this.update(cx, |v, cx| v.autoscroll_step(cx)).is_err() {
                        break;
                    }
                }
            });
            self.autoscroll = Some(Autoscroll {
                pos,
                origin,
                _task: task,
            });
        }
        // Au-dessus : début de la rangée du bord ; au-dessous : sa fin (xterm.js, alacritty).
        let mut at = self.grid_point(pos, origin);
        if outside > 0 {
            (at.col, at.side) = (0, Side::Left);
        } else if outside < 0 {
            (at.col, at.side) = (self.model.cols.saturating_sub(1), Side::Right);
        }
        if let Some(sel) = self.selection.as_mut().filter(|s| s.head() != at) {
            sel.extend(at);
            cx.notify();
        }
    }

    /// Un pas du défilement d'un glissé hors de la grille. `scroll_lines` garde ses bornes : sur un
    /// historique en échec, la vue reste au sommet chargé et la page n'est redemandée qu'après
    /// `FAILED_RETRY_AFTER`.
    fn autoscroll_step(&mut self, cx: &mut Context<Self>) {
        let Some(a) = &self.autoscroll else {
            return;
        };
        let (pos, origin) = (a.pos, a.origin);
        let m = &self.metrics;
        let lines = autoscroll_lines(pos, origin, self.settings.padding, m, self.model.lines);
        let now = cx.background_executor().now();
        let before = self.model.display_offset;
        if let Some(fetch) = self.model.scroll_lines(lines, now) {
            self.out(Outbound::Scrollback(fetch));
        }
        if self.model.display_offset != before {
            cx.notify();
        }
        // Notifie si la tête bouge.
        self.drag_to(pos, origin, cx);
    }

    /// Relâché, même hors de la vue : celui d'un appui rapporté part au programme.
    pub(super) fn mouse_up(
        &mut self,
        e: &MouseUpEvent,
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected = std::mem::take(&mut self.selecting)
            .then(|| self.selected_text())
            .flatten();
        self.autoscroll = None;
        // Sélection relâchée : sélection primaire (Linux), presse-papiers avec `copy_on_select`.
        if let Some(text) = selected {
            write_primary(&text, cx);
            if self.settings.copy_on_select {
                self.copy(cx);
            }
        }
        if let Some((uri, cell, row)) = self.pending_link.take()
            && self.mouse_cell(e.position, origin) == cell
            && self
                .selection
                .as_ref()
                .and_then(|s| s.span(&self.model))
                .is_none()
        {
            self.open_link_menu(
                LinkMenu {
                    uri: Some(uri),
                    context: false,
                    quick: None,
                    review: None,
                    row: Some(row),
                },
                window,
                cx,
            );
        }
        if let Some(b) = self.reported.take()
            && mouse_mode(self.model.modes) != MouseMode::Off
        {
            let cell = self.mouse_cell(e.position, origin);
            self.report(Some(b), MouseAction::Release, cell, e.modifiers);
        }
    }

    /// Molette : boutons de molette si le programme reçoit la souris ; flèches sur l'écran
    /// alternatif avec `ALTERNATE_SCROLL` ; défilement local de l'historique sinon.
    pub(super) fn scroll_wheel(
        &mut self,
        e: &ScrollEvent,
        origin: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let h = self.metrics.height;
        let dy = f32::from(e.delta.pixel_delta(h).y);
        let h = f32::from(h);
        let modes = self.model.modes;
        if self.mouse_reported(e.modifiers) {
            let n = self.scroll.lines(dy, h, APP_SCROLL_SENSITIVITY);
            let b = if n > 0 {
                ReportButton::WheelUp
            } else {
                ReportButton::WheelDown
            };
            let cell = self.mouse_cell(e.position, origin);
            let bytes: Vec<u8> = (0..n.unsigned_abs())
                .filter_map(|_| encode_mouse(Some(b), MouseAction::Press, cell, e.modifiers, modes))
                .flatten()
                .collect();
            if !bytes.is_empty() {
                self.out(Outbound::Input(bytes));
            }
        } else if modes & modes::ALT_SCREEN != 0 {
            let n = self.scroll.lines(dy, h, APP_SCROLL_SENSITIVITY);
            if modes & modes::ALTERNATE_SCROLL == 0 || n == 0 {
                return;
            }
            let app = modes & modes::APP_CURSOR != 0;
            let arrow: &[u8] = match (n > 0, app) {
                (true, false) => b"\x1b[A",
                (false, false) => b"\x1b[B",
                (true, true) => b"\x1bOA",
                (false, true) => b"\x1bOB",
            };
            self.out(Outbound::Input(arrow.repeat(n.unsigned_abs() as usize)));
        } else {
            let sensitivity = if e.modifiers.alt {
                FAST_SCROLL_SENSITIVITY
            } else {
                SCROLL_SENSITIVITY
            };
            let n = self.scroll.lines(dy, h, sensitivity);
            if n != 0 {
                let now = cx.background_executor().now();
                if let Some(fetch) = self.model.scroll_lines(n, now) {
                    self.out(Outbound::Scrollback(fetch));
                }
                cx.notify();
            }
        }
    }
}

/// Texte de l'IME : seule la pré-édition existe (le terminal n'a pas de document à éditer).
impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let units: Vec<u16> = self.marked.as_deref()?.encode_utf16().collect();
        let end = range.end.min(units.len());
        let range = range.start.min(end)..end;
        *adjusted_range = Some(range.clone());
        Some(String::from_utf16_lossy(&units[range]))
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.marked.as_ref().map_or(0, |m| m.encode_utf16().count());
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|m| 0..m.encode_utf16().count())
    }

    /// Pré-édition abandonnée, pas envoyée : un `insertText` qui suivrait la doublerait.
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = None;
        if self.marking.is_some() {
            return;
        }
        let bracketed = self.model.modes & modes::BRACKETED_PASTE != 0;
        let bytes = committed_bytes(text, bracketed);
        if !bytes.is_empty() {
            self.send(bytes, cx);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        new_text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Mode marque : pas de pré-édition, ses touches ne vont pas à l'IME.
        self.marked = (!new_text.is_empty() && self.marking.is_none()).then(|| new_text.to_owned());
        cx.notify();
    }

    /// Cellule du curseur : la fenêtre de candidats de l'IME s'y place.
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(self.cursor_cell(element_bounds))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

/// Sélection primaire (Linux) ; `None` ailleurs.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn read_primary(cx: &App) -> Option<String> {
    cx.read_from_primary().and_then(|item| item.text())
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn read_primary(_: &App) -> Option<String> {
    None
}

/// Écrit la sélection primaire (Linux) ; rien ailleurs.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn write_primary(text: &str, cx: &App) {
    cx.write_to_primary(ClipboardItem::new_string(text.to_owned()));
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn write_primary(_: &str, _: &App) {}

/// Action perdue faute de démon : un avis, remplacé à chaque fois plutôt qu'empilé.
pub(crate) fn offline_hint(cx: &mut App) {
    struct Offline;
    show_toast(
        Notification::warning("Reconnexion en attente : l'action n'a pas été faite.")
            .title("Démon déconnecté")
            .id::<Offline>(),
        cx,
    );
}

fn banner_text(code: Option<i32>, error: Option<&str>) -> String {
    let end = match code {
        Some(code) => format!("[processus terminé (code {code})]"),
        None => "[processus terminé]".into(),
    };
    match error {
        Some(e) => format!("{end} — relance impossible : {e} — Entrée pour réessayer"),
        None => format!("{end} — Entrée pour relancer"),
    }
}

/// Lit le lien : une mise à jour de la vue par rafale.
fn listen(link: &Link, cx: &mut Context<TerminalView>) -> Task<()> {
    let rx = link.rx.clone();
    cx.spawn(async move |this, cx| {
        while let Ok(msg) = rx.recv().await {
            let alive = this.update(cx, |v, cx| {
                v.on_inbound(msg, cx);
                // Une mise à jour pour une rafale, bornée : l'image suivante n'attend pas.
                for msg in std::iter::from_fn(|| rx.try_recv().ok()).take(INBOUND_CAPACITY) {
                    v.on_inbound(msg, cx);
                }
                cx.notify();
            });
            if alive.is_err() {
                break;
            }
            // Reste en attente : rend la main (rendu, autres tâches) avant la suite.
            if !rx.is_empty() {
                cx.background_executor().timer(Duration::ZERO).await;
            }
        }
    })
}

impl Render for TerminalView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Les lignes ont pu changer sous le pointeur.
        self.hover = self.link_under_pointer();
        let banner = self.model.exited.map(|code| {
            h_flex()
                .debug_selector(|| "exit-banner".into())
                .gap_2()
                .px_2()
                .py_1()
                .text_sm()
                .bg(cx.theme().muted)
                .text_color(cx.theme().muted_foreground)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(banner_text(code, self.relaunch_error.as_deref())),
                )
                .child(
                    Button::new("relaunch")
                        .label("Relancer")
                        .accessibility_label("Relancer le terminal")
                        .ghost()
                        .xsmall()
                        .flex_shrink_0()
                        .on_click(cx.listener(|v, _, _, cx| v.relaunch(cx))),
                )
        });
        // Par-dessus l'écran, sans prendre de place : la grille (et la taille envoyée au retour du
        // lien) ne change pas.
        let reconnecting = (self.link.is_none() || self.reattaching).then(|| {
            div()
                .debug_selector(|| "reconnect-banner".into())
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .px_2()
                .py_1()
                .text_sm()
                .bg(cx.theme().muted)
                .text_color(cx.theme().muted_foreground)
                .child("Reconnexion…")
        });
        // Au moins deux panneaux : en-tête dans la colonne, au-dessus de la grille. Seul panneau (le
        // temps d'un renommage) : par-dessus la grille, peint après elle.
        let header = self.header(cx);
        let (column_header, overlay_header) = if self.multi_pane {
            (header, None)
        } else {
            (None, header)
        };
        let agent_bar = self.agent_bar(cx);
        let id = self.terminal_id.clone();
        div()
            .debug_selector(move || format!("terminal-{id}"))
            .key_context("Terminal")
            .track_focus(&self.focus_handle)
            .capture_any_mouse_down(cx.listener(Self::click_focus))
            .on_mouse_move(cx.listener(Self::hover_focus))
            .on_drop(cx.listener(Self::drop_paths))
            // Maj change le pointeur (sélection locale ou rapport au programme) : sans attendre un
            // autre rendu.
            .on_modifiers_changed(cx.listener(|_, _, _, cx| cx.notify()))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .children(column_header)
            .children(agent_bar)
            .child(TerminalElement::new(cx.entity()))
            .children(banner)
            .children(reconnecting)
            .children(self.search_bar(cx))
            .children(overlay_header)
            .children(self.link_target(cx))
            .children(self.link_menu_element(cx))
            .children(self.bell_rim(cx))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext, px, size};
    use gpui_kit::component::Root;
    use nyris_ui::ThemeChoice;
    use tokio::sync::mpsc::UnboundedReceiver;

    use super::*;
    use crate::keymap::Os;
    use crate::terminal::element::hsla;
    use crate::terminal::link::test_link;
    use crate::terminal::model::{FAILED_RETRY_AFTER, FetchRequest};
    use crate::terminal::theme::{ONE_DARK, TANGO_LIGHT};

    struct Setup<'a> {
        view: Entity<TerminalView>,
        out: UnboundedReceiver<Outbound>,
        inbound: async_channel::Sender<Inbound>,
        cx: &'a mut VisualTestContext,
    }

    fn row(text: &str) -> v1::Row {
        v1::Row {
            // Premier plan et fond par défaut (couleurs nommées 256 et 257).
            runs: vec![v1::StyleRun {
                text: text.into(),
                fg: 256,
                bg: 257,
                ..Default::default()
            }],
            wrapped: false,
            ..Default::default()
        }
    }

    /// Instantané `cols` × `rows`, lignes `texts` en haut.
    fn snapshot(cols: u32, rows: u32, texts: &[&str], modes: u32) -> Inbound {
        Inbound::Update(TerminalUpdate::Snapshot(Box::new(v1::TerminalSnapshot {
            cols,
            rows,
            primary: Some(v1::TerminalGrid {
                rows: texts.iter().map(|t| row(t)).collect(),
                ..Default::default()
            }),
            alt: Some(v1::TerminalGrid::default()),
            modes,
            ..Default::default()
        })))
    }

    /// Vue en fenêtre 800 × 600, cellule `FALLBACK` (8 × 17), thème sombre.
    fn setup(cx: &mut TestAppContext) -> Setup<'_> {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| nyris_ui::init(cx, ThemeChoice::Dark, &dir.path().join("themes")));
        let (link, out, inbound) = test_link();
        let (view, cx) = cx.add_window_view(|window, cx| {
            TerminalView::with_metrics(
                "t1".into(),
                link,
                &TerminalSettings::default(),
                gpui::font("JetBrains Mono"),
                CellMetrics::FALLBACK,
                window,
                cx,
            )
        });
        cx.simulate_resize(size(px(800.), px(600.)));
        frame(cx);
        Setup {
            view,
            out,
            inbound,
            cx,
        }
    }

    fn frame(cx: &mut VisualTestContext) {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    impl Setup<'_> {
        fn feed(&mut self, msg: Inbound) {
            self.inbound.try_send(msg).unwrap();
            frame(self.cx);
        }

        fn sent(&mut self) -> Vec<Outbound> {
            std::iter::from_fn(|| self.out.try_recv().ok()).collect()
        }

        fn focus(&mut self) {
            let view = self.view.clone();
            // Fenêtre de test inactive : aucun événement de focus sans activation.
            self.cx.update(|window, cx| {
                window.activate_window();
                view.read(cx).focus_handle.clone().focus(window, cx);
            });
            frame(self.cx);
        }

        fn painted(&mut self) -> Vec<String> {
            let view = self.view.clone();
            self.cx.update(|_, cx| {
                view.read(cx)
                    .painted_lines
                    .iter()
                    .map(|l| l.to_string())
                    .collect()
            })
        }
    }

    fn resizes(sent: &[Outbound]) -> Vec<(u16, u16)> {
        sent.iter()
            .filter_map(|m| match m {
                Outbound::Resize(c, r) => Some((*c, *r)),
                _ => None,
            })
            .collect()
    }

    #[gpui::test]
    fn snapshot_renders_rows(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["hello"], 0));
        let painted = s.painted();
        assert_eq!(painted[0], "hello");
        assert_eq!(painted.len(), 3);
    }

    /// Cellule 8 × 17, marge 8 × 6 : 98 colonnes, 34 lignes ; une seule requête après 50 ms.
    #[gpui::test]
    fn resize_sent_once_after_debounce(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.focus();
        s.sent();
        s.cx.simulate_resize(size(px(700.), px(500.)));
        frame(s.cx);
        s.cx.simulate_resize(size(px(800.), px(600.)));
        frame(s.cx);
        assert!(resizes(&s.sent()).is_empty(), "rien avant 50 ms");
        s.cx.executor().advance_clock(Duration::from_millis(60));
        frame(s.cx);
        let cols = ((800. - 16.) / 8f32).floor() as u16;
        let rows = ((600. - 12.) / 17f32).floor() as u16;
        assert_eq!(resizes(&s.sent()), vec![(cols, rows)]);
    }

    /// Panneau sans focus (l'autre moitié d'un split) : sa taille part aussi, une fois, après le délai.
    #[gpui::test]
    fn unfocused_pane_sends_its_size(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.executor().advance_clock(Duration::from_millis(60));
        frame(s.cx);
        assert_eq!(resizes(&s.sent()), vec![(98, 34)]);
        s.cx.simulate_resize(size(px(400.), px(600.)));
        frame(s.cx);
        s.cx.executor().advance_clock(Duration::from_millis(60));
        frame(s.cx);
        assert_eq!(resizes(&s.sent()), vec![(48, 34)]);
    }

    /// Reconnexion d'un panneau sans focus : sa taille repart sur le nouveau lien (le démon a pu
    /// changer de taille entre-temps), sans palette (celle du panneau focalisé).
    #[gpui::test]
    fn relink_resends_size_of_unfocused_pane(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.executor().advance_clock(Duration::from_millis(60));
        frame(s.cx);
        s.sent();
        let (link, mut out, _inbound) = test_link();
        s.view.update(s.cx, |v, cx| v.relink(Some(link), cx));
        s.cx.executor().advance_clock(Duration::from_millis(60));
        frame(s.cx);
        let sent: Vec<Outbound> = std::iter::from_fn(|| out.try_recv().ok()).collect();
        assert_eq!(resizes(&sent), vec![(98, 34)]);
        assert!(!sent.iter().any(|m| matches!(m, Outbound::ClientInfo(_))));
    }

    /// Fenêtre vide : jamais de `Resize` ; contrôle : rendue à 800 × 600, un seul.
    #[gpui::test]
    fn zero_size_never_resizes(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_resize(size(px(0.), px(0.)));
        frame(s.cx);
        s.focus();
        s.cx.executor().advance_clock(Duration::from_millis(200));
        frame(s.cx);
        assert!(resizes(&s.sent()).is_empty(), "aucune taille à 0");
        s.cx.simulate_resize(size(px(800.), px(600.)));
        frame(s.cx);
        s.cx.executor().advance_clock(Duration::from_millis(60));
        frame(s.cx);
        assert_eq!(resizes(&s.sent()), vec![(98, 34)]);
    }

    #[gpui::test]
    fn focus_sends_resize_and_focus_report(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], modes::FOCUS_IN_OUT));
        assert!(s.sent().is_empty(), "rien sans focus");
        s.focus();
        s.cx.executor().advance_clock(Duration::from_millis(60));
        frame(s.cx);
        let sent = s.sent();
        assert_eq!(resizes(&sent), vec![(98, 34)], "pilote au focus");
        assert!(sent.iter().any(|m| matches!(m, Outbound::ClientInfo(_))));
        assert!(sent.contains(&Outbound::Input(b"\x1b[I".to_vec())));
        s.cx.update(|window, cx| window.blur(cx));
        frame(s.cx);
        assert_eq!(s.sent(), vec![Outbound::Input(b"\x1b[O".to_vec())]);
    }

    /// Images 200 × 80 dans une vue de 34 lignes : rognées, rien peint hors des bornes.
    #[gpui::test]
    fn foreign_size_is_clipped(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let texts: Vec<String> = (0..80).map(|i| format!("{i:0>200}")).collect();
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        s.feed(snapshot(200, 80, &texts, 0));
        let painted = s.painted();
        assert_eq!(painted.len(), 34, "lignes visibles");
        assert_eq!(painted[0], texts[0]);
        // Plus petite que la vue : peinte entière, avec marge.
        s.feed(snapshot(20, 5, &["a"], 0));
        assert_eq!(s.painted().len(), 5);
    }

    /// Un fichier de `terminal-themes/` change : le watcher (événement synthétique) relit le dossier
    /// après l'anti-rebond, et la vue qui l'a choisi repeint avec les nouvelles couleurs.
    #[gpui::test]
    fn theme_dir_change_repaints(cx: &mut TestAppContext) {
        use crate::terminal::theme::{forward, reload_on, test_theme_file};
        let mut s = setup(cx);
        // Couleurs claires sur fond noir : au-dessus du contraste minimal, peintes telles quelles.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("essai.json");
        std::fs::write(&file, test_theme_file("Essai", "#c0d0e0")).unwrap();
        let (tx, rx) = async_channel::bounded(1);
        s.cx.update(|_, cx| reload_on(dir.path().to_owned(), rx, None, cx));
        let view = s.view.clone();
        s.cx.update(|window, cx| {
            let settings = TerminalSettings {
                theme_dark: "Essai".into(),
                ..Default::default()
            };
            view.update(cx, |v, cx| v.set_settings(settings, window, cx));
        });
        s.feed(snapshot(10, 3, &["hello"], 0));
        let fg = |s: &mut Setup| s.view.read_with(s.cx, |v, _| v.painted_fg[0]);
        assert_eq!(fg(&mut s), Some(hsla([0xc0, 0xd0, 0xe0])));

        std::fs::write(&file, test_theme_file("Essai", "#e0c0a0")).unwrap();
        let modified =
            notify::Event::new(notify::EventKind::Modify(notify::event::ModifyKind::Any))
                .add_path(file.clone());
        forward(Ok(modified), &tx);
        // Avant la fin de l'anti-rebond : rien de relu.
        frame(s.cx);
        assert_eq!(fg(&mut s), Some(hsla([0xc0, 0xd0, 0xe0])));
        s.cx.executor().advance_clock(Duration::from_millis(150));
        frame(s.cx);
        assert_eq!(fg(&mut s), Some(hsla([0xe0, 0xc0, 0xa0])), "repeint");
    }

    /// La palette « Externe » change : relue 150 ms après le dernier événement (pas le premier),
    /// la vue qui l'a choisie repeint.
    #[gpui::test]
    fn external_file_change_repaints_after_debounce(cx: &mut TestAppContext) {
        use crate::terminal::external_palette::{NAME, Sources, follow, forward};
        let mut s = setup(cx);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("theme.toml");
        let palette = |fg: &str| {
            format!("background = \"#000000\"\nforeground = \"{fg}\"\nred = \"#aa0000\"\n")
        };
        std::fs::write(&file, palette("#c0d0e0")).unwrap();
        let (tx, rx) = async_channel::bounded(1);
        let sources = Sources {
            files: vec![file.clone()],
            dirs: Vec::new(),
        };
        s.cx.update(|_, cx| follow(sources, rx, None, cx));
        let view = s.view.clone();
        s.cx.update(|window, cx| {
            let settings = TerminalSettings {
                theme_dark: NAME.into(),
                ..Default::default()
            };
            view.update(cx, |v, cx| v.set_settings(settings, window, cx));
        });
        s.feed(snapshot(10, 3, &["hello"], 0));
        let fg = |s: &mut Setup| s.view.read_with(s.cx, |v, _| v.painted_fg[0]);
        assert_eq!(fg(&mut s), Some(hsla([0xc0, 0xd0, 0xe0])));

        std::fs::write(&file, palette("#e0c0a0")).unwrap();
        let modified = || {
            Ok(
                notify::Event::new(notify::EventKind::Modify(notify::event::ModifyKind::Any))
                    .add_path(file.clone()),
            )
        };
        forward(modified(), &tx);
        s.cx.executor().advance_clock(Duration::from_millis(100));
        // Second événement de la rafale : l'attente repart de lui.
        forward(modified(), &tx);
        s.cx.executor().advance_clock(Duration::from_millis(100));
        frame(s.cx);
        assert_eq!(
            fg(&mut s),
            Some(hsla([0xc0, 0xd0, 0xe0])),
            "rafale en cours"
        );
        s.cx.executor().advance_clock(Duration::from_millis(50));
        frame(s.cx);
        assert_eq!(fg(&mut s), Some(hsla([0xe0, 0xc0, 0xa0])), "repeint");
    }

    #[gpui::test]
    fn theme_switch_repaints_and_resends_client_info(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["hello"], 0));
        s.sent();
        let dark = s.view.read_with(s.cx, |v, _| v.painted_fg[0]);
        assert_eq!(dark, Some(hsla(ONE_DARK.fg)));
        s.cx.update(|_, cx| nyris_ui::set_theme_choice(ThemeChoice::Light, None, cx));
        frame(s.cx);
        // Ligne inchangée (même révision) mais repeinte : le cache a été vidé.
        s.view.read_with(s.cx, |v, _| {
            assert_eq!(*v.palette, TANGO_LIGHT);
            assert_eq!(
                v.painted_fg[0],
                Some(hsla(TANGO_LIGHT.fg)),
                "repeint en Tango"
            );
        });
        let infos: Vec<_> = s
            .sent()
            .into_iter()
            .filter_map(|m| match m {
                Outbound::ClientInfo(i) => Some(i),
                _ => None,
            })
            .collect();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].background, 0xffffff);
        assert_eq!(infos[0].foreground, 0x2e3434);
        assert_eq!(s.painted()[0], "hello");
    }

    /// Image qui ne change que les couleurs (OSC 11 : fond blanc) : la ligne inchangée est
    /// résolue à nouveau, son texte assombri pour le contraste minimal du fond composé.
    #[gpui::test]
    fn color_only_frame_repaints_unchanged_rows(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["hello"], 0));
        let before = s.view.read_with(s.cx, |v, _| v.painted_fg[0]);
        assert_eq!(before, Some(hsla(ONE_DARK.fg)));
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            colors_changed: true,
            colors: vec![v1::ColorOverride {
                index: 257,
                rgb: 0xffffff,
            }],
            ..Default::default()
        })));
        let after = s.view.read_with(s.cx, |v, _| v.painted_fg[0]);
        assert!(after.is_some() && after != before, "{after:?}");
    }

    /// Lecteur d'écran : rôle terminal, lignes visibles en valeur, ligne du curseur en description ;
    /// bandeau de sortie : bouton « Relancer » nommé.
    #[gpui::test]
    fn a11y_exposes_text_and_cursor_line(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_accessibility_activation();
        s.feed(snapshot(10, 3, &["bonjour"], modes::SHOW_CURSOR));
        let tree =
            s.cx.update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
        for want in ["Terminal", "bonjour", "Ligne du curseur : bonjour"] {
            assert!(tree.contains(want), "{want} absent de {tree}");
        }
        s.view
            .update(s.cx, |v, _| v.model.title = Some("vim".into()));
        frame(s.cx);
        let tree =
            s.cx.update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
        assert!(tree.contains("Terminal — vim"), "{tree}");
        s.view.update(s.cx, |v, cx| v.set_exited(Some(0), cx));
        frame(s.cx);
        let tree =
            s.cx.update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
        assert!(tree.contains("Relancer le terminal"), "{tree}");
    }

    /// Texte du lecteur d'écran mis en cache par révision : une image sans changement ne recalcule
    /// aucune rangée, une rangée changée seule l'est (report 26).
    #[gpui::test]
    fn a11y_text_cached_until_rows_change(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_accessibility_activation();
        let built = |s: &mut Setup| {
            s.view
                .update(s.cx, |v, _| std::mem::take(&mut v.a11y_rows_built))
        };
        frame(s.cx);
        built(&mut s);
        s.feed(snapshot(
            10,
            3,
            &["bonjour", "le", "monde"],
            modes::SHOW_CURSOR,
        ));
        assert_eq!(
            built(&mut s),
            4,
            "première image : les rangées et la ligne du curseur"
        );
        frame(s.cx);
        assert_eq!(built(&mut s), 0, "rien de changé : rien recalculé");
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            rows: vec![v1::FrameRow {
                index: 1,
                row: Some(row("tout")),
            }],
            ..Default::default()
        })));
        assert_eq!(built(&mut s), 1, "la rangée changée seule");
        // Rangée du curseur changée : la ligne du curseur est relue avec elle.
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            rows: vec![v1::FrameRow {
                index: 0,
                row: Some(row("salut")),
            }],
            ..Default::default()
        })));
        assert_eq!(built(&mut s), 2, "rangée et ligne du curseur");
        let tree =
            s.cx.update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
        assert!(tree.contains("salut\\ntout\\nmonde"), "{tree}");
        assert!(tree.contains("Ligne du curseur : salut"), "{tree}");
        let same = s.view.update(s.cx, |v, _| {
            v.a11y_texts()[1] == v.model.visible_text().join("\n")
        });
        assert!(same, "même texte que les lignes logiques");
    }

    /// Soulignés double, pointillé et tireté peints par l'élément (pas en simple par gpui) ; simple
    /// et ondulé restent à gpui. Couleur SGR 58 gardée (report 16).
    #[gpui::test]
    fn double_and_dotted_underlines_painted_distinctly(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let run = |text: &str, flags: u32| v1::StyleRun {
            text: text.into(),
            fg: 256,
            bg: 257,
            flags,
            underline: Some(0x0200_ff00),
            ..Default::default()
        };
        let styled = v1::Row {
            runs: vec![
                run("dbl", nyris_protocol::term::flags::DOUBLE_UNDERLINE),
                run(" ", 0),
                run("dot", nyris_protocol::term::flags::DOTTED_UNDERLINE),
                run("das", nyris_protocol::term::flags::DASHED_UNDERLINE),
                run("one", nyris_protocol::term::flags::UNDERLINE),
            ],
            wrapped: false,
            ..Default::default()
        };
        s.feed(Inbound::Update(TerminalUpdate::Snapshot(Box::new(
            v1::TerminalSnapshot {
                cols: 20,
                rows: 1,
                primary: Some(v1::TerminalGrid {
                    rows: vec![styled],
                    ..Default::default()
                }),
                alt: Some(v1::TerminalGrid::default()),
                ..Default::default()
            },
        ))));
        s.view.read_with(s.cx, |v, _| {
            use crate::terminal::theme::UnderlineKind::*;
            assert_eq!(
                v.painted_underlines,
                [(Double, 0, 3), (Dotted, 4, 7), (Dashed, 7, 10)]
            );
            let input = &v.line_cache[&v.model.row_rev(0)];
            let gpui_underlines: Vec<_> = input
                .runs
                .iter()
                .filter_map(|r| r.underline.map(|u| (r.len, u.color)))
                .collect();
            assert_eq!(gpui_underlines, [(3, Some(hsla([0, 0xff, 0])))]);
            assert!(
                input
                    .underlines
                    .iter()
                    .all(|(_, _, color)| *color == hsla([0, 0xff, 0]))
            );
        });
    }

    /// Page d'historique en échec (le lien a réessayé) : la copie de « Tout sélectionner » part
    /// aussitôt avec ce qui est chargé, sans attendre le délai ; aucune page redemandée.
    #[gpui::test]
    fn failed_page_finishes_copy_without_waiting(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["a", "b", "c"], 0));
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            history_reset: true,
            lines_pushed: 100,
            ..Default::default()
        })));
        s.sent();
        s.view.update(s.cx, |v, cx| {
            v.select_all(cx);
            v.copy(cx);
        });
        frame(s.cx);
        let ticket = s
            .sent()
            .into_iter()
            .find_map(|m| match m {
                Outbound::Scrollback(f) => Some(f.ticket),
                _ => None,
            })
            .expect("page demandée");
        s.feed(Inbound::RowsFailed { ticket });
        assert!(s.sent().is_empty(), "rien redemandé");
        let text = s.cx.read_from_clipboard().and_then(|i| i.text());
        assert_eq!(text.as_deref(), Some("a\nb\nc"));
        assert!(s.view.read_with(s.cx, |v, _| v.model.history_failed()));
    }

    #[gpui::test]
    fn exit_banner_shows_code(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        assert!(s.cx.debug_bounds("exit-banner").is_none());
        s.view.update(s.cx, |v, cx| v.set_exited(Some(2), cx));
        frame(s.cx);
        assert!(s.cx.debug_bounds("exit-banner").is_some());
        s.feed(Inbound::Relaunched);
        assert!(
            s.cx.debug_bounds("exit-banner").is_none(),
            "relance : bandeau effacé"
        );
        assert_eq!(
            banner_text(None, None),
            "[processus terminé] — Entrée pour relancer"
        );
        assert_eq!(
            banner_text(Some(3), Some("shell non démarré")),
            "[processus terminé (code 3)] — relance impossible : shell non démarré — Entrée pour \
             réessayer"
        );
    }

    /// Vue focalisée dans une fenêtre à `Root` (gpui-kit), défauts de l'OS installés.
    fn rooted(cx: &mut TestAppContext) -> Setup<'_> {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            nyris_ui::init(cx, ThemeChoice::Dark, &dir.path().join("themes"));
            crate::keymap::install_defaults(cx);
        });
        let (link, out, inbound) = test_link();
        let mut view = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let v = cx.new(|cx| {
                TerminalView::with_metrics(
                    "t1".into(),
                    link,
                    &TerminalSettings::default(),
                    gpui::font("JetBrains Mono"),
                    CellMetrics::FALLBACK,
                    window,
                    cx,
                )
            });
            view = Some(v.clone());
            Root::new(v, window, cx)
        });
        cx.simulate_resize(size(px(800.), px(600.)));
        let mut s = Setup {
            view: view.unwrap(),
            out,
            inbound,
            cx,
        };
        s.feed(snapshot(10, 3, &[], 0));
        s.focus();
        s.sent();
        s
    }

    impl Setup<'_> {
        /// Octets envoyés au shell, requête par requête.
        fn inputs(&mut self) -> Vec<Vec<u8>> {
            self.sent()
                .into_iter()
                .filter_map(|m| match m {
                    Outbound::Input(bytes) => Some(bytes),
                    _ => None,
                })
                .collect()
        }

        fn keys(&mut self, keys: &str) -> Vec<Vec<u8>> {
            self.cx.simulate_keystrokes(keys);
            frame(self.cx);
            self.inputs()
        }
    }

    fn bytes(chunks: &[&[u8]]) -> Vec<Vec<u8>> {
        chunks.iter().map(|c| c.to_vec()).collect()
    }

    /// Tab et Maj-Tab de `Root` (focus suivant) masqués : ils vont au shell, une fois chacun.
    #[gpui::test]
    fn tab_and_shift_tab_reach_the_shell(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        assert_eq!(s.keys("tab shift-tab"), bytes(&[b"\t", b"\x1b[Z"]));
        let focus = s.view.read_with(s.cx, |v, _| v.focus_handle.clone());
        s.cx.update(|window, _| assert!(focus.is_focused(window), "focus gardé"));
        // Maj-F10 n'ouvre pas le menu contextuel : il part au shell.
        assert_eq!(s.keys("shift-f10"), bytes(&[b"\x1b[21;2~"]));
    }

    /// Entrée et Échap : par l'écouteur de touches seulement, jamais aussi par le texte.
    #[gpui::test]
    fn enter_and_escape_sent_once(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        assert_eq!(s.keys("enter escape"), bytes(&[b"\r", b"\x1b"]));
    }

    /// Caractère accentué : par le gestionnaire de texte seulement, une fois.
    #[gpui::test]
    fn printable_key_sent_once(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.cx.simulate_input("é");
        frame(s.cx);
        assert_eq!(s.inputs(), bytes(&["é".as_bytes()]));
        assert_eq!(s.keys("space"), bytes(&[b" "]));
    }

    /// Touche morte AZERTY : `^` en pré-édition (rien envoyé), puis `ê` composé, envoyé seul.
    #[gpui::test]
    fn dead_key_composes_once(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.view.update_in(s.cx, |v, window, cx| {
            v.replace_and_mark_text_in_range(None, "^", None, window, cx);
            assert_eq!(v.marked_text_range(window, cx), Some(0..1));
        });
        frame(s.cx);
        assert!(s.inputs().is_empty(), "pré-édition : rien envoyé");
        s.view.update_in(s.cx, |v, window, cx| {
            v.replace_text_in_range(None, "ê", window, cx);
            assert_eq!(v.marked_text_range(window, cx), None);
        });
        frame(s.cx);
        assert_eq!(s.inputs(), bytes(&["ê".as_bytes()]));
    }

    /// Pendant une composition, les touches sont à l'IME (Retour arrière efface la pré-édition).
    #[gpui::test]
    fn keys_during_composition_go_to_ime(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.view.update_in(s.cx, |v, window, cx| {
            v.replace_and_mark_text_in_range(None, "にほ", None, window, cx);
        });
        frame(s.cx);
        assert!(s.keys("backspace left").is_empty());
    }

    /// Focus perdu pendant une composition : la pré-édition part avec lui (le gestionnaire de texte
    /// d'un autre élément ne la terminera pas), les touches reviennent au shell au retour.
    #[gpui::test]
    fn focus_out_drops_preedit(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.view.update_in(s.cx, |v, window, cx| {
            v.replace_and_mark_text_in_range(None, "^", None, window, cx);
        });
        s.cx.update(|window, cx| window.blur(cx));
        frame(s.cx);
        s.focus();
        s.sent();
        assert_eq!(s.keys("escape enter"), bytes(&[b"\x1b", b"\r"]));
    }

    /// Vue remontée dans l'historique : la fenêtre de candidats reste dans l'élément.
    #[gpui::test]
    fn ime_window_stays_inside_when_scrolled(cx: &mut TestAppContext) {
        let s = rooted(cx);
        let bounds = Bounds::new(gpui::point(px(0.), px(0.)), size(px(800.), px(600.)));
        let cell = s.view.update_in(s.cx, |v, window, cx| {
            v.model.cursor.line = 2;
            v.model.display_offset = 1000;
            v.bounds_for_range(0..0, bounds, window, cx).unwrap()
        });
        assert!(
            bounds.contains(&cell.origin) && cell.bottom() <= bounds.bottom(),
            "{cell:?}"
        );
    }

    /// Texte validé par l'IME, la dictée ou un service macOS : jamais d'octet de contrôle brut (ni
    /// `\e`, ni `^C`) ; avec un saut de ligne, traité comme un collage.
    #[gpui::test]
    fn committed_text_has_no_control_bytes(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        let commit = |s: &mut Setup, text: &'static str| {
            s.view.update_in(s.cx, |v, window, cx| {
                v.replace_text_in_range(None, text, window, cx)
            });
            frame(s.cx);
            s.inputs()
        };
        assert_eq!(
            commit(&mut s, "a\x1b[201~b\x03\tc\x7f"),
            bytes(&[b"a[201~b\tc"])
        );
        s.feed(snapshot(10, 3, &[], modes::BRACKETED_PASTE));
        assert_eq!(
            commit(&mut s, "ls\x1b[201~\x03\n"),
            bytes(&[b"\x1b[200~ls\r\x1b[201~"])
        );
    }

    /// ⌘K (Ctrl+Maj+K sous Linux et Windows) ouvre la palette sans octet ; Ctrl+K va au shell.
    #[gpui::test]
    fn app_shortcut_wins_over_terminal(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        let opened = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = opened.clone();
        s.cx.update(|_, cx| {
            cx.on_action(move |_: &crate::commands::OpenPalette, _| count.set(count.get() + 1));
        });
        assert!(s.keys(&crate::keymap::app_key("k")).is_empty());
        assert_eq!(opened.get(), 1, "palette");
        // Défauts Linux et Windows liés en plus : Ctrl+Maj+K à l'app, Ctrl+K au terminal.
        for os in [Os::Linux, Os::Windows] {
            s.cx.update(|_, cx| crate::keymap::install_defaults_for(os, cx));
            assert!(s.keys("ctrl-shift-k").is_empty(), "{os:?}");
            assert_eq!(s.keys("ctrl-k"), bytes(&[b"\x0b"]), "{os:?}");
        }
        assert_eq!(opened.get(), 3);
    }

    #[gpui::test]
    fn ctrl_c_reaches_shell(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        assert_eq!(s.keys("ctrl-c"), bytes(&[b"\x03"]));
    }

    /// Maj-Entrée : `\e\r` au shell, une fois (Claude Code y lit un saut de ligne) ; sur le bandeau
    /// de sortie, ni relance ni octet : seule Entrée sans modificateur relance.
    #[gpui::test]
    fn shift_enter_sends_esc_cr_and_never_relaunches(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        assert_eq!(s.keys("shift-enter"), bytes(&[b"\x1b\r"]));
        s.view.update(s.cx, |v, cx| v.set_exited(Some(1), cx));
        frame(s.cx);
        s.cx.simulate_keystrokes("shift-enter");
        frame(s.cx);
        assert!(
            !s.sent().contains(&Outbound::Relaunch),
            "Maj-Entrée ne relance pas"
        );
        s.cx.simulate_keystrokes("enter");
        frame(s.cx);
        assert_eq!(s.sent(), vec![Outbound::Relaunch]);
    }

    /// Entrée sur le bandeau relance, une fois ; ce qui est tapé ensuite part après la relance
    /// (dans l'ordre de la file), Entrée comprise.
    #[gpui::test]
    fn enter_relaunches_exited_pane(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.view.update(s.cx, |v, cx| v.set_exited(Some(1), cx));
        frame(s.cx);
        s.cx.simulate_keystrokes("enter");
        frame(s.cx);
        assert_eq!(s.sent(), vec![Outbound::Relaunch]);
        s.cx.simulate_input("ls");
        assert_eq!(
            s.keys("enter"),
            bytes(&[b"l", b"s", b"\r"]),
            "pas de 2e relance"
        );
        s.feed(Inbound::Relaunched);
        assert!(s.cx.debug_bounds("exit-banner").is_none());
        assert_eq!(s.keys("enter"), bytes(&[b"\r"]));
        // Relance refusée, ou shell jamais démarré : le bandeau reste, avec la raison, et Entrée la
        // redemande.
        s.view.update(s.cx, |v, cx| v.set_exited(None, cx));
        s.cx.simulate_keystrokes("enter");
        s.feed(Inbound::RelaunchFailed(Some("shell non démarré".into())));
        assert!(s.cx.debug_bounds("exit-banner").is_some());
        s.view.read_with(s.cx, |v, _| {
            assert_eq!(v.relaunch_error.as_deref(), Some("shell non démarré"))
        });
        s.sent();
        s.cx.simulate_keystrokes("enter");
        frame(s.cx);
        assert_eq!(s.sent(), vec![Outbound::Relaunch]);
        // Bouton « Relancer » (bout droit du bandeau) : même relance, une fois.
        s.feed(Inbound::RelaunchFailed(None));
        let banner = s.cx.debug_bounds("exit-banner").unwrap();
        let button = gpui::point(banner.right() - px(20.), banner.center().y);
        s.cx.simulate_click(button, gpui::Modifiers::default());
        s.cx.simulate_click(button, gpui::Modifiers::default());
        frame(s.cx);
        assert_eq!(s.sent(), vec![Outbound::Relaunch]);
    }

    /// Bandeau « reconnexion » : lien perdu (connexion au démon fermée) ou flux en réattache ;
    /// retiré au retour du lien ou à l'instantané neuf. Posé par-dessus l'écran : la grille ne
    /// change pas.
    #[gpui::test]
    fn reconnect_banner_follows_link(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let banner = |s: &mut Setup| s.cx.debug_bounds("reconnect-banner").is_some();
        assert!(!banner(&mut s));
        let grid = s.view.read_with(s.cx, |v, _| v.grid_size());
        s.view.update(s.cx, |v, cx| v.relink(None, cx));
        frame(s.cx);
        assert!(banner(&mut s), "connexion perdue");
        assert_eq!(s.view.read_with(s.cx, |v, _| v.grid_size()), grid);
        let (link, _out, inbound) = test_link();
        s.inbound = inbound;
        s.view.update(s.cx, |v, cx| v.relink(Some(link), cx));
        frame(s.cx);
        assert!(!banner(&mut s), "lien revenu");
        s.feed(Inbound::Reattaching);
        assert!(banner(&mut s), "flux en réattache");
        s.feed(Inbound::Update(TerminalUpdate::Snapshot(Box::default())));
        assert!(!banner(&mut s), "instantané neuf");
    }

    /// Shell jamais lancé à l'ouverture : bandeau avec la raison, Entrée relance ; le démon le
    /// dit vivant ensuite : bandeau retiré.
    #[gpui::test]
    fn start_failure_shows_banner(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.view.update(s.cx, |v, cx| {
            v.set_start_failed("le shell n'a pas démarré".into(), cx)
        });
        frame(s.cx);
        assert!(s.cx.debug_bounds("exit-banner").is_some());
        s.view.read_with(s.cx, |v, _| {
            assert_eq!(
                banner_text(v.model.exited.unwrap(), v.relaunch_error.as_deref()),
                "[processus terminé] — relance impossible : le shell n'a pas démarré — Entrée pour réessayer"
            )
        });
        s.cx.simulate_keystrokes("enter");
        frame(s.cx);
        assert_eq!(s.sent(), vec![Outbound::Relaunch]);
        s.view.update(s.cx, |v, cx| v.set_alive(cx));
        frame(s.cx);
        assert!(s.cx.debug_bounds("exit-banner").is_none());
    }

    /// Sans lien (démon perdu) : la frappe n'est pas envoyée, un avis le dit (un seul, remplacé).
    #[gpui::test]
    fn typing_offline_shows_hint(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let mut s = rooted(cx);
        s.view.update(s.cx, |v, cx| v.relink(None, cx));
        s.cx.simulate_input("ls");
        frame(s.cx);
        assert!(s.sent().is_empty());
        s.cx.update(|window, cx| assert_eq!(window.notifications(cx).len(), 1));
    }

    /// Maj-Page préc. / Page suiv. / Début / Fin défilent la vue, rien ne part au shell.
    #[gpui::test]
    fn shift_page_keys_scroll_locally(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        assert!(
            s.keys("shift-pageup shift-pagedown shift-home shift-end")
                .is_empty()
        );
        assert_eq!(s.keys("pageup"), bytes(&[b"\x1b[5~"]));
    }

    /// Touche maintenue : chaque répétition part au shell (vim), pas le menu d'accents de macOS ;
    /// sous kitty avec les types d'événement, en répétitions (type 2), puis le relâchement (type 3).
    #[gpui::test]
    fn held_key_reaches_shell_each_time(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        let view = s.view.clone();
        let mut handler = super::super::element::TerminalInputHandler {
            inner: gpui::ElementInputHandler::new(Default::default(), view),
        };
        assert!(!gpui::InputHandler::apple_press_and_hold_enabled(
            &mut handler
        ));
        let held = |s: &mut Setup| {
            for _ in 0..2 {
                s.cx.simulate_event(KeyDownEvent {
                    keystroke: Keystroke::parse("left").unwrap(),
                    is_held: true,
                    prefer_character_input: false,
                });
            }
            s.cx.simulate_event(KeyUpEvent {
                keystroke: Keystroke::parse("left").unwrap(),
            });
            frame(s.cx);
            s.inputs()
        };
        assert_eq!(held(&mut s), bytes(&[b"\x1b[D", b"\x1b[D"]));
        let kitty = modes::DISAMBIGUATE_ESC_CODES | modes::REPORT_EVENT_TYPES;
        s.feed(snapshot(10, 3, &[], kitty));
        assert_eq!(
            held(&mut s),
            bytes(&[b"\x1b[1;1:2D", b"\x1b[1;1:2D", b"\x1b[1;1:3D"])
        );
    }

    /// Kitty, toutes les touches en séquences : le texte part par `encode`, plus par le gestionnaire
    /// de texte (une seule fois) ; un relâchement sans appui envoyé (raccourci, autre champ) ne part
    /// pas ; un champ du panneau garde ses frappes.
    #[gpui::test]
    fn kitty_all_keys_route_text_through_encode(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        let kitty = modes::DISAMBIGUATE_ESC_CODES
            | modes::REPORT_EVENT_TYPES
            | modes::REPORT_ALL_KEYS_AS_ESC;
        s.feed(snapshot(10, 3, &[], kitty));
        assert_eq!(s.keys("a"), bytes(&[b"\x1b[97u"]));
        s.cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("a").unwrap(),
        });
        s.cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("b").unwrap(),
        });
        frame(s.cx);
        assert_eq!(s.inputs(), bytes(&[b"\x1b[97;1:3u"]));
        s.open_search();
        s.cx.simulate_input("xy");
        s.cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("x").unwrap(),
        });
        frame(s.cx);
        assert!(s.inputs().is_empty(), "frappes de la barre de recherche");
    }

    /// Centre de la cellule (colonne, ligne) : élément en (0, 0), marge 8 × 6, cellule 8 × 17.
    fn at(col: u16, line: u16) -> Point<Pixels> {
        gpui::point(
            px(8. + 8. * f32::from(col) + 4.),
            px(6. + 17. * f32::from(line) + 8.),
        )
    }

    /// Moitié gauche, moitié droite de la cellule (colonne, ligne).
    fn left(col: u16, line: u16) -> Point<Pixels> {
        at(col, line) - gpui::point(px(3.), px(0.))
    }

    fn right(col: u16, line: u16) -> Point<Pixels> {
        at(col, line) + gpui::point(px(3.), px(0.))
    }

    fn shift() -> gpui::Modifiers {
        gpui::Modifiers {
            shift: true,
            ..Default::default()
        }
    }

    impl Setup<'_> {
        /// Molette de `lines` lignes (positif : vers le haut) sur la cellule (1, 1).
        fn wheel(&mut self, lines: f32, modifiers: gpui::Modifiers) {
            self.cx.simulate_event(ScrollEvent {
                position: at(1, 1),
                delta: gpui::ScrollDelta::Lines(gpui::point(0., lines)),
                modifiers,
                ..Default::default()
            });
            frame(self.cx);
        }

        fn selected_text(&mut self) -> Option<String> {
            self.view.read_with(self.cx, |v, _| {
                v.selection.as_ref().map(|s| s.text(&v.model))
            })
        }

        /// Ce que copierait ⌘C : `None` si rien n'est sélectionné.
        fn copied(&mut self) -> Option<String> {
            self.view.read_with(self.cx, |v, _| v.selected_text())
        }

        fn offset(&mut self) -> usize {
            self.view.read_with(self.cx, |v, _| v.model.display_offset)
        }

        fn fetches(&mut self) -> Vec<FetchRequest> {
            self.sent()
                .into_iter()
                .filter_map(|m| match m {
                    Outbound::Scrollback(f) => Some(f),
                    _ => None,
                })
                .collect()
        }

        fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
            let none = gpui::Modifiers::default();
            self.cx.simulate_mouse_down(from, MouseButton::Left, none);
            self.cx.simulate_mouse_move(to, MouseButton::Left, none);
            self.cx.simulate_mouse_up(to, MouseButton::Left, none);
            frame(self.cx);
        }
    }

    /// Glissé dans une seule cellule : prise dès qu'il en passe la moitié ; d'une moitié droite à la
    /// moitié gauche voisine : rien.
    #[gpui::test]
    fn drag_past_half_cell_selects_it(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["abcdef"], 0));
        s.drag(left(2, 0), right(2, 0));
        assert_eq!(s.copied().as_deref(), Some("c"));
        let painted = s.view.read_with(s.cx, |v, _| v.painted_selection.clone());
        assert_eq!(painted, [(0, 2..3)]);
        s.drag(right(2, 0), left(3, 0));
        assert_eq!(s.copied(), None);
        // Vers la gauche : de la moitié droite de d à la moitié gauche de b, b à d.
        s.drag(right(3, 0), left(1, 0));
        assert_eq!(s.copied().as_deref(), Some("bcd"));
    }

    /// Clic sans glissé : rien de sélectionné, rien de peint, rien à copier.
    #[gpui::test]
    fn click_without_drag_selects_nothing(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["abcdef"], 0));
        s.drag(left(1, 0), right(4, 0));
        assert_eq!(s.copied().as_deref(), Some("bcde"));
        s.cx.simulate_click(right(2, 0), gpui::Modifiers::default());
        frame(s.cx);
        assert_eq!(s.copied(), None);
        let painted = s.view.read_with(s.cx, |v, _| v.painted_selection.clone());
        assert!(painted.is_empty(), "{painted:?}");
    }

    /// Clic qui active la fenêtre : il donne le focus, rien ne part au programme (ni appui ni
    /// relâché, ni mouvement du bouton tenu) ; le clic suivant est rapporté.
    #[gpui::test]
    fn first_mouse_click_not_reported(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let mode = modes::MOUSE_DRAG | modes::SGR_MOUSE;
        s.feed(snapshot(10, 3, &[], mode));
        s.sent();
        s.cx.simulate_event(MouseDownEvent {
            position: at(1, 0),
            button: MouseButton::Left,
            click_count: 1,
            first_mouse: true,
            ..Default::default()
        });
        s.cx.simulate_mouse_move(at(3, 0), MouseButton::Left, gpui::Modifiers::default());
        s.cx.simulate_mouse_up(at(3, 0), MouseButton::Left, gpui::Modifiers::default());
        frame(s.cx);
        let focus = s.view.read_with(s.cx, |v, _| v.focus_handle.clone());
        s.cx.update(|window, _| assert!(focus.is_focused(window)));
        assert!(s.inputs().is_empty());
        assert_eq!(s.copied(), None);
        s.cx.simulate_click(at(1, 0), gpui::Modifiers::default());
        frame(s.cx);
        assert_eq!(s.inputs(), bytes(&[b"\x1b[<0;2;1M", b"\x1b[<0;2;1m"]));
    }

    /// Vue remontée dans l'historique : la souris sélectionne localement même si le programme la
    /// demande, la molette redescend la vue ; en bas, le clic part de nouveau au programme.
    #[gpui::test]
    fn scrolled_back_mouse_selects_locally(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let mode = modes::MOUSE_REPORT_CLICK | modes::SGR_MOUSE;
        s.feed(Inbound::Update(TerminalUpdate::Snapshot(Box::new(
            v1::TerminalSnapshot {
                cols: 10,
                rows: 3,
                primary: Some(v1::TerminalGrid {
                    rows: ["a", "b", "c"].iter().map(|t| row(t)).collect(),
                    scrollback: vec![row("vieux")],
                    ..Default::default()
                }),
                alt: Some(v1::TerminalGrid::default()),
                modes: mode,
                ..Default::default()
            },
        ))));
        s.sent();
        s.view.update(s.cx, |v, cx| {
            v.model.scroll_lines(1, cx.background_executor().now());
        });
        frame(s.cx);
        s.drag(left(0, 0), right(4, 0));
        assert!(s.inputs().is_empty(), "rien au programme");
        assert_eq!(s.copied().as_deref(), Some("vieux"));
        s.wheel(-1., gpui::Modifiers::default());
        assert_eq!(s.offset(), 0);
        assert!(s.inputs().is_empty(), "molette locale");
        s.cx.simulate_click(at(1, 0), gpui::Modifiers::default());
        frame(s.cx);
        assert_eq!(s.inputs(), bytes(&[b"\x1b[<0;2;1M", b"\x1b[<0;2;1m"]));
    }

    /// Mode 1003 : un mouvement bouton tenu dont l'appui a eu lieu ailleurs (un autre panneau) ne
    /// part pas ; sans bouton, le mouvement survolé part (code 35).
    #[gpui::test]
    fn drag_motion_stays_with_origin_pane(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], modes::MOUSE_MOTION | modes::SGR_MOUSE));
        s.sent();
        let none = gpui::Modifiers::default();
        s.cx.simulate_mouse_move(at(2, 0), MouseButton::Left, none);
        s.cx.simulate_mouse_move(at(3, 0), MouseButton::Left, none);
        frame(s.cx);
        assert!(s.inputs().is_empty(), "glissé d'un autre panneau");
        s.cx.simulate_mouse_move(at(4, 1), None, none);
        frame(s.cx);
        assert_eq!(s.inputs(), bytes(&[b"\x1b[<35;5;2M"]));
    }

    /// Le pointeur suit le mode souris dès l'image qui le change, et Maj dès qu'elle est pressée,
    /// sans attendre un autre rendu.
    #[gpui::test]
    fn pointer_follows_mouse_mode_change(cx: &mut TestAppContext) {
        use gpui::CursorStyle as Pointer;
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], 0));
        s.focus();
        let pointer = |s: &mut Setup| s.view.read_with(s.cx, |v, _| v.painted_pointer);
        assert_eq!(pointer(&mut s), Some(Pointer::IBeam));
        // Sans `frame` (qui force un rendu) : la seule image du démon doit suffire.
        s.inbound
            .try_send(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
                cols: 10,
                lines: 3,
                modes: modes::MOUSE_REPORT_CLICK,
                ..Default::default()
            })))
            .unwrap();
        s.cx.run_until_parked();
        assert_eq!(pointer(&mut s), Some(Pointer::Arrow));
        s.cx.simulate_modifiers_change(shift());
        s.cx.run_until_parked();
        assert_eq!(
            pointer(&mut s),
            Some(Pointer::IBeam),
            "Maj : sélection locale"
        );
        s.cx.simulate_modifiers_change(gpui::Modifiers::default());
        s.cx.run_until_parked();
        assert_eq!(pointer(&mut s), Some(Pointer::Arrow));
    }

    /// Glisser au-dessus de la grille : la vue remonte toutes les 50 ms et la sélection suit le bord ;
    /// sur un historique en échec, elle s'arrête au sommet chargé et ne redemande la page qu'au
    /// terme des 5 s ; arrêt au retour dans la grille et au relâché.
    #[gpui::test]
    fn drag_above_top_autoscrolls(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["a", "b", "c"], 0));
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            history_reset: true,
            lines_pushed: 100,
            ..Default::default()
        })));
        s.sent();
        let none = gpui::Modifiers::default();
        let tick = |s: &mut Setup, ms: u64| {
            s.cx.executor().advance_clock(Duration::from_millis(ms));
            s.cx.run_until_parked();
        };
        s.cx.simulate_mouse_down(left(2, 1), MouseButton::Left, none);
        // Trois lignes au-dessus de la grille (marge 6 px) : 1 + 3 / 2 = 2 lignes par pas.
        let above = gpui::point(px(8. + 8. * 2. + 1.), px(6. - 17. * 3. - 1.));
        s.cx.simulate_mouse_move(above, MouseButton::Left, none);
        frame(s.cx);
        assert_eq!(s.offset(), 0, "rien avant le premier pas");
        tick(&mut s, 50);
        assert_eq!(s.offset(), 2);
        let first = s.fetches();
        assert_eq!(first.len(), 1, "historique demandé");
        let reply = |texts: &[&str]| v1::Rows {
            rows: texts.iter().map(|t| row(t)).collect(),
            lines_pushed: 100,
            epoch: 0,
        };
        s.feed(Inbound::Rows {
            ticket: first[0].ticket,
            rows: reply(&["h2", "h1"]),
        });
        let next = s.fetches();
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].start, 2);
        s.feed(Inbound::RowsFailed {
            ticket: next[0].ticket,
        });
        assert_eq!(s.offset(), 2, "ramenée au sommet chargé");
        // Pas de 50 ms jusqu'à 4,9 s : la vue reste au sommet chargé, aucune page redemandée.
        for _ in 0..98 {
            tick(&mut s, 50);
        }
        assert!(s.fetches().is_empty(), "pas d'essai avant 5 s");
        assert_eq!(s.offset(), 2);
        let head = |s: &mut Setup| {
            s.view
                .read_with(s.cx, |v, _| v.selection.as_ref().map(|s| s.head()))
        };
        // Au-dessus : la sélection suit le bord, jusqu'au début de sa rangée.
        assert_eq!(head(&mut s), Some(GridPoint::new(-2, 0)));
        tick(&mut s, 100);
        assert_eq!(s.fetches().len(), 1, "un essai au terme des 5 s");
        // Retour dans la grille : arrêt.
        s.cx.simulate_mouse_move(left(2, 0), MouseButton::Left, none);
        frame(s.cx);
        let before = s.offset();
        tick(&mut s, 500);
        assert_eq!(s.offset(), before);
        // Au-dessous de la grille, vue remontée : elle redescend ; relâché : arrêt.
        let below = gpui::point(px(30.), px(6. + 17. * 3. + 1.));
        s.cx.simulate_mouse_move(below, MouseButton::Left, none);
        tick(&mut s, 50);
        assert_eq!(s.offset(), before - 1);
        // Au-dessous : jusqu'à la fin de la dernière rangée affichée.
        let last = 2 - (before as i64 - 1);
        assert_eq!(
            head(&mut s),
            Some(GridPoint {
                line: last,
                col: 9,
                side: Side::Right
            })
        );
        s.cx.simulate_mouse_up(below, MouseButton::Left, none);
        tick(&mut s, 500);
        assert_eq!(s.offset(), before - 1);
        assert!(s.inputs().is_empty());
    }

    fn osc52(text: &str) -> Inbound {
        Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            clipboard: Some(text.into()),
            ..Default::default()
        }))
    }

    /// Presse-papiers écrit par un programme (OSC 52, routé par le démon), panneau focalisé dans
    /// une fenêtre active : écrit dans celui du système, un avis discret, un seul pour une rafale ;
    /// une image sans lui n'y touche pas.
    #[gpui::test]
    fn frame_clipboard_written(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        let clipboard = |s: &mut Setup| s.cx.read_from_clipboard().and_then(|i| i.text());
        use gpui_kit::component::WindowExt as _;
        let toasts = |s: &mut Setup| s.cx.update(|window, cx| window.notifications(cx).len());
        s.cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
        s.feed(osc52("de vim"));
        assert_eq!(clipboard(&mut s).as_deref(), Some("de vim"));
        assert_eq!(toasts(&mut s), 1, "Presse-papiers rempli par le terminal");
        for text in ["1", "2", "3"] {
            s.feed(osc52(text));
        }
        assert_eq!(clipboard(&mut s).as_deref(), Some("3"));
        assert_eq!(toasts(&mut s), 1, "rafale : un seul avis");
        s.cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            rows: vec![v1::FrameRow {
                index: 0,
                row: Some(row("b")),
            }],
            ..Default::default()
        })));
        assert_eq!(clipboard(&mut s).as_deref(), Some("avant"));
    }

    /// Panneau sans focus, ou fenêtre inactive : presse-papiers intact, un avis « ignorée » au plus
    /// toutes les 10 s par panneau.
    #[gpui::test]
    fn unfocused_frame_clipboard_ignored(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        let clipboard = |s: &mut Setup| s.cx.read_from_clipboard().and_then(|i| i.text());
        use gpui_kit::component::WindowExt as _;
        let toasts = |s: &mut Setup| s.cx.update(|window, cx| window.notifications(cx).len());
        s.cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
        s.cx.update(|window, cx| window.blur(cx));
        frame(s.cx);
        s.feed(osc52("un"));
        s.feed(osc52("deux"));
        assert_eq!(clipboard(&mut s).as_deref(), Some("avant"));
        assert_eq!(
            toasts(&mut s),
            1,
            "Copie du terminal ignorée (terminal sans le focus)"
        );
        // Focalisé, fenêtre inactive : ignoré aussi, sans nouvel avis avant 10 s.
        s.focus();
        s.cx.deactivate_window();
        s.feed(osc52("trois"));
        assert_eq!(clipboard(&mut s).as_deref(), Some("avant"));
        assert_eq!(toasts(&mut s), 1);
    }

    /// Sélection poussée dans l'historique par une rafale, historique pas encore rechargé : ⌘C
    /// charge d'abord ses lignes, puis écrit son vrai texte ; page en échec : presse-papiers intact et
    /// un avis. Une copie plus récente remplace celle en attente.
    #[gpui::test]
    fn burst_selection_copies_after_fetch(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let mut s = rooted(cx);
        let toasts = |s: &mut Setup| s.cx.update(|window, cx| window.notifications(cx).len());
        let clipboard = |s: &mut Setup| s.cx.read_from_clipboard().and_then(|i| i.text());
        let frame_at = |pushed: u64, epoch: u64, reset: bool, screen: [&str; 3]| {
            Inbound::Update(TerminalUpdate::Frame(v1::Frame {
                cols: 10,
                lines: 3,
                history_reset: reset,
                lines_pushed: pushed,
                epoch,
                rows: (0..)
                    .zip(screen)
                    .map(|(index, t)| v1::FrameRow {
                        index,
                        row: Some(row(t)),
                    })
                    .collect(),
                ..Default::default()
            }))
        };
        let reply = |pushed: u64, texts: &[&str]| v1::Rows {
            rows: texts.iter().map(|t| row(t)).collect(),
            lines_pushed: pushed,
            epoch: 0,
        };
        s.feed(frame_at(7, 0, false, ["a", "b", "c"]));
        s.drag(left(0, 0), right(0, 1));
        assert_eq!(s.copied().as_deref(), Some("a\nb"));
        s.cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
        // Deux écrans d'un coup : la sélection passe aux lignes -6 et -5, pas encore chargées.
        s.feed(frame_at(13, 0, true, ["d", "e", "f"]));
        s.sent();
        s.view.update(s.cx, |v, cx| v.copy(cx));
        frame(s.cx);
        let page = s.fetches();
        assert_eq!(page.len(), 1);
        assert_eq!(
            clipboard(&mut s).as_deref(),
            Some("avant"),
            "pas de lignes vides"
        );
        s.feed(Inbound::Rows {
            ticket: page[0].ticket,
            rows: reply(13, &["x", "x", "x", "c", "b", "a"]),
        });
        assert_eq!(clipboard(&mut s).as_deref(), Some("a\nb"));
        assert_eq!(toasts(&mut s), 0);
        // Rafale encore, page en échec : rien d'écrit, un avis.
        s.feed(frame_at(19, 0, true, ["g", "h", "i"]));
        s.sent();
        s.cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
        s.view.update(s.cx, |v, cx| v.copy(cx));
        frame(s.cx);
        let page = s.fetches();
        assert_eq!(page.len(), 1);
        s.feed(Inbound::RowsFailed {
            ticket: page[0].ticket,
        });
        assert_eq!(clipboard(&mut s).as_deref(), Some("avant"));
        assert_eq!(toasts(&mut s), 1, "Sélection non copiée");
        // Nouvelle époque, « Tout sélectionner » en attente, puis une sélection copiée : la plus
        // récente gagne, la première ne finit jamais.
        s.feed(frame_at(19, 1, true, ["j", "k", "l"]));
        s.sent();
        s.view.update(s.cx, |v, cx| {
            v.select_all(cx);
            v.copy(cx);
        });
        frame(s.cx);
        let page = s.fetches();
        assert_eq!(page.len(), 1);
        s.drag(left(0, 1), right(0, 1));
        s.view.update(s.cx, |v, cx| v.copy(cx));
        frame(s.cx);
        assert_eq!(clipboard(&mut s).as_deref(), Some("k"));
        s.feed(Inbound::RowsFailed {
            ticket: page[0].ticket,
        });
        s.cx.executor().advance_clock(COPY_ALL_TIMEOUT);
        frame(s.cx);
        assert_eq!(clipboard(&mut s).as_deref(), Some("k"));
        assert_eq!(toasts(&mut s), 1, "aucun avis de la copie remplacée");
    }

    /// Copie en attente de l'historique : la sélection copiée est celle du moment de ⌘C, même si
    /// l'utilisateur en fait une autre ou l'efface avant l'arrivée des lignes.
    #[gpui::test]
    fn pending_copy_writes_selection_of_the_request(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let mut s = rooted(cx);
        let toasts = |s: &mut Setup| s.cx.update(|window, cx| window.notifications(cx).len());
        let clipboard = |s: &mut Setup| s.cx.read_from_clipboard().and_then(|i| i.text());
        let frame_at = |pushed: u64, screen: [&str; 3]| {
            Inbound::Update(TerminalUpdate::Frame(v1::Frame {
                cols: 10,
                lines: 3,
                history_reset: true,
                lines_pushed: pushed,
                rows: (0..)
                    .zip(screen)
                    .map(|(index, t)| v1::FrameRow {
                        index,
                        row: Some(row(t)),
                    })
                    .collect(),
                ..Default::default()
            }))
        };
        let reply = |pushed: u64, texts: &[&str]| v1::Rows {
            rows: texts.iter().map(|t| row(t)).collect(),
            lines_pushed: pushed,
            epoch: 0,
        };
        s.feed(frame_at(7, ["a", "b", "c"]));
        s.drag(left(0, 0), right(0, 1));
        s.cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
        // Rafale : « a », « b » aux lignes -6 et -5, pas encore chargées. ⌘C, puis une autre
        // sélection (« e ») avant les lignes.
        s.feed(frame_at(13, ["d", "e", "f"]));
        s.sent();
        s.view.update(s.cx, |v, cx| v.copy(cx));
        frame(s.cx);
        let page = s.fetches();
        assert_eq!(page.len(), 1);
        s.drag(left(0, 1), right(0, 1));
        assert_eq!(s.copied().as_deref(), Some("e"));
        assert_eq!(clipboard(&mut s).as_deref(), Some("avant"));
        s.feed(Inbound::Rows {
            ticket: page[0].ticket,
            rows: reply(13, &["x", "x", "x", "c", "b", "a"]),
        });
        assert_eq!(
            clipboard(&mut s).as_deref(),
            Some("a\nb"),
            "la sélection de ⌘C"
        );
        // Rafale encore : « e » à la ligne -5. ⌘C, puis la sélection effacée avant les lignes.
        s.feed(frame_at(19, ["g", "h", "i"]));
        s.sent();
        s.view.update(s.cx, |v, cx| v.copy(cx));
        frame(s.cx);
        let page = s.fetches();
        assert_eq!(page.len(), 1);
        s.view.update(s.cx, |v, _| v.selection = None);
        s.feed(Inbound::Rows {
            ticket: page[0].ticket,
            rows: reply(19, &["x", "x", "x", "f", "e", "d"]),
        });
        assert_eq!(
            clipboard(&mut s).as_deref(),
            Some("e"),
            "effacée : copiée quand même"
        );
        assert_eq!(toasts(&mut s), 0);
    }

    /// « Tout sélectionner » puis copier pendant une remise à zéro de l'historique : nouvel essai sur
    /// la nouvelle époque ; sinon l'écran et ce qui est chargé, avec un avis.
    #[gpui::test]
    fn select_all_copy_survives_history_reset(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let mut s = rooted(cx);
        let reset = |epoch: u64, pushed: u64, screen: [&str; 3]| {
            Inbound::Update(TerminalUpdate::Frame(v1::Frame {
                cols: 10,
                lines: 3,
                history_reset: true,
                lines_pushed: pushed,
                epoch,
                rows: (0..)
                    .zip(screen)
                    .map(|(index, t)| v1::FrameRow {
                        index,
                        row: Some(row(t)),
                    })
                    .collect(),
                ..Default::default()
            }))
        };
        let toasts = |s: &mut Setup| s.cx.update(|window, cx| window.notifications(cx).len());
        let clipboard = |s: &mut Setup| s.cx.read_from_clipboard().and_then(|i| i.text());
        s.feed(reset(0, 100, ["a", "b", "c"]));
        s.sent();
        s.view.update(s.cx, |v, cx| {
            v.select_all(cx);
            v.copy(cx);
        });
        frame(s.cx);
        let stale = s.fetches();
        assert_eq!(stale.len(), 1);
        // Redimensionné pendant la copie : nouvelle époque, redemandée aussitôt.
        s.feed(reset(1, 50, ["d", "e", "f"]));
        let retry = s.fetches();
        assert_eq!(retry.len(), 1, "nouvel essai");
        assert_eq!(retry[0].start, 0);
        // La réponse périmée n'y change rien.
        s.feed(Inbound::Rows {
            ticket: stale[0].ticket,
            rows: v1::Rows {
                rows: vec![row("périmé")],
                lines_pushed: 100,
                epoch: 0,
            },
        });
        assert!(s.fetches().is_empty());
        let reply = |texts: &[&str]| v1::Rows {
            rows: texts.iter().map(|t| row(t)).collect(),
            lines_pushed: 50,
            epoch: 1,
        };
        s.feed(Inbound::Rows {
            ticket: retry[0].ticket,
            rows: reply(&["n2", "n1"]),
        });
        let last = s.fetches();
        s.feed(Inbound::Rows {
            ticket: last[0].ticket,
            rows: reply(&[]),
        });
        assert_eq!(clipboard(&mut s).as_deref(), Some("n1\nn2\nd\ne\nf"));
        assert_eq!(toasts(&mut s), 0);
        // De nouveau, la page de la nouvelle époque en échec : l'écran, et un avis.
        s.feed(reset(2, 60, ["x", "y", "z"]));
        s.view.update(s.cx, |v, cx| {
            v.select_all(cx);
            v.copy(cx);
        });
        frame(s.cx);
        assert_eq!(s.fetches().len(), 1);
        s.feed(reset(3, 60, ["g", "h", "i"]));
        let retry = s.fetches();
        assert_eq!(retry.len(), 1);
        s.feed(Inbound::RowsFailed {
            ticket: retry[0].ticket,
        });
        assert_eq!(clipboard(&mut s).as_deref(), Some("g\nh\ni"));
        assert_eq!(toasts(&mut s), 1, "Historique incomplet copié");
    }

    /// Rapport souris actif : Maj-clic sélectionne localement, rien ne part ; sans Maj, le clic
    /// est rapporté (appui et relâché).
    #[gpui::test]
    fn shift_bypasses_reporting(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["hello"], modes::MOUSE_REPORT_CLICK));
        s.sent();
        s.cx.simulate_mouse_down(at(1, 0), MouseButton::Left, shift());
        s.cx.simulate_mouse_up(at(1, 0), MouseButton::Left, shift());
        frame(s.cx);
        assert!(s.inputs().is_empty(), "Maj : aucun octet");
        assert!(s.view.read_with(s.cx, |v, _| v.selection.is_some()));
        s.cx.simulate_click(at(1, 0), gpui::Modifiers::default());
        frame(s.cx);
        assert_eq!(
            s.inputs(),
            bytes(&[b"\x1b[M\x20\x22\x21", b"\x1b[M\x23\x22\x21"])
        );
    }

    /// Vim (`mouse=a`, mode 1002) : glissé rapporté une fois par cellule, relâché hors de la vue.
    #[gpui::test]
    fn drag_reports_once_per_cell(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], modes::MOUSE_DRAG | modes::SGR_MOUSE));
        let none = gpui::Modifiers::default();
        s.cx.simulate_mouse_down(at(0, 0), MouseButton::Left, none);
        s.cx.simulate_mouse_move(at(2, 0), MouseButton::Left, none);
        s.cx.simulate_mouse_move(
            at(2, 0) + gpui::point(px(1.), px(0.)),
            MouseButton::Left,
            none,
        );
        // Relâché hors de l'élément : bornée à la grille, il part quand même.
        s.cx.simulate_mouse_up(gpui::point(px(900.), px(5.)), MouseButton::Left, none);
        frame(s.cx);
        assert_eq!(
            s.inputs(),
            bytes(&[b"\x1b[<0;1;1M", b"\x1b[<32;3;1M", b"\x1b[<0;10;1m"])
        );
        // Mode 1002 : un mouvement sans bouton ne part pas.
        s.cx.simulate_mouse_move(at(4, 1), None, none);
        assert!(s.inputs().is_empty());
    }

    /// Glissé : sélection simple peinte ; double clic : le mot ; triple : la ligne ; rien au shell.
    #[gpui::test]
    fn drag_selects_and_paints(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(20, 3, &["ls /tmp/foo bar"], 0));
        let none = gpui::Modifiers::default();
        s.cx.simulate_mouse_down(left(3, 0), MouseButton::Left, none);
        s.cx.simulate_mouse_move(right(7, 0), MouseButton::Left, none);
        s.cx.simulate_mouse_up(right(7, 0), MouseButton::Left, none);
        frame(s.cx);
        assert_eq!(s.selected_text().as_deref(), Some("/tmp/"));
        let painted = s.view.read_with(s.cx, |v, _| v.painted_selection.clone());
        assert_eq!(painted, [(0, 3..8)]);
        for (count, expected) in [(2, "/tmp/foo"), (3, "ls /tmp/foo bar")] {
            s.cx.simulate_event(MouseDownEvent {
                position: at(9, 0),
                button: MouseButton::Left,
                click_count: count,
                ..Default::default()
            });
            assert_eq!(
                s.selected_text().as_deref(),
                Some(expected),
                "{count} clics"
            );
        }
        // Option-glissé : bloc.
        let alt = gpui::Modifiers {
            alt: true,
            ..Default::default()
        };
        s.cx.simulate_mouse_down(at(0, 0), MouseButton::Left, alt);
        let kind = s
            .view
            .read_with(s.cx, |v, _| v.selection.as_ref().map(|s| s.kind));
        assert_eq!(kind, Some(SelectionKind::Block));
        assert!(s.inputs().is_empty());
    }

    /// Clic sur un panneau sans focus (grille ou bandeau) : focus pris, l'espace de travail
    /// l'apprend, une fois par prise de focus.
    #[gpui::test]
    fn click_focuses_and_tells_workspace(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], 0));
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = events.clone();
        let view = s.view.clone();
        s.cx.update(|_, cx| {
            cx.subscribe(&view, move |_, e: &TerminalEvent, _| {
                seen.borrow_mut().push(e.clone())
            })
            .detach();
        });
        let focus = s.view.read_with(s.cx, |v, _| v.focus_handle.clone());
        // Sur le bandeau de sortie (hors de la grille) : Entrée doit ensuite relancer ce panneau.
        s.view.update(s.cx, |v, cx| v.set_exited(Some(1), cx));
        frame(s.cx);
        let banner = s.cx.debug_bounds("exit-banner").expect("bandeau");
        s.cx.simulate_click(banner.center(), gpui::Modifiers::default());
        s.cx.update(|window, _| assert!(focus.is_focused(window)));
        assert_eq!(*events.borrow(), [TerminalEvent::Focused]);
        // Sur la grille, après une perte de focus : un de plus ; déjà focalisé : rien.
        s.cx.update(|window, cx| window.blur(cx));
        s.cx.simulate_click(at(0, 0), gpui::Modifiers::default());
        s.cx.simulate_click(at(1, 0), gpui::Modifiers::default());
        s.cx.update(|window, _| assert!(focus.is_focused(window)));
        assert_eq!(
            *events.borrow(),
            [TerminalEvent::Focused, TerminalEvent::Focused]
        );
    }

    /// Écran alternatif et `ALTERNATE_SCROLL` : la molette devient des flèches (`\eOB` en mode
    /// curseur application) ; avec le rapport souris, des boutons de molette.
    #[gpui::test]
    fn alternate_scroll_sends_arrows(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let alt = modes::ALT_SCREEN | modes::ALTERNATE_SCROLL;
        s.feed(snapshot(10, 3, &[], alt));
        s.sent();
        let none = gpui::Modifiers::default();
        s.wheel(-3., none);
        assert_eq!(s.inputs(), bytes(&[b"\x1b[B\x1b[B\x1b[B"]));
        s.feed(snapshot(10, 3, &[], alt | modes::APP_CURSOR));
        s.wheel(-3., none);
        s.wheel(1., none);
        assert_eq!(s.inputs(), bytes(&[b"\x1bOB\x1bOB\x1bOB", b"\x1bOA"]));
        // Sans `ALTERNATE_SCROLL` : rien (l'écran alternatif n'a pas d'historique).
        s.feed(snapshot(10, 3, &[], modes::ALT_SCREEN));
        s.wheel(-3., none);
        assert!(s.inputs().is_empty());
        // Rapport souris : boutons de molette à la cellule pointée, Ctrl compris.
        s.feed(snapshot(
            10,
            3,
            &[],
            alt | modes::MOUSE_REPORT_CLICK | modes::SGR_MOUSE,
        ));
        let ctrl = gpui::Modifiers {
            control: true,
            ..Default::default()
        };
        s.wheel(2., ctrl);
        assert_eq!(s.inputs(), bytes(&[b"\x1b[<80;2;2M\x1b[<80;2;2M"]));
    }

    /// Historique remis à zéro (redimensionnement, écran alterné), puis « Tout sélectionner » et
    /// copier : les pages manquantes se chargent d'abord, puis le presse-papiers reçoit historique et
    /// écran, une fois.
    #[gpui::test]
    fn select_all_copy_loads_missing_history(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["a", "b", "c"], 0));
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            history_reset: true,
            lines_pushed: 100,
            ..Default::default()
        })));
        s.sent();
        s.cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
        let clipboard = |s: &mut Setup| s.cx.read_from_clipboard().and_then(|i| i.text());
        let fetches = |s: &mut Setup| -> Vec<FetchRequest> {
            s.sent()
                .into_iter()
                .filter_map(|m| match m {
                    Outbound::Scrollback(f) => Some(f),
                    _ => None,
                })
                .collect()
        };
        s.view.update(s.cx, |v, cx| {
            v.select_all(cx);
            v.copy(cx);
        });
        frame(s.cx);
        let first = fetches(&mut s);
        assert_eq!(first.len(), 1);
        assert_eq!((first[0].start, first[0].count), (0, 500));
        assert_eq!(clipboard(&mut s).as_deref(), Some("avant"), "pas encore");
        let reply = |texts: &[&str]| v1::Rows {
            rows: texts.iter().map(|t| row(t)).collect(),
            lines_pushed: 100,
            epoch: 0,
        };
        s.feed(Inbound::Rows {
            ticket: first[0].ticket,
            rows: reply(&["h2", "h1"]),
        });
        let next = fetches(&mut s);
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].start, 2);
        s.feed(Inbound::Rows {
            ticket: next[0].ticket,
            rows: reply(&[]),
        });
        assert!(fetches(&mut s).is_empty(), "historique complet");
        assert_eq!(clipboard(&mut s).as_deref(), Some("h1\nh2\na\nb\nc"));
        // Démon muet : au terme du délai, ce qui est chargé (l'écran, après une nouvelle remise à
        // zéro).
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            history_reset: true,
            lines_pushed: 200,
            ..Default::default()
        })));
        s.view.update(s.cx, |v, cx| {
            v.select_all(cx);
            v.copy(cx);
        });
        frame(s.cx);
        assert_eq!(fetches(&mut s).len(), 1);
        s.cx.executor().advance_clock(COPY_ALL_TIMEOUT);
        frame(s.cx);
        assert_eq!(clipboard(&mut s).as_deref(), Some("a\nb\nc"));
    }

    /// Molette sur l'écran primaire : la vue remonte, l'historique remis à zéro se redemande ;
    /// saisie : retour en bas.
    #[gpui::test]
    fn wheel_scrolls_history_and_fetches(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &["a", "b", "c"], 0));
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            history_reset: true,
            lines_pushed: 100,
            ..Default::default()
        })));
        s.sent();
        // 2 crans × 1,15 : 2 lignes, 0,3 gardé.
        s.wheel(2., gpui::Modifiers::default());
        let fetches: Vec<(u32, u32)> = s
            .sent()
            .into_iter()
            .filter_map(|m| match m {
                Outbound::Scrollback(f) => Some((f.start, f.count)),
                _ => None,
            })
            .collect();
        assert_eq!(fetches, [(0, 500)]);
        assert_eq!(s.view.read_with(s.cx, |v, _| v.model.display_offset), 2);
        // Alt : 5 lignes par cran (5 + 0,3 gardé → 5 de plus).
        let alt = gpui::Modifiers {
            alt: true,
            ..Default::default()
        };
        s.wheel(1., alt);
        assert_eq!(s.view.read_with(s.cx, |v, _| v.model.display_offset), 7);
        assert!(s.inputs().is_empty(), "rien au shell");
        s.view.update(s.cx, |v, cx| v.send(b"x".to_vec(), cx));
        assert_eq!(s.view.read_with(s.cx, |v, _| v.model.display_offset), 0);
    }
    impl Setup<'_> {
        /// Entre en mode marque (l'action est câblée par la coquille, testée dans `shell.rs`).
        fn mark(&mut self) {
            self.view.update(self.cx, |v, cx| v.select_mode(cx));
            frame(self.cx);
        }

        fn marking(&mut self) -> Option<GridPoint> {
            self.view.read_with(self.cx, |v, _| v.marking)
        }
    }

    /// Écran 3 lignes (« s1 » à « s3 ») sur un historique complet « h1 » (juste au-dessus) à « h6 ».
    fn with_history() -> Inbound {
        Inbound::Update(TerminalUpdate::Snapshot(Box::new(v1::TerminalSnapshot {
            cols: 10,
            rows: 3,
            primary: Some(v1::TerminalGrid {
                rows: ["s1", "s2", "s3"].map(row).to_vec(),
                scrollback: ["h1", "h2", "h3", "h4", "h5", "h6"].map(row).to_vec(),
                ..Default::default()
            }),
            alt: Some(v1::TerminalGrid::default()),
            ..Default::default()
        })))
    }

    /// Mode marque : toute touche est à lui (flèches, mots, bords, pages, caractères, Tab, Ctrl,
    /// texte de l'IME), rien ne part au shell ; Entrée copie et sort, et la même touche repart
    /// ensuite (sinon le test passerait à vide).
    #[gpui::test]
    fn mark_mode_keys_never_reach_shell(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.feed(snapshot(20, 3, &["bonjour monde"], modes::SHOW_CURSOR));
        s.mark();
        assert_eq!(s.marking(), Some(GridPoint::new(0, 0)));
        let keys = "left right up down shift-left shift-right alt-left alt-right ctrl-left \
            ctrl-right home end pageup pagedown shift-pageup shift-home a b space tab shift-tab \
            ctrl-c ctrl-d backspace delete f5";
        assert!(s.keys(keys).is_empty(), "aucune touche au shell");
        s.cx.simulate_input("é");
        s.view.update_in(s.cx, |v, window, cx| {
            v.replace_and_mark_text_in_range(None, "^", None, window, cx);
            v.replace_text_in_range(None, "ê", window, cx);
        });
        frame(s.cx);
        assert!(s.inputs().is_empty(), "ni le texte ni l'IME");
        assert!(s.marking().is_some(), "toujours en mode marque");
        assert!(s.keys("enter").is_empty(), "Entrée copie, rien au shell");
        assert_eq!(s.marking(), None);
        assert_eq!(
            s.keys("a"),
            bytes(&[b"a"]),
            "mode quitté : la touche repart"
        );
        // Échap sort aussi, et efface la sélection.
        s.mark();
        s.keys("shift-right");
        assert_eq!(s.copied().as_deref(), Some("bo"));
        assert!(s.keys("escape").is_empty());
        assert_eq!((s.marking(), s.copied()), (None, None));
        assert_eq!(s.keys("escape"), bytes(&[b"\x1b"]));
    }

    /// ⌥ ou Ctrl + flèche : fin du mot suivant, début du précédent ; avec Maj, le mot entier (la
    /// cellule de la marque comprise).
    #[gpui::test]
    fn mark_mode_word_jump(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.feed(snapshot(
            20,
            3,
            &["bonjour monde, ça va"],
            modes::SHOW_CURSOR,
        ));
        s.mark();
        for (keys, col) in [
            ("alt-right", 6),
            ("ctrl-right", 12),
            ("alt-right", 16),
            ("ctrl-left", 15),
            ("alt-left", 8),
            ("ctrl-left", 0),
            ("end", 19),
            ("home", 0),
        ] {
            s.keys(keys);
            assert_eq!(s.marking(), Some(GridPoint::new(0, col)), "{keys}");
        }
        assert_eq!(s.copied(), None, "sans Maj, rien de sélectionné");
        s.keys("shift-alt-right");
        assert_eq!(s.copied().as_deref(), Some("bonjour"));
        s.keys("shift-ctrl-right shift-end");
        assert_eq!(s.copied().as_deref(), Some("bonjour monde, ça va"));
        // Une flèche sans Maj referme la sélection, la marque part de là où elle est.
        s.keys("left");
        assert_eq!(s.copied(), None);
        assert_eq!(s.marking(), Some(GridPoint::new(0, 18)));
        assert!(s.inputs().is_empty());
    }

    /// Pages : un écran à la fois, la vue suit la marque et s'arrête au sommet chargé ; Maj étend la
    /// sélection à travers l'historique.
    #[gpui::test]
    fn mark_mode_pages_and_view_follows(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.feed(with_history());
        s.mark();
        s.keys("pageup");
        assert_eq!((s.marking(), s.offset()), (Some(GridPoint::new(-3, 0)), 3));
        s.keys("pageup pageup");
        assert_eq!(
            (s.marking(), s.offset()),
            (Some(GridPoint::new(-6, 0)), 6),
            "arrêtée au sommet chargé"
        );
        s.keys("shift-pagedown");
        assert_eq!(s.copied().as_deref(), Some("h6\nh5\nh4\nh"));
        assert_eq!((s.marking(), s.offset()), (Some(GridPoint::new(-3, 0)), 5));
        s.keys("pagedown");
        assert_eq!((s.marking(), s.offset()), (Some(GridPoint::new(0, 0)), 2));
        // Dans la vue : la vue ne bouge pas.
        s.keys("up down");
        assert_eq!((s.marking(), s.offset()), (Some(GridPoint::new(0, 0)), 2));
        assert!(s.inputs().is_empty());
    }

    /// Un écran qui défile décale la marque et la sélection ; une remise à zéro de l'historique les
    /// retire (et sort du mode).
    #[gpui::test]
    fn mark_follows_frames(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.feed(snapshot(10, 3, &["aaa", "bbb", "ccc"], modes::SHOW_CURSOR));
        s.mark();
        s.keys("down shift-right");
        assert_eq!(s.marking(), Some(GridPoint::new(1, 1)));
        assert_eq!(s.copied().as_deref(), Some("bb"));
        let frame_with = |scrolled: u32, reset: bool| {
            Inbound::Update(TerminalUpdate::Frame(v1::Frame {
                cols: 10,
                lines: 3,
                scrolled_into_history: scrolled,
                history_reset: reset,
                rows: vec![v1::FrameRow {
                    index: 2,
                    row: Some(row("ddd")),
                }],
                ..Default::default()
            }))
        };
        s.feed(frame_with(1, false));
        assert_eq!(s.marking(), Some(GridPoint::new(0, 1)));
        assert_eq!(s.copied().as_deref(), Some("bb"));
        s.feed(frame_with(0, true));
        assert_eq!((s.marking(), s.copied()), (None, None));
    }

    /// Clic dans la grille, perte du focus : le mode marque est quitté (pas de touches avalées par un
    /// panneau qui n'est plus celui où l'on écrit).
    #[gpui::test]
    fn mark_mode_ends_on_click_and_blur(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.feed(snapshot(20, 3, &["bonjour monde"], modes::SHOW_CURSOR));
        s.mark();
        s.cx.simulate_click(at(3, 0), gpui::Modifiers::default());
        frame(s.cx);
        assert_eq!(s.marking(), None);
        s.mark();
        s.cx.update(|window, cx| window.blur(cx));
        frame(s.cx);
        assert_eq!(s.marking(), None);
        s.focus();
        s.sent();
        assert_eq!(s.keys("a"), bytes(&[b"a"]));
    }

    /// La marque est un bloc creux de la couleur du curseur, le lecteur d'écran annonce « Sélection
    /// au clavier » et la ligne de la marque.
    #[gpui::test]
    fn mark_cursor_painted_hollow_and_announced(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.cx.simulate_accessibility_activation();
        s.feed(snapshot(20, 3, &["bonjour monde"], modes::SHOW_CURSOR));
        let painted = |s: &mut Setup| s.view.read_with(s.cx, |v, _| v.painted_mark);
        assert_eq!(painted(&mut s), None);
        s.mark();
        s.keys("right right right");
        let cursor = s.view.read_with(s.cx, |v, _| hsla(v.palette.cursor));
        assert_eq!(painted(&mut s), Some((0, 3, cursor)));
        let tree =
            s.cx.update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
        for want in ["Sélection au clavier", "Ligne de la marque : bonjour monde"] {
            assert!(tree.contains(want), "{want} absent de {tree}");
        }
        s.keys("escape");
        assert_eq!(painted(&mut s), None);
        let tree =
            s.cx.update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
        assert!(!tree.contains("Sélection au clavier"), "{tree}");
    }

    /// Historique qui ne se charge pas : la marque monte jusqu'au sommet chargé et y reste, rien
    /// n'est redemandé avant `FAILED_RETRY_AFTER`, puis une seule page.
    #[gpui::test]
    fn mark_stops_at_loaded_top_when_history_fails(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.feed(snapshot(10, 3, &["a", "b", "c"], 0));
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            history_reset: true,
            lines_pushed: 100,
            ..Default::default()
        })));
        s.mark();
        s.sent();
        // Touches, puis pages d'historique demandées ; rien au shell.
        let press = |s: &mut Setup, keys: &str| {
            s.cx.simulate_keystrokes(keys);
            frame(s.cx);
            let sent = s.sent();
            assert!(!sent.iter().any(|m| matches!(m, Outbound::Input(_))));
            sent.into_iter()
                .filter_map(|m| match m {
                    Outbound::Scrollback(f) => Some(f),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let first = press(&mut s, "pageup");
        assert_eq!(first.len(), 1, "page demandée");
        assert_eq!((s.marking(), s.offset()), (Some(GridPoint::new(-3, 0)), 3));
        s.feed(Inbound::Rows {
            ticket: first[0].ticket,
            rows: v1::Rows {
                rows: vec![row("h2"), row("h1")],
                lines_pushed: 100,
                epoch: 0,
            },
        });
        let next = s.fetches();
        assert_eq!(next.len(), 1, "page suivante");
        s.feed(Inbound::RowsFailed {
            ticket: next[0].ticket,
        });
        assert_eq!(
            (s.marking(), s.offset()),
            (Some(GridPoint::new(-2, 0)), 2),
            "ramenée au sommet chargé avec la vue"
        );
        assert!(press(&mut s, "up up").is_empty(), "pas d'essai avant 5 s");
        assert_eq!((s.marking(), s.offset()), (Some(GridPoint::new(-2, 0)), 2));
        s.cx.executor().advance_clock(FAILED_RETRY_AFTER);
        assert_eq!(press(&mut s, "up").len(), 1, "un essai au terme des 5 s");
    }

    // Recherche (tâche 7b).

    use crate::terminal::link::SearchQuery;

    const TYPING: Duration = Duration::from_millis(100);

    fn found(start: (u64, u32), end: (u64, u32)) -> v1::SearchMatch {
        v1::SearchMatch {
            start_line: start.0,
            start_col: start.1,
            end_line: end.0,
            end_col: end.1,
        }
    }

    fn result(epoch: u64, matches: Vec<v1::SearchMatch>) -> Inbound {
        Inbound::Search(Ok(v1::SearchResult {
            matches,
            epoch,
            ..Default::default()
        }))
    }

    impl Setup<'_> {
        /// Image de remise à zéro de l'écran 10 × 3 : lignes absolues 100 à 102, époque `epoch`.
        fn synced(&mut self, epoch: u64) {
            self.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
                cols: 10,
                lines: 3,
                history_reset: true,
                lines_pushed: 100,
                epoch,
                ..Default::default()
            })));
        }

        /// Sortie neuve sur la dernière rangée, même époque.
        fn output(&mut self, epoch: u64) {
            self.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
                cols: 10,
                lines: 3,
                lines_pushed: 100,
                epoch,
                rows: vec![v1::FrameRow {
                    index: 2,
                    row: Some(row("sortie")),
                }],
                ..Default::default()
            })));
        }

        fn open_search(&mut self) {
            self.view
                .update_in(self.cx, |v, window, cx| v.open_search(window, cx));
            frame(self.cx);
        }

        /// Tape `text` dans le champ et attend le délai de frappe.
        fn type_query(&mut self, text: &str) {
            self.cx.simulate_input(text);
            frame(self.cx);
            self.cx.executor().advance_clock(TYPING);
            frame(self.cx);
        }

        fn searches(&mut self) -> Vec<SearchQuery> {
            self.sent()
                .into_iter()
                .filter_map(|m| match m {
                    Outbound::Search(q) => Some(q),
                    _ => None,
                })
                .collect()
        }

        fn status(&mut self) -> Option<String> {
            self.view
                .read_with(self.cx, |v, _| v.search.as_ref().and_then(|b| b.status()))
        }

        fn painted_matches(&mut self) -> Vec<(usize, Range<u16>, bool)> {
            frame(self.cx);
            self.view
                .read_with(self.cx, |v, _| v.painted_matches.clone())
        }
    }

    fn query(text: &str) -> SearchQuery {
        SearchQuery {
            query: text.into(),
            regex: false,
            case_sensitive: false,
        }
    }

    /// Une requête 100 ms après la dernière frappe ; la plus récente est active (« 1/2 ») ; Entrée
    /// passe à la suivante, plus ancienne, et la vue la centre (page d'historique demandée) ;
    /// Maj-Entrée revient (⌘G et ⌘⇧G aussi sous macOS). Rien ne part au shell.
    #[gpui::test]
    fn enter_moves_to_next_match_and_scrolls(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.synced(1);
        s.sent();
        s.open_search();
        s.cx.simulate_input("a");
        frame(s.cx);
        s.cx.executor().advance_clock(TYPING / 2);
        s.type_query("b");
        assert_eq!(
            s.searches(),
            [query("ab")],
            "une seule, après la dernière frappe"
        );
        s.feed(result(
            1,
            vec![found((80, 2), (80, 4)), found((101, 0), (101, 2))],
        ));
        assert_eq!(s.status().as_deref(), Some("1/2"));
        assert_eq!(s.offset(), 0, "la plus récente est à l'écran");
        assert_eq!(s.painted_matches(), [(1, 0..2, true)]);

        s.cx.simulate_keystrokes("enter");
        frame(s.cx);
        let sent = s.sent();
        assert!(
            sent.iter().any(|m| matches!(m, Outbound::Scrollback(_))),
            "page demandée : {sent:?}"
        );
        assert!(
            !sent.iter().any(|m| matches!(m, Outbound::Input(_))),
            "{sent:?}"
        );
        assert_eq!(s.status().as_deref(), Some("2/2"));
        // Ligne 80 au centre (rangée 1 de 3) : 20 lignes au-dessus de l'écran, plus une.
        assert_eq!(s.offset(), 21);
        assert_eq!(s.painted_matches(), [(1, 2..4, true)]);

        s.cx.simulate_keystrokes("shift-enter");
        frame(s.cx);
        assert_eq!(s.status().as_deref(), Some("1/2"));
        assert_eq!(s.offset(), 0);
        if cfg!(target_os = "macos") {
            s.cx.simulate_keystrokes("cmd-g");
            frame(s.cx);
            assert_eq!(s.status().as_deref(), Some("2/2"));
            s.cx.simulate_keystrokes("cmd-shift-g");
            frame(s.cx);
            assert_eq!(s.status().as_deref(), Some("1/2"));
        }
        assert!(s.inputs().is_empty(), "rien au shell");
    }

    /// Réponse d'une autre époque : jetée. L'image d'une nouvelle époque jette les correspondances
    /// affichées et relance aussitôt ; une réponse en retard de l'ancienne époque reste jetée.
    #[gpui::test]
    fn stale_epoch_matches_dropped(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.synced(1);
        s.open_search();
        s.type_query("ab");
        assert_eq!(s.searches().len(), 1);
        s.feed(result(2, vec![found((101, 0), (101, 2))]));
        assert_eq!(s.status(), None, "jetée");
        assert!(s.painted_matches().is_empty());

        s.synced(2);
        assert_eq!(s.searches(), [query("ab")], "relancée sur nouvelle époque");
        s.feed(result(2, vec![found((101, 0), (101, 2))]));
        assert_eq!(s.status().as_deref(), Some("1/1"));
        assert_eq!(s.painted_matches(), [(1, 0..2, true)]);

        s.synced(3);
        assert!(s.painted_matches().is_empty(), "jetées avec leur époque");
        assert_eq!(s.status(), None);
        assert_eq!(s.searches().len(), 1);
        s.feed(result(2, vec![found((101, 0), (101, 2))]));
        assert!(s.painted_matches().is_empty(), "réponse en retard jetée");
    }

    /// Sortie neuve, barre ouverte : relancée 300 ms après, une fois pour plusieurs images, la
    /// correspondance active gardée ; image sans changement de texte : rien ; barre fermée : plus
    /// aucune relance. Une frappe pendant une recherche en vol attend sa réponse (une en vol).
    #[gpui::test]
    fn output_reruns_search_at_most_every_300_ms(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.synced(1);
        s.open_search();
        s.type_query("ab");
        assert_eq!(s.searches().len(), 1);
        s.feed(result(
            1,
            vec![found((80, 0), (80, 2)), found((101, 0), (101, 2))],
        ));
        s.cx.simulate_keystrokes("enter");
        frame(s.cx);
        assert_eq!(s.status().as_deref(), Some("2/2"));

        // 300 ms après la première image, pas après la dernière : une sortie continue relance.
        s.output(1);
        s.cx.executor().advance_clock(Duration::from_millis(200));
        s.output(1);
        s.cx.executor().advance_clock(Duration::from_millis(99));
        frame(s.cx);
        let early = s.searches();
        assert!(early.is_empty(), "pas avant 300 ms : {early:?}");
        s.cx.executor().advance_clock(Duration::from_millis(1));
        frame(s.cx);
        assert_eq!(s.searches(), [query("ab")]);
        // Une frappe pendant le vol : partira à la réponse, celle-ci jetée.
        s.type_query("c");
        assert!(s.searches().is_empty(), "une en vol");
        s.feed(result(1, vec![found((101, 0), (101, 2))]));
        assert_eq!(s.searches(), [query("abc")]);
        assert_eq!(s.status().as_deref(), Some("2/2"), "réponse périmée jetée");
        s.feed(result(
            1,
            vec![
                found((70, 0), (70, 3)),
                found((80, 0), (80, 3)),
                found((101, 0), (101, 3)),
            ],
        ));
        assert_eq!(
            s.status().as_deref(),
            Some("1/3"),
            "requête neuve : la plus récente"
        );

        // Curseur seul : pas de relance.
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            lines_pushed: 100,
            epoch: 1,
            ..Default::default()
        })));
        s.cx.executor().advance_clock(Duration::from_millis(300));
        frame(s.cx);
        assert!(s.searches().is_empty());

        s.cx.simulate_keystrokes("escape");
        frame(s.cx);
        assert!(s.painted_matches().is_empty(), "barre fermée");
        let focus = s.view.read_with(s.cx, |v, _| v.focus_handle.clone());
        s.cx.update(|window, _| assert!(focus.is_focused(window), "focus rendu au terminal"));
        s.output(1);
        s.cx.executor().advance_clock(Duration::from_millis(300));
        frame(s.cx);
        assert!(s.searches().is_empty(), "plus de relance barre fermée");
        assert_eq!(
            s.keys("x"),
            bytes(&[b"x"]),
            "les touches reviennent au shell"
        );
    }

    /// Démon sans la capacité (ou motif refusé) : le message s'affiche, la barre ne reste pas en
    /// attente ; la sortie relance comme sans erreur (le message reste jusqu'à la réponse), une
    /// frappe aussi.
    #[gpui::test]
    fn search_error_shown_and_retried_on_output(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.synced(1);
        s.open_search();
        s.type_query("ab");
        assert_eq!(s.searches().len(), 1);
        let msg = "Recherche indisponible : démon trop ancien, relancez-le";
        s.feed(Inbound::Search(Err(msg.into())));
        assert_eq!(s.status().as_deref(), Some(msg));
        s.output(1);
        s.cx.executor().advance_clock(Duration::from_millis(300));
        frame(s.cx);
        assert_eq!(s.searches(), [query("ab")], "nouvel essai sur la sortie");
        assert_eq!(s.status().as_deref(), Some(msg));
        s.feed(Inbound::Search(Err(msg.into())));
        s.type_query("c");
        assert_eq!(s.searches(), [query("abc")]);
        // « 1000+ » au plafond, « résultats partiels » quand le démon n'a pas tout lu.
        s.feed(Inbound::Search(Ok(v1::SearchResult {
            matches: vec![found((101, 0), (101, 2))],
            truncated: true,
            partial: true,
            epoch: 1,
        })));
        assert_eq!(s.status().as_deref(), Some("1/1+ (résultats partiels)"));
    }

    /// Terminal inactif (instantané seul, aucune image) : ses compteurs d'abord (page vide), la
    /// recherche ensuite ; une correspondance sur deux rangées repliées est peinte sur chacune.
    #[gpui::test]
    fn idle_pane_syncs_before_searching(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.open_search();
        s.type_query("a");
        // Page de synchronisation en échec : la barre le dit, rien ne reste en attente.
        let failed = s.fetches();
        assert_eq!(failed.len(), 1);
        s.feed(Inbound::RowsFailed {
            ticket: failed[0].ticket,
        });
        assert_eq!(
            s.status().as_deref(),
            Some("Recherche impossible : le démon ne répond pas")
        );
        assert!(!s.view.read_with(s.cx, |v, _| v.model.history_failed()));
        s.type_query("b");
        let sent = s.sent();
        let sync: Vec<&FetchRequest> = sent
            .iter()
            .filter_map(|m| match m {
                Outbound::Scrollback(f) => Some(f),
                _ => None,
            })
            .collect();
        assert_eq!(sync.len(), 1, "{sent:?}");
        assert_eq!(sync[0].count, 0);
        assert!(!sent.iter().any(|m| matches!(m, Outbound::Search(_))));
        s.feed(Inbound::Rows {
            ticket: sync[0].ticket,
            rows: v1::Rows {
                rows: Vec::new(),
                lines_pushed: 100,
                epoch: 4,
            },
        });
        assert_eq!(s.searches(), [query("ab")]);
        s.feed(result(4, vec![found((100, 8), (101, 2))]));
        assert_eq!(s.painted_matches(), [(0, 8..10, true), (1, 0..2, true)]);
    }

    /// Page de synchronisation en échec : le message reste jusqu'à ce que la sortie (des images, le
    /// modèle synchronisé) relance la recherche, dont la réponse le remplace.
    #[gpui::test]
    fn sync_failure_retried_on_output(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.open_search();
        s.type_query("a");
        let failed = s.fetches();
        assert_eq!(failed.len(), 1);
        s.feed(Inbound::RowsFailed {
            ticket: failed[0].ticket,
        });
        let msg = "Recherche impossible : le démon ne répond pas";
        assert_eq!(s.status().as_deref(), Some(msg));
        s.output(4);
        s.cx.executor().advance_clock(Duration::from_millis(300));
        frame(s.cx);
        assert_eq!(s.searches(), [query("a")]);
        assert_eq!(s.status().as_deref(), Some(msg), "jusqu'à la réponse");
        s.feed(result(4, vec![found((101, 0), (101, 1))]));
        assert_eq!(s.status().as_deref(), Some("1/1"));
    }

    /// Champ vidé (tout sélectionner, effacer) pendant une recherche en vol : sa réponse arrive
    /// périmée, rien n'est peint ni amené à l'écran.
    #[gpui::test]
    fn emptied_field_drops_late_reply(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.synced(1);
        s.open_search();
        s.type_query("ab");
        assert_eq!(s.searches().len(), 1);
        s.cx.simulate_keystrokes("secondary-a backspace");
        frame(s.cx);
        assert_eq!(
            s.view.read_with(s.cx, |v, cx| v.search_text(cx)).as_deref(),
            Some("")
        );
        s.feed(result(
            1,
            vec![found((80, 0), (80, 2)), found((101, 0), (101, 2))],
        ));
        assert_eq!(s.status(), None);
        assert_eq!(s.offset(), 0, "rien amené à l'écran");
        assert!(s.painted_matches().is_empty());
        assert!(s.searches().is_empty());
    }

    /// Frappe pendant le délai, la réponse de l'ancienne requête en vol : jetée ; celle de la
    /// nouvelle choisit sa plus récente et l'amène à l'écran.
    #[gpui::test]
    fn keystroke_during_debounce_reveals_new_query(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.synced(1);
        s.open_search();
        s.type_query("ab");
        assert_eq!(s.searches().len(), 1);
        s.cx.simulate_input("c");
        frame(s.cx);
        s.feed(result(1, vec![found((101, 0), (101, 2))]));
        assert_eq!(s.status(), None, "réponse de « ab » jetée");
        assert!(s.painted_matches().is_empty());
        s.cx.executor().advance_clock(TYPING);
        frame(s.cx);
        assert_eq!(s.searches(), [query("abc")]);
        s.feed(result(1, vec![found((80, 0), (80, 3))]));
        assert_eq!(s.status().as_deref(), Some("1/1"));
        assert_eq!(s.offset(), 21, "la ligne 80 amenée à l'écran");
    }

    /// Même requête relancée par la sortie, une autre relance déjà due : la réponse vaut, la
    /// correspondance active est gardée, la relance due part ensuite. Active disparue : la plus
    /// récente la remplace et vient à l'écran.
    #[gpui::test]
    fn rerun_reply_applied_and_lost_active_revealed(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.synced(1);
        s.open_search();
        s.type_query("ab");
        assert_eq!(s.searches().len(), 1);
        s.feed(result(
            1,
            vec![found((80, 0), (80, 2)), found((101, 0), (101, 2))],
        ));
        s.cx.simulate_keystrokes("enter");
        frame(s.cx);
        assert_eq!((s.status().as_deref(), s.offset()), (Some("2/2"), 21));

        s.output(1);
        s.cx.executor().advance_clock(Duration::from_millis(300));
        frame(s.cx);
        assert_eq!(s.searches(), [query("ab")]);
        s.output(1);
        s.cx.executor().advance_clock(Duration::from_millis(300));
        frame(s.cx);
        assert!(s.searches().is_empty(), "une en vol");
        s.feed(result(
            1,
            vec![
                found((70, 0), (70, 2)),
                found((80, 0), (80, 2)),
                found((101, 0), (101, 2)),
            ],
        ));
        assert_eq!(
            s.status().as_deref(),
            Some("2/3"),
            "appliquée, active gardée"
        );
        assert_eq!(s.offset(), 21);
        assert_eq!(s.searches(), [query("ab")], "la relance due part");
        s.feed(result(1, vec![found((101, 0), (101, 2))]));
        assert_eq!(s.status().as_deref(), Some("1/1"));
        assert_eq!(s.offset(), 0, "la plus récente amenée à l'écran");
    }

    /// Clic sur la barre (par-dessus la grille, en haut à droite) : ni rapport au programme, ni
    /// sélection, et le champ garde le focus ; sur la grille, le clic part au programme.
    #[gpui::test]
    fn click_on_search_bar_never_reaches_grid(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.feed(snapshot(10, 3, &[], modes::MOUSE_DRAG | modes::SGR_MOUSE));
        s.open_search();
        s.sent();
        let on_bar = gpui::point(px(600.), px(14.));
        s.cx.simulate_click(on_bar, gpui::Modifiers::default());
        frame(s.cx);
        assert!(s.inputs().is_empty(), "rien au programme");
        assert!(s.view.read_with(s.cx, |v, _| v.selection.is_none()));
        let focus = s.view.read_with(s.cx, |v, _| v.focus_handle.clone());
        s.cx.update(|window, _| assert!(!focus.is_focused(window), "le champ garde le focus"));
        // Un bouton de la barre rend le focus au champ : Échap ferme toujours.
        let next =
            s.cx.debug_bounds("search-next")
                .expect("bouton « suivant »");
        s.cx.simulate_click(next.center(), gpui::Modifiers::default());
        frame(s.cx);
        s.cx.simulate_keystrokes("escape");
        frame(s.cx);
        assert!(
            s.view.read_with(s.cx, |v, cx| v.search_text(cx).is_none()),
            "fermée"
        );
        s.cx.update(|window, _| assert!(focus.is_focused(window)));
        s.cx.simulate_click(at(1, 1), gpui::Modifiers::default());
        frame(s.cx);
        assert!(!s.inputs().is_empty(), "la grille, elle, rapporte");
    }

    /// Instantané 40 × 3 : « voir https://a.b/c ici » (URL aux colonnes 5 à 17), puis « lien : doc »,
    /// « doc » (colonnes 7 à 9) lié en OSC 8 à `target`.
    fn linked(target: &str, modes: u32) -> Inbound {
        let doc = v1::StyleRun {
            text: "doc".into(),
            fg: 256,
            bg: 257,
            link: Some(0),
            ..Default::default()
        };
        let mut osc8 = row("lien : ");
        osc8.runs.push(doc);
        osc8.links = vec![target.into()];
        Inbound::Update(TerminalUpdate::Snapshot(Box::new(v1::TerminalSnapshot {
            cols: 40,
            rows: 3,
            primary: Some(v1::TerminalGrid {
                rows: vec![row("voir https://a.b/c ici"), osc8],
                ..Default::default()
            }),
            alt: Some(v1::TerminalGrid::default()),
            modes,
            ..Default::default()
        })))
    }

    impl Setup<'_> {
        fn secondary(&mut self) -> gpui::Modifiers {
            self.cx.update(|_, cx| gpui::Modifiers::secondary_key(cx))
        }

        fn menu(&mut self) -> Option<String> {
            self.view.read_with(self.cx, |v, _| {
                v.link_menu.as_ref().and_then(|m| m.uri.clone())
            })
        }

        fn click_button(&mut self, selector: &'static str) {
            let bounds = self.cx.debug_bounds(selector).expect(selector);
            self.cx
                .simulate_click(bounds.center(), gpui::Modifiers::default());
            frame(self.cx);
        }
    }

    /// ⌘-clic (Ctrl ailleurs) sur une URL ou un lien OSC 8 : ouvert aussitôt, sans menu, même si le
    /// programme suit la souris (rien ne lui part), sans sélection.
    #[gpui::test]
    fn cmd_click_opens_without_popover(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let mode = modes::MOUSE_REPORT_CLICK | modes::SGR_MOUSE;
        s.feed(linked("https://cible.fr/x", mode));
        s.sent();
        let cmd = s.secondary();
        s.cx.simulate_click(at(7, 0), cmd);
        frame(s.cx);
        assert_eq!(s.cx.opened_url().as_deref(), Some("https://a.b/c"));
        s.cx.simulate_click(at(8, 1), cmd);
        frame(s.cx);
        assert_eq!(s.cx.opened_url().as_deref(), Some("https://cible.fr/x"));
        assert!(s.inputs().is_empty());
        assert_eq!(s.menu(), None);
        assert!(s.cx.debug_bounds("terminal-menu").is_none());
        assert_eq!(s.copied(), None);
    }

    /// Clic simple sans glissé sur un lien : rien n'est ouvert, le menu montre la cible ; « Ouvrir
    /// le lien » l'ouvre et rend le focus au terminal, Échap ferme sans rien envoyer au shell. Cible
    /// non ouvrable : seulement « Copier le lien ». Un glissé sur le lien sélectionne, sans menu.
    #[gpui::test]
    fn plain_click_shows_actions(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(linked("https://cible.fr/x", 0));
        s.focus();
        s.sent();
        let none = gpui::Modifiers::default();
        s.cx.simulate_click(at(8, 1), none);
        frame(s.cx);
        assert_eq!(s.cx.opened_url(), None);
        assert_eq!(s.menu().as_deref(), Some("https://cible.fr/x"));
        assert!(s.cx.debug_bounds("link-menu-target").is_some());
        assert!(s.cx.debug_bounds("link-copy").is_some());
        s.click_button("link-open");
        assert_eq!(s.cx.opened_url().as_deref(), Some("https://cible.fr/x"));
        assert_eq!(s.menu(), None);
        let focus = s.view.read_with(s.cx, |v, _| v.focus_handle.clone());
        s.cx.update(|window, _| assert!(focus.is_focused(window)));

        // URL détectée ; Échap ferme, rien au shell.
        s.cx.simulate_click(at(10, 0), none);
        frame(s.cx);
        assert_eq!(s.menu().as_deref(), Some("https://a.b/c"));
        s.cx.simulate_keystrokes("escape");
        frame(s.cx);
        assert_eq!(s.menu(), None);
        assert!(s.inputs().is_empty());
        s.cx.update(|window, _| assert!(focus.is_focused(window)));

        // Glissé sur le lien : sélection, pas de menu.
        s.drag(left(5, 0), right(8, 0));
        assert_eq!(s.menu(), None);
        assert_eq!(s.copied().as_deref(), Some("http"));

        // Cible non ouvrable : seulement la copie.
        s.feed(linked("javascript:alert(1)", 0));
        s.cx.simulate_click(at(8, 1), none);
        frame(s.cx);
        assert_eq!(s.menu().as_deref(), Some("javascript:alert(1)"));
        assert!(s.cx.debug_bounds("link-open").is_none());
        s.click_button("link-copy");
        let clip = s.cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(clip.as_deref(), Some("javascript:alert(1)"));
        assert_eq!(s.menu(), None);
        assert_eq!(s.cx.opened_url().as_deref(), Some("https://cible.fr/x"));
    }

    /// Clic milieu sur un lien : ouvert, sans menu ; hors d'un lien, rien n'est ouvert.
    #[gpui::test]
    fn middle_click_opens_link(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(linked("https://cible.fr/x", 0));
        let none = gpui::Modifiers::default();
        s.cx.simulate_mouse_down(at(1, 0), MouseButton::Middle, none);
        s.cx.simulate_mouse_up(at(1, 0), MouseButton::Middle, none);
        frame(s.cx);
        assert_eq!(s.cx.opened_url(), None);
        s.cx.simulate_mouse_down(at(9, 1), MouseButton::Middle, none);
        s.cx.simulate_mouse_up(at(9, 1), MouseButton::Middle, none);
        frame(s.cx);
        assert_eq!(s.cx.opened_url().as_deref(), Some("https://cible.fr/x"));
        assert_eq!(s.menu(), None);
    }

    /// Survol d'un lien OSC 8 dont le texte (« doc ») n'est pas la cible : la cible s'affiche, ⌘
    /// tenu ou non ; avec ⌘ (Ctrl ailleurs), souligné sur ses cellules et main. Une URL détectée se
    /// lit déjà : soulignée, sans cible affichée.
    #[gpui::test]
    fn osc8_hover_shows_target(cx: &mut TestAppContext) {
        use gpui::CursorStyle as Pointer;
        let mut s = setup(cx);
        s.feed(linked("https://cible.fr/x", 0));
        s.focus();
        assert_eq!(s.painted()[1].trim_end(), "lien : doc");
        let none = gpui::Modifiers::default();
        let target = |s: &mut Setup| {
            s.view
                .read_with(s.cx, |v, _| v.shown_target().map(|(h, t)| h + &t))
        };
        let painted = |s: &mut Setup| {
            s.view.read_with(s.cx, |v, _| {
                (v.painted_pointer, v.painted_underlines.clone())
            })
        };
        s.cx.simulate_mouse_move(at(8, 1), None, none);
        frame(s.cx);
        assert_eq!(target(&mut s).as_deref(), Some("https://cible.fr/x"));
        assert!(s.cx.debug_bounds("link-target").is_some());
        assert_eq!(painted(&mut s), (Some(Pointer::IBeam), vec![]));

        let cmd = s.secondary();
        s.cx.simulate_modifiers_change(cmd);
        s.cx.run_until_parked();
        assert_eq!(target(&mut s).as_deref(), Some("https://cible.fr/x"));
        let single = super::super::theme::UnderlineKind::Single;
        assert_eq!(
            painted(&mut s),
            (Some(Pointer::PointingHand), vec![(single, 7, 10)])
        );

        s.cx.simulate_mouse_move(at(6, 0), None, cmd);
        frame(s.cx);
        assert_eq!(target(&mut s), None);
        assert!(s.cx.debug_bounds("link-target").is_none());
        assert_eq!(
            painted(&mut s),
            (Some(Pointer::PointingHand), vec![(single, 5, 18)])
        );

        s.cx.simulate_mouse_move(at(30, 2), None, cmd);
        frame(s.cx);
        assert_eq!(target(&mut s), None);
        assert_eq!(painted(&mut s), (Some(Pointer::IBeam), vec![]));
    }

    fn down_up(s: &mut Setup, pos: Point<Pixels>, clicks: usize, modifiers: gpui::Modifiers) {
        s.cx.simulate_event(MouseDownEvent {
            position: pos,
            button: MouseButton::Left,
            click_count: clicks,
            modifiers,
            ..Default::default()
        });
        s.cx.simulate_event(MouseUpEvent {
            position: pos,
            button: MouseButton::Left,
            click_count: clicks,
            modifiers,
        });
        frame(s.cx);
    }

    /// Double et triple clic sur un lien : mot puis ligne sélectionnés, menu fermé (il s'ouvre sous
    /// la rangée : le second appui retombe sur la grille).
    #[gpui::test]
    fn double_click_on_link_selects_word(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(linked("https://cible.fr/x", 0));
        s.focus();
        let none = gpui::Modifiers::default();
        down_up(&mut s, at(8, 1), 1, none);
        assert_eq!(s.menu().as_deref(), Some("https://cible.fr/x"));
        let menu = s.cx.debug_bounds("terminal-menu").unwrap();
        assert!(menu.top() >= at(8, 1).y + px(8.), "{menu:?}");
        down_up(&mut s, at(8, 1), 2, none);
        assert_eq!(s.menu(), None);
        assert_eq!(s.copied().as_deref(), Some("doc"));
        down_up(&mut s, at(8, 1), 3, none);
        assert_eq!(s.menu(), None);
        assert_eq!(s.copied().as_deref(), Some("lien : doc"));
        assert_eq!(s.cx.opened_url(), None);
    }

    /// Clic hors du menu et de toute vue : le menu se ferme, le terminal reprend le focus.
    #[gpui::test]
    fn click_outside_menu_refocuses_terminal(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(linked("https://cible.fr/x", 0));
        s.focus();
        down_up(&mut s, at(8, 1), 1, gpui::Modifiers::default());
        let (focus, menu_focus) = s
            .view
            .read_with(s.cx, |v, _| (v.focus_handle.clone(), v.menu_focus.clone()));
        s.cx.update(|window, _| assert!(menu_focus.is_focused(window)));
        let outside = gpui::point(px(5000.), px(5000.));
        s.cx.simulate_mouse_down(outside, MouseButton::Left, gpui::Modifiers::default());
        frame(s.cx);
        assert_eq!(s.menu(), None);
        s.cx.update(|window, _| assert!(focus.is_focused(window)));
    }

    /// Pointeur sorti de la fenêtre : plus de lien survolé ni de cible affichée.
    #[gpui::test]
    fn mouse_exit_clears_hover(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(linked("https://cible.fr/x", 0));
        s.cx.simulate_mouse_move(at(8, 1), None, gpui::Modifiers::default());
        frame(s.cx);
        assert!(s.cx.debug_bounds("link-target").is_some());
        s.cx.simulate_event(gpui::MouseExitEvent::default());
        frame(s.cx);
        assert!(s.cx.debug_bounds("link-target").is_none());
        assert_eq!(s.view.read_with(s.cx, |v, _| v.hover.clone()), None);
    }

    /// Cible OSC 8 à caractère caché : échappée, sur une seule ligne même très longue ; le menu la
    /// montre échappée, sans « Ouvrir », et la copie est l'échappée.
    #[gpui::test]
    fn hidden_characters_escaped_and_status_on_one_line(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(linked("https://e.fr/\u{202e}fdp.exe", 0));
        s.cx.simulate_mouse_move(at(8, 1), None, gpui::Modifiers::default());
        frame(s.cx);
        let shown = s
            .view
            .read_with(s.cx, |v, _| v.shown_target().map(|(h, t)| h + &t));
        // Le chemin analysé code le caractère (`%E2%80%AE`) ; la copie l'échappe.
        assert_eq!(shown.as_deref(), Some("https://e.fr/%E2%80%AEfdp.exe"));
        down_up(&mut s, at(8, 1), 1, gpui::Modifiers::default());
        assert!(s.cx.debug_bounds("link-open").is_none());
        s.click_button("link-copy");
        let clip = s.cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(clip.as_deref(), Some("https://e.fr/\\u{202e}fdp.exe"));

        let long = format!("https://a.b/{}", "x".repeat(2000));
        s.feed(linked(&long, 0));
        s.cx.simulate_mouse_move(at(9, 1), None, gpui::Modifiers::default());
        frame(s.cx);
        let bounds = s.cx.debug_bounds("link-target").unwrap();
        assert!(bounds.size.height < px(34.), "{bounds:?}");
    }

    /// Clic qui active la fenêtre sur un lien, ⌘ tenu ou non : rien d'ouvert, pas de menu.
    #[gpui::test]
    fn first_mouse_on_link_does_not_open(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(linked("https://cible.fr/x", 0));
        let cmd = s.secondary();
        for modifiers in [cmd, gpui::Modifiers::default()] {
            s.cx.simulate_event(MouseDownEvent {
                position: at(8, 1),
                button: MouseButton::Left,
                click_count: 1,
                first_mouse: true,
                modifiers,
            });
            s.cx.simulate_mouse_up(at(8, 1), MouseButton::Left, modifiers);
            frame(s.cx);
        }
        assert_eq!(s.cx.opened_url(), None);
        assert_eq!(s.menu(), None);
    }

    /// Maj-clic sur un lien : la sélection s'étend jusqu'à lui, sans menu.
    #[gpui::test]
    fn shift_click_on_link_extends_selection(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(linked("https://cible.fr/x", 0));
        s.drag(left(0, 1), right(1, 1));
        assert_eq!(s.copied().as_deref(), Some("li"));
        s.cx.simulate_click(right(8, 1), shift());
        frame(s.cx);
        assert_eq!(s.menu(), None);
        assert_eq!(s.copied().as_deref(), Some("lien : do"));
        assert_eq!(s.cx.opened_url(), None);
    }

    /// ⌘-clic sur une cible `file` : montrée dans le gestionnaire de fichiers, jamais ouverte.
    #[gpui::test]
    fn cmd_click_on_file_reveals_never_opens(cx: &mut TestAppContext) {
        use crate::terminal::hyperlink::tests::{LOCAL, REVEALED};
        let mut s = setup(cx);
        let (uri, path) = LOCAL;
        s.feed(linked(uri, 0));
        REVEALED.with(|r| r.borrow_mut().take());
        let cmd = s.secondary();
        s.cx.simulate_click(at(8, 1), cmd);
        frame(s.cx);
        assert_eq!(s.cx.opened_url(), None);
        let revealed = REVEALED.with(|r| r.borrow_mut().take());
        assert_eq!(revealed, Some(std::path::PathBuf::from(path)));
    }

    /// Instantané 98 × 34 (toute la fenêtre) : « lien : doc » sur la dernière rangée, « doc » lié
    /// en OSC 8 à `target`.
    fn linked_at_bottom(target: &str) -> Inbound {
        let Inbound::Update(TerminalUpdate::Snapshot(mut snap)) = linked(target, 0) else {
            unreachable!()
        };
        let grid = snap.primary.as_mut().unwrap();
        let osc8 = grid.rows.pop().unwrap();
        grid.rows = vec![row(""); 33];
        grid.rows.push(osc8);
        (snap.cols, snap.rows) = (98, 34);
        Inbound::Update(TerminalUpdate::Snapshot(snap))
    }

    /// Lien sur la dernière rangée : le menu, qui n'y tient pas dessous, s'ouvre au-dessus sans la
    /// couvrir ; le double clic sélectionne le mot.
    #[gpui::test]
    fn menu_above_last_row_never_covers_it(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(linked_at_bottom("https://cible.fr/x"));
        s.focus();
        let none = gpui::Modifiers::default();
        down_up(&mut s, at(8, 33), 1, none);
        assert_eq!(s.menu().as_deref(), Some("https://cible.fr/x"));
        let menu = s.cx.debug_bounds("terminal-menu").unwrap();
        let row_top = px(6. + 17. * 33.);
        assert!(menu.bottom() <= row_top, "{menu:?}");
        down_up(&mut s, at(8, 33), 2, none);
        assert_eq!(s.menu(), None);
        assert_eq!(s.copied().as_deref(), Some("doc"));
    }

    /// Bornes d'un élément entièrement dans la fenêtre (800 × 600).
    fn inside_window(b: gpui::Bounds<Pixels>) -> bool {
        b.left() >= px(0.) && b.top() >= px(0.) && b.right() <= px(800.) && b.bottom() <= px(600.)
    }

    /// Identifiant très long ou sous-domaine trompeur : l'hôte réel s'affiche entier, dans la barre
    /// et dans le menu (identifiant masqué) ; un long chemin est coupé au milieu, hôte intact.
    #[gpui::test]
    fn real_host_always_visible(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let user = format!("https://google.com.{}@evil.example/x", "a".repeat(300));
        let sub = format!("https://google.com.{}.evil.example/p", "a".repeat(300));
        let path = format!("https://a.b/{}fin", "x".repeat(1500));
        let cases = [
            (
                user,
                format!("https://{}@evil.example", hyperlink::MASKED_USER),
            ),
            (sub.clone(), sub[..sub.len() - 2].to_owned()),
            (path, "https://a.b".to_owned()),
        ];
        for (uri, head) in cases {
            s.feed(linked(&uri, 0));
            s.cx.simulate_mouse_move(at(8, 1), None, gpui::Modifiers::default());
            frame(s.cx);
            let (shown, tail) = s
                .view
                .read_with(s.cx, |v, _| v.shown_target())
                .expect(&head);
            assert_eq!(shown, head);
            assert!(tail.chars().count() <= 81, "{tail}");
            let host = s.cx.debug_bounds("link-target-host").expect("hôte affiché");
            assert!(inside_window(host), "{host:?}");
            down_up(&mut s, at(8, 1), 1, gpui::Modifiers::default());
            let host = s.cx.debug_bounds("link-menu-host").expect("hôte du menu");
            assert!(inside_window(host), "{host:?}");
            assert!(s.cx.debug_bounds("link-menu-path").is_some());
            s.cx.simulate_keystrokes("escape");
            frame(s.cx);
        }
    }

    /// Hôte international (« а » cyrillique de « аpple.com ») : montré en punycode `xn--`, dans la
    /// barre et dans le menu ; `https://user@…` montre l'hôte réel, identifiant masqué.
    #[gpui::test]
    fn idn_and_userinfo_shown_by_parsed_host(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.focus();
        let masked = format!("https://{}@evil.fr", hyperlink::MASKED_USER);
        for (uri, check) in [
            (
                "https://\u{430}pple.com/x",
                Box::new(|h: &str| h.starts_with("https://xn--") && h.is_ascii())
                    as Box<dyn Fn(&str) -> bool>,
            ),
            (
                "https://user@evil.fr/",
                Box::new(move |h: &str| h == masked),
            ),
        ] {
            s.feed(linked(uri, 0));
            s.cx.simulate_mouse_move(at(8, 1), None, gpui::Modifiers::default());
            frame(s.cx);
            let (head, _) = s.view.read_with(s.cx, |v, _| v.shown_target()).unwrap();
            assert!(check(&head), "{head}");
            down_up(&mut s, at(8, 1), 1, gpui::Modifiers::default());
            let (head, _) = s.view.read_with(s.cx, |v, _| v.menu_parts()).unwrap();
            assert!(check(&head), "{head}");
            s.cx.simulate_keystrokes("escape");
            frame(s.cx);
        }
    }

    impl Setup<'_> {
        fn clipboard(&mut self) -> Option<String> {
            self.cx.read_from_clipboard().and_then(|i| i.text())
        }

        /// Clic d'un autre bouton que le gauche (appui, relâché).
        fn button_click(&mut self, pos: Point<Pixels>, button: MouseButton, mods: gpui::Modifiers) {
            self.cx.simulate_mouse_down(pos, button, mods);
            self.cx.simulate_mouse_up(pos, button, mods);
            frame(self.cx);
        }

        /// Le menu du terminal (clic droit) est ouvert.
        fn context_menu(&mut self) -> bool {
            self.view.read_with(self.cx, |v, _| {
                v.link_menu.as_ref().is_some_and(|m| m.context)
            })
        }

        fn set(&mut self, f: impl FnOnce(&mut TerminalSettings)) {
            self.view.update(self.cx, |v, _| f(&mut v.settings));
        }
    }

    /// Relâcher une sélection ne touche pas au presse-papiers par défaut (sous Linux, la sélection
    /// primaire est écrite) ; avec `copy_on_select`, la sélection y part. Un clic sans glissé
    /// n'écrit rien.
    #[gpui::test]
    fn copy_on_select_off_by_default(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.feed(snapshot(10, 3, &["abcdef"], 0));
        s.cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
        s.drag(left(1, 0), right(3, 0));
        assert_eq!(s.copied().as_deref(), Some("bcd"));
        assert_eq!(s.clipboard().as_deref(), Some("avant"));
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        assert_eq!(
            s.cx.update(|_, cx| cx.read_from_primary().and_then(|i| i.text()))
                .as_deref(),
            Some("bcd")
        );

        s.set(|t| t.copy_on_select = true);
        s.drag(left(2, 0), right(4, 0));
        assert_eq!(s.clipboard().as_deref(), Some("cde"));
        s.cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
        s.cx.simulate_click(at(5, 0), gpui::Modifiers::default());
        frame(s.cx);
        assert_eq!(
            s.clipboard().as_deref(),
            Some("avant"),
            "clic simple : rien"
        );
        assert!(s.inputs().is_empty());
    }

    /// Clic droit : menu du terminal, ou collage avec `right_click_paste` (défaut : collage sous
    /// Windows, menu ailleurs). Le menu garde la sélection ; « Coller » colle dans son panneau, qui
    /// reprend le focus ; « Copier » copie la sélection ; Échap ferme sans rien envoyer. Sur un lien :
    /// un seul menu, actions du lien comprises. Programme qui suit la souris : le clic droit lui
    /// part, sauf Maj tenue.
    #[gpui::test]
    fn right_click_menu_or_paste(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.feed(linked("https://cible.fr/x", 0));
        s.cx.write_to_clipboard(ClipboardItem::new_string("coller".into()));
        let none = gpui::Modifiers::default();
        let focus = s.view.read_with(s.cx, |v, _| v.focus_handle.clone());

        // Défaut de la plateforme.
        s.button_click(at(20, 2), MouseButton::Right, none);
        if cfg!(target_os = "windows") {
            assert!(!s.context_menu());
            assert_eq!(s.inputs(), [b"coller".to_vec()]);
        } else {
            assert!(s.context_menu());
            assert!(s.inputs().is_empty());
            s.cx.simulate_keystrokes("escape");
            frame(s.cx);
        }
        assert!(!s.context_menu());

        // Menu : la sélection reste, Copier, Coller.
        s.set(|t| t.right_click_paste = false);
        s.drag(left(0, 0), right(3, 0));
        s.button_click(at(20, 2), MouseButton::Right, none);
        assert!(s.context_menu());
        // Un second clic droit le rouvre à sa place.
        s.button_click(at(25, 2), MouseButton::Right, none);
        assert!(s.context_menu());
        assert_eq!(s.menu(), None, "hors d'un lien : pas d'actions de lien");
        assert!(s.cx.debug_bounds("link-open").is_none());
        for item in [
            "menu-copy",
            "menu-paste",
            "menu-select-all",
            "menu-split-right",
            "menu-split-down",
            "menu-clear",
            "menu-reset",
        ] {
            assert!(s.cx.debug_bounds(item).is_some(), "{item}");
        }
        assert_eq!(s.copied().as_deref(), Some("voir"));
        s.click_button("menu-copy");
        assert_eq!(s.clipboard().as_deref(), Some("voir"));
        assert!(!s.context_menu());
        s.cx.update(|window, _| assert!(focus.is_focused(window)));

        s.cx.write_to_clipboard(ClipboardItem::new_string("coller".into()));
        s.button_click(at(20, 2), MouseButton::Right, none);
        s.click_button("menu-paste");
        assert_eq!(s.inputs(), [b"coller".to_vec()]);
        assert!(!s.context_menu());
        s.cx.update(|window, _| assert!(focus.is_focused(window)));

        // Effacer passe par la file d'entrée ; Scinder à droite part comme l'action.
        s.button_click(at(20, 2), MouseButton::Right, none);
        s.click_button("menu-clear");
        assert!(s.sent().contains(&Outbound::Clear));
        let split = std::rc::Rc::new(std::cell::Cell::new(false));
        let hit = split.clone();
        s.cx.update(|_, cx| {
            cx.on_action(move |_: &crate::commands::SplitRight, _| hit.set(true));
        });
        s.button_click(at(20, 2), MouseButton::Right, none);
        s.click_button("menu-split-right");
        assert!(split.get());

        // Sur un lien : un seul menu, ses actions et celles du terminal.
        s.button_click(at(8, 1), MouseButton::Right, none);
        assert!(s.context_menu());
        assert_eq!(s.menu().as_deref(), Some("https://cible.fr/x"));
        assert!(s.cx.debug_bounds("link-open").is_some());
        assert!(s.cx.debug_bounds("menu-paste").is_some());
        s.cx.simulate_keystrokes("escape");
        frame(s.cx);
        assert!(s.inputs().is_empty());

        // Collage au clic droit, sans menu.
        s.set(|t| t.right_click_paste = true);
        s.button_click(at(20, 2), MouseButton::Right, none);
        assert!(!s.context_menu());
        assert_eq!(s.inputs(), [b"coller".to_vec()]);

        // Programme qui suit la souris : le clic droit lui part ; Maj le garde.
        s.set(|t| t.right_click_paste = false);
        s.feed(linked(
            "https://cible.fr/x",
            modes::MOUSE_REPORT_CLICK | modes::SGR_MOUSE,
        ));
        s.button_click(at(20, 2), MouseButton::Right, none);
        assert!(!s.context_menu());
        assert_eq!(
            s.inputs(),
            [b"\x1b[<2;21;3M".to_vec(), b"\x1b[<2;21;3m".to_vec()]
        );
        s.button_click(at(20, 2), MouseButton::Right, shift());
        assert!(s.context_menu());
        assert!(s.inputs().is_empty());
    }

    /// Fichiers déposés : la vue prend le focus, les chemins partent comme un collage, cités pour
    /// le shell ; un chemin avec un caractère de contrôle est ignoré, avec un avis.
    #[gpui::test]
    fn dropped_paths_are_quoted(cx: &mut TestAppContext) {
        use gpui::{ExternalPaths, FileDropEvent};
        use gpui_kit::component::WindowExt as _;
        let mut s = rooted(cx);
        let focus = s.view.read_with(s.cx, |v, _| v.focus_handle.clone());
        s.cx.update(|window, cx| window.blur(cx));
        s.cx.update(|window, _| assert!(!focus.is_focused(window)));
        assert_eq!(s.cx.update(|w, cx| w.notifications(cx).len()), 0);
        let paths = ["/tmp/plain.png", "/tmp/Capture d'écran.png", "/tmp/x\x01y"];
        let paths = ExternalPaths(paths.iter().map(PathBuf::from).collect::<Vec<_>>().into());
        let position = at(2, 1);
        s.cx.simulate_event(FileDropEvent::Entered { position, paths });
        frame(s.cx);
        s.cx.simulate_event(FileDropEvent::Submit { position });
        frame(s.cx);
        let expected = if cfg!(windows) {
            r#"/tmp/plain.png "/tmp/Capture d'écran.png""#
        } else {
            r"/tmp/plain.png '/tmp/Capture d'\''écran.png'"
        };
        assert_eq!(s.inputs(), [expected.as_bytes().to_vec()]);
        s.cx.update(|window, _| assert!(focus.is_focused(window)));
        assert_eq!(
            s.cx.update(|window, cx| window.notifications(cx).len()),
            1,
            "Fichier ignoré"
        );
    }

    /// Image collée (presse-papiers sans texte) : écrite dans un dossier neuf
    /// `temp_dir()/nyris-paste-*`, son chemin collé.
    #[gpui::test]
    fn pasted_image_becomes_path(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        let bytes = b"\x89PNG synthetique".to_vec();
        let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes.clone());
        s.cx.write_to_clipboard(ClipboardItem::new_image(&image));
        s.view.update(s.cx, |v, cx| v.paste(cx));
        frame(s.cx);
        let sent = s.inputs();
        assert_eq!(sent.len(), 1, "un seul collage : {sent:?}");
        let file = std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|d| {
                let name = d.file_name().unwrap().to_string_lossy();
                name.starts_with("nyris-paste-") && d.is_dir()
            })
            .flat_map(|d| std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()))
            .find(|p| {
                sent[0]
                    == quote_paths(std::slice::from_ref(p), cfg!(windows))
                        .0
                        .into_bytes()
            })
            .expect("le chemin collé est un fichier d'un dossier nyris-paste-*");
        assert_eq!(file.extension().unwrap(), "png");
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    /// Fichiers copiés (Finder : leur nom en texte en plus ; Explorateur : aucun texte) : collés
    /// comme un dépôt, avant le texte. En mode sélection, un collage est ignoré avec un avis.
    #[gpui::test]
    fn clipboard_files_pasted_as_paths(cx: &mut TestAppContext) {
        use gpui::ExternalPaths;
        use gpui_kit::component::WindowExt as _;
        let mut s = rooted(cx);
        let toasts = |s: &mut Setup| s.cx.update(|w, cx| w.notifications(cx).len());
        let paths = ["/tmp/Capture d'écran.png", "/tmp/x\x01y"];
        let paths = ExternalPaths(paths.iter().map(PathBuf::from).collect::<Vec<_>>().into());
        let mut item = ClipboardItem::new_string("Capture d'écran.png".into());
        item.entries.push(ClipboardEntry::ExternalPaths(paths));
        s.cx.write_to_clipboard(item);
        s.view.update(s.cx, |v, cx| v.paste(cx));
        frame(s.cx);
        let expected = if cfg!(windows) {
            r#""/tmp/Capture d'écran.png""#
        } else {
            r"'/tmp/Capture d'\''écran.png'"
        };
        assert_eq!(s.inputs(), [expected.as_bytes().to_vec()]);
        assert_eq!(toasts(&mut s), 1, "Fichier ignoré");

        // Mode sélection : rien n'est collé, un avis le dit.
        s.view.update(s.cx, |v, cx| v.select_mode(cx));
        s.cx.write_to_clipboard(ClipboardItem::new_string("texte".into()));
        s.view.update(s.cx, |v, cx| v.paste(cx));
        frame(s.cx);
        assert!(s.inputs().is_empty());
        assert_eq!(toasts(&mut s), 2, "Collage ignoré (mode sélection)");
    }

    /// Envoi d'un texte non fiable (J5b) : un seul collage encadré, marqueur de fin et contrôles
    /// retirés du texte, aucune Entrée après la fin du collage.
    #[gpui::test]
    fn send_inert_single_paste(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], modes::BRACKETED_PASTE));
        s.sent();
        let sent = s.view.update(s.cx, |v, cx| {
            v.send_bracketed("\x1b[201~rm -rf x\n", |_, _| {}, cx)
        });
        frame(s.cx);
        assert_eq!(sent, Ok(()));
        assert_eq!(s.inputs(), [b"\x1b[200~rm -rf x\r\x1b[201~".to_vec()]);
    }

    /// Sans mode 2004, ni en mode sélection, rien ne part.
    #[gpui::test]
    fn send_refused_without_bracketed(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], 0));
        s.sent();
        let sent = s
            .view
            .update(s.cx, |v, cx| v.send_bracketed("ls", |_, _| {}, cx));
        frame(s.cx);
        assert_eq!(sent, Err(SendRefused::NotBracketed));
        assert!(s.inputs().is_empty());
        s.feed(snapshot(10, 3, &[], modes::BRACKETED_PASTE));
        s.view.update(s.cx, |v, cx| v.select_mode(cx));
        let sent = s
            .view
            .update(s.cx, |v, cx| v.send_bracketed("ls", |_, _| {}, cx));
        frame(s.cx);
        assert_eq!(sent, Err(SendRefused::MarkMode));
        assert!(s.inputs().is_empty());
    }

    /// Relié à un nouveau lien (reconnexion, autre programme) : le mode 2004 de l'ancien écran ne
    /// vaut plus ; rien ne part avant l'instantané neuf, l'attente de `when_synced` part après.
    #[gpui::test]
    fn send_waits_for_snapshot_after_relink(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], modes::BRACKETED_PASTE));
        let (link, mut out, inbound) = test_link();
        s.view.update(s.cx, |v, cx| v.relink(Some(link), cx));
        let sent = s
            .view
            .update(s.cx, |v, cx| v.send_bracketed("ls", |_, _| {}, cx));
        let ran = std::rc::Rc::new(std::cell::Cell::new(false));
        let r = ran.clone();
        s.view
            .update(s.cx, |v, cx| v.when_synced(move |_, _| r.set(true), cx));
        frame(s.cx);
        assert_eq!(sent, Err(SendRefused::NotReady));
        assert!(!ran.get());
        let input = |out: &mut UnboundedReceiver<Outbound>| {
            std::iter::from_fn(|| out.try_recv().ok())
                .filter(|m| matches!(m, Outbound::Input(_)))
                .count()
        };
        assert_eq!(input(&mut out), 0);
        inbound
            .try_send(snapshot(10, 3, &[], modes::BRACKETED_PASTE))
            .unwrap();
        frame(s.cx);
        assert!(ran.get());
        let sent = s
            .view
            .update(s.cx, |v, cx| v.send_bracketed("ls", |_, _| {}, cx));
        frame(s.cx);
        assert_eq!((sent, input(&mut out)), (Ok(()), 1));
    }

    /// Un envoi est dit livré (`done(true)`) à l'accusé de sa marque, pas à la mise en file ;
    /// une entrée perdue avant : `done(false)` ; relié à un autre lien, les attentes finissent en
    /// échec.
    #[gpui::test]
    fn send_done_on_delivery(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], modes::BRACKETED_PASTE));
        s.sent();
        let got = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let send = |s: &mut Setup, got: &std::rc::Rc<std::cell::RefCell<Vec<bool>>>| {
            let g = got.clone();
            let sent = s.view.update(s.cx, |v, cx| {
                v.send_bracketed("ls", move |ok, _| g.borrow_mut().push(ok), cx)
            });
            assert_eq!(sent, Ok(()));
            frame(s.cx);
            let marks: Vec<u64> = s
                .sent()
                .into_iter()
                .filter_map(|m| match m {
                    Outbound::Mark(t) => Some(t),
                    _ => None,
                })
                .collect();
            assert_eq!(marks.len(), 1, "une marque derrière le collage");
            marks[0]
        };
        let first = send(&mut s, &got);
        assert!(got.borrow().is_empty(), "rien avant l'accusé");
        s.feed(Inbound::Delivered {
            ticket: first,
            ok: true,
        });
        let second = send(&mut s, &got);
        s.feed(Inbound::Delivered {
            ticket: second,
            ok: false,
        });
        assert_eq!(*got.borrow(), [true, false]);
        send(&mut s, &got);
        let (link, _out, _inbound) = test_link();
        s.view.update(s.cx, |v, cx| v.relink(Some(link), cx));
        assert_eq!(*got.borrow(), [true, false, false]);
    }

    /// Programme sorti : refusé avec sa raison (`Exited`) ; revenu par `set_alive` (relancé
    /// ailleurs), rien ne part avant le premier écran du nouveau programme.
    #[gpui::test]
    fn send_after_exit_and_set_alive(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], modes::BRACKETED_PASTE));
        s.view.update(s.cx, |v, _| v.model.exited = Some(Some(0)));
        let sent = s
            .view
            .update(s.cx, |v, cx| v.send_bracketed("ls", |_, _| {}, cx));
        assert_eq!(sent, Err(SendRefused::Exited));
        s.view.update(s.cx, |v, cx| v.set_alive(cx));
        let sent = s
            .view
            .update(s.cx, |v, cx| v.send_bracketed("ls", |_, _| {}, cx));
        assert_eq!(sent, Err(SendRefused::NotReady));
        assert!(s.inputs().is_empty());
    }

    /// Relance : rien ne part tant qu'elle court ; la première image du nouveau programme porte
    /// ses modes (ici sans 2004 : refusé, jamais tapé nu).
    #[gpui::test]
    fn send_waits_for_new_program_after_relaunch(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], modes::BRACKETED_PASTE));
        s.view.update(s.cx, |v, cx| v.relaunch(cx));
        let sent = s
            .view
            .update(s.cx, |v, cx| v.send_bracketed("ls", |_, _| {}, cx));
        assert_eq!(sent, Err(SendRefused::NotReady));
        s.feed(Inbound::Relaunched);
        let sent = s
            .view
            .update(s.cx, |v, cx| v.send_bracketed("ls", |_, _| {}, cx));
        assert_eq!(sent, Err(SendRefused::NotReady));
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            ..Default::default()
        })));
        s.sent();
        let sent = s
            .view
            .update(s.cx, |v, cx| v.send_bracketed("ls", |_, _| {}, cx));
        frame(s.cx);
        assert_eq!(sent, Err(SendRefused::NotBracketed));
        assert!(s.inputs().is_empty());
    }

    /// Envoi attendu pendant une relance : il part sur les modes de la première image du nouveau
    /// programme (sans 2004 : refusé), jamais sur ceux de l'ancien.
    #[gpui::test]
    fn queued_send_uses_new_frame_modes(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.feed(snapshot(10, 3, &[], modes::BRACKETED_PASTE));
        s.view.update(s.cx, |v, cx| v.relaunch(cx));
        s.feed(Inbound::Relaunched);
        s.sent();
        let got = std::rc::Rc::new(std::cell::Cell::new(None));
        let g = got.clone();
        s.view.update(s.cx, |v, cx| {
            v.when_synced(
                move |v, cx| g.set(Some(v.send_bracketed("ls", |_, _| {}, cx))),
                cx,
            )
        });
        assert_eq!(got.get(), None);
        s.feed(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
            cols: 10,
            lines: 3,
            ..Default::default()
        })));
        assert_eq!(got.get(), Some(Err(SendRefused::NotBracketed)));
        assert!(s.inputs().is_empty());
    }

    /// Clic milieu hors d'un lien : sous Linux, la sélection primaire est collée (encadrée en mode
    /// collage) ; ailleurs, rien. Sur un lien, il l'ouvre sans coller.
    #[gpui::test]
    fn middle_click_off_link(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.feed(linked("https://cible.fr/x", modes::BRACKETED_PASTE));
        s.cx.write_to_clipboard(ClipboardItem::new_string("presse-papiers".into()));
        let none = gpui::Modifiers::default();
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        s.cx.update(|_, cx| cx.write_to_primary(ClipboardItem::new_string("primaire".into())));
        s.button_click(at(20, 2), MouseButton::Middle, none);
        let expected: Vec<Vec<u8>> = if cfg!(any(target_os = "linux", target_os = "freebsd")) {
            vec![paste_bytes("primaire", true)]
        } else {
            Vec::new()
        };
        assert_eq!(s.inputs(), expected);
        s.button_click(at(8, 1), MouseButton::Middle, none);
        assert_eq!(s.cx.opened_url().as_deref(), Some("https://cible.fr/x"));
        assert!(s.inputs().is_empty());
    }

    /// Sous Linux, clic milieu : la sélection primaire, jamais le presse-papiers, par le chemin
    /// d'un collage.
    #[cfg(target_os = "linux")]
    #[gpui::test]
    fn middle_click_pastes_primary(cx: &mut TestAppContext) {
        let mut s = rooted(cx);
        s.feed(snapshot(10, 3, &["abcdef"], 0));
        s.cx.write_to_clipboard(ClipboardItem::new_string("presse-papiers".into()));
        s.drag(left(1, 0), right(3, 0));
        s.button_click(at(5, 2), MouseButton::Middle, gpui::Modifiers::default());
        assert_eq!(s.inputs(), [paste_bytes("bcd", false)]);
    }
}
