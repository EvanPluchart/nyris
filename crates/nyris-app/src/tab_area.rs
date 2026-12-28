//! Zone d'onglets d'un espace : la barre d'onglets (`tab_bar`) et les panneaux de terminal de
//! l'onglet montré, rangés selon la disposition enregistrée par le démon. L'app rouverte retrouve
//! ses onglets et ses panneaux où elle les avait laissés.
//!
//! Le `SpaceDoc` tient la disposition et en est le seul écrivain ; la zone en est la vue : elle
//! l'observe, crée, rattache et lâche les vues de terminal, et tient le focus (clavier, champs).
//! Ses gestes d'onglet (créer, fermer, activer, renommer, épingler, colorer, déplacer) passent
//! tous par lui.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnimationExt as _, AnyElement, AnyView, App, ClipboardItem, Context, Div, Entity, EventEmitter,
    FocusHandle, Focusable as _, IntoElement, MouseButton, MouseUpEvent, ParentElement, Pixels,
    Render, Role, SharedString, Size, SpringAnimation, SpringConfig, Styled, Subscription,
    WeakEntity, Window, div, prelude::*, px,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::resizable::{ResizableState, h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use nyris_protocol::v1;
use nyris_protocol::v1::event::Kind;
use nyris_runtime::client::Connection;
use nyris_runtime::layout::{self, Axis, Node};
use nyris_runtime::tabs::{Side, Tab};
use nyris_ui::split_handle::{MIN_PANE, SplitHandle};
use serde_json::{Map, Value};

use crate::commands::ToggleZoomPane;
use crate::gpui_tokio::Tokio;
use crate::keymap::shortcut_text;
use crate::menus::{AppSettings, save_settings, show_toast};
use crate::settings::TerminalSettings;
use crate::space_doc::{
    DEFAULT_SIZE, DocEvent, Format, Placement, ReadOnly, Scope, SpaceDoc, exited_zero, unstarted,
};
use crate::tab_bar::{self, BarState};
use crate::tab_drag::{DragState, DraggedPane, DropHint, Pressed, drop_target};
use crate::terminal::clipboard::{ContextSource, context_text};
use crate::terminal::close_guard;
use crate::terminal::header::{BannerAction, HEADER_HEIGHT};
use crate::terminal::link::{Link, Started, spawn_link, started};
use crate::terminal::model::sanitize_title;
use crate::terminal::view::{TerminalEvent, TerminalView, offline_hint};
use crate::view_slot::{make_view, render_view_slot, view_header};

/// Panneau qui n'a pas le focus (habitude Orca).
const INACTIVE_OPACITY: f32 = 0.9;
/// Passage d'un panneau à l'opacité active ou inactive en 140 ms (Orca
/// `terminalPaneOpacityTransitionMs`) : ressort amorti critique (masse 1, raideur ω², amortissement
/// 2ω), ω ≈ 47,4 rad/s, posé en 140 ms selon `SpringConfig::settle_time` (écart et vitesse sous la
/// précision par défaut de gpui, `fade_settles_in_140_ms`).
const FADE: SpringConfig = SpringConfig::new(2250., 94.87, 1.);
/// Tous les panneaux, connexion perdue : l'écran reste, il ne vit plus.
const DISCONNECTED_OPACITY: f32 = 0.5;

pub struct TabArea {
    /// Document montré, seul écrivain de la disposition.
    pub(crate) doc: Entity<SpaceDoc>,
    /// Portée montrée : la fenêtre complète, ou une fenêtre d'onglets (ses onglets seulement).
    pub(crate) scope: Scope,
    /// Fenêtre d'onglets : onglet montré déjà recopié dans `WinRecord.active_tab`, et `Emptied`
    /// déjà émis.
    recorded: Option<String>,
    emptied: bool,
    /// Son nom (`layout::MAIN`, `layout::FLOATING`, `ws:<id>`), fixe.
    layout: SharedString,
    /// Vues des terminaux de l'onglet montré et des onglets cachés encore chauds (spec J4 §5.5 :
    /// leur flux suit, rien n'est peint).
    pub(crate) views: HashMap<String, Entity<TerminalView>>,
    /// Onglets cachés qui gardent des vues, et depuis quand (horloge de gpui) : la coquille les
    /// stationne selon `parking`.
    pub(crate) hidden: HashMap<String, Instant>,
    /// Onglet montré à la dernière synchronisation ; `None` si l'espace est quitté.
    shown_tab: Option<String>,
    /// Espace quitté (`leave`) : tous ses onglets sont cachés ; son document reste suivi.
    pub(crate) away: bool,
    /// Un état par scission et le focus de ses séparateurs ; vidés à chaque changement de structure
    /// (un chemin ne désigne plus le même nœud).
    splits: Splits,
    /// Place de chaque vue non terminal montrée : son focus (contexte `ViewSlot`, où ⌘W ferme la
    /// vue), qui rend la feuille active en entrant.
    slots: HashMap<String, (FocusHandle, Subscription)>,
    /// Vue de chaque feuille non terminal montrée que ce client sait montrer (`make_view`), gardée
    /// tant que sa feuille est dans un onglet de la portée, même caché : une vue garde son état d'un
    /// onglet à l'autre.
    pub(crate) leaf_views: HashMap<String, AnyView>,
    /// Barre d'onglets : menu, renommage, défilement.
    pub(crate) bar: BarState,
    /// Région F6 « Onglets », posée par la coquille ; la barre la suit.
    pub(crate) region: Option<FocusHandle>,
    /// Onglet actif à la dernière synchronisation : un autre est ramené en vue dans la barre.
    revealed: Option<String>,
    subscriptions: HashMap<String, Subscription>,
    /// Panneaux dont le shell est attendu (`wait_started`) sur la connexion actuelle : jamais deux
    /// attentes pour le même.
    waiting: HashSet<String>,
    /// Panneaux et onglets dont la fermeture attend la sonde du démon : un second « Fermer » est
    /// ignoré.
    probing: HashSet<String>,
    /// Caché (terminal flottant) : aucune vue ; le document reste.
    pub(crate) parked: bool,
    /// Connexion à laquelle les vues sont liées : une autre (ou aucune) les détache.
    linked: Option<Arc<Connection>>,
    /// Dernier chargement du document accordé aux vues.
    seen_loads: u64,
    /// Forme montrée (`shape` : axes et feuilles, dans l'ordre de l'arbre) : une autre jette les états
    /// des scissions, même à feuilles égales (panneau déplacé sous son voisin).
    shown: Vec<String>,
    /// Aperçu de dépôt d'un onglet glissé sur une feuille montrée (`tab_drag`).
    pub(crate) drop: Option<DropHint>,
    /// Le reste du glisser : appui, feuille visée, survol de la barre.
    pub(crate) drag: DragState,
    _doc: [Subscription; 2],
    /// États des agents : la barre redessine ses pastilles.
    _agents: Subscription,
}

/// Dernier panneau retiré (fermé, sorti, oublié) : le terminal flottant se cache.
pub struct Emptied;

impl EventEmitter<Emptied> for TabArea {}

/// L'espace tenu n'existe plus chez le démon (`unknown_workspace` à la création d'un terminal) : la
/// coquille revient à la principale.
pub struct SpaceGone;

impl EventEmitter<SpaceGone> for TabArea {}

/// États des scissions montrées, par onglet et chemin de nœud, et le focus de leurs séparateurs au
/// clavier, par onglet, chemin et rang (`SplitHandle`) : jetés ensemble.
#[derive(Default)]
struct Splits {
    states: HashMap<(String, Vec<usize>), Entity<ResizableState>>,
    focus: HashMap<(String, Vec<usize>, usize), FocusHandle>,
}

impl Splits {
    fn clear(&mut self) {
        self.states.clear();
        self.focus.clear();
    }

    /// Ceux de l'onglet `tab` seulement : ses scissions reprennent les tailles de l'arbre.
    fn forget(&mut self, tab: &str) {
        self.states.retain(|(t, _), _| t != tab);
        self.focus.retain(|(t, ..), _| t != tab);
    }
}

/// Forme de `node` : axes et feuilles, sans tailles ni actif ; les états des scissions ne valent
/// que pour elle.
fn shape(node: &Node) -> Vec<String> {
    match node {
        Node::Split { axis, children, .. } => std::iter::once(format!("{axis:?}("))
            .chain(children.iter().flat_map(shape))
            .chain(std::iter::once(")".to_owned()))
            .collect(),
        _ => node.leaf_ids().into_iter().map(str::to_owned).collect(),
    }
}

/// Feuille agrandie de `tab` montrée seule : présente, dans un arbre d'au moins deux feuilles.
pub(crate) fn zoomed_leaf(tab: &Tab) -> Option<&str> {
    let leaves = tab.tree.leaf_ids();
    tab.zoomed
        .as_deref()
        .filter(|z| leaves.len() >= 2 && leaves.contains(z))
}

/// Texte du bandeau d'un panneau agrandi ; sans raccourci, son titre seul.
fn zoom_banner(keys: Option<&str>) -> String {
    match keys {
        Some(keys) => format!("Panneau agrandi — {keys} pour revenir"),
        None => "Panneau agrandi".into(),
    }
}

/// « Réinitialiser… » (commande `ResetLayout`, toast d'une disposition illisible) : `doc`
/// réinitialisé après confirmation ; refus ou échec dits par un toast. Sans dialogue quand le
/// document n'est pas illisible : le refus vient tout de suite.
pub(crate) fn reset_layout(doc: Entity<SpaceDoc>, window: &mut Window, cx: &mut App) {
    let unreadable = doc.read(cx).read_only() == Some(ReadOnly::Unreadable);
    let run = move |cx: &mut App| {
        let reset = doc.update(cx, |doc, cx| doc.reset(cx));
        cx.spawn(async move |cx| {
            if let Err(error) = reset.await {
                cx.update(|cx| show_toast(Notification::warning(error), cx));
            }
        })
        .detach();
    };
    if !unreadable {
        run(cx);
        return;
    }
    crate::sidebar::menu::confirm(
        window,
        cx,
        "Réinitialiser la disposition ?".into(),
        Some(
            "Les onglets de cet espace sont reconstruits, un par terminal vivant. Aucun terminal \
             n'est fermé ; le document illisible est remplacé."
                .into(),
        ),
        "Réinitialiser",
        run,
    );
}

#[cfg(test)]
thread_local! {
    /// Textes des toasts « lecture seule » montrés (le message d'une `Notification` est privé).
    pub(crate) static READ_ONLY_TOASTS: std::cell::RefCell<Vec<&'static str>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

impl TabArea {
    /// Vue de la portée `scope` de `doc`, qu'elle observe. `sync` lâche toute vue sortie de la
    /// portée ; l'ordre détachement / rattachement entre deux zones n'importe pas (décision T2).
    pub fn for_doc(
        doc: Entity<SpaceDoc>,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = cx.observe_in(&doc, window, |ws, _, window, cx| ws.sync(window, cx));
        let events = cx.subscribe_in(&doc, window, |ws, _, event, window, cx| match event {
            DocEvent::Inserted { pane, focus } => {
                ws.sync(window, cx);
                if *focus && let Some(view) = ws.views.get(pane) {
                    let handle = view.read(cx).focus_handle().clone();
                    window.focus(&handle, cx);
                }
            }
            DocEvent::Emptied => cx.emit(Emptied),
            DocEvent::SpaceGone => cx.emit(SpaceGone),
            // Une fois par document et par connexion, puis à chaque geste refusé. Démon trop
            // ancien : celui de la liaison (« Redémarrer le démon »), qui remplace le sien.
            // Illisible : « Réinitialiser… » vise ce document, flottant compris (C13).
            DocEvent::ReadOnly(ReadOnly::OldDaemon) => {
                crate::daemon_link::old_daemon_toast(ReadOnly::OldDaemon.text(), cx)
            }
            DocEvent::ReadOnly(kind) => {
                struct ReadOnlyToast;
                #[cfg(test)]
                READ_ONLY_TOASTS.with(|t| t.borrow_mut().push(kind.text()));
                let toast = Notification::warning(kind.text()).id::<ReadOnlyToast>();
                let toast = if *kind == ReadOnly::Unreadable {
                    let doc = ws.doc.clone();
                    toast.action(move |_, _, cx| {
                        let (doc, note) = (doc.clone(), cx.entity().downgrade());
                        Button::new("reset-layout")
                            .label("Réinitialiser…")
                            .debug_selector(|| "reset-layout".into())
                            .on_click(move |_, window, cx| {
                                note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
                                reset_layout(doc.clone(), window, cx);
                            })
                    })
                } else {
                    toast
                };
                show_toast(toast, cx);
            }
        });
        let layout = doc.read(cx).name.clone();
        let agents = crate::agent_badge::AgentStates::install(cx);
        let _agents = cx.observe(&agents, |_, _, cx| cx.notify());
        Self {
            doc,
            scope,
            recorded: None,
            emptied: false,
            layout,
            views: HashMap::new(),
            hidden: HashMap::new(),
            shown_tab: None,
            away: false,
            splits: Splits::default(),
            slots: HashMap::new(),
            leaf_views: HashMap::new(),
            bar: BarState::new(),
            region: None,
            revealed: None,
            subscriptions: HashMap::new(),
            waiting: HashSet::new(),
            probing: HashSet::new(),
            parked: false,
            linked: None,
            seen_loads: 0,
            shown: Vec::new(),
            drop: None,
            drag: DragState::default(),
            _doc: [observe, events],
            _agents,
        }
    }

    /// Caché : vues lâchées (flux détachés, rien de peint ni gardé côté app), les terminaux tournent
    /// dans le démon. Le document reste : un terminal en cours de création y arrive, et l'affichage
    /// suivant relit tout. Stationnement des terminaux cachés (J2).
    pub fn park(&mut self, cx: &mut Context<Self>) {
        self.drop_views(cx);
        self.doc.update(cx, |doc, _| doc.park());
    }

    /// La moitié « vues » de `park` : vues lâchées tout de suite (flux détachés), plus aucune
    /// recréée (`parked`) ; le document, partagé avec une autre fenêtre, n'est pas stationné.
    pub(crate) fn drop_views(&mut self, cx: &mut Context<Self>) {
        self.parked = true;
        self.views.clear();
        self.hidden.clear();
        self.shown_tab = None;
        self.subscriptions.clear();
        self.splits.clear();
        self.slots.clear();
        self.leaf_views.clear();
        self.waiting.clear();
        self.shown.clear();
        cx.notify();
    }

    /// Réaffiché : terminaux et disposition relus, vues recréées et rattachées (instantané neuf),
    /// focus au panneau actif ; disposition vide : un terminal neuf, dans le dossier personnel.
    pub fn unpark(&mut self, cx: &mut Context<Self>) -> gpui::Task<()> {
        self.parked = false;
        self.doc.update(cx, |doc, cx| doc.unpark(cx))
    }

    /// Espace quitté : tous ses onglets deviennent cachés et suivent la règle de stationnement ;
    /// son document reste suivi (sortie, sonnerie, disposition d'ailleurs, reconnexion).
    pub(crate) fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.away = true;
        self.doc.update(cx, |doc, _| doc.hold_launch());
        self.sync(window, cx);
    }

    /// Espace repris : l'onglet montré reprend ses vues chaudes, ou en crée (`TerminalAttach` rend
    /// l'instantané).
    pub(crate) fn come_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.away = false;
        self.sync(window, cx);
    }

    /// Onglets `tabs` stationnés : leurs vues lâchées (flux détachés) ; leurs terminaux tournent
    /// dans le démon.
    pub(crate) fn park_tabs(&mut self, tabs: &[String], cx: &mut Context<Self>) {
        let doc = self.doc.read(cx).doc.as_ref();
        let gone: Vec<String> = self
            .views
            .keys()
            .filter(|id| {
                doc.and_then(|d| d.tab_of(id))
                    .is_some_and(|t| tabs.iter().any(|p| p == t))
            })
            .cloned()
            .collect();
        for id in &gone {
            self.views.remove(id);
            self.subscriptions.remove(id);
            self.waiting.remove(id);
        }
        self.hidden.retain(|t, _| !tabs.contains(t));
        cx.notify();
    }

    /// Vue du terminal `id`, d'un onglet de la portée : celle tenue, sinon (onglet stationné) une
    /// neuve, rattachée comme au retour de l'onglet (l'instantané d'attache porte ses modes). Son
    /// onglet compte comme caché depuis maintenant : la règle de stationnement le relâchera. `None`
    /// sans connexion, zone stationnée ou terminal hors de la portée.
    pub(crate) fn wake(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<TerminalView>> {
        if let Some(view) = self.views.get(id) {
            return Some(view.clone());
        }
        let conn = self.connection(cx).filter(|_| !self.parked)?;
        let tab = {
            let doc = self.doc.read(cx);
            let tab = doc.doc.as_ref()?.tab_of(id)?.to_owned();
            (doc.scope_of(&tab) == self.scope).then_some(tab)?
        };
        let link = spawn_link(conn, id.to_owned(), cx);
        self.add_view(id.to_owned(), link, window, cx);
        if self.shown_tab.as_ref() != Some(&tab) {
            self.hidden.insert(tab, cx.background_executor().now());
        }
        cx.notify();
        self.views.get(id).cloned()
    }

    /// `SendNotesToTerminal` : les notes ouvertes de l'espace de cette zone, au terminal (`diff::send`) ;
    /// hors d'un espace (terminal flottant), refusé avec sa raison.
    pub(crate) fn send_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match layout::layout_workspace_id(&self.layout) {
            Some(space) => crate::diff::send::send_notes(space.to_owned(), window, cx),
            None => {
                let text = crate::diff::send::FLOATING;
                crate::source_control::toast(
                    gpui_kit::component::notification::Notification::warning(text),
                    text,
                    cx,
                );
            }
        }
    }

    /// Commande du diff (palette, menu) : la vue active de la zone, si c'est un diff (ou, pour F7, un
    /// conflit) ; sinon un avis, jamais un geste muet.
    pub(crate) fn diff_command(
        &mut self,
        command: crate::diff::DiffCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = self
            .tree(cx)
            .and_then(Node::active_leaf)
            .and_then(|id| self.leaf_views.get(id))
            .cloned();
        if !crate::diff::run_command(view.as_ref(), command, window, cx) {
            let text = crate::diff::NO_DIFF;
            crate::source_control::toast(
                gpui_kit::component::notification::Notification::warning(text),
                text,
                cx,
            );
        }
    }

    pub fn connection(&self, cx: &App) -> Option<Arc<Connection>> {
        self.doc.read(cx).conn.clone()
    }

    pub fn layout(&self) -> &SharedString {
        &self.layout
    }

    fn tree<'a>(&self, cx: &'a App) -> Option<&'a Node> {
        self.doc.read(cx).tree(&self.scope)
    }

    /// Onglets de la portée, dans l'ordre de la barre.
    pub(crate) fn tab_ids_in_scope(&self, cx: &App) -> Vec<String> {
        self.doc
            .read(cx)
            .tabs_in(&self.scope)
            .iter()
            .map(|t| t.id.clone())
            .collect()
    }

    /// Onglet montré par la portée.
    pub(crate) fn shown_id(&self, cx: &App) -> Option<String> {
        self.doc.read(cx).shown(&self.scope).map(|t| t.id.clone())
    }

    /// Place dans le document entier de l'onglet de rang `at` de la portée ; au-delà, la fin.
    fn global_at(&self, at: usize, cx: &App) -> usize {
        let doc = self.doc.read(cx);
        let Some(d) = doc.doc.as_ref() else {
            return 0;
        };
        doc.tabs_in(&self.scope)
            .get(at)
            .and_then(|t| d.tabs.iter().position(|x| x.id == t.id))
            .unwrap_or(d.tabs.len())
    }

    fn active_id(&self, cx: &App) -> Option<String> {
        self.tree(cx)?.active().map(str::to_owned)
    }

    /// `f` sur la vue du panneau actif ; rien sans panneau.
    pub fn on_active(
        &self,
        window: &mut Window,
        cx: &mut App,
        f: impl FnOnce(&mut TerminalView, &mut Window, &mut Context<TerminalView>),
    ) {
        if let Some(view) = self.active_view(cx) {
            view.update(cx, |v, cx| f(v, window, cx));
        }
    }

    /// `f` sur le panneau actif, seulement si c'est sa propre vue qui a le focus : un champ du
    /// panneau (sous le contexte `Terminal`) garde ses touches, la copie, le collage et la sélection
    /// ne visent pas le shell à sa place.
    pub fn on_focused(
        &self,
        window: &Window,
        cx: &mut App,
        f: impl FnOnce(&mut TerminalView, &mut Context<TerminalView>),
    ) {
        if let Some(view) = self.active_view(cx)
            && view.read(cx).focus_handle().is_focused(window)
        {
            view.update(cx, f);
        }
    }

    pub fn is_empty(&self, cx: &App) -> bool {
        self.tree(cx).is_none()
    }

    /// Connecté, premier chargement pas encore fait : ni panneau ni état vide à montrer.
    pub fn is_loading(&self, cx: &App) -> bool {
        let doc = self.doc.read(cx);
        doc.conn.is_some() && !doc.launched && !self.parked
    }

    pub fn active_view(&self, cx: &App) -> Option<Entity<TerminalView>> {
        self.views.get(self.tree(cx)?.active()?).cloned()
    }

    /// Titre du panneau actif : choisi, sinon celui du programme (le titre de la fenêtre passe
    /// par `tab_title`, qui le reprend).
    #[cfg(test)]
    pub fn active_title(&self, cx: &App) -> Option<String> {
        let view = self.active_view(cx)?.read(cx);
        let title = view
            .pane_title
            .clone()
            .or_else(|| view.model.title.clone())?;
        (!title.is_empty()).then_some(title)
    }

    /// Focus au panneau actif, terminal ou vue ; faux s'il n'y en a pas.
    pub fn focus_active(&self, window: &mut Window, cx: &mut App) -> bool {
        let handle = match self.active_view(cx) {
            Some(view) => view.read(cx).focus_handle().clone(),
            None => {
                let leaf = self.tree(cx).and_then(Node::active_leaf);
                let inner = leaf
                    .and_then(|id| self.leaf_views.get(id))
                    .and_then(|view| crate::view_slot::view_focus(view, cx));
                match (inner, leaf.and_then(|id| self.slots.get(id))) {
                    (Some(handle), Some(_)) => handle,
                    (_, Some((handle, _))) => handle.clone(),
                    (_, None) => return false,
                }
            }
        };
        window.focus(&handle, cx);
        true
    }

    /// Connexion (re)faite : disposition et terminaux relus par le document, vues créées ou
    /// rattachées. `focus` : focus au panneau actif (lancement, « Réessayer ») ; sinon (reconnexion
    /// automatique) il ne suit le panneau actif que s'il était dans un terminal, jamais pris à un
    /// champ ou un dialogue. La tâche rendue finit une fois tout accordé.
    #[cfg(all(test, unix))]
    pub fn connected(
        &mut self,
        conn: Arc<Connection>,
        focus: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Task<()> {
        self.doc
            .update(cx, |doc, cx| doc.connected(conn, focus, cx))
    }

    /// Connexion perdue : liens lâchés, écrans gardés et atténués jusqu'à la reconnexion.
    #[cfg(test)]
    pub fn disconnected(&mut self, cx: &mut Context<Self>) {
        self.doc.update(cx, |doc, cx| doc.disconnected(cx));
    }

    /// Événements perdus : terminaux et disposition relus.
    #[cfg(all(test, unix))]
    pub fn resync(&mut self, cx: &mut Context<Self>) -> gpui::Task<()> {
        self.doc.update(cx, |doc, cx| doc.resync(cx))
    }

    /// Un événement du démon : au document (rend le chargement qu'il lance), puis aux vues. Hors
    /// tests, la liaison le passe elle-même au document.
    #[cfg(test)]
    pub fn on_event(
        &mut self,
        event: &v1::Event,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Task<()>> {
        let load = self.doc.update(cx, |doc, cx| doc.on_event(event, cx));
        self.daemon_event(event, cx);
        load
    }

    /// La part des vues d'un événement du démon (le document l'a reçu de la liaison) : sortie en
    /// erreur, titre, dossier, sonnerie.
    pub(crate) fn daemon_event(&mut self, event: &v1::Event, cx: &mut Context<Self>) {
        let Some(kind) = event.kind.as_ref() else {
            return;
        };
        match kind {
            Kind::TerminalExited(exit) if exit.code != Some(0) => {
                if let Some(view) = self.views.get(&exit.terminal_id) {
                    view.update(cx, |v, cx| v.set_exited(exit.code, cx));
                }
            }
            Kind::TerminalTitle(t) => {
                if let Some(view) = self.views.get(&t.terminal_id) {
                    view.update(cx, |v, cx| {
                        v.model.title = t.title.as_deref().map(sanitize_title);
                        cx.notify();
                    });
                }
            }
            Kind::TerminalCwd(c) => {
                // L'en-tête peut montrer le dossier.
                if let Some(view) = self.views.get(&c.terminal_id) {
                    view.update(cx, |v, cx| {
                        v.cwd = Some(c.cwd.clone());
                        cx.notify();
                    });
                }
            }
            Kind::TerminalBell(b) => {
                if let Some(view) = self.views.get(&b.terminal_id) {
                    view.update(cx, |v, cx| v.ring(cx));
                }
            }
            _ => {}
        }
    }

    /// Nouveau terminal après le panneau actif, le long de `axis` : dossier et taille du panneau
    /// actif, sinon le dossier de l'espace (vide : celui que choisit le démon, le dossier personnel
    /// pour la principale) et 80 × 24.
    pub fn new_terminal(&mut self, axis: Axis, cx: &mut Context<Self>) {
        if self.connection(cx).is_none() {
            offline_hint(cx);
            return;
        }
        let (cwd, size) = match self.active_view(cx) {
            Some(view) => {
                let view = view.read(cx);
                (view.cwd.clone(), view.grid_size())
            }
            None => (None, DEFAULT_SIZE),
        };
        let scope = self.scope.clone();
        self.doc.update(cx, |doc, cx| {
            let placement = doc.after_active(&scope, axis);
            doc.create(placement, true, cwd, size, cx)
        });
    }

    /// Documents à onglets : la barre se montre dès qu'il y a un onglet, en v2 comme sur un vieux
    /// démon qui garde un document v2 (lecture seule : les onglets ne sont jamais cachés). Jamais
    /// pour le flottant ni pour un arbre nu, où les gestes d'onglet ne font rien.
    pub fn show_bar(&self, cx: &App) -> bool {
        let doc = self.doc.read(cx);
        doc.name != layout::FLOATING && Self::tabbed(doc) && !doc.tabs_in(&self.scope).is_empty()
    }

    /// Document à onglets : v2, ou v2 gardé par un vieux démon (lecture seule).
    fn tabbed(doc: &SpaceDoc) -> bool {
        doc.format() == Format::V2 || doc.read_only() == Some(ReadOnly::OldDaemon)
    }

    /// Titre montré de l'onglet `tab` (`SpaceDoc::tab_titles`) ; vide s'il n'existe pas.
    pub(crate) fn tab_title(&self, tab: &str, cx: &App) -> String {
        let doc = self.doc.read(cx);
        doc.doc
            .as_ref()
            .and_then(|d| d.tabs.iter().position(|t| t.id == tab))
            .and_then(|at| doc.tab_titles().into_iter().nth(at))
            .unwrap_or_default()
    }

    /// Onglet visé par une commande d'onglet : celui qui a le focus dans la barre, sinon le montré
    /// de la portée. Sans barre (flottant, arbre nu) : aucun.
    pub fn bar_target(&self, window: &Window, cx: &App) -> Option<String> {
        if !self.show_bar(cx) {
            return None;
        }
        let doc = self.doc.read(cx);
        window
            .context_stack()
            .iter()
            .rev()
            .find_map(|c| c.get("tab"))
            .map(|t| t.to_string())
            .filter(|t| doc.doc.as_ref().is_some_and(|d| d.tab(t).is_some()))
            .filter(|t| doc.scope_of(t) == self.scope)
            .or_else(|| self.shown_id(cx))
    }

    /// « + », ⌘T : un onglet neuf en fin de barre, actif et focalisé, dans le dossier du panneau
    /// actif. Arbre nu (flottant, vieux démon) : un terminal à droite, comme en J3.
    pub fn new_tab(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if !Self::tabbed(self.doc.read(cx)) {
            return self.new_terminal(Axis::H, cx);
        }
        if self.doc.update(cx, |doc, cx| doc.refused(cx)) {
            return;
        }
        if self.connection(cx).is_none() {
            offline_hint(cx);
            return;
        }
        let cwd = self.active_view(cx).and_then(|v| v.read(cx).cwd.clone());
        let size = self
            .active_view(cx)
            .map_or(DEFAULT_SIZE, |v| v.read(cx).grid_size());
        let window = self.scope.window().map(str::to_owned);
        self.doc.update(cx, |doc, cx| {
            doc.create(Placement::Tab { window }, true, cwd, size, cx)
        });
    }

    /// Un onglet neuf avec l'agent `launch` (J6b, ⌘⌥T, menu ▾, dialogue « Nouvel agent… ») : le
    /// terminal part dans le dossier du panneau actif, le démon y écrit la commande de l'agent. Arbre
    /// nu (flottant) : un panneau à droite, comme ⌘T. Démon sans `agent.v1` : rien.
    pub(crate) fn new_agent_tab(&mut self, launch: v1::AgentLaunch, cx: &mut Context<Self>) {
        self.new_agent_tab_from(launch, None, cx);
    }

    /// `new_agent_tab` depuis le panneau `from` (commande d'invite de son clic droit) : son dossier et
    /// sa taille, et, sans onglets, à côté de lui ; `None` : le panneau actif.
    fn new_agent_tab_from(
        &mut self,
        launch: v1::AgentLaunch,
        from: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let Some(conn) = self.connection(cx) else {
            offline_hint(cx);
            return;
        };
        if !conn.supports(nyris_protocol::CAP_AGENT) {
            return;
        }
        let view = match from {
            Some(id) => self.views.get(id).cloned(),
            None => self.active_view(cx),
        };
        let (cwd, size) = match view {
            Some(view) => {
                let view = view.read(cx);
                (view.cwd.clone(), view.grid_size())
            }
            None => (None, DEFAULT_SIZE),
        };
        let tabbed = Self::tabbed(self.doc.read(cx));
        let scope = self.scope.clone();
        let from = from.map(str::to_owned);
        self.doc.update(cx, |doc, cx| {
            let beside = from.and_then(|target| Some((doc.tab_of(&target)?, target)));
            let placement = match (tabbed, beside) {
                (true, _) => Placement::Tab {
                    window: scope.window().map(str::to_owned),
                },
                (false, Some((tab, target))) => Placement::Split {
                    tab,
                    target,
                    axis: Axis::H,
                    window: scope.window().map(str::to_owned),
                },
                (false, None) => doc.after_active(&scope, Axis::H),
            };
            doc.create_agent(launch, placement, true, cwd, size, cx)
        });
    }

    /// Un onglet neuf en fin de barre, actif et focalisé, dont le terminal lance `argv` (`gh auth
    /// login`, J5d) dans le dossier de l'espace.
    pub(crate) fn run_in_new_tab(&mut self, argv: Vec<String>, cx: &mut Context<Self>) {
        if self.doc.update(cx, |doc, cx| doc.refused(cx)) {
            return;
        }
        if self.connection(cx).is_none() {
            offline_hint(cx);
            return;
        }
        let window = self.scope.window().map(str::to_owned);
        self.doc.update(cx, |doc, cx| {
            doc.create_running(
                argv,
                Placement::Tab { window },
                true,
                None,
                DEFAULT_SIZE,
                cx,
            )
        });
    }

    /// Feuille `leaf` sortie dans un onglet neuf à la place `at` (`None` : après le sien), actif et
    /// focalisé ; une écriture, aucun terminal tué ni créé. Sans barre (flottant, arbre nu) ou
    /// feuille seule : rien.
    pub fn pane_to_tab(
        &mut self,
        leaf: &str,
        at: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.show_bar(cx) {
            return;
        }
        // Rang dans la barre de la portée : place dans le document entier.
        let at = at.map(|at| self.global_at(at, cx));
        if self.doc.update(cx, |doc, cx| doc.leaf_to_tab(leaf, at, cx)) {
            self.sync(window, cx);
            self.focus_active(window, cx);
        }
    }

    /// « Déplacer le panneau vers un nouvel onglet » : la feuille active (terminal ou vue).
    pub fn active_pane_to_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let leaf = self
            .tree(cx)
            .and_then(|t| t.active_leaf())
            .map(str::to_owned);
        if let Some(leaf) = leaf {
            self.pane_to_tab(&leaf, None, window, cx);
        }
    }

    /// Onglet `tab` rendu actif (clic, Entrée), son panneau actif focalisé. Lecture seule : ici
    /// seulement.
    pub fn activate(&mut self, tab: String, window: &mut Window, cx: &mut Context<Self>) {
        self.doc.update(cx, |doc, cx| doc.activate(&tab, cx));
        // Vues de l'onglet créées tout de suite : le focus va à son panneau actif.
        self.sync(window, cx);
        self.focus_active(window, cx);
    }

    /// Onglet suivant ou précédent de la barre, en boucle (⌘} ⌘{, Ctrl-PgSuiv / PgPréc). Lecture
    /// seule : ici seulement, comme un clic. Sans barre, la touche remonte jusqu'au programme.
    pub fn step_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tab_at(cx, |n, at| {
            let at = at?;
            Some(if forward {
                (at + 1) % n
            } else {
                (at + n - 1) % n
            })
        });
        match tab {
            Some(tab) => self.activate(tab, window, cx),
            None => cx.propagate(),
        }
    }

    /// Onglet suivant ou précédent de la sorte du montré (⌘⌥] ⌘⌥[), compté depuis lui comme
    /// `tab_at`, en boucle ; seul de sa sorte : rien. Lecture seule : ici seulement. Sans barre, la
    /// touche remonte jusqu'au programme.
    pub fn step_same_kind(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.show_bar(cx) {
            return cx.propagate();
        }
        let space = self.doc.read(cx);
        let live = |w: &str| space.windows.contains_key(w);
        let tab = space
            .shown(&self.scope)
            .zip(space.doc.as_ref())
            .and_then(|(shown, doc)| {
                doc.next_same_kind(&shown.id, forward, &live)
                    .map(str::to_owned)
            });
        if let Some(tab) = tab {
            self.activate(tab, window, cx);
        }
    }

    /// Onglet de rang `n` (1–9). Sans lui (ni barre : flottant, ancien démon), la touche remonte
    /// jusqu'au programme, comme en J3 (Alt-chiffre est le `digit-argument` de readline).
    pub fn go_to_tab(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.tab_at(cx, |_, _| n.checked_sub(1)) {
            Some(tab) => self.activate(tab, window, cx),
            None => cx.propagate(),
        }
    }

    /// Onglet de la barre au rang `pick(nombre d'onglets, rang du montré)` ; sans barre : aucun.
    fn tab_at(
        &self,
        cx: &App,
        pick: impl FnOnce(usize, Option<usize>) -> Option<usize>,
    ) -> Option<String> {
        if !self.show_bar(cx) {
            return None;
        }
        let tabs = self.tab_ids_in_scope(cx);
        let shown = self.shown_id(cx);
        let at = tabs.iter().position(|t| Some(t) == shown.as_ref());
        tabs.get(pick(tabs.len(), at)?).cloned()
    }

    /// Ferme l'onglet `tab` (voir `close_tabs`).
    pub fn close_tab(&mut self, tab: String, window: &mut Window, cx: &mut Context<Self>) {
        self.close_tabs(vec![tab], window, cx);
    }

    /// Ferme les autres onglets que `tab`, épinglés exceptés.
    pub fn close_others(&mut self, tab: String, window: &mut Window, cx: &mut Context<Self>) {
        let others = self.tab_ids(cx, |ix, t, at| ix != at && !t.pinned, &tab);
        self.close_tabs(others, window, cx);
    }

    /// Ferme les onglets à droite de `tab`, épinglés exceptés.
    pub fn close_to_right(&mut self, tab: String, window: &mut Window, cx: &mut Context<Self>) {
        let right = self.tab_ids(cx, |ix, t, at| ix > at && !t.pinned, &tab);
        self.close_tabs(right, window, cx);
    }

    /// Onglets de la portée retenus par `keep(rang, onglet, rang de tab)`.
    pub(crate) fn tab_ids(
        &self,
        cx: &App,
        keep: impl Fn(usize, &Tab, usize) -> bool,
        tab: &str,
    ) -> Vec<String> {
        let doc = self.doc.read(cx);
        let tabs = doc.tabs_in(&self.scope);
        let Some(at) = tabs.iter().position(|t| t.id == tab) else {
            return Vec::new();
        };
        tabs.into_iter()
            .enumerate()
            .filter(|(ix, t)| keep(*ix, t, at))
            .map(|(_, t)| t.id.clone())
            .collect()
    }

    /// Ferme les onglets `tabs` : chaque panneau vivant est sondé (`close_guard`) ; des programmes
    /// en cours, ou un onglet épinglé (même au repos), demandent **une** confirmation qui nomme les
    /// panneaux occupés. Puis une seule écriture.
    fn close_tabs(&mut self, tabs: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let leaves: Vec<String> = self.doc.read(cx).doc.as_ref().map_or(Vec::new(), |d| {
            let tabs = tabs.iter().filter_map(|t| d.tab(t));
            tabs.flat_map(|t| t.tree.leaf_ids())
                .map(str::to_owned)
                .collect()
        });
        let again = tabs.clone();
        if self.ask_unsaved(&leaves, window, cx, move |area, window, cx| {
            area.close_tabs_now(again.clone(), window, cx)
        }) {
            return;
        }
        self.close_tabs_now(tabs, window, cx);
    }

    /// Une vue de `leaves` porte des modifications non enregistrées (vue de conflit) : « Fermer
    /// sans enregistrer ? », `then` une fois confirmé ; vrai si la question est posée.
    fn ask_unsaved(
        &self,
        leaves: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> bool {
        let unsaved = leaves.iter().any(|l| {
            self.leaf_views
                .get(l)
                .is_some_and(|v| crate::view_slot::view_unsaved(v, cx))
        });
        if !unsaved {
            return false;
        }
        let this = cx.weak_entity();
        crate::source_control::confirm(
            window,
            cx,
            "Fermer sans enregistrer ?".into(),
            "Les modifications faites ici seront perdues.".into(),
            "Fermer",
            move |window, cx| {
                this.update(cx, |area, cx| then(area, window, cx)).ok();
            },
        );
        true
    }

    fn close_tabs_now(&mut self, tabs: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        if tabs.is_empty() || self.doc.update(cx, |doc, cx| doc.refused(cx)) {
            return;
        }
        let Some(conn) = self.connection(cx) else {
            offline_hint(cx);
            return;
        };
        if tabs.iter().any(|t| self.probing.contains(t)) {
            return;
        }
        let doc = self.doc.read(cx);
        let Some(d) = doc.doc.as_ref() else {
            return;
        };
        let pinned = tabs.iter().any(|t| d.tab(t).is_some_and(|t| t.pinned));
        let exited = |id: &str| doc.list.iter().any(|t| t.terminal_id == id && t.exited);
        let panes: Vec<String> = tabs
            .iter()
            .filter_map(|t| d.tab(t))
            .flat_map(|t| t.tree.panes())
            .filter(|p| !exited(p))
            .map(str::to_owned)
            .collect();
        let probes: Vec<(String, gpui::Task<(v1::ProbeState, String)>)> =
            if close_guard::enabled(cx) {
                panes
                    .into_iter()
                    .map(|p| (p.clone(), close_guard::probe(conn.clone(), p, cx)))
                    .collect()
            } else {
                Vec::new()
            };
        if probes.is_empty() && !pinned {
            self.doc.update(cx, |doc, cx| doc.close_tabs(&tabs, cx));
            return;
        }
        self.probing.extend(tabs.iter().cloned());
        cx.spawn_in(window, async move |this, cx| {
            let mut busy = Vec::new();
            for (id, probe) in probes {
                let (state, command) = probe.await;
                if state != v1::ProbeState::Idle {
                    busy.push((id, command));
                }
            }
            this.update_in(cx, |area, window, cx| {
                for t in &tabs {
                    area.probing.remove(t);
                }
                // Onglets partis entre-temps : rien à fermer pour eux.
                let doc = area.doc.read(cx).doc.as_ref();
                let tabs: Vec<String> = tabs
                    .into_iter()
                    .filter(|t| doc.is_some_and(|d| d.tab(t).is_some()))
                    .collect();
                if tabs.is_empty() {
                    return;
                }
                if busy.is_empty() && !pinned {
                    area.doc.update(cx, |doc, cx| doc.close_tabs(&tabs, cx));
                    return;
                }
                let titles: Vec<(String, String)> = busy
                    .iter()
                    .map(|(id, command)| {
                        let doc = area.doc.read(cx);
                        let title = doc.pane_name(id).unwrap_or_else(|| "Terminal".into());
                        (title, command.clone())
                    })
                    .collect();
                let (heading, description) = close_text(pinned, tabs.len(), &titles);
                let this = cx.weak_entity();
                close_guard::confirm_with(
                    heading,
                    description,
                    !busy.is_empty(),
                    window,
                    cx,
                    move |window, cx| {
                        this.update(cx, |area, cx| {
                            area.doc.update(cx, |doc, cx| doc.close_tabs(&tabs, cx));
                            // Vues accordées tout de suite : le focus va au nouvel onglet actif.
                            area.sync(window, cx);
                            area.focus_active(window, cx);
                        })
                        .ok();
                    },
                );
            })
            .ok();
        })
        .detach();
    }

    /// Champ de renommage de l'onglet `tab`, prérempli et tout sélectionné ; Entrée ou un clic
    /// ailleurs écrit le titre (128 caractères au plus), Échap annule. Vide, ou inchangé (titre
    /// affiché proposé), le titre choisi est retiré : l'onglet suit son programme (comme un panneau,
    /// `TerminalView::finish_rename`, Orca).
    pub fn rename_tab(&mut self, tab: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.doc.update(cx, |doc, cx| doc.refused(cx)) {
            return;
        }
        if self.connection(cx).is_none() {
            offline_hint(cx);
            return;
        }
        let Some((title, chosen)) = self
            .doc
            .read(cx)
            .doc
            .as_ref()
            .and_then(|d| d.tab(&tab))
            .map(|t| (self.tab_title(&t.id, cx), t.title.is_some()))
        else {
            return;
        };
        self.bar.unchanged = if chosen { String::new() } else { title.clone() };
        self.bar.menu = None;
        let input = cx.new(|cx| InputState::new(window, cx).default_value(title));
        input.update(cx, |i, cx| {
            i.select_all(window, cx);
            i.focus(window, cx);
        });
        let events = cx.subscribe_in(
            &input,
            window,
            |area, _, e: &InputEvent, window, cx| match e {
                InputEvent::PressEnter { .. } => area.end_rename(true, window, cx),
                // Clic ailleurs : enregistré (Orca, comme un panneau).
                InputEvent::Blur => area.end_rename(true, window, cx),
                _ => {}
            },
        );
        self.bar.renaming = Some((tab, input));
        self.bar.rename_events = Some(events);
        cx.notify();
    }

    /// Fin du renommage ; `commit` : le titre est écrit s'il change. Le focus revient au panneau
    /// actif s'il était dans le champ.
    pub(crate) fn end_rename(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((tab, input)) = self.bar.renaming.take() else {
            return;
        };
        self.bar.rename_events = None;
        let focused = input.focus_handle(cx).contains_focused(window, cx);
        if commit {
            let text = input.read(cx).value().to_string();
            let unchanged = std::mem::take(&mut self.bar.unchanged);
            self.doc.update(cx, |doc, cx| {
                doc.update(cx, |d| {
                    let title = layout::clean_title(&text)
                        .filter(|t| t.trim() != unchanged.trim() || unchanged.is_empty());
                    match d.tab(&tab) {
                        Some(t) if t.title != title => {
                            d.set_title(&tab, title.as_deref());
                            true
                        }
                        _ => false,
                    }
                })
            });
        }
        if focused {
            self.focus_active(window, cx);
        }
        cx.notify();
    }

    /// Retire le titre choisi de l'onglet `tab`.
    pub fn clear_tab_title(&mut self, tab: String, cx: &mut Context<Self>) {
        self.doc.update(cx, |doc, cx| {
            doc.update(cx, |d| match d.tab(&tab) {
                Some(t) if t.title.is_some() => {
                    d.set_title(&tab, None);
                    true
                }
                _ => false,
            })
        });
    }

    /// Épingle ou désépingle l'onglet `tab` (épinglés en tête de barre).
    pub fn toggle_pin(&mut self, tab: String, cx: &mut Context<Self>) {
        self.doc.update(cx, |doc, cx| {
            doc.update(cx, |d| {
                let Some(pinned) = d.tab(&tab).map(|t| t.pinned) else {
                    return false;
                };
                d.set_pinned(&tab, !pinned);
                true
            })
        });
    }

    /// Couleur de l'onglet `tab` (un nom de `tabs::TAB_COLORS`, ou aucune).
    pub fn set_color(&mut self, tab: String, color: Option<&str>, cx: &mut Context<Self>) {
        let color = color.and_then(nyris_runtime::tabs::clean_color);
        self.doc.update(cx, |doc, cx| {
            doc.update(cx, |d| match d.tab(&tab) {
                Some(t) if t.color != color => {
                    d.set_color(&tab, color);
                    true
                }
                _ => false,
            })
        });
    }

    /// Déplace l'onglet `tab` d'une place (`delta` : -1 ou 1), dans sa partition (épinglés ou non).
    /// Focalisé dans la barre, il garde le focus.
    pub fn move_tab(
        &mut self,
        tab: String,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = |area: &Self, cx: &App| area.tab_ids_in_scope(cx).iter().position(|t| *t == tab);
        let Some(from) = at(self, cx) else {
            return;
        };
        self.move_tab_to(&tab, from.saturating_add_signed(delta), cx);
        // Les onglets de la barre sont focalisés par rang (gpui_base) : le focus resterait au rang
        // quitté, sur le voisin. ←/→ le fait suivre l'onglet déplacé.
        // ponytail: lié aux touches ←/→ de `gpui_base::Tabs` et au focus par rang ; à remplacer
        // par un focus direct si gpui-base expose les poignées de ses onglets.
        let moved = at(self, cx).is_some_and(|to| to != from);
        let focused = window
            .context_stack()
            .iter()
            .any(|c| c.get("tab").is_some_and(|t| *t == tab));
        if moved && focused {
            let key = if delta < 0 { "left" } else { "right" };
            if let Ok(key) = gpui::Keystroke::parse(key) {
                // Après ce geste : la zone est encore empruntée ici.
                window.defer(cx, move |window, cx| {
                    window.dispatch_keystroke(key, cx);
                });
            }
        }
    }

    /// Onglet `tab` au rang `to` de la barre de la portée (glisser, Alt-←/→), dans sa partition ;
    /// une écriture s'il bouge.
    pub(crate) fn move_tab_to(&mut self, tab: &str, to: usize, cx: &mut Context<Self>) {
        let to = self.global_at(to, cx);
        self.doc.update(cx, |doc, cx| doc.move_tab(tab, to, cx));
    }

    /// Ferme le panneau actif : son terminal est tué, le précédent prend le focus. Un terminal vivant
    /// est d'abord sondé (`close_guard`) : un programme en cours, ou pas de réponse, demande
    /// confirmation.
    pub fn close_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.active_id(cx) else {
            // Vue active (⌘W) : sa feuille se ferme, rien à sonder.
            let view = self
                .tree(cx)
                .and_then(|t| t.active_leaf())
                .map(str::to_owned);
            if let Some(view) = view {
                self.close_view(&view, window, cx);
            }
            return;
        };
        let Some(conn) = self.connection(cx) else {
            offline_hint(cx);
            return;
        };
        let exited = self
            .views
            .get(&id)
            .is_some_and(|v| v.read(cx).model.exited.is_some());
        if exited || !close_guard::enabled(cx) {
            self.close_pane(&id, cx);
            return;
        }
        if !self.probing.insert(id.clone()) {
            return;
        }
        let probe = close_guard::probe(conn, id.clone(), cx);
        cx.spawn_in(window, async move |this, cx| {
            let (state, command) = probe.await;
            this.update_in(cx, |ws, window, cx| {
                ws.probing.remove(&id);
                // Panneau parti entre-temps (sorti, retiré ailleurs) : rien à fermer.
                if !ws.views.contains_key(&id) {
                    return;
                }
                if state == v1::ProbeState::Idle {
                    ws.close_pane(&id, cx);
                    return;
                }
                // Le focus a changé de panneau pendant la sonde : le dialogue nomme celui qui sera fermé.
                let active = ws.active_id(cx).as_deref() == Some(id.as_str());
                let other = (!active).then(|| {
                    ws.views[&id]
                        .read(cx)
                        .model
                        .title
                        .clone()
                        .unwrap_or_default()
                });
                let heading = close_guard::heading(other.as_deref());
                let this = cx.weak_entity();
                close_guard::confirm(heading, &command, window, cx, move |window, cx| {
                    this.update(cx, |ws, cx| {
                        if ws.views.contains_key(&id) {
                            ws.close_pane(&id, cx);
                            // Vues accordées tout de suite : le focus va au nouveau panneau actif.
                            ws.sync(window, cx);
                            ws.focus_active(window, cx);
                        }
                    })
                    .ok();
                });
            })
            .ok();
        })
        .detach();
    }

    /// « Fermer » d'une vue : sa feuille retirée du document, une écriture ; aucun terminal en jeu.
    /// Modifiée et pas enregistrée : confirmé d'abord (`ask_unsaved`).
    pub(crate) fn close_view(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let leaf = id.to_owned();
        let close = move |area: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            area.doc.update(cx, |doc, cx| doc.close_view(&leaf, cx));
        };
        if !self.ask_unsaved(&[id.to_owned()], window, cx, close.clone()) {
            close(self, window, cx);
        }
    }

    /// ⌘⇧↩ : le panneau actif de l'onglet montré agrandi, ou revenu ; une écriture. Le focus reste
    /// où il est (au panneau agrandi), sauf sur un séparateur, que le zoom ne peint plus : il va au
    /// panneau actif.
    pub fn toggle_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let divider = self.divider_focused(window);
        let scope = self.scope.clone();
        if self.doc.update(cx, |doc, cx| doc.toggle_zoom(&scope, cx)) && divider {
            self.focus_active(window, cx);
        }
    }

    /// « Égaliser les panneaux » : tailles de l'onglet montré retirées, une écriture ; ses scissions
    /// oublient les leurs (le kit répartit à parts égales), focus de séparateur compris : il va au
    /// panneau actif.
    pub fn equalize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.shown_id(cx);
        let divider = self.divider_focused(window);
        let scope = self.scope.clone();
        if self.doc.update(cx, |doc, cx| doc.equalize(&scope, cx))
            && let Some(tab) = tab
        {
            self.splits.forget(&tab);
            if divider {
                self.focus_active(window, cx);
            }
            cx.notify();
        }
    }

    /// Un séparateur de scission a le focus (clavier).
    fn divider_focused(&self, window: &Window) -> bool {
        self.splits.focus.values().any(|h| h.is_focused(window))
    }

    /// Tue le terminal `id` et retire son panneau. Sans démon, le terminal survivrait au panneau : rien
    /// n'est fermé.
    fn close_pane(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.connection(cx).is_none() {
            offline_hint(cx);
            return;
        }
        self.doc.update(cx, |doc, cx| doc.close_pane(id, cx));
    }

    /// Feuille suivante ou précédente (terminal ou vue), dans l'ordre de l'arbre, en boucle.
    pub fn focus_pane(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tree) = self.tree(cx) else {
            return;
        };
        let order: Vec<String> = tree.leaf_ids().into_iter().map(str::to_owned).collect();
        let n = order.len();
        let at = tree
            .active_leaf()
            .and_then(|a| order.iter().position(|p| p == a))
            .unwrap_or(0);
        let next = if forward {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        };
        let next = order[next].clone();
        let scope = self.scope.clone();
        self.doc
            .update(cx, |doc, cx| doc.set_active_pane(&scope, &next, cx));
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Champ de renommage du panneau actif. Sans démon, le titre ne pourrait pas s'enregistrer : un
    /// avis à la place.
    pub fn rename_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.active_view(cx) else {
            return;
        };
        if self.connection(cx).is_none() {
            offline_hint(cx);
            return;
        }
        view.update(cx, |v, cx| v.start_rename(window, cx));
    }

    /// Retire le titre choisi du panneau actif.
    pub fn clear_active_title(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.active_id(cx) else {
            return;
        };
        if self.connection(cx).is_none() {
            offline_hint(cx);
            return;
        }
        self.set_title(&id, None, cx);
    }

    /// Titre choisi du panneau `id` posé (ou retiré) et la disposition écrite, s'il change.
    fn set_title(&mut self, id: &str, title: Option<String>, cx: &mut Context<Self>) {
        let scope = self.scope.clone();
        let changed = self.doc.update(cx, |doc, cx| {
            doc.update_shown(&scope, cx, |tree| tree.set_pane_title(id, title))
        });
        if changed {
            self.sync_headers(cx);
            cx.notify();
        }
    }

    /// Titre choisi et en-tête (au moins deux feuilles, vues comprises) de chaque vue, depuis l'arbre.
    fn sync_headers(&self, cx: &mut App) {
        let Some(tree) = self.tree(cx).cloned() else {
            return;
        };
        let multi = tree.leaf_ids().len() >= 2;
        let tabbed = self.show_bar(cx);
        let zoomed = self
            .doc
            .read(cx)
            .shown(&self.scope)
            .and_then(zoomed_leaf)
            .map(str::to_owned);
        // Panneaux montrés seulement : une vue chaude d'un onglet caché garde son en-tête.
        let shown = tree.panes();
        for (id, view) in self
            .views
            .iter()
            .filter(|(id, _)| shown.contains(&id.as_str()))
        {
            let title = tree.pane_title(id);
            let zoom = zoomed.as_deref() == Some(id.as_str());
            view.update(cx, |v, cx| {
                if v.pane_title != title
                    || v.multi_pane != multi
                    || v.tabbed != tabbed
                    || v.zoomed != zoom
                {
                    v.pane_title = title;
                    v.multi_pane = multi;
                    v.tabbed = tabbed;
                    v.zoomed = zoom;
                    cx.notify();
                }
            });
        }
    }

    /// Taille de police : `step` points de plus (bornée à 6–72), ou rétablie (`None` : clé retirée).
    /// Enregistrée si le fichier des réglages était valide au lancement ; tous les panneaux
    /// remesurent leur cellule (le focalisé renvoie sa grille).
    pub fn change_font_size(
        &mut self,
        step: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = cx.global_mut::<AppSettings>();
        let current = state.settings.terminal().0.font_size;
        let size = step.map(|step| (current + step).clamp(6.0, 72.0));
        // Taille inchangée (borne atteinte, ou déjà celle par défaut) : rien à réécrire.
        if size.unwrap_or(TerminalSettings::default().font_size) == current {
            return;
        }
        state.settings.set_terminal_font_size(size);
        let failed = state
            .path
            .clone()
            .and_then(|path| save_settings(&path, |s| s.set_terminal_font_size(size)).err());
        if let Some(message) = failed {
            tracing::error!("{message}");
            show_toast(
                Notification::error(message).title("Taille de police non enregistrée"),
                cx,
            );
        }
        self.reload_settings(window, cx);
    }

    /// Réglages du terminal en mémoire (`AppSettings`) repris par tous les panneaux (police,
    /// cellule, palette), après une modification.
    pub fn reload_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx.global::<AppSettings>().settings.terminal().0;
        for view in self.views.values() {
            view.update(cx, |v, cx| v.set_settings(settings.clone(), window, cx));
        }
    }

    /// Sélection du panneau actif, sinon sortie de la dernière commande, sinon écran visible (avec un
    /// avis) : au presse-papiers. Sans démon, seule la sélection se copie.
    pub fn copy_context(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.active_view(cx) else {
            return;
        };
        // Par la copie de la vue : « Tout sélectionner » y charge d'abord l'historique manquant.
        if view.read(cx).selected_text().is_some() {
            view.update(cx, |v, cx| v.copy(cx));
            return;
        }
        let Some(conn) = self.connection(cx) else {
            offline_hint(cx);
            return;
        };
        let view = view.read(cx);
        let id = view.terminal_id.clone();
        let screen = view.model.visible_text();
        let last = Tokio::spawn(cx, async move { conn.terminal_last_output(&id).await });
        cx.spawn(async move |_, cx| {
            let last = match last.await {
                Ok(Ok(last)) => Some(last),
                Ok(Err(e)) => {
                    tracing::warn!("sortie de la dernière commande : {e}");
                    None
                }
                Err(e) => {
                    tracing::warn!("sortie de la dernière commande : {e}");
                    None
                }
            };
            let (text, source) = context_text(None, last, screen);
            cx.update(|cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                if source == ContextSource::Screen {
                    struct ScreenCopied;
                    show_toast(
                        Notification::info(
                            "Sortie de la dernière commande indisponible : écran copié.",
                        )
                        .id::<ScreenCopied>(),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    /// Accorde les vues au document : vues retirées lâchées, nouvelles créées et liées, gardées sans
    /// lien (reconnexion) rattachées. Après un chargement : panneau d'un champ gardé actif, focus
    /// qui suit le panneau actif, sorties, relances et shells attendus repris de la liste.
    pub(crate) fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.parked {
            return;
        }
        let loaded = self.doc.read(cx).loaded;
        let reload = loaded.count != self.seen_loads;
        self.seen_loads = loaded.count;
        // Le focus était dans un panneau : il suit le panneau actif, qui a pu changer (`nyris term
        // new` rend le sien actif). Sinon frappe, ⌘W et titre viseraient deux panneaux différents.
        let mut follow = false;
        // Le focus est dans un champ d'un panneau (recherche, renommage, menu) : ce panneau reste
        // actif, et son onglet montré, sinon ⌘W, la recherche et le titre viseraient un autre panneau
        // que celui du champ. Le focus suit le panneau actif, il n'est jamais pris à un champ : c'est
        // l'actif qui suit. État local, jamais écrit pour lui-même : deux fenêtres avec chacune un
        // champ ouvert se renverraient sinon la disposition sans fin.
        let field = self.views.iter().find_map(|(id, v)| {
            let handle = v.read(cx).focus_handle();
            (handle.contains_focused(window, cx) && !handle.is_focused(window)).then(|| id.clone())
        });
        let scope = self.scope.clone();
        let hidden = |id: &str, cx: &App| {
            self.doc
                .read(cx)
                .tree(&scope)
                .is_none_or(|t| !t.panes().contains(&id))
        };
        match field {
            Some(id) if reload || hidden(&id, cx) => self.doc.update(cx, |doc, _| {
                if let Some(tab) = doc
                    .doc
                    .as_ref()
                    .and_then(|d| d.tab_of(&id))
                    .map(str::to_owned)
                    .filter(|t| doc.scope_of(t) == scope)
                {
                    doc.set_active_local(&scope, &tab, &id);
                }
            }),
            Some(_) => {}
            None => self.doc.update(cx, |doc, _| doc.clear_local(&scope)),
        }
        if reload {
            follow = !loaded.created
                && (loaded.focus
                    || self
                        .views
                        .values()
                        .any(|v| v.read(cx).focus_handle().is_focused(window))
                    || self.slots.values().any(|(h, _)| h.is_focused(window)));
        }
        let conn = self.connection(cx);
        let same = match (&self.linked, &conn) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            // Liens d'une connexion précédente (perdue, ou « Réessayer » alors qu'elle vivait)
            // lâchés : toutes les vues se rattachent à la nouvelle.
            self.waiting.clear();
            for view in self.views.values() {
                view.update(cx, |v, cx| v.relink(None, cx));
            }
            self.linked = conn.clone();
        }
        // Feuilles montrées : celles de l'onglet montré, aucune si l'espace est quitté ; ses
        // terminaux ont une vue.
        let leaves: Vec<String> = match self.away {
            true => Vec::new(),
            false => self
                .tree(cx)
                .map(|t| t.leaf_ids().into_iter().map(str::to_owned).collect())
                .unwrap_or_default(),
        };
        let ids: Vec<String> = match self.tree(cx) {
            Some(tree) if !self.away => tree.panes().into_iter().map(str::to_owned).collect(),
            _ => Vec::new(),
        };
        // L'onglet qui cesse d'être montré devient caché, ses vues gardées (§5.5) ; sorti de la
        // portée (une autre fenêtre le montre), il est lâché tout de suite.
        let shown_tab = match self.away {
            true => None,
            false => self.shown_id(cx),
        };
        if shown_tab != self.shown_tab
            && let Some(old) = std::mem::replace(&mut self.shown_tab, shown_tab)
            && self.doc.read(cx).scope_of(&old) == self.scope
        {
            self.hidden.insert(old, cx.background_executor().now());
        }
        if let Some(tab) = &self.shown_tab {
            self.hidden.remove(tab);
        }
        let outside: Vec<String> = {
            let doc = self.doc.read(cx);
            self.hidden
                .keys()
                .filter(|t| doc.scope_of(t) != self.scope)
                .cloned()
                .collect()
        };
        for tab in outside {
            self.hidden.remove(&tab);
        }
        let tabs: HashMap<String, String> = {
            let doc = self.doc.read(cx).doc.as_ref();
            self.views
                .keys()
                .filter_map(|id| Some((id.clone(), doc?.tab_of(id)?.to_owned())))
                .collect()
        };
        let mut refocus = false;
        let hidden = &self.hidden;
        self.views.retain(|id, view| {
            let shown = ids.contains(id);
            if !shown {
                refocus |= view.read(cx).focus_handle().is_focused(window);
            }
            shown || tabs.get(id).is_some_and(|t| hidden.contains_key(t))
        });
        let views = &self.views;
        self.subscriptions.retain(|id, _| views.contains_key(id));
        let kept: HashSet<&String> = views.keys().filter_map(|id| tabs.get(id)).collect();
        self.hidden.retain(|t, _| kept.contains(t));
        // Terminaux que ce client vient de créer (⌘T, scission) : vivants, rien à relire.
        let fresh = self.doc.update(cx, |doc, _| std::mem::take(&mut doc.fresh));
        let mut created = Vec::new();
        if let Some(conn) = &conn {
            for id in &ids {
                if !self.views.contains_key(id) {
                    let link = spawn_link(conn.clone(), id.clone(), cx);
                    self.add_view(id.clone(), link, window, cx);
                    if !fresh.contains(id) {
                        created.push(id.clone());
                    }
                }
            }
            // Montrées ou chaudes : toutes rattachées à la connexion neuve.
            for (id, view) in &self.views {
                if !view.read(cx).is_linked() {
                    let link = spawn_link(conn.clone(), id.clone(), cx);
                    view.update(cx, |v, cx| v.relink(Some(link), cx));
                }
            }
        }
        // Vues non terminal montrées : une place focalisable chacune ; focus dans une place retirée
        // (vue fermée, déplacée) : au panneau actif.
        self.slots.retain(|id, (handle, _)| {
            let kept = leaves.contains(id) && !ids.contains(id);
            refocus |= !kept && handle.contains_focused(window, cx);
            kept
        });
        // Vues des feuilles : retirées quand leur feuille n'est plus dans aucun onglet de la portée
        // (fermée, déplacée vers une autre fenêtre), créées pour celles montrées.
        let (kept, shown_views): (HashSet<String>, Vec<NewView>) = {
            let doc = self.doc.read(cx);
            let kept = doc
                .tabs_in(&self.scope)
                .iter()
                .flat_map(|t| t.tree.leaf_ids())
                .map(str::to_owned)
                .collect();
            let tree = self.tree(cx);
            let shown = leaves
                .iter()
                .filter(|l| !self.leaf_views.contains_key(*l))
                .filter_map(|l| {
                    let tree = tree?;
                    let kind = tree.view_kind(l)?.to_owned();
                    Some((l.clone(), kind, tree.view_extra(l)?.clone()))
                })
                .collect();
            (kept, shown)
        };
        let before = self.leaf_views.len();
        self.leaf_views.retain(|id, _| kept.contains(id));
        let mut views_changed = before != self.leaf_views.len();
        let doc = self.doc.clone();
        for (id, kind, extra) in shown_views {
            if let Some(view) = make_view(&kind, &id, &extra, &doc, window, cx) {
                self.leaf_views.insert(id, view);
                views_changed = true;
            }
        }
        if views_changed {
            // L'union `GitWatch` suit les onglets de diff ; `sync` peut tourner dans une mise à jour
            // de la liaison : différé.
            cx.defer(|cx| {
                if let Some(link) = crate::daemon_link::Link::global(cx) {
                    link.update(cx, |l, cx| l.sync_git_watch(cx));
                }
            });
        }
        for id in leaves.iter().filter(|l| !ids.contains(l)) {
            if !self.slots.contains_key(id) {
                let handle = cx.focus_handle();
                let leaf = id.clone();
                let entered = cx.on_focus_in(&handle, window, move |ws, _, cx| {
                    ws.doc.update(cx, |doc, cx| doc.activate_pane(&leaf, cx));
                });
                self.slots.insert(id.clone(), (handle, entered));
            }
        }
        let shown = match self.away {
            true => Vec::new(),
            false => self.tree(cx).map(shape).unwrap_or_default(),
        };
        if reload || shown != self.shown {
            self.splits.clear();
            self.shown = shown;
        }
        // Onglet montré changé : ramené en vue dans la barre (rang dans la portée).
        let active = self.shown_id(cx).and_then(|id| {
            let at = self.tab_ids_in_scope(cx).iter().position(|t| *t == id)?;
            Some((at, id))
        });
        if let Some((ix, id)) = active
            && self.revealed.as_ref() != Some(&id)
        {
            self.bar.scroll.scroll_to_item(ix);
            self.revealed = Some(id);
        }
        self.sync_headers(cx);
        if reload {
            self.reloaded(cx);
        } else if !created.is_empty() {
            self.exit_states(created, cx);
        }
        // Espace quitté : le focus n'y revient jamais (la coquille le tient).
        if !self.away && (refocus || follow) {
            self.focus_active(window, cx);
        }
        self.window_scope(cx);
        cx.notify();
    }

    /// Fenêtre d'onglets : son onglet montré recopié dans `WinRecord.active_tab` ; plus aucun
    /// onglet après un chargement : `Emptied` (la fenêtre se ferme), une fois.
    fn window_scope(&mut self, cx: &mut Context<Self>) {
        let Scope::Window(id) = &self.scope else {
            return;
        };
        let id = id.clone();
        let doc = self.doc.read(cx);
        let loaded = doc.loaded.count > 0;
        let empty = doc.tabs_in(&self.scope).is_empty();
        let shown = self.shown_id(cx);
        if shown.is_some() && shown != self.recorded {
            self.recorded = shown.clone();
            if let Some(link) = crate::daemon_link::Link::global(cx) {
                link.update(cx, |l, cx| {
                    l.update_record(&id, cx, |r| r.active_tab = shown)
                });
            }
        }
        if loaded && empty && !self.emptied {
            self.emptied = true;
            cx.emit(Emptied);
        }
    }

    /// Après un chargement : shells attendus, sorties et relances de la liste du démon.
    fn reloaded(&mut self, cx: &mut Context<Self>) {
        let list = self.doc.read(cx).list.clone();
        // Panneaux neufs ou déjà connus (reconnexion pendant une restauration) : tous attendus.
        let unstarted: Vec<String> = unstarted(&list, &self.waiting)
            .into_iter()
            .map(str::to_owned)
            .collect();
        for id in unstarted {
            self.wait_started(id, cx);
        }
        for info in &list {
            // Lancé : une chute à pid 0 plus tard (relance, restauration) sera de nouveau attendue.
            if info.pid != 0 {
                self.waiting.remove(&info.terminal_id);
            }
            let Some(view) = self.views.get(&info.terminal_id) else {
                continue;
            };
            view.update(cx, |v, cx| {
                if info.exited {
                    // Sorti avec 0 : pas de bandeau, le panneau se ferme à la réponse du démon.
                    if !exited_zero(info) && v.model.exited != Some(info.exit_code) {
                        v.set_exited(info.exit_code, cx);
                    }
                } else if v.model.exited.is_some() && info.pid != 0 {
                    // Relancé ailleurs pendant une coupure, ou relance différée enfin aboutie.
                    v.set_alive(cx);
                }
                if !info.cwd.is_empty() {
                    v.cwd = Some(info.cwd.clone());
                }
            });
        }
    }

    /// Vues créées hors chargement (onglet stationné ou jamais montré, espace repris) : le flux
    /// rattaché ne dit pas qu'un terminal est sorti en erreur, la liste du démon si. Jamais pour un
    /// terminal que ce client vient de créer (⌘T, scission : `SpaceDoc::fresh`).
    fn exit_states(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let Some(conn) = self.connection(cx) else {
            return;
        };
        let list = Tokio::spawn(cx, async move { conn.terminal_list().await });
        cx.spawn(async move |this, cx| {
            let list = match list.await {
                Ok(Ok(list)) => list,
                Ok(Err(e)) => return tracing::debug!("sorties non relues : {e}"),
                Err(e) => return tracing::debug!("sorties non relues : {e}"),
            };
            this.update(cx, |ws, cx| {
                for info in list.iter().filter(|t| ids.contains(&t.terminal_id)) {
                    if let Some(view) = ws.views.get(&info.terminal_id)
                        && info.exited
                        && !exited_zero(info)
                    {
                        view.update(cx, |v, cx| {
                            if v.model.exited != Some(info.exit_code) {
                                v.set_exited(info.exit_code, cx);
                            }
                        });
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn add_view(&mut self, id: String, link: Link, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx
            .try_global::<AppSettings>()
            .map(|s| s.settings.terminal().0)
            .unwrap_or_default();
        let workspace_id = layout::layout_workspace_id(&self.layout).unwrap_or_default();
        let workspace_id = workspace_id.to_owned();
        let pressed = self.drag.pressed.clone();
        let view = cx.new(|cx| {
            let mut view = TerminalView::new(id.clone(), link, &settings, window, cx);
            view.workspace_id = workspace_id;
            view.drag_press = Some(pressed);
            view
        });
        let pane = id.clone();
        let subscription = cx.subscribe_in(&view, window, move |ws, _, event, window, cx| {
            ws.view_event(&pane, event, window, cx)
        });
        self.subscriptions.insert(id.clone(), subscription);
        self.views.insert(id, view);
    }

    fn view_event(
        &mut self,
        id: &str,
        event: &TerminalEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TerminalEvent::Focused => {
                self.doc.update(cx, |doc, cx| doc.activate_pane(id, cx));
            }
            TerminalEvent::Forgotten => {
                self.doc.update(cx, |doc, cx| doc.remove_pane(id, cx));
            }
            TerminalEvent::Renamed(title) => self.set_title(id, title.clone(), cx),
            TerminalEvent::LaunchAgent(launch) => {
                self.new_agent_tab_from(launch.clone(), Some(id), cx)
            }
            TerminalEvent::Banner(action) => self.banner_action(id, *action, cx),
            TerminalEvent::Hovered => {
                // Le focus est dans un autre terminal, pas dans un champ de texte (recherche,
                // renommage, dialogue, palette) : il suit la souris.
                let in_terminal = self
                    .views
                    .values()
                    .any(|v| v.read(cx).focus_handle().is_focused(window));
                if in_terminal && let Some(view) = self.views.get(id) {
                    view.update(cx, |v, cx| v.take_focus(window, cx));
                }
            }
        }
    }

    /// Bouton du bandeau d'agent du terminal `id` : sa requête au démon (`agent.v1`) ; un refus en
    /// toast (`banner_error_text`), le bandeau suit le démon (`AgentChanged`).
    pub(crate) fn banner_action(&mut self, id: &str, action: BannerAction, cx: &mut Context<Self>) {
        let Some(conn) = self.connection(cx) else {
            offline_hint(cx);
            return;
        };
        if !conn.supports(nyris_protocol::CAP_AGENT) {
            return;
        }
        let id = id.to_owned();
        let sent = crate::sidebar::call(cx, async move {
            match action {
                BannerAction::Retry => conn.agent_resume(&id).await,
                BannerAction::LaunchNow => conn.agent_launch_now(&id).await,
                BannerAction::Dismiss => conn.agent_banner_dismiss(&id).await,
            }
        });
        let title = match action {
            BannerAction::Retry => "Reprise non relancée",
            BannerAction::LaunchNow => "Agent non lancé",
            BannerAction::Dismiss => "Bandeau non fermé",
        };
        cx.spawn(async move |_, cx| {
            if let Err(e) = sent.await {
                let text = crate::agents::banner_error_text(&e, action);
                cx.update(|cx| show_toast(Notification::error(text).title(title), cx));
            }
        })
        .detach();
    }

    /// Shell d'un panneau pas encore lancé (lancement refusé, différé par le pty-host, restauration
    /// en cours) : même attente bornée qu'une relance, puis le bandeau s'il ne démarre pas. Connexion
    /// perdue entre-temps : rien, la reconnexion attend à nouveau.
    fn wait_started(&mut self, id: String, cx: &mut Context<Self>) {
        let (Some(conn), Some(view)) = (self.connection(cx), self.views.get(&id)) else {
            return;
        };
        // Relance en cours : son lien attend déjà le shell, et donnera le bandeau.
        if view.read(cx).is_relaunching() {
            return;
        }
        let view = view.downgrade();
        self.waiting.insert(id.clone());
        let wait = {
            let (conn, id) = (conn.clone(), id.clone());
            Tokio::spawn(cx, async move { started(&conn, &id).await })
        };
        cx.spawn(async move |this, cx| {
            let outcome = wait.await;
            this.update(cx, |ws, cx| {
                // Attente d'une connexion précédente : celle de la connexion actuelle décide.
                if !ws.connection(cx).is_some_and(|c| Arc::ptr_eq(&c, &conn)) {
                    return;
                }
                match outcome {
                    // Gardé dans `waiting` jusqu'à la déconnexion : jamais réattendu, le bandeau ne
                    // revient pas sur une relance en cours ; `reloaded` l'efface s'il démarre.
                    Ok(Started::Failed(error)) => {
                        view.update(cx, |v, cx| v.set_start_failed(error, cx)).ok();
                    }
                    // La déconnexion vide `waiting`, la reconnexion attend à nouveau.
                    Ok(Started::Lost) => {}
                    // Lancé : un bandeau d'une connexion précédente s'efface.
                    Ok(Started::Ok) => {
                        ws.waiting.remove(&id);
                        view.update(cx, |v, cx| {
                            if v.model.exited.is_some() {
                                v.set_alive(cx);
                            }
                        })
                        .ok();
                    }
                    _ => {
                        ws.waiting.remove(&id);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// Connexion posée sans chargement (tests : faux démon), à la liaison aussi s'il y en a une.
    #[cfg(test)]
    pub(crate) fn set_connection(&mut self, conn: Arc<Connection>, cx: &mut Context<Self>) {
        if let Some(link) = crate::daemon_link::Link::global(cx) {
            link.update(cx, |link, _| link.set_connection(conn.clone()));
        }
        self.linked = Some(conn.clone());
        self.doc.update(cx, |doc, _| doc.conn = Some(conn));
    }

    /// Arbre posé tel quel (tests) et vues accordées.
    #[cfg(test)]
    pub(crate) fn set_tree(
        &mut self,
        tree: Option<Node>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.doc.update(cx, |doc, _| doc.set_tree(tree));
        self.sync(window, cx);
    }

    /// Panneaux sans démon (tests) : vues à liens factices, dont les bouts rendus (par panneau).
    #[cfg(test)]
    pub(crate) fn show_offline(
        &mut self,
        tree: Node,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> HashMap<String, TestLinkEnds> {
        let mut ends = HashMap::new();
        for id in tree.panes() {
            let (link, out, inbound) = crate::terminal::link::test_link();
            self.add_view(id.to_owned(), link, window, cx);
            ends.insert(id.to_owned(), (out, inbound));
        }
        self.shown = shape(&tree);
        self.doc.update(cx, |doc, _| doc.set_tree(Some(tree)));
        self.sync_headers(cx);
        cx.notify();
        ends
    }
}

/// Bouts d'un lien factice : ce que la vue envoie, et de quoi la nourrir.
#[cfg(test)]
pub(crate) type TestLinkEnds = (
    tokio::sync::mpsc::UnboundedReceiver<crate::terminal::link::Outbound>,
    async_channel::Sender<crate::terminal::link::Inbound>,
);

/// Titre et texte de la confirmation de fermeture d'onglets : `pinned` (un onglet épinglé, même au
/// repos), `count` onglets, `busy` titres des panneaux occupés et leur programme au premier plan
/// (`Probe.command`, vide : inconnu).
fn close_text(pinned: bool, count: usize, busy: &[(String, String)]) -> (String, String) {
    let heading = match (pinned, count) {
        (true, _) => "Fermer l'onglet épinglé ?",
        (false, 1) => "Fermer l'onglet ?",
        _ => "Fermer les onglets ?",
    };
    let names: Vec<String> = busy
        .iter()
        .map(|(t, command)| match close_guard::running(command) {
            Some(what) => format!("« {t} » ({what})"),
            None => format!("« {t} »"),
        })
        .collect();
    let description = match names.len() {
        0 => "Il est épinglé.".to_owned(),
        1 => format!(
            "Un programme tourne dans {}. Le fermer l'arrêtera.",
            names[0]
        ),
        _ => format!(
            "Des programmes tournent dans {}. Fermer les arrêtera.",
            names.join(", ")
        ),
    };
    (heading.to_owned(), description)
}

impl Render for TabArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        // Panneau lâché sur la barre hors d'un onglet (espace vide, « + ») : un onglet en fin ; sur
        // un onglet, le sien le reçoit avant (gpui : le plus profond d'abord).
        let bar = self.show_bar(cx).then(|| {
            div()
                .flex_shrink_0()
                .w_full()
                .child(tab_bar::render_bar(self, window, cx))
                .on_drop(cx.listener(|area, dragged: &DraggedPane, window, cx| {
                    area.drop_pane_on_bar(dragged, usize::MAX, window, cx)
                }))
        });
        let doc = self.doc.read(cx);
        let offline = doc.conn.is_none();
        let shown = doc
            .shown(&self.scope)
            .map(|t| (t.id.clone(), t.tree.clone()));
        let zoomed = doc
            .shown(&self.scope)
            .and_then(zoomed_leaf)
            .map(str::to_owned);
        let title = doc
            .shown(&self.scope)
            .map(|t| self.tab_title(&t.id, cx))
            .unwrap_or_default();
        // Aperçu de dépôt : seulement pendant un glisser (un relâché qu'aucune feuille n'a reçu ne
        // le laisse pas affiché).
        let hint = self
            .drop
            .as_ref()
            .filter(|_| cx.has_active_drag())
            .map(|h| (h.leaf.clone(), h.side, self.drag.target.size));
        let content = match (&shown, zoomed) {
            // Agrandi : sa feuille seule, sous le bandeau qui dit comment revenir.
            (Some((tab, tree)), Some(leaf)) => {
                let node = tree.find_leaf(&leaf).cloned();
                let focus = self
                    .views
                    .get(&leaf)
                    .map(|v| v.read(cx).focus_handle().clone())
                    .or_else(|| self.region.clone());
                let keys = focus.and_then(|f| shortcut_text(&ToggleZoomPane, &f, window, cx));
                let text = zoom_banner(keys.as_deref());
                let banner = div()
                    .id("zoom-banner")
                    .role(Role::Status)
                    .aria_label(text.clone())
                    .debug_selector(|| "zoom-banner".into())
                    .flex_shrink_0()
                    .h(nyris_ui::zoom::scaled(HEADER_HEIGHT, cx))
                    .px_2()
                    .flex()
                    .items_center()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(text);
                let leaf = node.map(|node| {
                    render_node(
                        &node,
                        Vec::new(),
                        tab,
                        (
                            &self.views,
                            &self.slots,
                            &self.leaf_views,
                            offline,
                            hint.as_ref(),
                            Some(&self.drag.pressed),
                        ),
                        &mut self.splits,
                        &weak,
                        cx,
                    )
                });
                v_flex()
                    .size_full()
                    .child(banner)
                    .child(div().flex_1().min_h_0().w_full().children(leaf))
                    .into_any_element()
            }
            (Some((tab, tree)), None) => render_node(
                tree,
                Vec::new(),
                tab,
                (
                    &self.views,
                    &self.slots,
                    &self.leaf_views,
                    offline,
                    hint.as_ref(),
                    (tree.leaf_ids().len() >= 2).then_some(&self.drag.pressed),
                ),
                &mut self.splits,
                &weak,
                cx,
            ),
            (None, _) => div().into_any_element(),
        };
        // Barre montrée : la zone est le panneau de l'onglet actif, nommée par son titre.
        let panel = match bar.is_some() {
            true => div().id("tab-panel").role(Role::TabPanel).aria_label(title),
            false => div().id("tab-panel"),
        };
        v_flex()
            .size_full()
            // Relâché d'un glisser, ici ou hors de la zone (fenêtre source) : `released`.
            .capture_any_mouse_up(cx.listener(|area, e: &MouseUpEvent, window, cx| {
                if e.button == MouseButton::Left {
                    area.released(e.position, window, cx);
                }
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|area, e: &MouseUpEvent, window, cx| {
                    area.released(e.position, window, cx)
                }),
            )
            .when(offline, |d| d.opacity(DISCONNECTED_OPACITY))
            .children(bar)
            .child(panel.flex_1().min_h_0().w_full().child(content))
    }
}

/// Feuille de vue montrée sans vue : identifiant, sorte, clés.
type NewView = (String, String, Map<String, Value>);

/// Vues des terminaux, places des vues non terminal, hors ligne, aperçu de dépôt (feuille, côté,
/// taille), appui de la zone (deux feuilles au moins : une vue a sa ligne de titre, poignée de son
/// glisser).
type Leaves<'a> = (
    &'a HashMap<String, Entity<TerminalView>>,
    &'a HashMap<String, (FocusHandle, Subscription)>,
    &'a HashMap<String, AnyView>,
    bool,
    Option<&'a (String, Side, Size<Pixels>)>,
    Option<&'a Pressed>,
);

/// La feuille `leaf` (`el`) à l'opacité active ou inactive. Un ressort de clé stable (la feuille)
/// la suit d'un état à l'autre sans changer l'identité de ses enfants ; monté, il part de sa cible :
/// aucune transition à l'affichage.
fn fade(el: Div, leaf: &str, active: bool) -> AnyElement {
    let to = if active { 1. } else { INACTIVE_OPACITY };
    el.with_spring(
        SharedString::from(format!("fade-{leaf}")),
        SpringAnimation::new(FADE).to(to),
        |d, opacity| d.opacity(opacity),
    )
    .into_any_element()
}

/// `views` : les vues, et hors ligne : un panneau sans vue (onglet stationné, repris hors ligne) le
/// dit au lieu de rester vide ; il revient à la reconnexion. Puis l'aperçu de dépôt : chaque feuille
/// est cible de dépôt d'onglet.
fn render_node(
    node: &Node,
    path: Vec<usize>,
    tab: &str,
    views: Leaves,
    splits: &mut Splits,
    weak: &WeakEntity<TabArea>,
    cx: &mut Context<TabArea>,
) -> AnyElement {
    let (panes, slots, views, offline, hint, pressed) = views;
    let hint_on = |leaf: &str| {
        hint.filter(|h| h.0 == leaf)
            .map(|&(_, side, size)| (side, size))
    };
    match node {
        Node::Pane {
            terminal, active, ..
        } => {
            let view = panes.get(terminal).cloned();
            let missing = (view.is_none() && offline).then(|| {
                div()
                    .debug_selector(|| "pane-offline".into())
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Hors ligne : ce terminal reviendra à la reconnexion")
            });
            let leaf = div().size_full().children(view).children(missing);
            let leaf = drop_target(leaf, terminal, hint_on(terminal), weak, cx);
            fade(leaf, terminal, *active)
        }
        Node::View {
            view, id, active, ..
        } => {
            let (owner, leaf) = (weak.clone(), id.clone());
            let close = move |window: &mut Window, cx: &mut App| {
                owner
                    .update(cx, |area, cx| area.close_view(&leaf, window, cx))
                    .ok();
            };
            let focus = slots.get(id).map(|(handle, _)| handle.clone());
            let leaf = v_flex()
                .size_full()
                .children(pressed.map(|p| view_header(view, id, p, cx)))
                .child(render_view_slot(
                    view,
                    id,
                    views.get(id).cloned(),
                    focus,
                    close,
                    cx,
                ));
            let leaf = drop_target(leaf, id, hint_on(id), weak, cx);
            fade(leaf, id, *active)
        }
        Node::Split { axis, children, .. } => {
            let state = splits
                .states
                .entry((tab.to_owned(), path.clone()))
                .or_insert_with(|| cx.new(|_| ResizableState::default()))
                .clone();
            let id = SharedString::from(format!("split-{path:?}"));
            let group = match axis {
                Axis::H => h_resizable(id),
                Axis::V => v_resizable(id),
            };
            let sizes = node.valid_sizes();
            let (owner, at, shown) = (weak.clone(), path.clone(), tab.to_owned());
            let mut group = group.with_state(&state).on_resize(move |state, _, cx| {
                let sizes = state
                    .read(cx)
                    .sizes()
                    .iter()
                    .map(|s| f32::from(*s))
                    .collect();
                owner
                    .update(cx, |ws, cx| {
                        ws.doc
                            .update(cx, |doc, cx| doc.resized(&shown, &at, sizes, cx))
                    })
                    .ok();
            });
            let handle_axis = match axis {
                Axis::H => gpui::Axis::Horizontal,
                Axis::V => gpui::Axis::Vertical,
            };
            let last = children.len().saturating_sub(1);
            for (i, child) in children.iter().enumerate() {
                let mut child_path = path.clone();
                child_path.push(i);
                // Spec J4 §5.7 : 50 px au plus petit (le kit en prend 100 par défaut).
                let mut panel = resizable_panel()
                    .size_range(px(MIN_PANE)..Pixels::MAX)
                    .child(render_node(
                        child,
                        child_path,
                        tab,
                        (panes, slots, views, offline, hint, pressed),
                        splits,
                        weak,
                        cx,
                    ));
                if let Some(sizes) = sizes {
                    panel = panel.size(px(sizes[i]));
                }
                if i < last {
                    panel = panel.child(split_handle(
                        &state,
                        tab,
                        &path,
                        i,
                        handle_axis,
                        splits,
                        weak,
                        cx,
                    ));
                }
                group = group.child(panel);
            }
            group.into_any_element()
        }
    }
}

/// Séparateur au clavier de la frontière qui suit le panneau `ix` de la scission `path` : posé
/// après ce panneau, dans l'ordre de l'arbre (Tab), sous la poignée du kit (la souris lui reste).
/// Un pas écrit les tailles comme un glissement ; en lecture seule, rien ne bouge et le toast
/// revient.
#[allow(clippy::too_many_arguments)]
fn split_handle(
    state: &Entity<ResizableState>,
    tab: &str,
    path: &[usize],
    ix: usize,
    axis: gpui::Axis,
    splits: &mut Splits,
    weak: &WeakEntity<TabArea>,
    cx: &mut Context<TabArea>,
) -> SplitHandle {
    let focus = splits
        .focus
        .entry((tab.to_owned(), path.to_vec(), ix))
        .or_insert_with(|| cx.focus_handle().tab_stop(true).tab_index(0))
        .clone();
    let id = SharedString::from(format!("split-handle-{path:?}-{ix}"));
    let (refuse, resize) = (weak.clone(), weak.clone());
    let (shown, at) = (tab.to_owned(), path.to_vec());
    SplitHandle::new(id, state.clone(), ix, axis, focus)
        .refuse(move |_, cx| {
            refuse
                .update(cx, |ws, cx| {
                    ws.doc
                        .update(cx, |doc, cx| doc.refused(cx) || doc.offline(cx))
                })
                .unwrap_or(true)
        })
        .on_resize(move |sizes, _, cx| {
            let sizes = sizes.iter().map(|s| f32::from(*s)).collect();
            resize
                .update(cx, |ws, cx| {
                    ws.doc
                        .update(cx, |doc, cx| doc.resized(&shown, &at, sizes, cx))
                })
                .ok();
        })
}

#[cfg(all(test, unix))]
pub(crate) mod harness {
    //! La vraie fenêtre (coquille, espace de travail) sur un vrai démon : aide des tests au démon
    //! réel, réexportée par `test_support`. Module enfant : il lit les champs privés de `TabArea`.

    use std::future::Future;
    use std::time::{Duration, Instant};

    use gpui::{TestAppContext, VisualTestContext, size};
    use gpui_kit::component::Root;
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::keymap::install_defaults;
    use crate::settings::Settings;
    use crate::shell::Shell;
    use crate::space_doc::lock;
    use crate::test_support::Daemon;
    use nyris_runtime::tabs::{self, Doc};

    pub(crate) const WAIT: Duration = Duration::from_secs(20);

    /// La vraie fenêtre (coquille, espace de travail) sur un vrai démon.
    pub(crate) struct Harness<'a> {
        pub(crate) daemon: Daemon,
        /// Connexion du test, comme celle d'un autre client (CLI).
        pub(crate) conn: Arc<Connection>,
        /// La coquille ; `None` pour un espace de travail ouvert seul.
        pub(crate) shell: Option<Entity<Shell>>,
        /// Espace visé par les aides ; `None` : celui que la coquille montre, relu à chaque appel
        /// (il change quand on change d'espace).
        pub(crate) target: Option<Entity<TabArea>>,
        pub(crate) cx: &'a mut VisualTestContext,
    }

    /// Le terminal `id` ajouté par `conn` à l'onglet actif de `main` (un onglet neuf sans document),
    /// écrit sur la version lue ; rend le document écrit et sa version.
    pub(crate) async fn foreign_add_pane(conn: &Connection, id: &str) -> (String, u64) {
        let seen = conn.layout_get().await.unwrap();
        let mut doc = tabs::parse_doc(&seen.tree_json).unwrap();
        match doc.as_mut().and_then(|d| d.active.clone().map(|a| (d, a))) {
            Some((doc, active)) => {
                let tab = doc.tab_mut(&active).unwrap();
                tab.tree = layout::add_pane(Some(tab.tree.clone()), id);
            }
            None => doc = Some(tabs::add_tab(doc, id, None, None)),
        }
        let json = tabs::to_json_doc(&doc.unwrap());
        let version = conn.layout_set(&json, Some(seen.version)).await.unwrap();
        (json, version)
    }

    pub(crate) fn block<R>(cx: &TestAppContext, f: impl Future<Output = R>) -> R {
        cx.update(|cx| Tokio::handle(cx)).block_on(f)
    }

    /// App prête (thème, raccourcis, Tokio) et démon lancé ; `None` si ses binaires manquent.
    pub(crate) fn init(cx: &mut TestAppContext) -> Option<(Daemon, Arc<Connection>)> {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            crate::gpui_tokio::init(cx);
            nyris_ui::init(cx, ThemeChoice::Dark, &dir.path().join("themes"));
            cx.set_global(AppSettings {
                settings: Settings::default(),
                path: None,
            });
            install_defaults(cx);
        });
        let daemon = block(cx, Daemon::start())?;
        let conn = block(cx, daemon.connect());
        Some((daemon, conn))
    }

    /// Ouvre la fenêtre : la coquille se connecte au démon du test.
    pub(crate) fn open(
        cx: &mut TestAppContext,
        daemon: Daemon,
        conn: Arc<Connection>,
    ) -> Harness<'_> {
        open_shell(cx, daemon, conn).0
    }

    /// `open`, et la coquille.
    pub(crate) fn open_shell(
        cx: &mut TestAppContext,
        daemon: Daemon,
        conn: Arc<Connection>,
    ) -> (Harness<'_>, Entity<Shell>) {
        let link = cx.update(|cx| crate::daemon_link::Link::install(daemon.paths.clone(), cx));
        let mut shell = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| Shell::new(crate::shell::WindowInit::first(), window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        // La coquille ne se connecte plus : `windows::launch` le fait dans l'app.
        link.update(cx, |l, cx| l.connect(true, cx));
        cx.simulate_resize(size(px(1200.), px(800.)));
        cx.update(|window, _| window.activate_window());
        let shell = shell.unwrap();
        (
            Harness {
                daemon,
                conn,
                shell: Some(shell.clone()),
                target: None,
                cx,
            },
            shell,
        )
    }

    pub(crate) fn frame(cx: &mut VisualTestContext) {
        // Rappels « image suivante » compris : la liste d'onglets y règle son arrêt de tabulation.
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.refresh();
        });
        cx.run_until_parked();
    }

    /// Attend `cond`, en laissant tourner la fenêtre et passer le temps (E/S du démon, délais).
    pub(crate) fn wait(h: &mut Harness, what: &str, mut cond: impl FnMut(&mut Harness) -> bool) {
        let deadline = Instant::now() + WAIT;
        loop {
            frame(h.cx);
            if cond(h) {
                return;
            }
            if Instant::now() >= deadline {
                let (panes, list) = (h.panes(), h.list());
                panic!("jamais : {what} ; panneaux {panes:?} ; démon {list:#?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    impl Harness<'_> {
        /// Espace visé : `target`, sinon celui que la coquille montre.
        pub(crate) fn ws(&mut self) -> Entity<TabArea> {
            if let Some(ws) = &self.target {
                return ws.clone();
            }
            let shell = self.shell.clone().expect("coquille ou espace visé");
            shell.read_with(self.cx, |s, _| s.workspace.clone().unwrap())
        }

        pub(crate) fn block<R>(&mut self, f: impl Future<Output = R>) -> R {
            self.cx.update(|_, cx| Tokio::handle(cx)).block_on(f)
        }

        /// Document de l'espace visé.
        pub(crate) fn doc(&mut self) -> Entity<SpaceDoc> {
            self.ws().read_with(self.cx, |ws, _| ws.doc.clone())
        }

        /// Arbre de l'espace visé.
        pub(crate) fn tree(&mut self) -> Option<Node> {
            self.doc()
                .read_with(self.cx, |doc, _| doc.tree(&Scope::Full).cloned())
        }

        pub(crate) fn panes(&mut self) -> Vec<String> {
            self.tree()
                .map(|t| t.panes().into_iter().map(str::to_owned).collect())
                .unwrap_or_default()
        }

        pub(crate) fn active(&mut self) -> Option<String> {
            self.tree().and_then(|t| t.active().map(str::to_owned))
        }

        pub(crate) fn view(&mut self, id: &str) -> Entity<TerminalView> {
            self.ws().read_with(self.cx, |ws, _| ws.views[id].clone())
        }

        pub(crate) fn focused(&mut self, id: &str) -> bool {
            let view = self.view(id);
            self.cx
                .update(|window, cx| view.read(cx).focus_handle().is_focused(window))
        }

        pub(crate) fn text(&mut self, id: &str) -> Vec<String> {
            self.view(id)
                .read_with(self.cx, |v, _| v.model.visible_text())
        }

        /// Invite du shell affichée : ce qui est tapé ensuite n'arrive pas sur sa ligne.
        pub(crate) fn ready(&mut self, id: &str) {
            wait(self, "invite", |h| {
                let text = h.text(id);
                let last = text.iter().rfind(|l| !l.is_empty());
                last.is_some_and(|l| l.ends_with(['$', '#', '%', '>']))
            });
        }

        pub(crate) fn type_in(&mut self, id: &str, bytes: &[u8]) {
            let view = self.view(id);
            view.update(self.cx, |v, cx| v.send(bytes.to_vec(), cx));
        }

        /// `bytes` au terminal `id` par la connexion du test : sans vue (onglet caché, espace
        /// quitté).
        pub(crate) fn send(&mut self, id: &str, bytes: &[u8]) {
            let (conn, id, bytes) = (self.conn.clone(), id.to_owned(), bytes.to_vec());
            self.block(async move { conn.terminal_input(&id, &bytes).await.unwrap() });
        }

        /// Panneau actif de l'onglet `tab` de l'espace visé.
        pub(crate) fn pane_of(&mut self, tab: &str) -> String {
            self.doc().read_with(self.cx, |doc, _| {
                let tab = doc.doc.as_ref().and_then(|d| d.tab(tab)).expect("onglet");
                tab.tree.active().expect("panneau actif").to_owned()
            })
        }

        pub(crate) fn list(&mut self) -> Vec<v1::TerminalInfo> {
            let conn = self.conn.clone();
            self.block(async move { conn.terminal_list().await.unwrap() })
        }

        /// Arbre de l'onglet actif de la disposition `name` du démon.
        pub(crate) fn stored(&mut self, name: &str) -> Option<Node> {
            self.stored_doc(name)
                .and_then(|d| d.active_tab().map(|t| t.tree.clone()))
        }

        /// Document `name` du démon (un arbre nu : un onglet).
        pub(crate) fn stored_doc(&mut self, name: &str) -> Option<Doc> {
            let (conn, name) = (self.conn.clone(), name.to_owned());
            let json =
                self.block(async move { conn.layout_get_in(&name).await.unwrap().tree_json });
            tabs::parse_doc(&json).unwrap()
        }

        /// Arbre de l'app, écrit au démon et sans écriture en route.
        pub(crate) fn settled(&mut self) -> bool {
            let (tree, idle, name) = self.doc().read_with(self.cx, |doc, _| {
                (
                    doc.tree(&Scope::Full).cloned(),
                    lock(&doc.written).is_empty(),
                    doc.name.clone(),
                )
            });
            idle && self.stored(&name) == tree
        }

        pub(crate) fn known(&mut self, id: &str) -> bool {
            self.list().iter().any(|t| t.terminal_id == id)
        }

        pub(crate) fn has_banner(&mut self) -> bool {
            self.cx.debug_bounds("exit-banner").is_some()
        }

        pub(crate) fn dialog(&mut self) -> bool {
            use gpui_kit::component::WindowExt as _;
            self.cx.update(|window, cx| window.has_active_dialog(cx))
        }

        pub(crate) fn probe(&mut self, id: &str) -> v1::ProbeState {
            let (conn, id) = (self.conn.clone(), id.to_owned());
            self.block(async move { conn.terminal_probe(&id).await.unwrap() })
        }

        pub(crate) fn click(&mut self, selector: &'static str) {
            let bounds = self.cx.debug_bounds(selector).expect(selector);
            self.cx
                .simulate_click(bounds.center(), gpui::Modifiers::default());
        }
    }
}

#[cfg(all(test, unix))]
pub(crate) mod tests {
    use std::time::{Duration, Instant};

    use gpui::TestAppContext;
    use gpui_kit::component::Root;

    use super::harness::{Harness, WAIT, block, frame, init, open, open_shell, wait};
    use super::*;
    use crate::commands::{
        ClearPaneTitle, ClosePane, CopyTerminalContext, FocusNextPane, NewTerminal, RetryDaemon,
        SplitDown, SplitRight, TerminalPaste, ToggleFloatingTerminal,
    };
    use crate::keymap::app_key;
    use crate::shell::Shell;
    use crate::space_doc::lock;
    use nyris_runtime::tabs;
    use std::sync::atomic::Ordering;

    fn pane(id: &str, active: bool) -> serde_json::Value {
        if active {
            serde_json::json!({"terminal": id, "active": true})
        } else {
            serde_json::json!({"terminal": id})
        }
    }

    /// Démon neuf, aucune disposition : au lancement, un terminal, focalisé, et la disposition
    /// enregistrée.
    #[gpui::test]
    fn empty_layout_at_launch_opens_a_terminal(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let id = h.panes()[0].clone();
        wait(&mut h, "panneau focalisé", |h| h.focused(&id));
        h.ready(&id);
        wait(&mut h, "disposition enregistrée", |h| h.settled());
        assert_eq!(h.active().as_deref(), Some(id.as_str()));
    }

    /// Disposition `h` de trois terminaux, le deuxième actif : le premier sorti avec 3 (bandeau), le
    /// troisième avec 0 (retiré, oublié du démon). L'app rouvre sur les deux premiers, le second
    /// focalisé.
    #[gpui::test]
    fn opens_on_last_layout(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let ids = block(cx, async {
            let mut ids = Vec::new();
            for _ in 0..3 {
                ids.push(conn.terminal_create(Default::default()).await.unwrap());
            }
            conn.terminal_input(&ids[0], b"exit 3\r").await.unwrap();
            conn.terminal_input(&ids[2], b"exit 0\r").await.unwrap();
            let deadline = Instant::now() + WAIT;
            loop {
                let list = conn.terminal_list().await.unwrap();
                let exited = |id: &str| list.iter().any(|t| t.terminal_id == id && t.exited);
                if exited(&ids[0]) && exited(&ids[2]) {
                    break;
                }
                assert!(Instant::now() < deadline, "les shells ne sortent pas");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let tree = serde_json::json!({"split": "h", "children": [
                pane(&ids[0], false), pane(&ids[1], true), pane(&ids[2], false),
            ]});
            conn.layout_set(&tree.to_string(), None).await.unwrap();
            ids
        });
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "deux panneaux", |h| h.panes() == ids[..2]);
        assert_eq!(h.active().as_deref(), Some(ids[1].as_str()));
        wait(&mut h, "second focalisé", |h| h.focused(&ids[1]));
        let first = h.view(&ids[0]);
        let exited = first.read_with(h.cx, |v, _| v.model.exited);
        assert_eq!(exited, Some(Some(3)), "sortie relue au démon");
        assert!(h.has_banner());
        wait(&mut h, "sorti avec 0 oublié", |h| !h.known(&ids[2]));
        wait(&mut h, "disposition sans lui", |h| h.settled());
    }

    /// Scission à droite, scission en bas, fermeture : la disposition du démon suit, le terminal
    /// fermé est oublié.
    #[gpui::test]
    fn split_and_close_update_layout(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.cx.dispatch_action(SplitRight);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        wait(&mut h, "le nouveau focalisé", |h| h.focused(&b));
        h.cx.dispatch_action(SplitDown);
        wait(&mut h, "trois panneaux", |h| h.panes().len() == 3);
        let c = h.panes()[2].clone();
        wait(&mut h, "le dernier focalisé", |h| h.focused(&c));
        let expected = serde_json::json!({"split": "h", "children": [
            pane(&a, false),
            {"split": "v", "children": [pane(&b, false), pane(&c, true)]},
        ]});
        wait(&mut h, "disposition écrite", |h| h.settled());
        assert_eq!(
            h.stored(layout::MAIN),
            layout::parse(&expected.to_string()).unwrap()
        );
        h.cx.dispatch_action(ClosePane);
        wait(&mut h, "panneau fermé", |h| {
            h.panes() == [a.clone(), b.clone()]
        });
        assert_eq!(h.active(), Some(b.clone()));
        wait(&mut h, "focus au précédent", |h| h.focused(&b));
        wait(&mut h, "disposition écrite", |h| h.settled());
        let expected = serde_json::json!({"split": "h", "children": [
            pane(&a, false), pane(&b, true),
        ]});
        assert_eq!(
            h.stored(layout::MAIN),
            layout::parse(&expected.to_string()).unwrap()
        );
        wait(&mut h, "terminal fermé oublié", |h| !h.known(&c));
    }

    /// « Scinder à droite » du menu du clic droit : l'action de l'app, avec le dossier et la taille
    /// du panneau cliqué (la vue n'est plus en cours de mise à jour quand elle part).
    #[gpui::test]
    fn context_menu_split_adds_pane(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        let view = h.view(&a);
        h.cx.update(|window, cx| {
            let settings = crate::settings::TerminalSettings {
                right_click_paste: false,
                ..Default::default()
            };
            view.update(cx, |v, cx| v.set_settings(settings, window, cx));
        });
        let center = gpui::point(px(600.), px(400.));
        let none = gpui::Modifiers::default();
        h.cx.simulate_mouse_down(center, gpui::MouseButton::Right, none);
        h.cx.simulate_mouse_up(center, gpui::MouseButton::Right, none);
        frame(h.cx);
        let item = h.cx.debug_bounds("menu-split-right").expect("menu ouvert");
        h.cx.simulate_click(item.center(), none);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        wait(&mut h, "le nouveau focalisé", |h| h.focused(&b));
    }

    /// « Renommer le panneau… » du menu du clic droit : champ dans l'en-tête (montré le temps du
    /// renommage, seul panneau), Entrée écrit le titre dans la disposition du démon ; relue, la
    /// disposition le rend. « Effacer le titre du panneau » (palette) le retire.
    #[gpui::test]
    fn rename_saves_title_in_layout(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        wait(&mut h, "disposition écrite", |h| h.settled());
        let leak =
            |what: &str| -> &'static str { Box::leak(format!("{what}-{a}").into_boxed_str()) };
        let (header, field) = (leak("pane-header"), leak("pane-rename"));
        assert!(
            h.cx.debug_bounds(header).is_none(),
            "un panneau : pas d'en-tête"
        );
        let center = gpui::point(px(600.), px(400.));
        let none = gpui::Modifiers::default();
        h.cx.simulate_mouse_down(center, gpui::MouseButton::Right, none);
        h.cx.simulate_mouse_up(center, gpui::MouseButton::Right, none);
        frame(h.cx);
        assert!(
            h.cx.debug_bounds("menu-clear-title").is_none(),
            "pas de titre : rien à effacer"
        );
        let item = h.cx.debug_bounds("menu-rename").expect("menu ouvert");
        h.cx.simulate_click(item.center(), none);
        frame(h.cx);
        assert!(
            h.cx.debug_bounds(header).is_some(),
            "en-tête le temps du renommage"
        );
        assert!(h.cx.debug_bounds(field).is_some());
        h.cx.simulate_keystrokes("b u i l d enter");
        frame(h.cx);
        assert!(
            h.cx.debug_bounds(header).is_none(),
            "renommé : en-tête caché"
        );
        let title = |h: &mut Harness| h.ws().read_with(h.cx, |ws, cx| ws.active_title(cx));
        assert_eq!(title(&mut h).as_deref(), Some("build"));
        wait(&mut h, "titre écrit", |h| h.settled());
        let stored = h.stored(layout::MAIN).unwrap();
        assert_eq!(stored.pane_title(&a).as_deref(), Some("build"));
        // Oublié par l'app, relu au démon.
        h.ws().update(h.cx, |ws, cx| {
            ws.doc.update(cx, |doc, _| {
                let tab = doc.shown(&Scope::Full).unwrap().id.clone();
                let tree = &mut doc.doc.as_mut().unwrap().tab_mut(&tab).unwrap().tree;
                tree.set_pane_title(&a, None);
            });
            ws.sync_headers(cx);
        });
        assert_ne!(title(&mut h).as_deref(), Some("build"));
        h.ws().update(h.cx, |ws, cx| ws.resync(cx)).detach();
        wait(&mut h, "titre relu", |h| {
            title(h).as_deref() == Some("build")
        });
        let view = h.view(&a);
        let shown = view.read_with(h.cx, |v, _| v.header_title());
        assert_eq!(shown, "build");
        h.cx.dispatch_action(ClearPaneTitle);
        wait(&mut h, "titre retiré", |h| {
            h.settled() && h.stored(layout::MAIN).unwrap().pane_title(&a).is_none()
        });
        assert_ne!(title(&mut h).as_deref(), Some("build"));
        // Depuis la palette : le champ s'ouvre et garde le focus après sa fermeture.
        h.cx.simulate_keystrokes(&app_key("k"));
        frame(h.cx);
        h.cx.simulate_input("renommer le panneau");
        frame(h.cx);
        h.cx.simulate_keystrokes("enter");
        frame(h.cx);
        assert!(
            h.cx.debug_bounds(field).is_some(),
            "champ ouvert depuis la palette"
        );
        assert!(!h.focused(&a), "le champ a le focus");
        h.cx.simulate_keystrokes("t e s t enter");
        frame(h.cx);
        assert_eq!(title(&mut h).as_deref(), Some("test"));
        assert!(h.focused(&a));
    }

    /// ⌘D : le premier panneau, qui perd le focus et la moitié de sa largeur, redimensionne son
    /// terminal (le démon renvoie ses images à la nouvelle largeur).
    #[gpui::test]
    fn split_resizes_the_first_pane(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.ready(&a);
        // Le délai du redimensionnement court sur l'horloge simulée de gpui.
        let cols = |h: &mut Harness| {
            h.cx.executor().advance_clock(Duration::from_millis(60));
            let view = h.view(&a);
            view.read_with(h.cx, |v, _| (v.model.cols, v.grid_size().0))
        };
        wait(&mut h, "taille pleine reçue", |h| {
            let (model, grid) = cols(h);
            model == grid
        });
        let full = cols(&mut h).0;
        h.cx.dispatch_action(SplitRight);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        wait(&mut h, "premier panneau à sa nouvelle largeur", |h| {
            let (model, grid) = cols(h);
            model == grid && model < full
        });
    }

    /// `exit 0` : panneau retiré ; `exit 3` : bandeau, Entrée relance un shell qui répond.
    #[gpui::test]
    fn exit_zero_closes_pane_nonzero_keeps_banner(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.cx.dispatch_action(SplitRight);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        h.ready(&a);
        h.ready(&b);
        h.type_in(&a, b"exit 0\r");
        wait(&mut h, "panneau sorti avec 0 retiré", |h| {
            h.panes() == [b.clone()]
        });
        wait(&mut h, "terminal oublié", |h| !h.known(&a));
        wait(&mut h, "focus au restant", |h| h.focused(&b));
        h.type_in(&b, b"exit 3\r");
        wait(&mut h, "bandeau", |h| h.has_banner());
        let view = h.view(&b);
        assert_eq!(view.read_with(h.cx, |v, _| v.model.exited), Some(Some(3)));
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "relancé", |h| !h.has_banner());
        let live = h
            .list()
            .into_iter()
            .find(|t| t.terminal_id == b)
            .is_some_and(|t| !t.exited && t.pid != 0);
        assert!(live, "shell relancé avec un PID");
        h.type_in(&b, b"echo ap\"\"res\r");
        wait(&mut h, "le shell relancé répond", |h| {
            h.text(&b).iter().any(|l| l.ends_with("apres"))
        });
    }

    /// Une autre connexion ajoute un terminal à la disposition (`nyris term new`) : l'app l'affiche
    /// sans relance.
    #[gpui::test]
    fn layout_changed_event_updates_panes(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let conn = h.conn.clone();
        let x = h.block(async move {
            let x = conn.terminal_create(Default::default()).await.unwrap();
            harness::foreign_add_pane(&conn, &x).await;
            x
        });
        wait(&mut h, "deux panneaux", |h| {
            h.panes() == [a.clone(), x.clone()]
        });
        assert_eq!(h.active(), Some(x.clone()));
        // Le focus suit le panneau actif : la frappe, ⌘W et le titre visent le même panneau.
        wait(&mut h, "nouveau focalisé", |h| h.focused(&x));
        h.ready(&x);
    }

    /// Terminal du flottant (`background`, dans la disposition `floating`) : la principale ignore
    /// l'écriture du flottant et n'adopte jamais son terminal, même en relisant la liste quand une
    /// autre connexion lui ajoute un panneau.
    #[gpui::test]
    fn main_ignores_floating_terminals(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let conn = h.conn.clone();
        let (f, floating) = h.block(async move {
            let create = v1::TerminalCreate {
                background: true,
                ..Default::default()
            };
            let f = conn.terminal_create(create).await.unwrap();
            let tree = layout::to_json(&layout::add_pane(None, &f));
            let version = conn
                .layout_set_in(layout::FLOATING, &tree, None)
                .await
                .unwrap();
            (
                f,
                v1::LayoutChanged {
                    tree_json: tree,
                    version: version + 100,
                    name: layout::FLOATING.into(),
                },
            )
        });
        let event = v1::Event {
            kind: Some(Kind::LayoutChanged(floating)),
        };
        let load = h.ws().update(h.cx, |ws, cx| ws.on_event(&event, cx));
        assert!(load.is_none(), "disposition du flottant ignorée");
        let conn = h.conn.clone();
        let x = h.block(async move {
            let x = conn.terminal_create(Default::default()).await.unwrap();
            harness::foreign_add_pane(&conn, &x).await;
            x
        });
        wait(&mut h, "deux panneaux", |h| {
            h.panes() == [a.clone(), x.clone()]
        });
        wait(&mut h, "disposition écrite", |h| h.settled());
        assert!(!h.panes().contains(&f));
        assert!(h.list().iter().any(|t| t.terminal_id == f && !t.exited));
    }

    /// Flottant ouvert sur un démon sans disposition : son terminal est créé `background` et écrit
    /// sous `floating` ; la principale reste vide.
    #[gpui::test]
    fn floating_terminals_are_background(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let floating_conn = block(cx, daemon.connect());
        let mut ws = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| {
                let doc = cx.new(|_| SpaceDoc::floating());
                TabArea::for_doc(doc, Scope::Full, window, cx)
            });
            ws = Some(view.clone());
            Root::new(view, window, cx)
        });
        let ws = ws.unwrap();
        ws.update(cx, |ws, cx| ws.connected(floating_conn, true, cx).detach());
        let mut h = Harness {
            daemon,
            conn,
            shell: None,
            target: Some(ws),
            cx,
        };
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        let conn = h.conn.clone();
        wait(&mut h, "disposition du flottant écrite", |h| {
            let conn = conn.clone();
            let json = h.block(async move {
                conn.layout_get_in(layout::FLOATING)
                    .await
                    .unwrap()
                    .tree_json
            });
            layout::parse(&json)
                .unwrap()
                .is_some_and(|t| t.panes() == [f.as_str()])
        });
        let info = h.list().into_iter().find(|t| t.terminal_id == f).unwrap();
        assert!(info.background, "terminal du flottant en arrière-plan");
        assert_eq!(h.stored(layout::MAIN), None, "principale intacte");
    }

    /// Disposition `floating` du démon.
    fn floating_stored(h: &mut Harness) -> Option<Node> {
        let conn = h.conn.clone();
        let json = h.block(async move {
            conn.layout_get_in(layout::FLOATING)
                .await
                .unwrap()
                .tree_json
        });
        layout::parse(&json).unwrap()
    }

    fn floating_shown(shell: &Entity<Shell>, h: &mut Harness) -> bool {
        shell.read_with(h.cx, |s, cx| s.floating.read(cx).visible)
    }

    /// Coquille connectée, un panneau principal focalisé ; le flottant devient l'espace visé (les
    /// aides du harnais le visent), la principale est rendue à part.
    fn with_floating(h: &mut Harness, shell: &Entity<Shell>) -> (Entity<TabArea>, String) {
        wait(h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(h, "focalisé", |h| h.focused(&a));
        wait(h, "disposition écrite", |h| h.settled());
        let floating = shell.read_with(h.cx, |s, cx| s.floating_ws(cx));
        let main = h.ws();
        h.target = Some(floating);
        (main, a)
    }

    /// ⌘⌥A : un terminal neuf (en arrière-plan, sous `floating`), focalisé ; caché puis remontré :
    /// le même, jamais un second.
    #[gpui::test]
    fn toggle_floating_creates_terminal_once(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let (main, a) = with_floating(&mut h, &shell);
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        wait(&mut h, "panneau flottant focalisé", |h| h.focused(&f));
        wait(&mut h, "disposition du flottant écrite", |h| {
            floating_stored(h).is_some_and(|t| t.panes() == [f.as_str()])
        });
        let info = h.list().into_iter().find(|t| t.terminal_id == f).unwrap();
        assert!(info.background, "terminal du flottant en arrière-plan");
        h.cx.dispatch_action(ToggleFloatingTerminal);
        frame(h.cx);
        assert!(!floating_shown(&shell, &mut h));
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "panneau flottant rattaché", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.views.get(&f).is_some_and(|v| v.read(cx).is_linked())
            })
        });
        wait(&mut h, "refocalisé", |h| h.focused(&f));
        assert_eq!(h.panes(), [f.as_str()]);
        let floating: Vec<_> = h.list().into_iter().filter(|t| t.background).collect();
        assert_eq!(
            floating.len(),
            1,
            "un seul terminal flottant : {floating:#?}"
        );
        assert_eq!(floating_stored(&mut h).unwrap().panes(), [f.as_str()]);
        let main_panes = main.read_with(h.cx, |ws, _| ws.views.keys().cloned().collect::<Vec<_>>());
        assert_eq!(main_panes, [a], "la principale n'a rien adopté");
    }

    /// Flottant montré, focus passé à la barre d'état (F6) : ⌘T crée dans le flottant (terminal en
    /// arrière-plan), jamais un terminal principal sous le panneau.
    #[gpui::test]
    fn new_terminal_from_region_goes_to_floating(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let (main, a) = with_floating(&mut h, &shell);
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        wait(&mut h, "panneau flottant focalisé", |h| h.focused(&f));
        h.cx.simulate_keystrokes("f6");
        frame(h.cx);
        assert!(!h.focused(&f), "focus passé à une région");
        h.cx.dispatch_action(NewTerminal);
        wait(&mut h, "second panneau flottant", |h| h.panes().len() == 2);
        let new = h.panes().into_iter().find(|p| *p != f).unwrap();
        let info = h.list().into_iter().find(|t| t.terminal_id == new).unwrap();
        assert!(info.background, "créé dans le flottant");
        let main_panes = main.read_with(h.cx, |ws, _| ws.views.keys().cloned().collect::<Vec<_>>());
        assert_eq!(main_panes, [a], "rien de créé sous le panneau");
        let all = h.list();
        assert_eq!(all.len(), 3, "a, f et le nouveau : {all:#?}");
    }

    /// Caché : plus aucune vue ni lien (rien de peint ni de gardé), le terminal vit dans le démon et
    /// le focus revient à la principale ; remontré, l'écran revient de l'instantané. Dernier panneau
    /// fermé : le flottant se cache.
    #[gpui::test]
    fn hiding_floating_detaches_views(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let (main, a) = with_floating(&mut h, &shell);
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        h.ready(&f);
        h.type_in(&f, b"echo fl\"\"ot\r");
        wait(&mut h, "sortie", |h| {
            h.text(&f).iter().any(|l| l.ends_with("flot"))
        });
        let view = h.view(&f).downgrade();
        h.cx.dispatch_action(ToggleFloatingTerminal);
        frame(h.cx);
        assert!(view.upgrade().is_none(), "vue lâchée, lien avec elle");
        assert!(h.ws().read_with(h.cx, |ws, _| ws.views.is_empty()));
        assert!(
            h.cx.debug_bounds("floating-terminal").is_none(),
            "rien de peint"
        );
        assert!(
            h.list().iter().any(|t| t.terminal_id == f && !t.exited),
            "terminal vivant dans le démon"
        );
        let a_view = main.read_with(h.cx, |ws, _| ws.views[&a].clone());
        assert!(
            h.cx.update(|window, cx| a_view.read(cx).focus_handle().is_focused(window)),
            "focus rendu à la principale"
        );
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "écran revenu de l'instantané", |h| {
            h.ws().read_with(h.cx, |ws, _| ws.views.contains_key(&f))
                && h.text(&f).iter().any(|l| l.ends_with("flot"))
        });
        wait(&mut h, "refocalisé", |h| h.focused(&f));
        // Le dernier panneau fermé (shell sorti avec 0) : caché, focus à la principale.
        h.type_in(&f, b"exit\r");
        wait(&mut h, "flottant caché", |h| !floating_shown(&shell, h));
        assert!(h.ws().read_with(h.cx, |ws, _| ws.views.is_empty()));
        assert!(
            h.cx.update(|window, cx| a_view.read(cx).focus_handle().is_focused(window)),
            "focus rendu à la principale"
        );
    }

    /// Montré, caché, remontré avant que le premier terminal ne soit créé : un seul terminal, montré.
    #[gpui::test]
    fn quick_toggles_create_one_terminal(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        with_floating(&mut h, &shell);
        for _ in 0..3 {
            h.cx.dispatch_action(ToggleFloatingTerminal);
        }
        wait(&mut h, "un panneau flottant rattaché", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.views.len() == 1 && ws.views.values().all(|v| v.read(cx).is_linked())
            })
        });
        assert!(floating_shown(&shell, &mut h));
        let f = h.panes()[0].clone();
        wait(&mut h, "disposition du flottant écrite", |h| {
            floating_stored(h).is_some_and(|t| t.panes() == [f.as_str()])
        });
        let floating: Vec<_> = h.list().into_iter().filter(|t| t.background).collect();
        assert_eq!(floating.len(), 1, "{floating:#?}");
    }

    /// Le shell du flottant sort avec 0 pendant qu'il est caché : remontré, un terminal neuf le
    /// remplace, le panneau reste montré (l'oubli du terminal sorti, plus rapide que la création, ne
    /// le cache pas), et l'ancien est oublié du démon.
    #[gpui::test]
    fn floating_exited_while_hidden_reopens(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        with_floating(&mut h, &shell);
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        h.ready(&f);
        h.type_in(&f, b"sleep 1; exit\r");
        h.cx.dispatch_action(ToggleFloatingTerminal);
        frame(h.cx);
        assert!(!floating_shown(&shell, &mut h));
        wait(&mut h, "sorti avec 0", |h| {
            h.list()
                .iter()
                .any(|t| t.terminal_id == f && t.exited && t.exit_code == Some(0))
        });
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "terminal neuf rattaché", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.views.len() == 1
                    && !ws.views.contains_key(&f)
                    && ws.views.values().all(|v| v.read(cx).is_linked())
            })
        });
        assert!(floating_shown(&shell, &mut h), "le panneau reste montré");
        let g = h.panes()[0].clone();
        wait(&mut h, "refocalisé", |h| h.focused(&g));
        wait(&mut h, "l'ancien oublié", |h| !h.known(&f));
        let floating: Vec<_> = h.list().into_iter().filter(|t| t.background).collect();
        assert_eq!(floating.len(), 1, "{floating:#?}");
    }

    /// Course de `floating_exited_while_hidden_reopens` : la sortie avec 0 du terminal caché n'est
    /// livrée à l'app qu'après le réaffichage. Son oubli (`forget_exited`) finit avant le chargement
    /// du réaffichage et retire le dernier panneau : le flottant ne se recache pas (`Emptied`), le
    /// chargement ouvre un terminal neuf.
    #[gpui::test]
    fn floating_exit_seen_after_reshow_reopens(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        with_floating(&mut h, &shell);
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        h.ready(&f);
        // Comme `floating_exited_while_hidden_reopens` : tapé par la vue, sorti une fois caché.
        h.type_in(&f, b"sleep 1; exit\r");
        h.cx.dispatch_action(ToggleFloatingTerminal);
        frame(h.cx);
        assert!(!floating_shown(&shell, &mut h));
        wait(&mut h, "sorti avec 0", |h| {
            h.list()
                .iter()
                .any(|t| t.terminal_id == f && t.exited && t.exit_code == Some(0))
        });
        // Oublié par le démon (la demande de `forget_exited`) ; puis, dans un même tour, réaffiché
        // (chargement en route) et le panneau retiré comme à la réponse du démon.
        let (conn, id) = (h.conn.clone(), f.clone());
        h.block(async move { conn.terminal_kill_exited(&id).await.unwrap() });
        let doc = h.doc();
        shell.update_in(h.cx, |s, window, cx| {
            s.toggle_floating(window, cx);
            doc.update(cx, |doc, cx| doc.remove_pane(&f, cx));
        });
        wait(&mut h, "terminal neuf rattaché", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.views.len() == 1
                    && !ws.views.contains_key(&f)
                    && ws.views.values().all(|v| v.read(cx).is_linked())
            })
        });
        assert!(floating_shown(&shell, &mut h), "le panneau reste montré");
        let floating: Vec<_> = h.list().into_iter().filter(|t| t.background).collect();
        assert_eq!(floating.len(), 1, "{floating:#?}");
    }

    /// Événements, resynchronisation, coupure et reconnexion atteignent aussi le flottant : une
    /// disposition `floating` écrite ailleurs y paraît ; démon arrêté, ses vues perdent leur lien ;
    /// relancé, elles se rattachent seules.
    #[gpui::test]
    fn floating_follows_reconnect_and_events(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let (main, a) = with_floating(&mut h, &shell);
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        wait(&mut h, "disposition du flottant écrite", |h| {
            floating_stored(h).is_some_and(|t| t.panes() == [f.as_str()])
        });
        // Un autre client ajoute un terminal au flottant.
        let conn = h.conn.clone();
        let g = h.block(async move {
            let create = v1::TerminalCreate {
                background: true,
                ..Default::default()
            };
            let g = conn.terminal_create(create).await.unwrap();
            let tree = layout::parse(
                &conn
                    .layout_get_in(layout::FLOATING)
                    .await
                    .unwrap()
                    .tree_json,
            )
            .unwrap();
            let tree = layout::to_json(&layout::add_pane(tree, &g));
            conn.layout_set_in(layout::FLOATING, &tree, None)
                .await
                .unwrap();
            g
        });
        wait(&mut h, "panneau ajouté ailleurs", |h| {
            h.panes() == [f.clone(), g.clone()]
        });
        assert_eq!(
            main.read_with(h.cx, |ws, _| ws.views.keys().cloned().collect::<Vec<_>>()),
            [a.as_str()]
        );
        go_offline(&mut h);
        wait(&mut h, "vues du flottant sans lien", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.views.values().all(|v| !v.read(cx).is_linked())
            })
        });
        come_back(&mut h);
        assert_eq!(h.panes(), [f.clone(), g.clone()]);
        assert!(floating_shown(&shell, &mut h));
        h.ready(&g);
        h.type_in(&g, b"echo re\"\"tour\r");
        wait(&mut h, "shell du flottant joignable", |h| {
            h.text(&g).iter().any(|l| l.ends_with("retour"))
        });
        let main_linked = main.read_with(h.cx, |ws, cx| {
            ws.connection(cx).is_some() && ws.views.values().all(|v| v.read(cx).is_linked())
        });
        assert!(main_linked, "la principale aussi");
    }

    /// Démon arrêté : panneaux gardés, sans lien ; relancé puis « Réessayer » : mêmes panneaux,
    /// écrans restaurés, shells joignables.
    #[gpui::test]
    fn reconnect_reattaches_panes(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.cx.dispatch_action(SplitRight);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        h.ready(&a);
        h.type_in(&a, b"echo ma\"\"rque\r");
        wait(&mut h, "sortie", |h| {
            h.text(&a).iter().any(|l| l.ends_with("marque"))
        });
        wait(&mut h, "disposition écrite", |h| h.settled());
        h.daemon.stop_daemon();
        wait(&mut h, "déconnecté", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.connection(cx).is_none() && ws.views.values().all(|v| !v.read(cx).is_linked())
            })
        });
        assert_eq!(h.panes(), [a.clone(), b.clone()], "écrans gardés");
        assert!(
            h.cx.debug_bounds("reconnect-banner").is_some(),
            "bandeau « reconnexion »"
        );
        // Sans démon, ni fermeture ni création : un avis au lieu d'une perte silencieuse.
        h.cx.dispatch_action(ClosePane);
        h.cx.dispatch_action(NewTerminal);
        h.cx.run_until_parked();
        assert_eq!(h.panes(), [a.clone(), b.clone()], "rien fait sans démon");
        // Écran vidé pendant la coupure : la réattache le rend depuis l'instantané du démon.
        let view = h.view(&a);
        view.update(h.cx, |v, _| {
            v.model = crate::terminal::model::ScreenModel::from_snapshot(&Default::default())
        });
        let rt = h.cx.update(|_, cx| Tokio::handle(cx));
        rt.block_on(h.daemon.start_daemon());
        h.conn = rt.block_on(h.daemon.connect());
        h.cx.dispatch_action(RetryDaemon);
        wait(&mut h, "reconnecté", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.connection(cx).is_some() && ws.views.values().all(|v| v.read(cx).is_linked())
            })
        });
        assert_eq!(h.panes(), [a.clone(), b.clone()]);
        wait(&mut h, "bandeau « reconnexion » retiré", |h| {
            h.cx.debug_bounds("reconnect-banner").is_none()
        });
        wait(&mut h, "écran restauré", |h| {
            h.text(&a).iter().any(|l| l.ends_with("marque"))
        });
        h.type_in(&a, b"echo ap\"\"res\r");
        wait(&mut h, "shell joignable", |h| {
            h.text(&a).iter().any(|l| l.ends_with("apres"))
        });
    }

    /// Démon tué : la coquille attend la reconnexion (bandeau « Reconnexion… »).
    pub(super) fn go_offline(h: &mut Harness) {
        h.daemon.stop_daemon();
        wait(h, "déconnecté", |h| {
            h.ws().read_with(h.cx, |ws, cx| ws.connection(cx).is_none())
        });
    }

    /// Démon relancé : la coquille se reconnecte seule (minuteur, sans « Réessayer »).
    pub(super) fn come_back(h: &mut Harness) {
        let rt = h.cx.update(|_, cx| Tokio::handle(cx));
        rt.block_on(h.daemon.start_daemon());
        h.conn = rt.block_on(h.daemon.connect());
        // Plus long que tout délai de la file (500 ms, puis 1 s après une reconnexion récente).
        h.cx.executor().advance_clock(Duration::from_secs(2));
        wait(h, "reconnecté", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.connection(cx).is_some() && ws.views.values().all(|v| v.read(cx).is_linked())
            })
        });
    }

    /// Reconnexion automatique : le focus reste au champ qui l'avait (I1). La barre de recherche
    /// garde sa frappe, rien n'atteint le shell ; le champ de renommage n'est ni enregistré à
    /// moitié ni fermé.
    #[gpui::test]
    fn auto_reconnect_keeps_field_focus(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.ready(&a);
        wait(&mut h, "disposition écrite", |h| h.settled());

        let view = h.view(&a);
        // Barre ouverte pendant la coupure, frappe avant et après la reconnexion.
        go_offline(&mut h);
        h.cx.simulate_keystrokes(&app_key("f"));
        h.cx.simulate_keystrokes("a b");
        come_back(&mut h);
        h.cx.simulate_keystrokes("c d");
        frame(h.cx);
        assert_eq!(
            view.read_with(h.cx, |v, cx| v.search_text(cx)).as_deref(),
            Some("abcd"),
            "frappe gardée au champ"
        );
        assert!(!h.focused(&a), "le terminal n'a pas pris le focus");
        h.cx.simulate_keystrokes("escape");
        // File d'entrée ordonnée : un « cd » parti au shell aurait précédé cette commande.
        h.ready(&a);
        h.type_in(&a, b"echo fi\"\"n\r");
        wait(&mut h, "rien au shell avant la commande", |h| {
            h.text(&a).iter().any(|l| l.ends_with("fin"))
        });

        h.ws()
            .update_in(h.cx, |ws, window, cx| ws.rename_active(window, cx));
        h.cx.simulate_keystrokes("x y");
        go_offline(&mut h);
        come_back(&mut h);
        h.cx.simulate_keystrokes("z");
        frame(h.cx);
        assert_eq!(
            view.read_with(h.cx, |v, cx| v.rename_text(cx)).as_deref(),
            Some("xyz"),
            "champ ouvert, frappe gardée"
        );
        let title = h.tree().and_then(|t| t.pane_title(&a));
        assert_eq!(title, None, "rien enregistré à moitié");
    }

    /// Dernier panneau fermé : état vide avec l'indication de « Nouveau terminal », dont le
    /// raccourci rouvre un terminal.
    #[gpui::test]
    fn closing_last_pane_shows_empty_state(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        // Un seul panneau : passer au suivant ne change rien, donc n'écrit rien.
        wait(&mut h, "disposition écrite", |h| h.settled());
        h.cx.dispatch_action(FocusNextPane);
        assert!(
            h.doc()
                .read_with(h.cx, |doc, _| lock(&doc.written).is_empty()),
            "écriture sans changement"
        );
        h.cx.dispatch_action(ClosePane);
        wait(&mut h, "état vide", |h| {
            h.panes().is_empty() && h.cx.debug_bounds("main-hint-new-terminal").is_some()
        });
        wait(&mut h, "disposition vide écrite", |h| h.settled());
        wait(&mut h, "terminal oublié", |h| !h.known(&a));
        h.cx.simulate_keystrokes(&app_key("t"));
        wait(&mut h, "rouvert au raccourci", |h| h.panes().len() == 1);
    }

    /// Deux changements de panneau actif d'affilée (deux écritures) : l'écho du premier ne ramène
    /// pas l'arbre en arrière.
    #[gpui::test]
    fn quick_writes_do_not_revert(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        h.cx.dispatch_action(SplitRight);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let ws = h.ws();
        h.cx.update(|window, cx| {
            ws.update(cx, |ws, cx| {
                ws.focus_pane(false, window, cx);
                ws.focus_pane(true, window, cx);
            })
        });
        wait(&mut h, "échos revenus", |h| h.settled());
        assert_eq!(
            h.active(),
            Some(b.clone()),
            "pas de retour à l'écriture d'avant"
        );
        assert_eq!(h.stored(layout::MAIN).unwrap().active(), Some(b.as_str()));
    }

    /// `nyris term new` écrit sa disposition pendant que l'app insère un panneau, avant qu'elle ait
    /// vu cette écriture : la sienne, fondée sur la version d'avant, est refusée ; l'app relit la
    /// disposition et l'accorde aux terminaux. Les trois panneaux restent, dans l'ordre du démon puis
    /// le sien (sans version, l'app aurait écrasé l'arbre de la CLI : `[a, b, x]`).
    #[gpui::test]
    fn layout_conflict_reloads_and_keeps_new_pane(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let conn = h.conn.clone();
        let (b, x) = h.block(async move {
            let b = conn.terminal_create(Default::default()).await.unwrap();
            let x = conn.terminal_create(Default::default()).await.unwrap();
            (b, x)
        });
        let (ws, conn, id) = (h.ws(), h.conn.clone(), b.clone());
        // Un seul tour de l'app : son `LayoutChanged` attend, l'écrivain envoie l'arbre périmé.
        h.cx.update(|window, cx| {
            let rt = Tokio::handle(cx);
            rt.block_on(harness::foreign_add_pane(&conn, &x));
            let _ = window;
            let doc = ws.read(cx).doc.clone();
            doc.update(cx, |doc, cx| {
                let placement = doc.after_active(&Scope::Full, Axis::H);
                doc.insert(id, placement, true, cx)
            });
            let written = doc.read(cx).written.clone();
            rt.block_on(async {
                while lock(&written).iter().any(|p| !p.done) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            });
        });
        // Scission de l'app rejouée sur le document relu : `b` reste après sa cible `a`.
        wait(&mut h, "trois panneaux, écrits", |h| {
            h.panes() == [a.clone(), b.clone(), x.clone()] && h.settled()
        });
        let tabs = h.stored_doc(layout::MAIN).unwrap().tabs.len();
        assert_eq!(tabs, 1, "aucun onglet caché");
    }

    /// `TerminalExited` 0 reçu alors qu'un autre client a déjà relancé le shell : rien de tué, le
    /// panneau reste, lié.
    #[gpui::test]
    fn exit_zero_close_spares_relaunched_shell(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.ready(&a);
        let exited = v1::Event {
            kind: Some(Kind::TerminalExited(v1::TerminalExited {
                terminal_id: a.clone(),
                code: Some(0),
            })),
        };
        let ws = h.ws();
        let task =
            h.cx.update(|_, cx| ws.update(cx, |ws, cx| ws.on_event(&exited, cx)))
                .expect("tâche de l'oubli");
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        h.cx.spawn(async move |_| {
            task.await;
            flag.store(true, Ordering::SeqCst);
        })
        .detach();
        wait(&mut h, "réponse du démon", |_| {
            done.load(Ordering::SeqCst)
        });
        assert_eq!(h.panes(), std::slice::from_ref(&a), "panneau gardé");
        assert!(h.view(&a).read_with(h.cx, |v, _| v.is_linked()));
        let alive = h
            .list()
            .iter()
            .any(|t| t.terminal_id == a && !t.exited && t.pid != 0);
        assert!(alive, "shell épargné");
        h.type_in(&a, b"echo vi\"\"vant\r");
        wait(&mut h, "le shell répond", |h| {
            h.text(&a).iter().any(|l| l.ends_with("vivant"))
        });
    }

    /// Liste relue où un terminal est sorti avec 0, relancé depuis par un autre client : son panneau ne
    /// part jamais (même place, même vue), aucun arbre sans lui n'est écrit, et le shell vit.
    #[gpui::test]
    fn exit_zero_in_list_spares_relaunched_shell(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.cx.dispatch_action(SplitRight);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        h.ready(&a);
        wait(&mut h, "disposition écrite", |h| h.settled());
        let before = h.tree();
        let view = h.view(&a).entity_id();
        let mut events = h.conn.events();
        let mut list = h.list();
        for t in list.iter_mut().filter(|t| t.terminal_id == a) {
            t.exited = true;
            t.exit_code = Some(0);
        }
        let doc = h.doc();
        let (tree, queued) = h.cx.update(|_, cx| {
            doc.update(cx, |doc, cx| {
                let json = doc.json();
                doc.apply(&json, &list, false, cx);
                (
                    doc.tree(&Scope::Full).cloned(),
                    !lock(&doc.written).is_empty(),
                )
            })
        });
        assert_eq!(tree, before, "panneau gardé à sa place");
        assert!(!queued, "aucune écriture sans lui");
        // Le shell répond : la demande d'oubli, partie avant, a eu sa réponse.
        h.type_in(&a, b"echo vi\"\"vant\r");
        wait(&mut h, "le shell répond", |h| {
            h.text(&a).iter().any(|l| l.ends_with("vivant"))
        });
        wait(&mut h, "disposition écrite", |h| h.settled());
        assert_eq!(h.panes(), [a.clone(), b.clone()]);
        assert_eq!(h.view(&a).entity_id(), view, "même vue");
        assert!(!h.has_banner());
        let alive = h
            .list()
            .iter()
            .any(|t| t.terminal_id == a && !t.exited && t.pid != 0);
        assert!(alive, "shell épargné");
        while let Ok(event) = events.try_recv() {
            if let Some(Kind::LayoutChanged(l)) = event.kind {
                let tree = layout::parse(&l.tree_json).unwrap();
                assert!(
                    tree.is_some_and(|t| t.panes().contains(&a.as_str())),
                    "arbre sans lui écrit : {}",
                    l.tree_json
                );
            }
        }
    }

    /// Disposition relue plus ancienne que la version connue (événement dépassé) : son arbre n'est
    /// pas repris, le nôtre reste.
    #[gpui::test]
    fn stale_loaded_layout_is_ignored(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.cx.dispatch_action(SplitDown);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let ours = h.tree();
        let stale = v1::Layout {
            tree_json:
                serde_json::json!({"split": "h", "children": [pane(&a, false), pane(&b, true)]})
                    .to_string(),
            version: 0,
            ..Default::default()
        };
        let doc = h.doc();
        let load =
            h.cx.update(|_, cx| doc.update(cx, |doc, cx| doc.load(Some(stale), false, cx)));
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        h.cx.spawn(async move |_| {
            load.await;
            flag.store(true, Ordering::SeqCst);
        })
        .detach();
        wait(&mut h, "relu", |_| done.load(Ordering::SeqCst));
        wait(&mut h, "disposition écrite", |h| h.settled());
        assert_eq!(h.tree(), ours);
        assert_eq!(h.stored(layout::MAIN), ours);
    }

    /// `LayoutChanged` d'ailleurs reçu, son accord pas encore fait : une écriture de l'app dans
    /// l'intervalle se fonde toujours sur la version d'avant, refusée, au lieu d'écraser l'arbre venu
    /// d'ailleurs.
    #[gpui::test]
    fn foreign_event_before_apply_still_conflicts(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let conn = h.conn.clone();
        let (b, x, foreign) = h.block(async move {
            let b = conn.terminal_create(Default::default()).await.unwrap();
            let x = conn.terminal_create(Default::default()).await.unwrap();
            let (tree_json, version) = harness::foreign_add_pane(&conn, &x).await;
            let foreign = v1::Layout {
                tree_json,
                version,
                name: layout::MAIN.into(),
            };
            (b, x, foreign)
        });
        let (ws, conn, id) = (h.ws(), h.conn.clone(), b.clone());
        let changed = v1::Event {
            kind: Some(Kind::LayoutChanged(v1::LayoutChanged {
                tree_json: foreign.tree_json.clone(),
                version: foreign.version,
                ..Default::default()
            })),
        };
        let stored = h.cx.update(|window, cx| {
            let rt = Tokio::handle(cx);
            let _ = window;
            let doc = ws.read(cx).doc.clone();
            doc.update(cx, |doc, cx| {
                if let Some(load) = doc.on_event(&changed, cx) {
                    load.detach();
                }
                let placement = doc.after_active(&Scope::Full, Axis::H);
                doc.insert(id, placement, true, cx);
            });
            let written = doc.read(cx).written.clone();
            rt.block_on(async {
                while lock(&written).iter().any(|p| !p.done) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                conn.layout_get().await.unwrap()
            })
        });
        assert_eq!(stored, foreign, "écriture de l'app refusée");
        // Scission de l'app rejouée sur le document relu : `b` reste après sa cible `a`.
        wait(&mut h, "trois panneaux, écrits", |h| {
            h.panes() == [a.clone(), b.clone(), x.clone()] && h.settled()
        });
        let tabs = h.stored_doc(layout::MAIN).unwrap().tabs.len();
        assert_eq!(tabs, 1, "aucun onglet caché");
    }

    /// Comme `nyris term new` : un terminal neuf dans un onglet actif en fin de barre, écrit par la
    /// connexion du test sur la version lue.
    fn foreign_tab(h: &mut Harness) -> String {
        let conn = h.conn.clone();
        h.block(async move {
            let x = conn.terminal_create(Default::default()).await.unwrap();
            let seen = conn.layout_get().await.unwrap();
            let doc = tabs::add_tab(tabs::parse_doc(&seen.tree_json).unwrap(), &x, None, None);
            let json = tabs::to_json_doc(&doc);
            conn.layout_set(&json, Some(seen.version)).await.unwrap();
            x
        })
    }

    /// Champ de recherche du panneau `id` ouvert : il a le focus, pas le terminal.
    fn open_search(h: &mut Harness, id: &str) {
        let view = h.view(id);
        view.update_in(h.cx, |v, window, cx| v.open_search(window, cx));
        frame(h.cx);
        assert!(field_focused(h, id), "champ focalisé");
    }

    fn field_focused(h: &mut Harness, id: &str) -> bool {
        let view = h.view(id);
        h.cx.update(|window, cx| {
            let handle = view.read(cx).focus_handle();
            handle.contains_focused(window, cx) && !handle.is_focused(window)
        })
    }

    /// Document `main` de la liaison, connecté sans fenêtre, à deux onglets, le premier activé
    /// (écriture retenue) ; rend aussi la poignée Tokio et l'identifiant du premier onglet. Sans fenêtre : la sortie d'un
    /// contexte de test qui en a une plante dans gpui (SIGSEGV), crochets de Nyris ôtés ou non.
    pub(crate) fn held_first_tab(
        cx: &mut TestAppContext,
        paths: &nyris_runtime::Paths,
        conn: &Arc<Connection>,
    ) -> (tokio::runtime::Handle, Entity<SpaceDoc>, String) {
        // Pris avant la sortie : l'app n'est plus lue après.
        let rt = cx.update(|cx| Tokio::handle(cx));
        let link = cx.update(|cx| crate::daemon_link::Link::install(paths.clone(), cx));
        let doc = link.update(cx, |l, cx| l.doc(layout::MAIN, "", false, cx));
        doc.update(cx, |doc, cx| doc.connected(conn.clone(), false, cx))
            .detach();
        crate::test_support::until(cx, "un terminal au lancement, écrit", |cx| {
            // Pas de boucle d'événements : les échos ne reviennent pas, les écritures restent faites.
            doc.read_with(cx, |d, _| {
                d.tree(&Scope::Full).is_some() && lock(&d.written).iter().all(|p| p.done)
            })
        });
        let creator = conn.clone();
        rt.block_on(async move {
            let x = creator.terminal_create(Default::default()).await.unwrap();
            let seen = creator.layout_get().await.unwrap();
            let doc = tabs::add_tab(tabs::parse_doc(&seen.tree_json).unwrap(), &x, None, None);
            let json = tabs::to_json_doc(&doc);
            creator.layout_set(&json, Some(seen.version)).await.unwrap();
        });
        doc.update(cx, |doc, cx| doc.resync(cx)).detach();
        crate::test_support::until(cx, "second onglet relu", |cx| {
            doc.read_with(cx, |d, _| d.doc.as_ref().is_some_and(|d| d.tabs.len() == 2))
        });
        let first = doc.read_with(cx, |d, _| d.doc.as_ref().unwrap().tabs[0].id.clone());
        doc.update(cx, |doc, cx| doc.activate(&first, cx));
        (rt, doc, first)
    }

    /// Attend que `tab` soit l'onglet actif écrit au démon.
    pub(crate) fn stored_active(rt: &tokio::runtime::Handle, conn: &Connection, tab: &str) {
        let deadline = Instant::now() + WAIT;
        loop {
            let stored = rt.block_on(conn.layout_get_in(layout::MAIN)).unwrap();
            let stored = tabs::parse_doc(&stored.tree_json).unwrap().unwrap();
            if stored.active.as_deref() == Some(tab) {
                return;
            }
            assert!(Instant::now() < deadline, "jamais écrit : {stored:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Sortie de l'app dans les 300 ms d'une activation : l'écriture retenue part quand même, par le
    /// crochet de sortie de la liaison, qui garde les documents.
    #[gpui::test]
    fn quit_flushes_held_active(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (rt, _doc, first) = held_first_tab(cx, &daemon.paths, &conn);
        cx.quit();
        stored_active(&rt, &conn, &first);
    }

    /// Onglet B activé (écriture retenue) pendant que la CLI ajoute l'onglet C actif : C reste
    /// actif, B juste avant lui dans `mru` ; le focus, dans un champ du panneau de A, n'a pas bougé.
    #[gpui::test]
    fn cli_tab_survives_held_active_conflict(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let b = foreign_tab(&mut h);
        wait(&mut h, "onglet B montré", |h| h.panes() == [b.clone()]);
        let tab_a = tabs::tab_id_for(&a);
        let tab_b = tabs::tab_id_for(&b);
        h.doc()
            .update(h.cx, |doc, cx| doc.update(cx, |d| d.activate(&tab_a)));
        wait(&mut h, "onglet A montré, écrit", |h| {
            h.panes() == [a.clone()] && h.settled()
        });
        wait(&mut h, "A focalisé", |h| h.focused(&a));
        open_search(&mut h, &a);
        h.doc().update(h.cx, |doc, cx| doc.activate(&tab_b, cx));
        frame(h.cx);
        assert_eq!(
            h.panes(),
            std::slice::from_ref(&a),
            "le champ garde son onglet montré"
        );
        let c = foreign_tab(&mut h);
        let tab_c = tabs::tab_id_for(&c);
        wait(&mut h, "C actif, B juste avant", |h| {
            let doc = h.stored_doc(layout::MAIN).unwrap();
            doc.active.as_ref() == Some(&tab_c)
                && doc.mru.ends_with(&[tab_b.clone(), tab_c.clone()])
        });
        assert!(field_focused(&mut h, &a), "focus resté au champ de A");
        assert_eq!(h.panes(), std::slice::from_ref(&a));
    }

    /// Règle J2c1 : le panneau d'un champ focalisé reste actif ici après une disposition venue
    /// d'ailleurs, sans jamais être écrit.
    #[gpui::test]
    fn focused_field_pane_survives_foreign_layout_changed(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        h.ws().update(h.cx, |ws, cx| ws.new_terminal(Axis::H, cx));
        wait(&mut h, "deux panneaux, écrits", |h| {
            h.panes().len() == 2 && h.settled()
        });
        let b = h.panes()[1].clone();
        assert_eq!(h.active(), Some(b.clone()));
        open_search(&mut h, &b);
        let conn = h.conn.clone();
        let x = h.block(async move {
            let x = conn.terminal_create(Default::default()).await.unwrap();
            harness::foreign_add_pane(&conn, &x).await;
            x
        });
        wait(&mut h, "trois panneaux", |h| h.panes().len() == 3);
        frame(h.cx);
        assert_eq!(h.active(), Some(b.clone()), "actif tenu par le champ");
        assert!(field_focused(&mut h, &b));
        let stored = h.stored(layout::MAIN).unwrap();
        assert_eq!(stored.active(), Some(x.as_str()), "jamais écrit");
    }

    fn clipboard(h: &mut Harness) -> String {
        h.cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()
    }

    /// Collage de 96 Kio sur 8 000 lignes (plus d'un morceau de 64 KiB) dans `cat > fichier` : le
    /// fichier reçoit chaque ligne une fois, dans l'ordre.
    #[gpui::test]
    fn large_paste_reaches_the_shell_once(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.ready(&a);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("colle.txt");
        // « pret » affiché : le shell a quitté sa ligne de commande, `cat` lit la suite.
        let command = format!("echo pr\"\"et; cat > '{}'\r", file.display());
        h.type_in(&a, command.as_bytes());
        wait(&mut h, "cat lancé", |h| {
            h.text(&a).iter().any(|l| l.ends_with("pret"))
        });
        let text: String = (0..8000).map(|i| format!("ligne {i:05}\n")).collect();
        assert!(text.len() > 64 * 1024);
        h.cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
        h.cx.dispatch_action(TerminalPaste);
        wait(&mut h, "fichier complet", |_| {
            std::fs::metadata(&file).is_ok_and(|m| m.len() >= text.len() as u64)
        });
        h.type_in(&a, b"\x04");
        h.ready(&a);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }

    /// `sh` sans intégration : pas de sortie de la dernière commande, l'écran visible est copié, avec
    /// un avis ; une sélection passe avant.
    #[gpui::test]
    fn copy_context_falls_back_to_screen(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.ready(&a);
        h.type_in(&a, b"echo ec\"\"ran\r");
        wait(&mut h, "sortie", |h| {
            h.text(&a).iter().any(|l| l.ends_with("ecran"))
        });
        h.cx.dispatch_action(CopyTerminalContext);
        wait(&mut h, "écran copié", |h| clipboard(h).contains("ecran"));
        h.cx.update(|window, cx| {
            use gpui_kit::component::WindowExt as _;
            assert_eq!(window.notifications(cx).len(), 1, "avis");
        });
        let view = h.view(&a);
        view.update(h.cx, |v, cx| v.select_all(cx));
        let selected = view.read_with(h.cx, |v, _| v.selected_text()).unwrap();
        h.cx.dispatch_action(CopyTerminalContext);
        wait(&mut h, "sélection copiée", |h| clipboard(h) == selected);
    }

    /// Terminal tué par un autre client : son panneau se ferme.
    #[gpui::test]
    fn forgotten_terminal_closes_pane(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.cx.dispatch_action(SplitRight);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        h.ready(&b);
        let conn = h.conn.clone();
        let id = b.clone();
        h.block(async move { conn.terminal_kill(&id).await.unwrap() });
        wait(&mut h, "panneau fermé", |h| h.panes() == [a.clone()]);
        wait(&mut h, "disposition écrite", |h| h.settled());
    }

    /// Programme au premier plan (`sleep`, vraie sonde du démon) : fermer demande confirmation ;
    /// « Annuler » garde le panneau et son terminal, et rend le focus au panneau.
    #[gpui::test]
    fn close_busy_pane_asks(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.ready(&a);
        h.type_in(&a, b"sleep 30\r");
        wait(&mut h, "sleep au premier plan", |h| {
            h.probe(&a) == v1::ProbeState::Busy
        });
        h.cx.dispatch_action(ClosePane);
        wait(&mut h, "dialogue", |h| h.dialog());
        assert_eq!(h.panes(), [a.as_str()], "rien fermé sans réponse");
        h.click("close-running-cancel");
        wait(&mut h, "dialogue fermé", |h| !h.dialog());
        assert_eq!(h.panes(), [a.as_str()], "annulé : panneau gardé");
        assert!(h.known(&a), "annulé : terminal gardé");
        wait(&mut h, "focus rendu au panneau", |h| h.focused(&a));
    }

    /// Shell à son invite (vraie sonde) : sondé, puis fermé sans dialogue.
    #[gpui::test]
    fn close_idle_pane_no_dialog(cx: &mut TestAppContext) {
        use crate::terminal::close_guard::tests::PROBES;
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.ready(&a);
        h.cx.dispatch_action(ClosePane);
        wait(&mut h, "fermé", |h| h.panes().is_empty());
        assert!(!h.dialog(), "au repos : pas de dialogue");
        assert_eq!(PROBES.with(|n| n.get()), 1, "sondé");
        wait(&mut h, "terminal oublié", |h| !h.known(&a));
    }

    /// Onglets A (actif) et B (un panneau, caché puis stationné après 31 s, sans onglet chaud gardé) :
    /// `exit 0` dans B, sans vue, retire l'onglet du document ; A reste actif, `mru` oublie B, le
    /// démon oublie son terminal (spec J4 §5.5 : le `SpaceDoc` traite la sortie).
    #[gpui::test]
    fn exit_zero_in_parked_tab_removes_it(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        shell.update(h.cx, |s, cx| {
            s.link.update(cx, |l, _| l.park_policy.warm = 0)
        });
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        h.ws().update_in(h.cx, |ws, w, cx| ws.new_tab(w, cx));
        let doc = h.doc();
        let tabs = move |h: &mut Harness| {
            doc.read_with(h.cx, |d, _| {
                let d = d.doc.as_ref().unwrap();
                let ids = d.tabs.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
                (ids, d.active.clone(), d.mru.clone())
            })
        };
        wait(&mut h, "B montré", |h| {
            let (ids, active, _) = tabs(h);
            ids.len() == 2 && active.as_ref() == Some(&ids[1]) && h.panes().len() == 1
        });
        let (ids, ..) = tabs(&mut h);
        let (a, b) = (ids[0].clone(), ids[1].clone());
        let pane = h.pane_of(&b);
        h.ready(&pane);
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(a.clone(), w, cx));
        frame(h.cx);
        let ws = h.ws();
        assert!(
            ws.read_with(h.cx, |ws, _| ws.views.contains_key(&pane)),
            "B chaud"
        );
        h.cx.executor().advance_clock(Duration::from_secs(31));
        frame(h.cx);
        assert!(
            !ws.read_with(h.cx, |ws, _| ws.views.contains_key(&pane)),
            "B stationné"
        );
        h.send(&pane, b"exit 0\r");
        wait(&mut h, "B retiré, son terminal oublié", |h| {
            let (ids, active, mru) = tabs(h);
            ids == [a.clone()]
                && active.as_ref() == Some(&a)
                && !mru.contains(&b)
                && !h.known(&pane)
        });
    }

    /// Sortie en erreur d'un onglet stationné : au réaffichage (sans chargement), le panneau montre
    /// son bandeau de sortie ; le flux rattaché ne le dit pas, la liste du démon si.
    #[gpui::test]
    fn exit_error_in_parked_tab_shows_banner(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        shell.update(h.cx, |s, cx| {
            s.link.update(cx, |l, _| l.park_policy.warm = 0)
        });
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        h.ws().update_in(h.cx, |ws, w, cx| ws.new_tab(w, cx));
        let doc = h.doc();
        let tabs = move |h: &mut Harness| {
            doc.read_with(h.cx, |d, _| {
                let d = d.doc.as_ref().unwrap();
                let ids = d.tabs.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
                (ids, d.active.clone())
            })
        };
        wait(&mut h, "B montré", |h| {
            let (ids, active) = tabs(h);
            ids.len() == 2 && active.as_ref() == Some(&ids[1]) && h.panes().len() == 1
        });
        let (ids, _) = tabs(&mut h);
        let (a, b) = (ids[0].clone(), ids[1].clone());
        let pane = h.pane_of(&b);
        h.ready(&pane);
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(a.clone(), w, cx));
        h.cx.executor().advance_clock(Duration::from_secs(31));
        frame(h.cx);
        let ws = h.ws();
        assert!(
            !ws.read_with(h.cx, |ws, _| ws.views.contains_key(&pane)),
            "B stationné"
        );
        h.send(&pane, b"exit 3\r");
        wait(&mut h, "sorti avec 3", |h| {
            h.list()
                .iter()
                .any(|t| t.terminal_id == pane && t.exited && t.exit_code == Some(3))
        });
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(b.clone(), w, cx));
        wait(&mut h, "bandeau de sortie", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.views
                    .get(&pane)
                    .is_some_and(|v| v.read(cx).model.exited == Some(Some(3)))
            })
        });
        assert_eq!(tabs(&mut h).0, [a, b], "onglet gardé");
    }

    /// Relance de l'app : l'onglet B, restauré mais jamais montré (aucune vue), voit son shell sortir
    /// avec 3 ; montré pour la première fois, son panneau a le bandeau de sortie.
    #[gpui::test]
    fn exit_error_in_never_shown_tab_shows_banner(cx: &mut TestAppContext) {
        use nyris_runtime::tabs;

        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (a, b) = block(cx, {
            let conn = conn.clone();
            async move {
                let a = conn.terminal_create(Default::default()).await.unwrap();
                let b = conn.terminal_create(Default::default()).await.unwrap();
                let mut doc = tabs::add_tab(None, &a, None, None);
                doc = tabs::add_tab(Some(doc), &b, None, None);
                let first = doc.tabs[0].id.clone();
                doc.activate(&first);
                conn.layout_set(&tabs::to_json_doc(&doc), None)
                    .await
                    .unwrap();
                (a, b)
            }
        });
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "onglet A montré", |h| h.panes() == [a.clone()]);
        let ws = h.ws();
        assert!(
            !ws.read_with(h.cx, |ws, _| ws.views.contains_key(&b)),
            "B sans vue"
        );
        h.send(&b, b"exit 3\r");
        wait(&mut h, "B sorti avec 3", |h| {
            h.list()
                .iter()
                .any(|t| t.terminal_id == b && t.exited && t.exit_code == Some(3))
        });
        let tab_b = tabs::tab_id_for(&b);
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(tab_b, w, cx));
        wait(&mut h, "bandeau de sortie", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.views
                    .get(&b)
                    .is_some_and(|v| v.read(cx).model.exited == Some(Some(3)))
            })
        });
    }
}

/// Un espace par projet (`ws:<id>`), le dernier rouvert, et le retour à `main` : vraie coquille, vrai
/// démon, un dépôt ajouté par la connexion du test.
#[cfg(all(test, unix))]
mod space_tests {
    use std::collections::HashSet;
    use std::path::Path;
    use std::time::Duration;

    use gpui::TestAppContext;

    use super::harness::{Harness, init, open_shell, wait};
    use super::*;
    use crate::shell::Shell;
    use crate::test_support::git_repo;
    use nyris_runtime::tabs;

    /// Le dépôt `repo` ajouté par la connexion du test : son projet, son espace `main` et le dossier
    /// de celui-ci.
    fn add_project(h: &mut Harness, repo: &Path) -> (String, String, String) {
        let (conn, repo) = (h.conn.clone(), repo.to_str().unwrap().to_owned());
        h.block(async move {
            let project = conn.project_add(&repo, false).await.unwrap().id;
            let snapshot = conn.project_list().await.unwrap();
            let ws = snapshot
                .workspaces
                .iter()
                .find(|w| w.project_id == project)
                .unwrap();
            (project, ws.id.clone(), ws.path.clone())
        })
    }

    fn shell(h: &Harness) -> Entity<Shell> {
        h.shell.clone().unwrap()
    }

    /// Attend que la coquille connaisse l'espace `id` (instantané relu), puis l'active, focus au
    /// panneau actif.
    fn activate(h: &mut Harness, id: &str) {
        activate_with(h, id, true);
    }

    fn activate_with(h: &mut Harness, id: &str, focus: bool) {
        let shell = shell(h);
        if !id.is_empty() {
            wait(h, "espace dans l'instantané", |h| {
                shell.read_with(h.cx, |s, cx| {
                    s.projects
                        .read(cx)
                        .snapshot()
                        .is_some_and(|snap| snap.workspaces.iter().any(|w| w.id == id))
                })
            });
        }
        shell.update_in(h.cx, |s, window, cx| {
            s.activate_workspace(id, focus, window, cx)
        });
    }

    fn space(h: &mut Harness) -> String {
        shell(h).read_with(h.cx, |s, cx| s.current_space(cx))
    }

    fn ids(h: &mut Harness) -> HashSet<String> {
        h.list().into_iter().map(|t| t.terminal_id).collect()
    }

    fn in_space(h: &mut Harness, w: &str) -> HashSet<String> {
        h.list()
            .into_iter()
            .filter(|t| t.workspace_id == w)
            .map(|t| t.terminal_id)
            .collect()
    }

    fn canonical(path: &str) -> std::path::PathBuf {
        std::fs::canonicalize(path).unwrap()
    }

    /// Coquille ouverte sur `main`, un panneau écrit ; rend son terminal.
    fn main_pane(h: &mut Harness) -> String {
        wait(h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(h, "disposition écrite", |h| h.settled());
        a
    }

    /// Activer `W` : un terminal de `W`, dans le dossier du dépôt, rangé sous `ws:W` ; `main` revient
    /// avec son panneau ; `W` réactivé retrouve le sien, sans en créer.
    #[gpui::test]
    fn switching_spaces_keeps_each_layout(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (_, w, path) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        assert_eq!(space(&mut h), w);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        let t = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&t));
        let info = h.list().into_iter().find(|i| i.terminal_id == t).unwrap();
        assert_eq!(info.workspace_id, w);
        assert!(info.background, "jamais adopté par un client J2");
        assert_eq!(canonical(&info.cwd), canonical(&path));
        assert_eq!(canonical(&path), canonical(repo.to_str().unwrap()));
        wait(&mut h, "ws:W écrite", |h| h.settled());
        let layout = layout::workspace_layout(&w);
        assert_eq!(h.stored(&layout).unwrap().panes(), [t.as_str()]);
        assert_eq!(h.stored(layout::MAIN).unwrap().panes(), [a.as_str()]);
        let known = ids(&mut h);
        activate(&mut h, "");
        assert_eq!(space(&mut h), "");
        wait(&mut h, "panneau de main", |h| h.panes() == [a.clone()]);
        activate(&mut h, &w);
        wait(&mut h, "panneau de W", |h| h.panes() == [t.clone()]);
        wait(&mut h, "ws:W écrite", |h| h.settled());
        assert_eq!(ids(&mut h), known, "aucun terminal créé");
    }

    /// `W` quitté, ses vues stationnées ; son shell sort avec 3 : `W` repris, le panneau montre son
    /// bandeau de sortie (le flux rattaché ne le dit pas).
    #[gpui::test]
    fn left_space_exit_error_shows_banner_on_return(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (_, w, _) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        let t = h.panes()[0].clone();
        h.ready(&t);
        wait(&mut h, "ws:W écrite", |h| h.settled());
        let ws = h.ws();
        activate(&mut h, "");
        wait(&mut h, "panneau de main", |h| h.panes() == [a.clone()]);
        h.cx.executor()
            .advance_clock(Duration::from_secs(5 * 60 + 1));
        wait(&mut h, "vues de W stationnées", |h| {
            ws.read_with(h.cx, |ws, _| ws.views.is_empty())
        });
        h.send(&t, b"exit 3\r");
        wait(&mut h, "sorti avec 3", |h| {
            h.list()
                .iter()
                .any(|i| i.terminal_id == t && i.exited && i.exit_code == Some(3))
        });
        activate(&mut h, &w);
        wait(&mut h, "bandeau de sortie", |h| {
            ws.read_with(h.cx, |ws, cx| {
                ws.views
                    .get(&t)
                    .is_some_and(|v| v.read(cx).model.exited == Some(Some(3)))
            })
        });
    }

    /// `W` quitté, ses vues stationnées (au-delà des 5 min d'un onglet chaud) : la sonnerie de son
    /// onglet caché le marque non lu (écrit), et son titre OSC nomme l'onglet ; rien n'attend une
    /// vue.
    #[gpui::test]
    fn left_space_tab_state_needs_no_view(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (_, w, _) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        h.ws().update_in(h.cx, |ws, w, cx| ws.new_tab(w, cx));
        let doc = h.doc();
        let tabs = |h: &mut Harness| {
            doc.read_with(h.cx, |d, _| {
                d.doc.as_ref().map_or(Vec::new(), |d| {
                    d.tabs.iter().map(|t| t.id.clone()).collect::<Vec<_>>()
                })
            })
        };
        wait(&mut h, "deux onglets dans W", |h| tabs(h).len() == 2);
        let (first, second) = (tabs(&mut h)[0].clone(), tabs(&mut h)[1].clone());
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(first.clone(), w, cx));
        h.cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY);
        wait(&mut h, "ws:W écrite", |h| h.settled());
        let pane = h.pane_of(&second);
        let ws = h.ws();
        activate(&mut h, "");
        wait(&mut h, "panneau de main", |h| h.panes() == [a.clone()]);
        h.cx.executor()
            .advance_clock(Duration::from_secs(5 * 60 + 1));
        wait(&mut h, "vues de W stationnées", |h| {
            ws.read_with(h.cx, |ws, _| ws.views.is_empty())
        });
        h.send(&pane, b"printf '\\033]0;build\\007\\007'\n");
        let layout = layout::workspace_layout(&w);
        wait(&mut h, "non lu écrit, titre suivi", |h| {
            let unread = doc.read_with(h.cx, |d, _| {
                d.doc.as_ref().unwrap().tab(&second).unwrap().unread
            });
            let title = ws.read_with(h.cx, |ws, cx| ws.tab_title(&second, cx));
            unread
                && title == "build"
                && h.stored_doc(&layout).unwrap().tab(&second).unwrap().unread
        });
        assert!(
            ws.read_with(h.cx, |ws, _| ws.views.is_empty()),
            "toujours aucune vue"
        );
    }

    /// `W` quitté : une écriture d'ailleurs sur `ws:W`, la sonnerie d'un onglet caché, une autre
    /// écriture d'ailleurs ; `W` repris, le non-lu est toujours écrit. Le document d'un espace
    /// quitté suit les écritures d'ailleurs : la sienne n'est pas refusée puis perdue.
    #[gpui::test]
    fn left_space_unread_survives_foreign_write(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (_, w, _) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        h.ws().update_in(h.cx, |ws, w, cx| ws.new_tab(w, cx));
        let doc = h.doc();
        wait(&mut h, "deux onglets dans W", |h| {
            doc.read_with(h.cx, |d, _| {
                d.doc.as_ref().is_some_and(|d| d.tabs.len() == 2)
            })
        });
        let (first, second) = doc.read_with(h.cx, |d, _| {
            let d = d.doc.as_ref().unwrap();
            (d.tabs[0].id.clone(), d.tabs[1].id.clone())
        });
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(first.clone(), w, cx));
        h.cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY);
        wait(&mut h, "ws:W écrite", |h| h.settled());
        let pane = h.pane_of(&second);
        activate(&mut h, "");
        wait(&mut h, "panneau de main", |h| h.panes() == [a.clone()]);
        let layout = layout::workspace_layout(&w);
        // Un autre client renomme le premier onglet, sur la version qu'il lit.
        let foreign = |h: &mut Harness, title: &'static str| {
            let (conn, layout, first) = (h.conn.clone(), layout.clone(), first.clone());
            h.block(async move {
                let seen = conn.layout_get_in(&layout).await.unwrap();
                let mut doc = tabs::parse_doc(&seen.tree_json).unwrap().unwrap();
                doc.tab_mut(&first).unwrap().title = Some(title.into());
                let json = tabs::to_json_doc(&doc);
                conn.layout_set_in(&layout, &json, Some(seen.version))
                    .await
                    .unwrap();
            });
        };
        foreign(&mut h, "un");
        h.send(&pane, b"printf '\\007'\n");
        wait(&mut h, "non lu écrit", |h| {
            h.stored_doc(&layout).unwrap().tab(&second).unwrap().unread
        });
        foreign(&mut h, "deux");
        activate(&mut h, &w);
        wait(&mut h, "W repris, non lu gardé", |h| {
            let stored = h.stored_doc(&layout).unwrap();
            let shown = doc.read_with(h.cx, |d, _| {
                d.doc.as_ref().unwrap().tab(&second).unwrap().unread
            });
            shown
                && stored.tab(&second).unwrap().unread
                && stored.tab(&first).unwrap().title.as_deref() == Some("deux")
        });
    }

    /// `W` actif, la fenêtre fermée : une nouvelle coquille rouvre `W`, avec ses panneaux.
    #[gpui::test]
    fn relaunch_opens_last_active_workspace(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        main_pane(&mut h);
        let (_, w, _) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        wait(&mut h, "ws:W écrite", |h| h.settled());
        let panes = h.panes();
        let conn = h.conn.clone();
        wait(&mut h, "W actif chez le démon", |h| {
            let conn = conn.clone();
            h.block(async move { conn.project_list().await.unwrap().active_workspace_id }) == w
        });
        h.cx.update(|window, _| window.remove_window());
        h.cx.run_until_parked();
        let Harness { daemon, conn, .. } = h;
        // Relance : une liaison neuve, comme dans un nouveau processus (celle d'avant garde
        // l'espace rendu à sa connexion).
        cx.update(|cx| cx.remove_global::<crate::daemon_link::LinkHandle>());
        let (mut h, _) = open_shell(cx, daemon, conn);
        wait(&mut h, "W rouvert", |h| space(h) == w && h.panes() == panes);
        // Lancement dans un espace de projet : son premier panneau prend le focus resté libre.
        wait(&mut h, "panneau de W focalisé", |h| h.focused(&panes[0]));
    }

    /// `W` quitté pour `main` pendant que son terminal du lancement se crée : la coquille finit sur
    /// `main` et ses panneaux ; le terminal de `W` arrivé après n'est jamais rangé sous `main`, et
    /// `ws:W` ne tient que des terminaux de `W`.
    #[gpui::test]
    fn rapid_switch_settles_on_last(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (_, w, _) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        assert_eq!(space(&mut h), w);
        wait(&mut h, "terminal du lancement de W demandé", |h| {
            h.doc().read_with(h.cx, |doc, _| doc.launched)
        });
        activate(&mut h, "");
        assert_eq!(space(&mut h), "");
        wait(&mut h, "terminal de W créé", |h| {
            !in_space(h, &w).is_empty()
        });
        wait(&mut h, "panneaux de main", |h| h.panes() == [a.clone()]);
        wait(&mut h, "main écrite", |h| h.settled());
        assert_eq!(h.stored(layout::MAIN).unwrap().panes(), [a.as_str()]);
        let conn = h.conn.clone();
        wait(&mut h, "main active chez le démon", |h| {
            let conn = conn.clone();
            h.block(async move { conn.project_list().await.unwrap().active_workspace_id })
                .is_empty()
        });
        assert_eq!(space(&mut h), "");
        let of_w = in_space(&mut h, &w);
        if let Some(tree) = h.stored(&layout::workspace_layout(&w)) {
            assert!(tree.panes().iter().all(|p| of_w.contains(*p)), "{tree:?}");
        }
    }

    /// Focus hors de la zone principale (F6 vers la barre d'état) : un `W` neuf activé sans focus
    /// ouvre son terminal sans le lui prendre.
    #[gpui::test]
    fn unfocused_activation_keeps_focus_out(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.cx.dispatch_action(crate::commands::FocusNextRegion);
        assert!(!h.focused(&a), "focus parti de la zone principale");
        let (_, w, _) = add_project(&mut h, &repo);
        activate_with(&mut h, &w, false);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        let t = h.panes()[0].clone();
        wait(&mut h, "ws:W écrite", |h| h.settled());
        assert!(!h.focused(&t), "focus laissé hors de W");
    }

    /// Flottant montré : un `W` neuf activé avec focus ouvre son terminal sous le flottant, qui garde
    /// le focus.
    #[gpui::test]
    fn activation_under_floating_keeps_floating_focus(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        main_pane(&mut h);
        let floating = shell(&h).read_with(h.cx, |s, cx| s.floating_ws(cx));
        h.cx.dispatch_action(crate::commands::ToggleFloatingTerminal);
        h.target = Some(floating);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        wait(&mut h, "flottant focalisé", |h| h.focused(&f));
        h.target = None;
        let (_, w, _) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        let t = h.panes()[0].clone();
        wait(&mut h, "ws:W écrite", |h| h.settled());
        assert!(!h.focused(&t), "jamais sous le flottant");
        h.target = Some(shell(&h).read_with(h.cx, |s, cx| s.floating_ws(cx)));
        assert!(h.focused(&f), "le flottant garde le focus");
    }

    /// Dernier panneau fermé, focus dedans : la liste de la barre, qui montre un projet, prend le
    /// focus (spec J3 §6) ; Fin puis Entrée y activent `W`, dont le panneau prend le focus. Barre
    /// masquée (⌘B) : le focus revient à la racine, comme avant.
    #[gpui::test]
    fn closing_last_pane_focuses_sidebar(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (_, w, _) = add_project(&mut h, &repo);
        let sidebar = shell.read_with(h.cx, |s, _| s.sidebar.clone());
        wait(&mut h, "projet dans la barre", |h| {
            sidebar.read_with(h.cx, |v, cx| v.shows_projects(cx))
        });
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.cx.dispatch_action(crate::commands::ClosePane);
        let list = |h: &mut Harness| {
            h.cx.update(|window, cx| sidebar.read(cx).focus_handle().is_focused(window))
        };
        wait(&mut h, "focus à la liste", |h| {
            h.panes().is_empty() && list(h)
        });
        // ⌘T depuis la liste : le panneau neuf prend le focus ; refermé, il le rend à la liste.
        h.cx.simulate_keystrokes(&crate::keymap::app_key("t"));
        wait(&mut h, "panneau neuf focalisé", |h| {
            let panes = h.panes();
            panes.len() == 1 && h.focused(&panes[0])
        });
        wait(&mut h, "main écrite", |h| h.settled());
        h.cx.dispatch_action(crate::commands::ClosePane);
        wait(&mut h, "focus rendu à la liste", |h| {
            h.panes().is_empty() && list(h)
        });

        h.cx.simulate_keystrokes("end");
        let selected = sidebar.read_with(h.cx, |v, _| v.selected.clone());
        assert_eq!(selected, Some(format!("ws:{w}")));
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "panneau de W focalisé", |h| {
            let panes = h.panes();
            space(h) == w && panes.len() == 1 && h.focused(&panes[0])
        });

        h.cx.dispatch_action(crate::commands::ToggleSidebar);
        wait(&mut h, "ws:W écrite", |h| h.settled());
        h.cx.dispatch_action(crate::commands::ClosePane);
        let root = |h: &mut Harness| {
            h.cx.update(|window, cx| shell.read(cx).focus_handle.is_focused(window))
        };
        wait(&mut h, "focus à la racine", |h| {
            h.panes().is_empty() && root(h)
        });
        assert!(!list(&mut h));
    }

    /// `W` actif, son projet retiré par un autre client : retour à `main`, sans terminal créé dans
    /// `W`.
    #[gpui::test]
    fn removed_active_workspace_falls_back_to_main(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (project, w, _) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        assert_eq!(space(&mut h), w);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        wait(&mut h, "ws:W écrite", |h| h.settled());
        let before = in_space(&mut h, &w);
        let conn = h.conn.clone();
        h.block(async move { conn.project_remove(&project).await.unwrap() });
        wait(&mut h, "retour à main", |h| {
            space(h).is_empty() && h.panes() == [a.clone()]
        });
        wait(&mut h, "main écrite", |h| h.settled());
        assert!(in_space(&mut h, &w).is_subset(&before), "rien créé dans W");
    }

    /// Un terminal créé dans `W` n'apparaît jamais dans `main`, même relue.
    #[gpui::test]
    fn main_ignores_workspace_terminals(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (_, w, _) = add_project(&mut h, &repo);
        let conn = h.conn.clone();
        let (u, x) = h.block(async move {
            let create = v1::TerminalCreate {
                workspace_id: w,
                ..Default::default()
            };
            let u = conn.terminal_create(create).await.unwrap();
            let x = conn.terminal_create(Default::default()).await.unwrap();
            harness::foreign_add_pane(&conn, &x).await;
            (u, x)
        });
        wait(&mut h, "deux panneaux", |h| {
            h.panes() == [a.clone(), x.clone()]
        });
        wait(&mut h, "main écrite", |h| h.settled());
        assert!(!h.panes().contains(&u));
        assert!(
            !h.stored(layout::MAIN)
                .unwrap()
                .panes()
                .contains(&u.as_str())
        );
    }
}

/// Fermeture gardée sans démon réel, sur tous les systèmes : panneaux à liens factices (`show_offline`),
/// connexion à un faux démon qui répond `Ok` à tout et note les terminaux tués, sonde imposée
/// (`close_guard::tests::FAKE`).
#[cfg(test)]
pub(crate) mod close_tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use gpui::{Modifiers, Pixels, TestAppContext, VisualTestContext, point};
    use gpui_kit::component::{Root, WindowExt as _};
    use nyris_runtime::Paths;
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::terminal::close_guard::PROBE_TIMEOUT;
    use crate::terminal::close_guard::tests::{ASKED, DESCRIBED, FAKE, FAKE_COMMAND, PROBES};
    use crate::test_support::{Killed, fake_daemon};

    pub(super) struct Setup<'a> {
        pub(super) ws: Entity<TabArea>,
        killed: Killed,
        pub(super) cx: &'a mut VisualTestContext,
        /// Bouts des liens factices, gardés : les vues restent liées.
        pub(super) ends: HashMap<String, TestLinkEnds>,
        _dir: tempfile::TempDir,
    }

    /// Panneaux `a` et `b` (`b` actif, focalisé), reliés au faux démon.
    pub(super) fn setup(cx: &mut TestAppContext, settings: Option<PathBuf>) -> Setup<'_> {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let loaded = settings.as_deref().map(|p| match crate::settings::load(p) {
            crate::settings::Loaded::Ok(s) => s,
            other => panic!("réglages attendus : {other:?}"),
        });
        cx.update(|cx| {
            crate::gpui_tokio::init(cx);
            nyris_ui::init(cx, ThemeChoice::Dark, &dir.path().join("themes"));
            cx.set_global(AppSettings {
                settings: loaded.unwrap_or_default(),
                path: settings,
            });
        });
        let killed = Killed::default();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let conn = cx
            .update(|cx| Tokio::handle(cx))
            .block_on(fake_daemon(paths, killed.clone()));
        let mut ws = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| {
                let doc = cx.new(|_| SpaceDoc::main());
                TabArea::for_doc(doc, Scope::Full, window, cx)
            });
            ws = Some(view.clone());
            Root::new(view, window, cx)
        });
        let ws = ws.unwrap();
        let tree = layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#,
        )
        .unwrap()
        .unwrap();
        let ends = ws.update_in(cx, |ws, window, cx| {
            let ends = ws.show_offline(tree, window, cx);
            ws.set_connection(Arc::new(conn), cx);
            ws.focus_active(window, cx);
            ends
        });
        cx.run_until_parked();
        Setup {
            ws,
            killed,
            cx,
            ends,
            _dir: dir,
        }
    }

    /// Document en lecture seule : la vue l'annonce par un toast, un seul même si le geste refusé le
    /// répète.
    #[gpui::test]
    fn read_only_doc_shows_toast(cx: &mut TestAppContext) {
        let s = setup(cx, None);
        s.ws.update(s.cx, |ws, cx| {
            ws.doc.update(cx, |doc, cx| doc.apply("{", &[], false, cx))
        });
        s.cx.run_until_parked();
        s.cx.update(|window, cx| {
            assert_eq!(
                window.notifications(cx).len(),
                1,
                "« Disposition illisible »"
            )
        });
        s.ws.update(s.cx, |ws, cx| ws.close_pane("a", cx));
        s.cx.run_until_parked();
        s.cx.update(|window, cx| assert_eq!(window.notifications(cx).len(), 1));
    }

    impl Setup<'_> {
        fn close(&mut self) {
            self.ws
                .update_in(self.cx, |ws, window, cx| ws.close_active(window, cx));
        }

        fn panes(&mut self) -> Vec<String> {
            self.ws.read_with(self.cx, |ws, cx| {
                ws.tree(cx)
                    .map(|t| t.panes().into_iter().map(str::to_owned).collect())
                    .unwrap_or_default()
            })
        }

        pub(super) fn focused(&mut self, id: &str) -> bool {
            let view = self.ws.read_with(self.cx, |ws, _| ws.views[id].clone());
            self.cx
                .update(|window, cx| view.read(cx).focus_handle().is_focused(window))
        }

        fn dialog(&mut self) -> bool {
            self.cx.run_until_parked();
            self.cx.update(|window, cx| window.has_active_dialog(cx))
        }

        fn click(&mut self, at: gpui::Point<Pixels>) {
            self.cx.simulate_click(at, Modifiers::default());
            self.cx.run_until_parked();
        }

        /// Attend que le faux démon ait reçu l'ordre de tuer `id` (E/S Tokio réelles).
        fn wait_killed(&mut self, id: &str) {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !self.killed.lock().unwrap().iter().any(|k| k == id) {
                assert!(Instant::now() < deadline, "{id} jamais tué");
                self.cx.run_until_parked();
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    /// Sonde sans réponse : rien avant 4 s, puis le dialogue ; un second « Fermer » pendant la sonde n'en
    /// lance pas d'autre. Entrée : fermé quand même, le panneau restant reprend le focus.
    #[gpui::test]
    fn probe_timeout_asks(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        FAKE.with(|f| *f.borrow_mut() = Some(None));
        s.close();
        s.close();
        assert_eq!(PROBES.with(|n| n.get()), 1, "une sonde à la fois");
        s.cx.executor()
            .advance_clock(PROBE_TIMEOUT - Duration::from_millis(1));
        assert!(!s.dialog(), "délai pas écoulé");
        assert_eq!(s.panes(), ["a", "b"]);
        s.cx.executor().advance_clock(Duration::from_millis(1));
        assert!(s.dialog(), "dialogue après le délai");
        assert_eq!(
            ASKED.with(|a| a.borrow().clone()).as_deref(),
            Some("Un programme tourne dans ce terminal.")
        );
        assert_eq!(s.panes(), ["a", "b"]);
        s.cx.simulate_keystrokes("enter");
        assert!(!s.dialog());
        assert_eq!(s.panes(), ["a"], "fermé quand même");
        assert!(s.focused("a"), "focus au panneau restant");
        s.wait_killed("b");
    }

    /// `claude` au premier plan (`Probe.command`) : la confirmation dit « Claude travaille ».
    #[gpui::test]
    fn close_confirm_names_agent(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        FAKE.with(|f| *f.borrow_mut() = Some(Some(v1::ProbeState::Busy)));
        FAKE_COMMAND.with(|c| *c.borrow_mut() = "claude".into());
        s.close();
        assert!(s.dialog());
        assert_eq!(
            DESCRIBED.with(|a| a.borrow().clone()).as_deref(),
            Some("Claude travaille. Le fermer l'arrêtera.")
        );
    }

    /// Entrée sur « Annuler » focalisé annule : le programme tourne encore.
    #[gpui::test]
    fn enter_on_cancel_keeps_the_pane(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        FAKE.with(|f| *f.borrow_mut() = Some(Some(v1::ProbeState::Busy)));
        s.close();
        assert!(s.dialog());
        // Le focus part sur « Fermer quand même » ; « Annuler » est juste avant.
        crate::sidebar::new_workspace::tests::press(s.cx, "shift-tab");
        crate::sidebar::new_workspace::tests::press(s.cx, "enter");
        assert!(!s.dialog(), "annulé");
        assert_eq!(s.panes(), ["a", "b"]);
    }

    /// « Ne plus demander » cochée, puis « Fermer quand même » : `terminal.confirm_close_running` à faux
    /// dans `settings.json`, autres clés gardées ; le panneau suivant se ferme sans sonde.
    #[gpui::test]
    fn dont_ask_again_saves_setting(cx: &mut TestAppContext) {
        let files = tempfile::tempdir().unwrap();
        let file = files.path().join("settings.json");
        std::fs::write(
            &file,
            r#"{"theme":"dark","terminal":{"font_size":15},"editeur":{"x":1}}"#,
        )
        .unwrap();
        let mut s = setup(cx, Some(file.clone()));
        FAKE.with(|f| *f.borrow_mut() = Some(Some(v1::ProbeState::Busy)));
        s.close();
        assert!(s.dialog());
        let row = s.cx.debug_bounds("close-running-dont-ask").unwrap();
        // La case, au début de la ligne.
        s.click(point(row.origin.x + px(8.), row.center().y));
        let confirm = s.cx.debug_bounds("close-running-confirm").unwrap();
        s.click(confirm.center());
        assert_eq!(s.panes(), ["a"], "fermé");
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["terminal"]["confirm_close_running"], false, "{saved}");
        assert_eq!(saved["terminal"]["font_size"], 15, "{saved}");
        assert_eq!(saved["editeur"]["x"], 1, "{saved}");
        assert_eq!(saved["theme"], "dark", "{saved}");
        // Plus demandé : le dernier panneau se ferme sans sonde ni dialogue.
        s.close();
        assert!(s.panes().is_empty());
        assert!(!s.dialog());
        assert_eq!(PROBES.with(|n| n.get()), 1, "une seule sonde");
    }

    /// Le focus passe à un autre panneau pendant la sonde : le dialogue nomme le panneau sondé (son
    /// titre), et « Fermer quand même » ferme celui-là, pas l'actif.
    #[gpui::test]
    fn background_pane_is_named(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.ws.update(s.cx, |ws, cx| {
            ws.views["b"].update(cx, |v, _| v.model.title = Some("build".into()))
        });
        FAKE.with(|f| *f.borrow_mut() = Some(None));
        s.close();
        s.ws.update_in(s.cx, |ws, window, cx| ws.focus_pane(false, window, cx));
        assert!(s.focused("a"));
        s.cx.executor().advance_clock(PROBE_TIMEOUT);
        assert!(s.dialog());
        assert_eq!(
            ASKED.with(|a| a.borrow().clone()).as_deref(),
            Some("Un programme tourne dans « build ».")
        );
        let confirm = s.cx.debug_bounds("close-running-confirm").unwrap();
        s.click(confirm.center());
        assert_eq!(s.panes(), ["a"], "le panneau sondé est fermé");
        assert!(s.focused("a"));
        s.wait_killed("b");
    }

    /// Connexion du lancement perdue avant le premier chargement : celui de la reconnexion
    /// automatique (sans `focus`) donne quand même le focus au panneau actif. Les suivants ne le
    /// prennent jamais à un champ.
    #[gpui::test]
    fn first_load_after_dropped_launch_focuses_pane(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, _| window.activate_window());
        s.cx.update(|window, cx| window.blur(cx));
        s.cx.run_until_parked();
        assert!(!s.focused("b"));
        let info = |id: &str| v1::TerminalInfo {
            terminal_id: id.into(),
            pid: 42,
            ..Default::default()
        };
        let list = [info("a"), info("b")];
        let apply = |s: &mut Setup| {
            s.ws.update(s.cx, |ws, cx| {
                ws.doc.update(cx, |doc, cx| {
                    let json = doc.json();
                    doc.apply(&json, &list, false, cx)
                })
            });
            s.cx.run_until_parked();
        };
        apply(&mut s);
        assert!(
            s.focused("b"),
            "premier chargement : focus au panneau actif"
        );
        let b = s.ws.read_with(s.cx, |ws, _| ws.views["b"].clone());
        b.update_in(s.cx, |v, window, cx| v.open_search(window, cx));
        apply(&mut s);
        assert!(
            !s.focused("b"),
            "reconnexion suivante : le champ garde le focus"
        );
    }

    /// Une disposition venue d'ailleurs rend « a » actif pendant que le focus est dans le champ de
    /// recherche de « b » : « b » reste actif (⌘W, la recherche et le titre visent le panneau du
    /// champ) et le champ garde le focus. Focus dans le terminal même : il suit l'actif venu
    /// d'ailleurs.
    #[gpui::test]
    fn external_layout_keeps_field_pane_active(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, _| window.activate_window());
        let info = |id: &str| v1::TerminalInfo {
            terminal_id: id.into(),
            pid: 42,
            ..Default::default()
        };
        let list = [info("a"), info("b")];
        let a_active =
            r#"{"split":"h","children":[{"terminal":"a","active":true},{"terminal":"b"}]}"#;
        let apply = |s: &mut Setup| {
            s.ws.update(s.cx, |ws, cx| {
                ws.doc
                    .update(cx, |doc, cx| doc.apply(a_active, &list, false, cx))
            });
            s.cx.update(|window, _| window.refresh());
            s.cx.run_until_parked();
        };
        let active = |s: &mut Setup| s.ws.read_with(s.cx, |ws, cx| ws.active_id(cx));
        // Premier chargement (celui du lancement) passé.
        s.ws.update(s.cx, |ws, cx| {
            ws.doc.update(cx, |doc, cx| {
                let json = doc.json();
                doc.apply(&json, &list, false, cx)
            })
        });
        let b = s.ws.read_with(s.cx, |ws, _| ws.views["b"].clone());
        b.update_in(s.cx, |v, window, cx| v.open_search(window, cx));
        s.cx.update(|window, _| window.refresh());
        s.cx.run_until_parked();
        apply(&mut s);
        assert_eq!(
            active(&mut s).as_deref(),
            Some("b"),
            "le panneau du champ reste actif"
        );
        s.cx.update(|window, cx| {
            let handle = b.read(cx).focus_handle();
            assert!(handle.contains_focused(window, cx) && !handle.is_focused(window));
        });
        assert!(b.read_with(s.cx, |v, cx| v.search_text(cx)).is_some());
        // Focus dans le terminal « b » : l'actif d'ailleurs gagne, le focus le suit.
        s.ws.update_in(s.cx, |ws, window, cx| ws.focus_active(window, cx));
        apply(&mut s);
        assert_eq!(active(&mut s).as_deref(), Some("a"));
        assert!(s.focused("a"), "le focus suit le panneau actif");
    }
}

/// Titres, focus qui suit la souris, sonnerie : deux panneaux sur le faux démon, tous systèmes.
#[cfg(test)]
mod pane_tests {
    use std::time::Duration;

    use gpui::{Modifiers, MouseButton, Task, TestAppContext, point};
    use tokio::sync::mpsc::unbounded_channel;

    use super::close_tests::{Setup, setup};
    use super::*;
    use crate::keymap::install_defaults;
    use crate::space_doc::{ACTIVE_SAVE_DELAY, lock};
    use crate::terminal::header::{BELL_EVERY, BELL_FLASH};
    use crate::terminal::link::Outbound;

    /// Le ressort de `fade` passe de 100 % à `INACTIVE_OPACITY` en 140 ms environ (Orca), à la
    /// précision par défaut de gpui (0,001).
    #[test]
    fn fade_settles_in_140_ms() {
        let from = gpui::SpringState {
            position: 1.,
            velocity: 0.,
        };
        let t = FADE.settle_time(from, INACTIVE_OPACITY, 0.001);
        assert!(
            (Duration::from_millis(130)..=Duration::from_millis(150)).contains(&t),
            "{t:?}"
        );
    }

    /// Sélecteur de test d'un élément de la vue `id`.
    fn selector(what: &str, id: &str) -> &'static str {
        Box::leak(format!("{what}-{id}").into_boxed_str())
    }

    impl Setup<'_> {
        fn view(&mut self, id: &str) -> Entity<TerminalView> {
            self.ws.read_with(self.cx, |ws, _| ws.views[id].clone())
        }

        fn frame(&mut self) {
            self.cx.update(|window, _| window.refresh());
            self.cx.run_until_parked();
        }

        fn shown(&mut self, what: &str, id: &str) -> bool {
            self.frame();
            self.cx.debug_bounds(selector(what, id)).is_some()
        }

        fn active(&mut self) -> Option<String> {
            self.ws.read_with(self.cx, |ws, cx| ws.active_id(cx))
        }

        fn title(&mut self, id: &str) -> Option<String> {
            self.ws
                .read_with(self.cx, |ws, cx| ws.tree(cx)?.pane_title(id))
        }

        /// Octets partis vers le shell de `id` depuis le dernier appel.
        fn typed(&mut self, id: &str) -> Vec<u8> {
            self.cx.run_until_parked();
            let (out, _) = self.ends.get_mut(id).unwrap();
            let mut bytes = Vec::new();
            while let Ok(msg) = out.try_recv() {
                if let Outbound::Input(b) = msg {
                    bytes.extend(b);
                }
            }
            bytes
        }

        fn ring(&mut self, id: &str) {
            let event = v1::Event {
                kind: Some(Kind::TerminalBell(v1::TerminalBell {
                    terminal_id: id.into(),
                })),
            };
            self.ws.update(self.cx, |ws, cx| ws.on_event(&event, cx));
        }

        /// Pointeur au centre du panneau `id`, bouton `button` tenu.
        fn hover(&mut self, id: &str, button: Option<MouseButton>) {
            self.frame();
            let bounds = self.cx.debug_bounds(selector("terminal", id)).unwrap();
            // Deux mouvements : le premier peut seulement entrer dans la fenêtre.
            for dx in [0., 1.] {
                let at = point(bounds.center().x + px(dx), bounds.center().y);
                self.cx
                    .simulate_mouse_move(at, button, Modifiers::default());
            }
        }
    }

    /// Champ de renommage (deux panneaux, `b` actif) : frappe, collages (raccourci de la plateforme,
    /// ⌘V / Ctrl+V, ceux du terminal sous Linux et Windows), Entrée et Échap restent au champ ;
    /// aucun octet ne part au shell. Entrée enregistre le titre, Échap annule.
    #[gpui::test]
    fn rename_typing_never_reaches_shell(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, cx| {
            install_defaults(cx);
            window.activate_window();
            cx.write_to_clipboard(ClipboardItem::new_string("colle".into()));
        });
        s.typed("a");
        s.typed("b");
        s.ws.update_in(s.cx, |ws, window, cx| ws.rename_active(window, cx));
        assert!(s.shown("pane-rename", "b"), "champ dans l'en-tête");
        assert!(!s.focused("b"), "le champ a le focus, pas le terminal");
        s.cx.simulate_keystrokes("x y");
        s.cx.simulate_keystrokes("secondary-v");
        let paste = if cfg!(target_os = "macos") {
            &["cmd-v"][..]
        } else {
            &["ctrl-shift-v", "shift-insert"][..]
        };
        for keys in paste {
            s.cx.simulate_keystrokes(keys);
        }
        let text = s.view("b").read_with(s.cx, |v, cx| v.rename_text(cx));
        let text = text.expect("champ ouvert");
        assert!(
            text.starts_with("xycolle"),
            "frappe et collage au champ : {text}"
        );
        assert_eq!(
            text.matches("colle").count(),
            1 + paste.len(),
            "chaque collage au champ : {text}"
        );
        s.cx.simulate_keystrokes("enter");
        assert!(!s.shown("pane-rename", "b"), "Entrée ferme le champ");
        assert_eq!(s.title("b").as_deref(), Some(text.as_str()), "titre posé");
        assert!(s.focused("b"), "focus rendu au terminal");
        // Échap : rien ne change.
        s.ws.update_in(s.cx, |ws, window, cx| ws.rename_active(window, cx));
        assert!(s.shown("pane-rename", "b"));
        s.cx.simulate_keystrokes("z escape");
        assert!(!s.shown("pane-rename", "b"), "Échap ferme le champ");
        assert_eq!(s.title("b").as_deref(), Some(text.as_str()), "Échap annule");
        assert!(s.focused("b"));
        assert_eq!(s.typed("b"), b"", "rien au shell");
        assert_eq!(s.typed("a"), b"");
        // Le terminal reçoit de nouveau ses touches.
        s.cx.simulate_keystrokes("q");
        assert_eq!(s.typed("b"), b"q");
    }

    /// Clic dans le champ de renommage : le champ garde le focus (le terminal ne le prend pas) et le
    /// renommage continue ; clic sur la grille : le terminal reprend le focus, le titre tapé est
    /// enregistré (Orca).
    #[gpui::test]
    fn click_in_rename_field_keeps_it(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, cx| {
            install_defaults(cx);
            window.activate_window();
        });
        s.ws.update_in(s.cx, |ws, window, cx| ws.rename_active(window, cx));
        assert!(s.shown("pane-rename", "b"));
        let field = s.cx.debug_bounds(selector("pane-rename", "b")).unwrap();
        s.cx.simulate_click(field.center(), Modifiers::default());
        assert!(s.shown("pane-rename", "b"), "champ toujours ouvert");
        assert!(!s.focused("b"), "le champ garde le focus");
        s.cx.simulate_keystrokes("x");
        let text = s.view("b").read_with(s.cx, |v, cx| v.rename_text(cx));
        let text = text.filter(|t| t.contains('x')).expect("frappe au champ");
        let grid = s.cx.debug_bounds(selector("terminal", "b")).unwrap();
        s.cx.simulate_click(grid.center(), Modifiers::default());
        assert!(s.focused("b"), "clic sur la grille : le terminal");
        assert!(!s.shown("pane-rename", "b"), "champ fermé");
        assert_eq!(s.title("b"), Some(text), "titre enregistré");
        assert_eq!(s.typed("b"), b"");
    }

    /// Titres d'une disposition écrite par un autre client (contrôles, bidi, trop longs) et dossier
    /// courant piégé : nettoyés, coupés, dans l'en-tête comme dans le titre de la fenêtre.
    #[gpui::test]
    fn stored_titles_are_sanitized(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        let long = "é".repeat(5000);
        let json = serde_json::json!({"split": "h", "children": [
            {"terminal": "a", "title": "\u{7}\u{202e}"},
            {"terminal": "b", "active": true, "title": "\u{202e}abc\u{1b}x"},
        ]});
        s.ws.update_in(s.cx, |ws, window, cx| {
            let tree = layout::parse(&json.to_string()).unwrap();
            ws.set_tree(tree, window, cx);
            ws.views["a"].update(cx, |v, _| v.cwd = Some("/tmp/\u{202e}evil\u{1b}".into()));
        });
        let title = |s: &mut Setup| s.ws.read_with(s.cx, |ws, cx| ws.active_title(cx));
        let header = |s: &mut Setup, id: &str| s.view(id).read_with(s.cx, |v, _| v.header_title());
        assert_eq!(title(&mut s).as_deref(), Some("abcx"));
        assert_eq!(header(&mut s, "b"), "abcx");
        // Titre vide une fois nettoyé : aucun ; le dossier, nettoyé, le remplace.
        assert_eq!(header(&mut s, "a"), "evil");
        s.ws.update(s.cx, |ws, cx| {
            ws.views["a"].update(cx, |v, _| v.cwd = Some("/tmp/\u{7}\u{202e}".into()))
        });
        assert_eq!(
            header(&mut s, "a"),
            "Terminal",
            "dossier vide une fois nettoyé"
        );
        let json = serde_json::json!({"terminal": "b", "active": true, "title": long});
        s.ws.update_in(s.cx, |ws, window, cx| {
            ws.set_tree(layout::parse(&json.to_string()).unwrap(), window, cx)
        });
        let capped = "é".repeat(layout::MAX_PANE_TITLE);
        assert_eq!(title(&mut s), Some(capped.clone()));
        assert_eq!(header(&mut s, "b"), capped);
    }

    /// Seul panneau, programme qui reçoit la souris (vim, htop) : le champ de renommage est au-dessus
    /// de la grille ; un clic dedans le garde ouvert et focalisé, sans rapport de souris ni sélection.
    #[gpui::test]
    fn single_pane_rename_field_is_on_top(cx: &mut TestAppContext) {
        use crate::terminal::link::Inbound;
        use nyris_protocol::term::modes;
        use nyris_runtime::client::TerminalUpdate;

        let mut s = setup(cx, None);
        s.cx.update(|window, cx| {
            install_defaults(cx);
            window.activate_window();
        });
        s.ws.update_in(s.cx, |ws, window, cx| {
            let tree = layout::parse(r#"{"terminal":"b","active":true}"#).unwrap();
            ws.set_tree(tree, window, cx);
            ws.focus_active(window, cx);
        });
        let snapshot = v1::TerminalSnapshot {
            cols: 80,
            rows: 24,
            primary: Some(v1::TerminalGrid::default()),
            alt: Some(v1::TerminalGrid::default()),
            modes: modes::MOUSE_REPORT_CLICK | modes::SGR_MOUSE,
            ..Default::default()
        };
        let (_, inbound) = &s.ends["b"];
        inbound
            .try_send(Inbound::Update(TerminalUpdate::Snapshot(Box::new(
                snapshot,
            ))))
            .unwrap();
        s.frame();
        s.typed("b");
        s.ws.update_in(s.cx, |ws, window, cx| ws.rename_active(window, cx));
        assert!(s.shown("pane-rename", "b"));
        let field = s.cx.debug_bounds(selector("pane-rename", "b")).unwrap();
        s.cx.simulate_click(field.center(), Modifiers::default());
        assert!(s.shown("pane-rename", "b"), "champ toujours ouvert");
        assert!(!s.focused("b"), "le champ garde le focus");
        assert_eq!(s.typed("b"), b"", "aucun rapport de souris au programme");
        let selected = s.view("b").read_with(s.cx, |v, _| v.selection.is_some());
        assert!(!selected, "aucune sélection");
        s.cx.simulate_keystrokes("x");
        let text = s.view("b").read_with(s.cx, |v, cx| v.rename_text(cx));
        assert!(text.is_some_and(|t| t.contains('x')), "frappe au champ");
    }

    /// Seul panneau : le champ de renommage passe par-dessus l'écran ; ouvert puis validé, la grille
    /// ne change pas (aucun redimensionnement, aucun SIGWINCH au programme).
    #[gpui::test]
    fn single_pane_rename_does_not_resize(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, cx| {
            install_defaults(cx);
            window.activate_window();
        });
        let json = r#"{"terminal":"b","active":true}"#;
        s.ws.update_in(s.cx, |ws, window, cx| {
            ws.set_tree(layout::parse(json).unwrap(), window, cx);
            ws.focus_active(window, cx);
        });
        let settle = |s: &mut Setup| {
            for _ in 0..3 {
                s.frame();
                s.cx.executor().advance_clock(Duration::from_millis(100));
            }
            s.cx.run_until_parked();
        };
        let resizes = |s: &mut Setup| {
            let (out, _) = s.ends.get_mut("b").unwrap();
            let mut n = 0;
            while let Ok(msg) = out.try_recv() {
                n += usize::from(matches!(msg, Outbound::Resize(..)));
            }
            n
        };
        settle(&mut s);
        resizes(&mut s);
        s.ws.update_in(s.cx, |ws, window, cx| ws.rename_active(window, cx));
        assert!(s.shown("pane-rename", "b"));
        settle(&mut s);
        s.cx.simulate_keystrokes("o k enter");
        settle(&mut s);
        assert_eq!(s.title("b").as_deref(), Some("ok"));
        assert_eq!(resizes(&mut s), 0, "grille inchangée");
    }

    /// Titre de la fenêtre : titre choisi, sinon celui du programme. En-tête (deux panneaux) : titre
    /// choisi, sinon celui du programme, sinon le nom du dossier courant.
    #[gpui::test]
    fn window_title_prefers_custom_title(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.ws.update(s.cx, |ws, cx| {
            ws.views["b"].update(cx, |v, _| v.model.title = Some("vim".into()));
            ws.views["a"].update(cx, |v, _| v.cwd = Some("/tmp/projet".into()));
        });
        let title = |s: &mut Setup| s.ws.read_with(s.cx, |ws, cx| ws.active_title(cx));
        assert_eq!(title(&mut s).as_deref(), Some("vim"));
        s.ws.update(s.cx, |ws, cx| ws.set_title("b", Some("build".into()), cx));
        assert_eq!(title(&mut s).as_deref(), Some("build"));
        let header = |s: &mut Setup, id: &str| s.view(id).read_with(s.cx, |v, _| v.header_title());
        assert_eq!(header(&mut s, "b"), "build");
        assert_eq!(header(&mut s, "a"), "projet");
        assert!(s.shown("pane-header", "a") && s.shown("pane-header", "b"));
        // Titre retiré : celui du programme revient.
        s.ws.update(s.cx, |ws, cx| ws.clear_active_title(cx));
        assert_eq!(title(&mut s).as_deref(), Some("vim"));
        assert_eq!(header(&mut s, "b"), "vim");
    }

    /// Réglages par défaut : survoler un autre panneau ne déplace pas le focus.
    #[gpui::test]
    fn focus_follows_mouse_off_by_default(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, _| window.activate_window());
        assert!(s.focused("b"));
        s.hover("a", None);
        assert!(s.focused("b"), "le focus reste");
        assert_eq!(s.active().as_deref(), Some("b"));
    }

    /// `terminal.focus_follows_mouse` : le panneau survolé prend le focus et devient actif, sauf
    /// bouton tenu, fenêtre inactive ou champ de texte focalisé.
    #[gpui::test]
    fn hover_focuses_when_enabled(cx: &mut TestAppContext) {
        let files = tempfile::tempdir().unwrap();
        let file = files.path().join("settings.json");
        std::fs::write(&file, r#"{"terminal":{"focus_follows_mouse":true}}"#).unwrap();
        let mut s = setup(cx, Some(file));
        s.cx.update(|window, _| window.activate_window());
        assert!(s.focused("b"));
        s.hover("a", Some(MouseButton::Left));
        assert!(s.focused("b"), "bouton tenu : pas de focus");
        s.cx.deactivate_window();
        s.hover("a", None);
        assert!(s.focused("b"), "fenêtre inactive : pas de focus");
        s.cx.update(|window, _| window.activate_window());
        let b = s.view("b");
        b.update_in(s.cx, |v, window, cx| v.open_search(window, cx));
        s.hover("a", None);
        assert!(!s.focused("a"), "champ de recherche focalisé : il le garde");
        b.update_in(s.cx, |v, window, cx| v.close_search(window, cx));
        assert!(s.focused("b"));
        s.hover("a", None);
        assert!(s.focused("a"), "survol : focus");
        assert_eq!(s.active().as_deref(), Some("a"), "panneau actif");
    }

    /// Souris balayée sur trois panneaux : chaque passage les rend actifs aussitôt, mais une seule
    /// écriture de la disposition part, `ACTIVE_SAVE_DELAY` après le dernier.
    #[gpui::test]
    fn hover_sweep_writes_layout_once(cx: &mut TestAppContext) {
        let files = tempfile::tempdir().unwrap();
        let file = files.path().join("settings.json");
        std::fs::write(&file, r#"{"terminal":{"focus_follows_mouse":true}}"#).unwrap();
        let mut s = setup(cx, Some(file));
        let tree = layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true},{"terminal":"c"}]}"#,
        )
        .unwrap()
        .unwrap();
        let (tx, mut rx) = unbounded_channel();
        s.ends = s.ws.update_in(s.cx, |ws, window, cx| {
            let ends = ws.show_offline(tree, window, cx);
            ws.focus_active(window, cx);
            ws.doc.update(cx, |doc, _| {
                doc.writer = Some((tx, Task::ready(Ok(())), Task::ready(())))
            });
            ends
        });
        s.cx.update(|window, _| window.activate_window());
        s.cx.run_until_parked();
        assert!(s.focused("b"));
        for id in ["a", "b", "c"] {
            s.hover(id, None);
            s.cx.run_until_parked();
            assert_eq!(s.active().as_deref(), Some(id), "actif aussitôt");
        }
        let mut writes = || std::iter::from_fn(|| rx.try_recv().ok()).collect::<Vec<_>>();
        assert!(writes().is_empty(), "rien écrit pendant le balayage");
        s.cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        s.cx.run_until_parked();
        let written = writes();
        assert_eq!(written.len(), 1, "une écriture : {written:?}");
        let stored = layout::parse(&written[0]).unwrap().unwrap();
        assert_eq!(stored.active(), Some("c"));
        // Écho revenu.
        s.ws.update(s.cx, |ws, cx| lock(&ws.doc.read(cx).written).clear());
        // Disposition relue pendant le délai (resynchronisation, reconnexion) : l'écriture en attente
        // part aussitôt, le panneau survolé reste actif.
        s.hover("a", None);
        s.cx.run_until_parked();
        let list = ["a", "b", "c"].map(|id| v1::TerminalInfo {
            terminal_id: id.into(),
            pid: 42,
            ..Default::default()
        });
        s.ws.update(s.cx, |ws, cx| {
            ws.doc
                .update(cx, |doc, cx| doc.apply(&written[0], &list, false, cx))
        });
        s.cx.run_until_parked();
        assert_eq!(s.active().as_deref(), Some("a"));
        assert!(s.focused("a"));
        let flushed = writes();
        assert_eq!(flushed.len(), 1, "écrite aussitôt : {flushed:?}");
        s.cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        s.cx.run_until_parked();
        assert!(writes().is_empty(), "pas une seconde fois");
    }

    /// Trois panneaux (`b` actif, focalisé), focus qui suit la souris, écrivain de test : ses
    /// écritures arrivent sur le canal rendu.
    fn hover_setup(
        cx: &mut TestAppContext,
    ) -> (
        Setup<'_>,
        tokio::sync::mpsc::UnboundedReceiver<String>,
        tempfile::TempDir,
    ) {
        let files = tempfile::tempdir().unwrap();
        let file = files.path().join("settings.json");
        std::fs::write(&file, r#"{"terminal":{"focus_follows_mouse":true}}"#).unwrap();
        let mut s = setup(cx, Some(file));
        let tree = layout::parse(THREE).unwrap().unwrap();
        let (tx, rx) = unbounded_channel();
        s.ends = s.ws.update_in(s.cx, |ws, window, cx| {
            let ends = ws.show_offline(tree, window, cx);
            ws.focus_active(window, cx);
            ws.doc.update(cx, |doc, _| {
                doc.writer = Some((tx, Task::ready(Ok(())), Task::ready(())))
            });
            ends
        });
        s.cx.update(|window, _| window.activate_window());
        s.cx.run_until_parked();
        assert!(s.focused("b"));
        (s, rx, files)
    }

    const THREE: &str = r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true},{"terminal":"c"}]}"#;

    fn alive(ids: &[&str]) -> Vec<v1::TerminalInfo> {
        ids.iter()
            .map(|id| v1::TerminalInfo {
                terminal_id: (*id).into(),
                pid: 42,
                ..Default::default()
            })
            .collect()
    }

    fn drain(rx: &mut tokio::sync::mpsc::UnboundedReceiver<String>) -> Vec<String> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    impl Setup<'_> {
        fn apply(&mut self, json: &str, list: &[v1::TerminalInfo]) {
            self.ws.update(self.cx, |ws, cx| {
                ws.doc
                    .update(cx, |doc, cx| doc.apply(json, list, false, cx))
            });
            self.cx.run_until_parked();
        }
    }

    /// Disposition d'un autre client reçue pendant le délai : sa structure (scission, ordre,
    /// tailles, panneau retiré) reste ; seul le panneau survolé y devient actif, écrit une fois.
    #[gpui::test]
    fn hover_save_keeps_foreign_layout(cx: &mut TestAppContext) {
        let (mut s, mut rx, _files) = hover_setup(cx);
        s.hover("a", None);
        s.cx.run_until_parked();
        assert_eq!(s.active().as_deref(), Some("a"));
        let foreign = r#"{"split":"v","children":[{"terminal":"c","active":true},{"terminal":"a"}],"sizes":[100.0,300.0]}"#;
        s.apply(foreign, &alive(&["a", "c"]));
        let expected = layout::parse(
            r#"{"split":"v","children":[{"terminal":"c"},{"terminal":"a","active":true}],"sizes":[100.0,300.0]}"#,
        )
        .unwrap();
        let tree = s.ws.read_with(s.cx, |ws, cx| ws.tree(cx).cloned());
        assert_eq!(
            tree, expected,
            "structure de l'autre client, panneau survolé actif"
        );
        assert!(s.focused("a"));
        let written = drain(&mut rx);
        assert_eq!(written.len(), 1, "{written:?}");
        assert_eq!(layout::parse(&written[0]).unwrap(), expected);
        s.cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        s.cx.run_until_parked();
        assert!(drain(&mut rx).is_empty(), "pas une seconde fois");
    }

    /// Champ ouvert dans « b » ; un autre client rend « a » actif : « b » reste actif ici, sans rien
    /// écrire (deux fenêtres avec chacune un champ ouvert ne se renvoient pas la disposition). Une
    /// structure changée par le rapprochement s'écrit, avec l'actif reçu, pas l'actif local.
    #[gpui::test]
    fn field_override_is_never_written(cx: &mut TestAppContext) {
        let (mut s, mut rx, _files) = hover_setup(cx);
        // Premier chargement (celui du lancement) passé.
        s.apply(THREE, &alive(&["a", "b", "c"]));
        drain(&mut rx);
        let b = s.view("b");
        b.update_in(s.cx, |v, window, cx| v.open_search(window, cx));
        s.frame();
        let a_active = r#"{"split":"h","children":[{"terminal":"a","active":true},{"terminal":"b"},{"terminal":"c"}]}"#;
        s.apply(a_active, &alive(&["a", "b", "c"]));
        assert_eq!(
            s.active().as_deref(),
            Some("b"),
            "le panneau du champ reste actif"
        );
        assert!(drain(&mut rx).is_empty(), "rien d'écrit pour l'actif local");
        s.apply(a_active, &alive(&["a", "b"]));
        assert_eq!(s.active().as_deref(), Some("b"));
        let written = drain(&mut rx);
        assert_eq!(written.len(), 1, "{written:?}");
        let tree = layout::parse(&written[0]).unwrap().unwrap();
        assert_eq!(tree.panes(), ["a", "b"]);
        assert_eq!(tree.active(), Some("a"), "l'actif reçu, pas l'actif local");
    }

    /// Relecture plus ancienne que la version connue (`load` rend alors notre arbre) pendant le
    /// délai : rien n'est perdu, l'écriture part au terme du délai.
    #[gpui::test]
    fn hover_save_survives_stale_reload(cx: &mut TestAppContext) {
        let (mut s, mut rx, _files) = hover_setup(cx);
        s.hover("a", None);
        s.cx.run_until_parked();
        let ours = s.ws.read_with(s.cx, |ws, cx| ws.doc.read(cx).json());
        s.apply(&ours, &alive(&["a", "b", "c"]));
        assert!(drain(&mut rx).is_empty());
        s.cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        s.cx.run_until_parked();
        let written = drain(&mut rx);
        assert_eq!(written.len(), 1, "{written:?}");
        assert_eq!(
            layout::parse(&written[0]).unwrap().unwrap().active(),
            Some("a")
        );
    }

    /// Délai écoulé pendant une coupure : le changement attend la reconnexion, dont le chargement
    /// l'écrit au lieu de rendre l'ancien panneau actif.
    #[gpui::test]
    fn hover_save_survives_disconnect(cx: &mut TestAppContext) {
        let (mut s, mut rx, _files) = hover_setup(cx);
        s.hover("a", None);
        s.cx.run_until_parked();
        s.ws.update(s.cx, |ws, cx| ws.disconnected(cx));
        s.cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        s.cx.run_until_parked();
        assert!(drain(&mut rx).is_empty());
        let (tx, mut rx) = unbounded_channel();
        s.ws.update(s.cx, |ws, cx| {
            ws.doc.update(cx, |doc, _| {
                doc.writer = Some((tx, Task::ready(Ok(())), Task::ready(())))
            })
        });
        s.apply(THREE, &alive(&["a", "b", "c"]));
        assert_eq!(s.active().as_deref(), Some("a"));
        assert!(s.focused("a"));
        let written = drain(&mut rx);
        assert_eq!(written.len(), 1, "{written:?}");
        assert_eq!(
            layout::parse(&written[0]).unwrap().unwrap().active(),
            Some("a")
        );
    }

    /// Sonnerie : bord du panneau à la couleur d'accent pendant 1,5 s, sans changer la grille.
    #[gpui::test]
    fn bell_flashes_pane_rim(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.frame();
        let grid = s.view("a").read_with(s.cx, |v, _| v.grid_size());
        assert!(!s.shown("bell-rim", "a"));
        s.ring("a");
        assert!(s.shown("bell-rim", "a"), "bord allumé");
        assert!(!s.shown("bell-rim", "b"), "seulement le panneau qui sonne");
        assert_eq!(s.view("a").read_with(s.cx, |v, _| v.grid_size()), grid);
        s.cx.executor()
            .advance_clock(BELL_FLASH - Duration::from_millis(1));
        assert!(s.shown("bell-rim", "a"));
        s.cx.executor().advance_clock(Duration::from_millis(1));
        assert!(!s.shown("bell-rim", "a"), "éteint après 1,5 s");
    }

    /// Une sonnerie au plus par seconde : une seconde, 0,5 s après, ne prolonge pas le flash ; une
    /// sonnerie une seconde après la première le rallume.
    #[gpui::test]
    fn bell_throttled(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.ring("a");
        assert!(s.shown("bell-rim", "a"));
        s.cx.executor().advance_clock(BELL_EVERY / 2);
        s.ring("a");
        s.cx.executor().advance_clock(BELL_FLASH - BELL_EVERY / 2);
        assert!(!s.shown("bell-rim", "a"), "la seconde n'a pas compté");
        s.ring("a");
        assert!(s.shown("bell-rim", "a"), "une seconde passée : rallumé");
    }

    /// Réglages des tests de commandes rapides : menu au clic droit partout (Windows colle par
    /// défaut) et `quick` en `quick_commands`.
    fn quick_settings(dir: &std::path::Path, quick: &str) -> std::path::PathBuf {
        let path = dir.join("settings.json");
        let json =
            format!(r#"{{"terminal":{{"right_click_paste":false}},"quick_commands":{quick}}}"#);
        std::fs::write(&path, json).unwrap();
        path
    }

    const QUICK: &str = r#"[{"label":"Statut","command":"git status"},
        {"label":"Build","command":"cd src\nmake"},
        {"label":"Insérer","command":"echo ","append_enter":false}]"#;

    impl Setup<'_> {
        fn click_on(&mut self, selector: &'static str) {
            self.frame();
            let bounds = self.cx.debug_bounds(selector).expect(selector);
            self.cx
                .simulate_click(bounds.center(), Modifiers::default());
            self.frame();
        }

        fn right_click(&mut self, id: &str) {
            self.frame();
            let at = self
                .cx
                .debug_bounds(selector("terminal", id))
                .unwrap()
                .center();
            self.cx
                .simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
            self.cx
                .simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
            self.frame();
        }

        fn menu_open(&mut self) -> bool {
            self.frame();
            self.cx.debug_bounds("terminal-menu").is_some()
        }
    }

    /// `OpenQuickCommands` (palette) : menu des commandes rapides seules, en haut du panneau actif ;
    /// Échap le ferme sans rien envoyer ; une entrée part au panneau actif, brute (lignes jointes,
    /// Entrée finale), et lui rend le focus. En mode sélection, refusée.
    #[gpui::test]
    fn quick_command_sent_to_active_pane(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        let mut s = setup(cx, Some(quick_settings(dir.path(), QUICK)));
        s.cx.update(|window, _| window.activate_window());
        s.typed("a");
        s.typed("b");
        let b = s.view("b");
        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        assert!(s.menu_open());
        let menu = s.cx.debug_bounds("terminal-menu").unwrap();
        let pane = s.cx.debug_bounds(selector("terminal", "b")).unwrap();
        assert!(
            pane.contains(&menu.origin) && menu.top() < pane.top() + px(40.),
            "en haut du panneau actif : {menu:?} dans {pane:?}"
        );
        assert!(s.cx.debug_bounds("menu-copy").is_none(), "commandes seules");
        assert!(s.cx.debug_bounds("menu-quick-empty").is_none());
        s.cx.simulate_keystrokes("escape");
        assert!(!s.menu_open(), "Échap ferme");
        assert!(s.focused("b"), "focus rendu au terminal");
        assert_eq!(s.typed("b"), b"");

        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        s.click_on("menu-quick-1");
        assert!(!s.menu_open());
        assert_eq!(s.typed("b"), b"cd src; make\r");
        assert_eq!(s.typed("a"), b"");
        assert!(s.focused("b"));
        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        s.click_on("menu-quick-2");
        assert_eq!(s.typed("b"), b"echo", "sans Entrée");

        // Mode sélection : rien ne part.
        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        b.update(s.cx, |v, cx| v.select_mode(cx));
        s.click_on("menu-quick-0");
        assert_eq!(s.typed("b"), b"", "refusée en mode sélection");
        let toasts = s.cx.update(|window, cx| window.notifications(cx).len());
        assert_eq!(toasts, 1, "un avis le dit");
    }

    /// Clic droit sur `a` (`b` actif) : la section des commandes rapides suit les actions du
    /// terminal, et l'entrée choisie part au panneau cliqué.
    #[gpui::test]
    fn context_menu_quick_command_goes_to_clicked_pane(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = setup(cx, Some(quick_settings(dir.path(), QUICK)));
        s.cx.update(|window, _| window.activate_window());
        s.typed("a");
        s.typed("b");
        s.right_click("a");
        assert!(s.cx.debug_bounds("menu-copy").is_some(), "menu du terminal");
        s.click_on("menu-quick-0");
        assert!(!s.menu_open());
        assert_eq!(s.typed("a"), b"git status\r");
        assert_eq!(s.typed("b"), b"");
        assert!(s.focused("a"));
    }

    /// Aucune commande rapide : pas de section au clic droit ; au menu de la palette, l'entrée
    /// « modifier les réglages » crée `settings.json` (`{}`) s'il manque et l'ouvre dans l'éditeur du
    /// système (différée : la vue est en pleine mise à jour), puis ferme le menu.
    #[gpui::test]
    fn quick_commands_empty_entry_opens_settings(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = setup(cx, Some(quick_settings(dir.path(), "[]")));
        s.cx.update(|window, _| window.activate_window());
        // Fichier absent (chemin de `Paths`, pas `AppSettings.path`).
        let file = dir.path().join("neuf").join("settings.json");
        let path = file.clone();
        s.cx.update(|_, cx| cx.set_global(crate::settings::SettingsPath(path)));
        s.typed("b");
        s.right_click("b");
        assert!(s.cx.debug_bounds("menu-copy").is_some(), "menu du terminal");
        assert!(
            s.cx.debug_bounds("menu-quick-empty").is_none(),
            "pas au clic droit"
        );
        assert!(s.cx.debug_bounds("menu-quick-list").is_none());
        s.cx.simulate_keystrokes("escape");
        let b = s.view("b");
        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        s.click_on("menu-quick-empty");
        assert!(!s.menu_open());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{}\n", "créé");
        assert_eq!(s.cx.opened_path(), Some(file.clone()), "ouvert");
        // Présent (même invalide) : jamais réécrit.
        std::fs::write(&file, "{ invalide").unwrap();
        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        s.click_on("menu-quick-empty");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ invalide");
        assert_eq!(s.typed("b"), b"");
    }

    /// `settings.json` relu à chaque ouverture : une commande ajoutée après le lancement apparaît
    /// (palette et clic droit) ; fichier invalide : la dernière liste lue reste ; une entrée ignorée
    /// fait un toast, pas remontré tant que les avertissements ne changent pas.
    #[gpui::test]
    fn quick_commands_reread_on_open(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        let file = quick_settings(dir.path(), "[]");
        let mut s = setup(cx, Some(file.clone()));
        s.cx.update(|window, _| window.activate_window());
        let path = file.clone();
        s.cx.update(|_, cx| cx.set_global(crate::settings::SettingsPath(path)));
        let b = s.view("b");
        let open = |s: &mut Setup, b: &Entity<TerminalView>| {
            b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
            s.frame();
        };
        open(&mut s, &b);
        assert!(s.cx.debug_bounds("menu-quick-empty").is_some());
        s.cx.simulate_keystrokes("escape");
        quick_settings(dir.path(), r#"[{"label":"Ajoutée","command":"make"}]"#);
        open(&mut s, &b);
        assert!(s.cx.debug_bounds("menu-quick-empty").is_none());
        s.click_on("menu-quick-0");
        s.typed("a");
        assert_eq!(s.typed("b"), b"make\r", "sans redémarrer");
        s.right_click("a");
        s.click_on("menu-quick-0");
        assert_eq!(s.typed("a"), b"make\r", "clic droit aussi");

        std::fs::write(&file, "{ invalide").unwrap();
        open(&mut s, &b);
        assert!(
            s.cx.debug_bounds("menu-quick-0").is_some(),
            "dernière liste gardée"
        );
        s.cx.simulate_keystrokes("escape");

        let toasts = |s: &mut Setup| s.cx.update(|window, cx| window.notifications(cx).len());
        assert_eq!(toasts(&mut s), 0);
        quick_settings(dir.path(), r#"[{"label":"A","command":"a"},{"label":"B"}]"#);
        open(&mut s, &b);
        assert_eq!(toasts(&mut s), 1, "entrée ignorée signalée");
        assert!(s.cx.debug_bounds("menu-quick-1").is_none());
        s.cx.simulate_keystrokes("escape");
        s.cx.update(|window, cx| window.clear_notifications(cx));
        // Fermeture animée : le toast quitte la liste à la fin.
        s.cx.executor().advance_clock(Duration::from_secs(5));
        s.frame();
        assert_eq!(toasts(&mut s), 0, "toast fermé");
        open(&mut s, &b);
        assert_eq!(toasts(&mut s), 0, "mêmes avertissements : pas remontrés");
    }
}

/// Barre d'onglets contre un vrai démon : chaque geste et son écriture (une seule).
#[cfg(all(test, unix))]
mod bar_tests {
    use gpui::{KeyBinding, Modifiers, MouseButton, TestAppContext};

    use super::harness::{Harness, frame, init, open, wait};
    use super::*;
    use crate::commands::{CloseTab, MoveTabLeft, MoveTabRight, RenameTab};
    use crate::terminal::close_guard::tests::{ASKED, DESCRIBED, FAKE, FAKE_COMMAND};

    /// Onglets de l'app, dans l'ordre.
    fn tabs(h: &mut Harness) -> Vec<String> {
        h.doc().read_with(h.cx, |doc, _| {
            doc.doc
                .as_ref()
                .map(|d| d.tabs.iter().map(|t| t.id.clone()).collect())
                .unwrap_or_default()
        })
    }

    fn active_tab(h: &mut Harness) -> Option<String> {
        h.doc()
            .read_with(h.cx, |doc, _| doc.doc.as_ref()?.active.clone())
    }

    /// Onglets écrits au démon, dans l'ordre.
    fn stored_tabs(h: &mut Harness) -> Vec<String> {
        h.stored_doc(layout::MAIN)
            .map(|d| d.tabs.iter().map(|t| t.id.clone()).collect())
            .unwrap_or_default()
    }

    /// Version de la disposition du démon : une par écriture.
    fn version(h: &mut Harness) -> u64 {
        let conn = h.conn.clone();
        h.block(async move { conn.layout_get().await.unwrap().version })
    }

    /// App ouverte sur `n` onglets (un panneau chacun), écrits ; le premier actif.
    fn with_tabs(cx: &mut TestAppContext, n: usize) -> Option<Harness<'_>> {
        let (daemon, conn) = init(cx)?;
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        for i in 1..n {
            h.ws().update_in(h.cx, |ws, w, cx| ws.new_tab(w, cx));
            wait(&mut h, "onglet ouvert", |h| tabs(h).len() == i + 1);
        }
        let first = tabs(&mut h)[0].clone();
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(first.clone(), w, cx));
        // Activation écrite après son délai (horloge du test).
        h.cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY);
        wait(&mut h, "écrit", |h| {
            h.settled() && h.stored_doc(layout::MAIN).unwrap().active.as_ref() == Some(&first)
        });
        Some(h)
    }

    fn center(h: &mut Harness, selector: &'static str) -> gpui::Point<gpui::Pixels> {
        frame(h.cx);
        h.cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} absent"))
            .center()
    }

    fn middle_click(h: &mut Harness, selector: &'static str) {
        let at = center(h, selector);
        h.cx.simulate_mouse_down(at, MouseButton::Middle, Modifiers::default());
        h.cx.simulate_mouse_up(at, MouseButton::Middle, Modifiers::default());
        frame(h.cx);
    }

    fn right_click(h: &mut Harness, selector: &'static str) {
        let at = center(h, selector);
        h.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        h.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        frame(h.cx);
    }

    fn click(h: &mut Harness, selector: &'static str) {
        let at = center(h, selector);
        h.cx.simulate_click(at, Modifiers::default());
        frame(h.cx);
    }

    /// « + » : un second onglet, actif, son panneau focalisé ; une écriture.
    #[gpui::test]
    fn new_tab_button_opens_tab(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 1) else {
            return;
        };
        let before = version(&mut h);
        click(&mut h, "tab-new");
        wait(&mut h, "deux onglets écrits", |h| {
            tabs(h).len() == 2 && h.settled()
        });
        let new = tabs(&mut h)[1].clone();
        assert_eq!(active_tab(&mut h), Some(new.clone()));
        assert_eq!(stored_tabs(&mut h), tabs(&mut h));
        let pane = h.panes()[0].clone();
        wait(&mut h, "son panneau focalisé", |h| h.focused(&pane));
        assert_eq!(version(&mut h), before + 1, "une écriture");
    }

    /// Clic sur un onglet : actif, son panneau focalisé.
    #[gpui::test]
    fn click_activates_and_focuses(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 2) else {
            return;
        };
        let second = tabs(&mut h)[1].clone();
        click(&mut h, "tab-1");
        assert_eq!(active_tab(&mut h), Some(second));
        let pane = h.panes()[0].clone();
        wait(&mut h, "panneau focalisé", |h| h.focused(&pane));
    }

    /// Bouton du milieu : ferme l'onglet, sauf épinglé.
    #[gpui::test]
    fn middle_click_closes_but_not_pinned(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 2) else {
            return;
        };
        let (first, second) = (tabs(&mut h)[0].clone(), tabs(&mut h)[1].clone());
        h.ws()
            .update(h.cx, |ws, cx| ws.toggle_pin(first.clone(), cx));
        middle_click(&mut h, "tab-0");
        assert_eq!(tabs(&mut h).len(), 2, "épinglé : gardé");
        assert!(!h.dialog());
        middle_click(&mut h, "tab-1");
        wait(&mut h, "fermé, écrit", |h| {
            tabs(h) == [first.clone()] && h.settled()
        });
        assert!(!stored_tabs(&mut h).contains(&second));
    }

    /// Deux panneaux occupés : un seul dialogue, qui les nomme ; « Annuler » : rien fermé.
    #[gpui::test]
    fn closing_busy_tab_confirms_once(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 2) else {
            return;
        };
        h.ws().update(h.cx, |ws, cx| ws.new_terminal(Axis::H, cx));
        wait(&mut h, "deux panneaux", |h| {
            h.panes().len() == 2 && h.settled()
        });
        let panes = h.panes();
        for (p, title) in panes.iter().zip(["build", "serveur"]) {
            h.doc().update(h.cx, |doc, cx| {
                doc.update(cx, |d| {
                    let tab = d.tab_of(p).unwrap().to_owned();
                    d.tab_mut(&tab)
                        .unwrap()
                        .tree
                        .set_pane_title(p, Some(title.into()))
                })
            });
        }
        // Titres écrits avant la version de départ : sinon leur écriture peut la suivre.
        wait(&mut h, "titres écrits", |h| h.settled());
        FAKE.with(|f| *f.borrow_mut() = Some(Some(v1::ProbeState::Busy)));
        let before = version(&mut h);
        h.cx.dispatch_action(CloseTab);
        frame(h.cx);
        assert!(h.dialog(), "un dialogue");
        assert_eq!(
            ASKED.with(|a| a.borrow().clone()).as_deref(),
            Some("Fermer l'onglet ?")
        );
        let text = DESCRIBED.with(|a| a.borrow().clone()).unwrap();
        assert!(
            text.contains("« build »") && text.contains("« serveur »"),
            "{text}"
        );
        assert!(h.cx.debug_bounds("close-running-dont-ask").is_some());
        h.cx.simulate_keystrokes("escape");
        frame(h.cx);
        assert!(!h.dialog());
        assert_eq!(tabs(&mut h).len(), 2, "Échap : rien fermé");
        assert_eq!(version(&mut h), before);
        // Entrée confirme : l'onglet part, une écriture.
        h.cx.dispatch_action(CloseTab);
        frame(h.cx);
        assert!(h.dialog());
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "fermé, écrit", |h| {
            tabs(h).len() == 1 && h.settled()
        });
        assert_eq!(version(&mut h), before + 1);
    }

    /// Onglet épinglé, au repos : « Fermer l'onglet épinglé ? » ; confirmé, fermé.
    #[gpui::test]
    fn closing_pinned_tab_confirms(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 2) else {
            return;
        };
        let (first, second) = (tabs(&mut h)[0].clone(), tabs(&mut h)[1].clone());
        h.ws()
            .update(h.cx, |ws, cx| ws.toggle_pin(first.clone(), cx));
        wait(&mut h, "épinglé écrit", |h| h.settled());
        FAKE.with(|f| *f.borrow_mut() = Some(Some(v1::ProbeState::Idle)));
        h.cx.dispatch_action(CloseTab);
        frame(h.cx);
        assert!(h.dialog());
        assert_eq!(
            ASKED.with(|a| a.borrow().clone()).as_deref(),
            Some("Fermer l'onglet épinglé ?")
        );
        assert!(
            h.cx.debug_bounds("close-running-dont-ask").is_none(),
            "rien qui tourne : pas de case"
        );
        // Échap annule, Entrée confirme, sans la case aussi.
        h.cx.simulate_keystrokes("escape");
        frame(h.cx);
        assert!(!h.dialog());
        assert_eq!(tabs(&mut h).len(), 2, "Échap : rien fermé");
        h.cx.dispatch_action(CloseTab);
        frame(h.cx);
        assert!(h.dialog());
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "fermé, écrit", |h| {
            tabs(h) == [second.clone()] && h.settled()
        });
    }

    /// ⌘T (`NewTerminal`) en v2 : un onglet neuf, pas une scission.
    #[gpui::test]
    fn new_terminal_opens_tab(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 1) else {
            return;
        };
        h.cx.dispatch_action(crate::commands::NewTerminal);
        wait(&mut h, "deux onglets écrits", |h| {
            tabs(h).len() == 2 && h.settled()
        });
        assert_eq!(h.panes().len(), 1, "un panneau dans le nouvel onglet");
    }

    /// Renommer sans rien changer (titre proposé rendu tel quel) ne choisit aucun titre : l'onglet
    /// suit toujours son programme. Effacé, de même.
    #[gpui::test]
    fn unchanged_rename_keeps_auto_title(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 1) else {
            return;
        };
        let tab = tabs(&mut h)[0].clone();
        let title = |h: &mut Harness| {
            h.doc().read_with(h.cx, |doc, _| {
                doc.doc.as_ref().unwrap().tab(&tab).unwrap().title.clone()
            })
        };
        let before = version(&mut h);
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.rename_tab(tab.clone(), w, cx));
        frame(h.cx);
        h.cx.simulate_keystrokes("enter");
        frame(h.cx);
        assert_eq!(title(&mut h), None, "inchangé : aucun titre");
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.rename_tab(tab.clone(), w, cx));
        frame(h.cx);
        h.cx.simulate_keystrokes("backspace enter");
        frame(h.cx);
        assert_eq!(title(&mut h), None, "vide : aucun titre");
        assert_eq!(version(&mut h), before, "rien écrit");
    }

    /// « Fermer les autres » épargne les épinglés ; une écriture.
    #[gpui::test]
    fn close_others_spares_pinned(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 3) else {
            return;
        };
        let ids = tabs(&mut h);
        h.ws()
            .update(h.cx, |ws, cx| ws.toggle_pin(ids[0].clone(), cx));
        wait(&mut h, "épinglé écrit", |h| h.settled());
        let before = version(&mut h);
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.close_others(ids[2].clone(), w, cx));
        wait(&mut h, "fermés, écrit", |h| {
            tabs(h) == [ids[0].clone(), ids[2].clone()] && h.settled()
        });
        assert_eq!(version(&mut h), before + 1, "une écriture");
    }

    /// Menu, « Renommer » : le titre tapé est écrit, coupé à 128 caractères.
    #[gpui::test]
    fn rename_from_menu_writes_title(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 2) else {
            return;
        };
        let second = tabs(&mut h)[1].clone();
        right_click(&mut h, "tab-1");
        click(&mut h, "tab-menu-Renommer");
        let long = "x".repeat(130);
        h.cx.simulate_input(&long);
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "titre écrit", |h| {
            let doc = h.stored_doc(layout::MAIN).unwrap();
            doc.tab(&second).and_then(|t| t.title.clone()) == Some("x".repeat(128))
        });
    }

    /// Menu, pastille « Vert » : `green` écrit.
    #[gpui::test]
    fn color_from_menu_writes_name(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 1) else {
            return;
        };
        let tab = tabs(&mut h)[0].clone();
        right_click(&mut h, "tab-0");
        click(&mut h, "tab-color-green");
        wait(&mut h, "couleur écrite", |h| {
            let doc = h.stored_doc(layout::MAIN).unwrap();
            doc.tab(&tab).and_then(|t| t.color) == Some("green")
        });
        assert!(h.cx.debug_bounds("tab-menu").is_none(), "menu fermé");
    }

    /// Glissé devant un épinglé, un onglet s'arrête au bord de sa partition ; une écriture.
    #[gpui::test]
    fn drag_reorders_within_partition(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 3) else {
            return;
        };
        let ids = tabs(&mut h);
        h.ws()
            .update(h.cx, |ws, cx| ws.toggle_pin(ids[0].clone(), cx));
        wait(&mut h, "épinglé écrit", |h| h.settled());
        let before = version(&mut h);
        let (from, to) = (center(&mut h, "tab-2"), center(&mut h, "tab-0"));
        h.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        let mid = gpui::point((from.x + to.x) / 2., from.y);
        h.cx.simulate_mouse_move(mid, MouseButton::Left, Modifiers::default());
        h.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        h.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        wait(&mut h, "réordonné, écrit", |h| {
            tabs(h) == [ids[0].clone(), ids[2].clone(), ids[1].clone()] && h.settled()
        });
        // Une activation retenue se verrait après son délai.
        h.cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY);
        frame(h.cx);
        assert_eq!(
            active_tab(&mut h),
            Some(ids[0].clone()),
            "glisser n'active pas"
        );
        assert_eq!(version(&mut h), before + 1, "une écriture");
    }

    /// F6 jusqu'aux onglets, → : F2 renomme l'onglet focalisé, pas l'actif.
    #[gpui::test]
    fn keyboard_bar_f2_renames_focused_tab(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 2) else {
            return;
        };
        h.cx.update(|_, cx| cx.bind_keys([KeyBinding::new("f2", RenameTab, Some("TabBar"))]));
        let (first, second) = (tabs(&mut h)[0].clone(), tabs(&mut h)[1].clone());
        let in_bar = |h: &mut Harness| {
            h.cx.update(|w, _| w.context_stack().iter().any(|c| c.contains("BarTab")))
        };
        for _ in 0..crate::regions::Region::ALL.len() {
            if in_bar(&mut h) {
                break;
            }
            h.cx.simulate_keystrokes("f6");
            frame(h.cx);
        }
        assert!(in_bar(&mut h), "F6 mène aux onglets");
        h.cx.simulate_keystrokes("right");
        frame(h.cx);
        h.cx.simulate_keystrokes("f2");
        frame(h.cx);
        let renaming = h
            .ws()
            .read_with(h.cx, |ws, _| ws.bar.renaming.as_ref().map(|r| r.0.clone()));
        assert_eq!(renaming, Some(second.clone()), "l'onglet focalisé");
        h.cx.simulate_input("logs");
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "titre écrit", |h| {
            let doc = h.stored_doc(layout::MAIN).unwrap();
            doc.tab(&second).and_then(|t| t.title.clone()).as_deref() == Some("logs")
        });
        assert_eq!(active_tab(&mut h), Some(first), "l'actif n'a pas changé");
    }

    /// Alt-→ / Alt-← : l'onglet actif change de place ; une écriture chacun.
    #[gpui::test]
    fn alt_arrows_move_tab(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 3) else {
            return;
        };
        h.cx.update(|_, cx| {
            cx.bind_keys([
                KeyBinding::new("alt-right", MoveTabRight, None),
                KeyBinding::new("alt-left", MoveTabLeft, None),
            ])
        });
        let ids = tabs(&mut h);
        let before = version(&mut h);
        h.cx.simulate_keystrokes("alt-right");
        wait(&mut h, "déplacé à droite", |h| {
            tabs(h) == [ids[1].clone(), ids[0].clone(), ids[2].clone()] && h.settled()
        });
        assert_eq!(version(&mut h), before + 1);
        h.cx.simulate_keystrokes("alt-left");
        wait(&mut h, "revenu", |h| tabs(h) == ids && h.settled());
        assert_eq!(version(&mut h), before + 2);
        assert_eq!(active_tab(&mut h), Some(ids[0].clone()));
    }

    /// Alt-→ dans la barre : l'onglet focalisé change de place et garde le focus.
    #[gpui::test]
    fn alt_arrow_in_bar_keeps_focus_on_moved_tab(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 3) else {
            return;
        };
        h.cx.update(|_, cx| cx.bind_keys([KeyBinding::new("alt-right", MoveTabRight, None)]));
        let ids = tabs(&mut h);
        let in_bar = |h: &mut Harness| {
            h.cx.update(|w, _| w.context_stack().iter().any(|c| c.contains("BarTab")))
        };
        for _ in 0..crate::regions::Region::ALL.len() {
            if in_bar(&mut h) {
                break;
            }
            h.cx.simulate_keystrokes("f6");
            frame(h.cx);
        }
        assert!(in_bar(&mut h), "F6 mène aux onglets");
        h.cx.simulate_keystrokes("alt-right");
        wait(&mut h, "déplacé, écrit", |h| {
            tabs(h) == [ids[1].clone(), ids[0].clone(), ids[2].clone()] && h.settled()
        });
        frame(h.cx);
        let ws = h.ws();
        let target = h.cx.update(|w, cx| ws.read(cx).bar_target(w, cx));
        assert!(in_bar(&mut h), "focus resté dans la barre");
        assert_eq!(target, Some(ids[0].clone()), "sur l'onglet déplacé");
    }

    /// Titre montré de l'onglet `tab`.
    fn shown_title(h: &mut Harness, tab: &str) -> String {
        h.ws().read_with(h.cx, |ws, cx| ws.tab_title(tab, cx))
    }

    /// Le terminal de l'onglet caché `tab`, stationné (au-delà des 5 min d'un onglet chaud), reçoit
    /// le titre OSC `title` (sans vue : par le démon).
    fn osc_title(h: &mut Harness, tab: &str, title: &str) {
        let pane = h.pane_of(tab);
        h.cx.executor()
            .advance_clock(std::time::Duration::from_secs(5 * 60 + 1));
        frame(h.cx);
        assert!(
            h.ws()
                .read_with(h.cx, |ws, _| !ws.views.contains_key(&pane)),
            "onglet caché : sans vue"
        );
        h.send(&pane, format!("printf '\\033]0;{title}\\007'\n").as_bytes());
        wait(h, "titre de l'onglet suivi", |h| {
            shown_title(h, tab) == title
        });
    }

    /// Sonnerie dans l'onglet caché : pastille, `unread` écrit ; activé, effacée dans l'écriture de
    /// l'activation (une seule).
    #[gpui::test]
    fn bell_in_hidden_tab_shows_dot(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 2) else {
            return;
        };
        let second = tabs(&mut h)[1].clone();
        let pane = h.pane_of(&second);
        assert!(h.cx.debug_bounds("tab-unread-1").is_none());
        h.send(&pane, b"printf '\\007'\n");
        wait(&mut h, "pastille, non lu écrit", |h| {
            h.cx.debug_bounds("tab-unread-1").is_some()
                && h.stored_doc(layout::MAIN)
                    .unwrap()
                    .tab(&second)
                    .unwrap()
                    .unread
        });
        assert!(h.cx.debug_bounds("tab-unread-0").is_none());
        let before = version(&mut h);
        click(&mut h, "tab-1");
        h.cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY);
        wait(&mut h, "effacée, écrit", |h| {
            let doc = h.stored_doc(layout::MAIN).unwrap();
            !doc.tab(&second).unwrap().unread && doc.active.as_ref() == Some(&second)
        });
        assert!(h.cx.debug_bounds("tab-unread-1").is_none());
        assert_eq!(version(&mut h), before + 1, "une écriture");
    }

    /// Titre OSC du terminal d'un onglet sans vue : le titre de l'onglet suit. Sans titre : le nom
    /// du dossier (« · 2 » pour le second du même dossier).
    #[gpui::test]
    fn osc_title_of_parked_tab_updates(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 2) else {
            return;
        };
        let second = tabs(&mut h)[1].clone();
        let pane = h.pane_of(&second);
        let cwd = h
            .list()
            .into_iter()
            .find(|t| t.terminal_id == pane)
            .unwrap()
            .cwd;
        let folder = crate::tab_title::folder(&cwd).unwrap();
        let first = tabs(&mut h)[0].clone();
        // Créé sans dossier demandé, le premier terminal prend celui du démon, qui ne l'annonce pas
        // (rien n'a changé) : l'app le relit après la création. Sous macOS, un `$HOME` temporaire
        // sous `/var` l'aurait fait annoncer (`/private/var`) : `TMPDIR` sans lien pour le voir.
        wait(&mut h, "dossier du premier onglet", |h| {
            shown_title(h, &first) == folder
        });
        assert_eq!(
            shown_title(&mut h, &second),
            format!("{folder} · 2"),
            "même dossier, second dans la barre"
        );
        osc_title(&mut h, &second, "build");
    }

    /// Carte au survol : rien sur un titre entier, même après 600 ms ; sur un titre tronqué, la
    /// carte, et « Commande en cours » si la sonde répond « occupé ».
    #[gpui::test]
    fn hover_card_only_when_truncated(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 2) else {
            return;
        };
        let second = tabs(&mut h)[1].clone();
        let long = "un titre bien trop long pour tenir dans un onglet de la barre";
        h.doc().update(h.cx, |doc, cx| {
            doc.update(cx, |d| {
                d.set_title(&second, Some(long));
                true
            })
        });
        FAKE.with(|f| *f.borrow_mut() = Some(Some(v1::ProbeState::Busy)));
        let hover = |h: &mut Harness, selector: &'static str| {
            let at = center(h, selector);
            h.cx.simulate_mouse_move(at, None, Modifiers::default());
            h.cx.executor().advance_clock(tab_bar::TAB_CARD_DELAY);
            frame(h.cx);
        };
        hover(&mut h, "tab-title-0");
        assert!(
            h.cx.debug_bounds("tab-hover-card").is_none(),
            "titre entier : aucune carte"
        );
        hover(&mut h, "tab-title-1");
        assert!(
            h.cx.debug_bounds("tab-hover-card").is_some(),
            "tronqué : la carte"
        );
        wait(&mut h, "commande en cours", |h| {
            h.cx.debug_bounds("tab-hover-busy").is_some()
        });
        // Titre coupé dans son onglet, ✕ compris : la carte n'élargit rien.
        let tab = h.cx.debug_bounds("tab-1").unwrap();
        for inner in ["tab-title-1", "tab-close-1"] {
            let b = h.cx.debug_bounds(inner).unwrap();
            assert!(
                b.right() <= tab.right() && b.left() >= tab.left(),
                "{inner} {b:?} hors de l'onglet {tab:?}"
            );
        }
    }

    /// « Fermer les autres » : les panneaux occupés des onglets cachés (sans vue) sont nommés par
    /// leur titre, pas « Terminal ».
    #[gpui::test]
    fn hidden_busy_panes_are_named(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 3) else {
            return;
        };
        let ids = tabs(&mut h);
        osc_title(&mut h, &ids[1], "build");
        osc_title(&mut h, &ids[2], "serveur");
        FAKE.with(|f| *f.borrow_mut() = Some(Some(v1::ProbeState::Busy)));
        FAKE_COMMAND.with(|c| *c.borrow_mut() = "claude".into());
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.close_others(ids[0].clone(), w, cx));
        wait(&mut h, "dialogue", |h| h.dialog());
        let text = DESCRIBED.with(|a| a.borrow().clone()).unwrap();
        assert!(
            text.contains("« build » (Claude travaille)") && text.contains("« serveur »"),
            "{text}"
        );
    }

    /// « Renommer l'onglet… » depuis la palette : le champ s'ouvre et garde le focus.
    #[gpui::test]
    fn rename_tab_from_palette_keeps_field(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 1) else {
            return;
        };
        let tab = tabs(&mut h)[0].clone();
        h.cx.simulate_keystrokes(&crate::keymap::app_key("k"));
        frame(h.cx);
        h.cx.simulate_input("renommer l'onglet");
        frame(h.cx);
        h.cx.simulate_keystrokes("enter");
        frame(h.cx);
        let input = h
            .ws()
            .read_with(h.cx, |ws, _| ws.bar.renaming.as_ref().map(|r| r.1.clone()));
        let input = input.expect("champ ouvert depuis la palette");
        let focused =
            h.cx.update(|w, cx| input.focus_handle(cx).contains_focused(w, cx));
        assert!(focused, "le champ a le focus");
        h.cx.simulate_input("api");
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "titre écrit", |h| {
            let doc = h.stored_doc(layout::MAIN).unwrap();
            doc.tab(&tab).and_then(|t| t.title.clone()).as_deref() == Some("api")
        });
    }

    /// Trois onglets (un titre, une couleur, un épinglé), le 2e scindé, actif, son panneau droit
    /// actif ; démon tué puis relancé : après la reconnexion, même document au démon, mêmes
    /// terminaux vivants, même onglet et panneau actifs, texte d'avant visible.
    #[gpui::test]
    fn tabs_resume_after_daemon_kill(cx: &mut TestAppContext) {
        use super::tests::{come_back, go_offline};

        let Some(mut h) = with_tabs(cx, 3) else {
            return;
        };
        let ids = tabs(&mut h);
        let (first, second, third) = (ids[0].clone(), ids[1].clone(), ids[2].clone());
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(second.clone(), w, cx));
        h.ws().update(h.cx, |ws, cx| ws.new_terminal(Axis::H, cx));
        wait(&mut h, "onglet 2 scindé", |h| h.panes().len() == 2);
        let right = h.panes()[1].clone();
        assert_eq!(h.active(), Some(right.clone()), "panneau droit actif");
        // Épingler le premier le garde en tête : l'ordre ne bouge pas.
        h.ws().update(h.cx, |ws, cx| {
            ws.toggle_pin(first.clone(), cx);
            ws.set_color(third.clone(), Some("teal"), cx);
        });
        h.doc().update(h.cx, |doc, cx| {
            doc.update(cx, |d| {
                d.set_title(&second, Some("serveur"));
                true
            })
        });
        h.ready(&right);
        h.type_in(&right, b"echo re\"\"prise\r");
        wait(&mut h, "sortie", |h| {
            h.text(&right).iter().any(|l| l.ends_with("reprise"))
        });
        h.cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY);
        wait(&mut h, "écrit", |h| {
            h.settled() && h.stored_doc(layout::MAIN).unwrap().active.as_ref() == Some(&second)
        });
        let before = h.stored_doc(layout::MAIN).unwrap();
        assert_eq!(
            stored_tabs(&mut h),
            [first.clone(), second.clone(), third.clone()]
        );
        assert!(before.tab(&first).unwrap().pinned);
        assert_eq!(
            before.tab(&second).unwrap().title.as_deref(),
            Some("serveur")
        );
        assert_eq!(before.tab(&third).unwrap().color, Some("teal"));
        let live = |h: &mut Harness| {
            let mut ids: Vec<String> = h
                .list()
                .into_iter()
                .filter(|t| !t.exited)
                .map(|t| t.terminal_id)
                .collect();
            ids.sort();
            ids
        };
        let terminals = live(&mut h);
        assert_eq!(terminals.len(), 4, "{terminals:?}");

        go_offline(&mut h);
        // Écran vidé pendant la coupure : le texte revient de l'instantané du démon.
        h.view(&right).update(h.cx, |v, _| {
            v.model = crate::terminal::model::ScreenModel::from_snapshot(&Default::default())
        });
        come_back(&mut h);
        wait(&mut h, "écran rendu", |h| {
            h.text(&right).iter().any(|l| l.ends_with("reprise"))
        });
        wait(&mut h, "rien en route", |h| h.settled());
        assert_eq!(h.stored_doc(layout::MAIN).unwrap(), before);
        assert_eq!(live(&mut h), terminals);
        assert_eq!(active_tab(&mut h), Some(second.clone()));
        assert_eq!(h.pane_of(&second), right);
        assert_eq!(h.active(), Some(right));
    }

    /// Médiane et maximum.
    fn median_max(
        mut times: Vec<std::time::Duration>,
    ) -> (std::time::Duration, std::time::Duration) {
        times.sort();
        (times[times.len() / 2], times[times.len() - 1])
    }

    /// Banc (spec J4 §5.12) : passage à un onglet chaud (vues gardées, écrans pleins), jusqu'à
    /// l'image dessinée ; budget 16 ms.
    /// `#[gpui::test]` met le texte en forme avec le `NoopTextSystem` de gpui (rien n'est mis en
    /// forme) : chiffres planchers ; la variante `_coretext` (macOS) passe par CoreText.
    #[gpui::test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_warm_tab_switch(cx: &mut TestAppContext) {
        warm_tab_switch(cx);
    }

    /// `bench_warm_tab_switch`, texte mis en forme par CoreText (système de texte de la plateforme macOS).
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_warm_tab_switch_coretext() {
        crate::test_support::with_platform_text(warm_tab_switch);
    }

    fn warm_tab_switch(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 2) else {
            return;
        };
        let ids = tabs(&mut h);
        for tab in &ids {
            h.ws()
                .update_in(h.cx, |ws, w, cx| ws.activate(tab.clone(), w, cx));
            let pane = h.pane_of(tab);
            h.ready(&pane);
            h.type_in(&pane, b"seq 1 300\r");
            wait(&mut h, "écran plein", |h| {
                h.text(&pane).iter().any(|l| l == "300")
            });
        }
        let panes: Vec<String> = ids.iter().map(|t| h.pane_of(t)).collect();
        let mut times = Vec::new();
        for i in 0..21 {
            let tab = ids[i % 2].clone();
            let start = std::time::Instant::now();
            h.ws().update_in(h.cx, |ws, w, cx| ws.activate(tab, w, cx));
            h.cx.update(|window, cx| window.draw(cx).clear(cx));
            times.push(start.elapsed());
            frame(h.cx);
            let ws = h.ws();
            let warm = ws.read_with(h.cx, |ws, _| panes.iter().all(|p| ws.views.contains_key(p)));
            assert!(warm, "les deux onglets chauds");
        }
        let (median, max) = median_max(times);
        eprintln!("BANC onglet chaud : médiane {median:?}, max {max:?} (budget 16 ms)");
        assert!(median <= std::time::Duration::from_millis(16));
    }

    /// Banc (spec J4 §5.12) : onglet stationné (120 × 40, 5 000 lignes d'historique) réaffiché,
    /// jusqu'à la première image qui montre son écran ; budget 100 ms.
    /// `#[gpui::test]` met le texte en forme avec le `NoopTextSystem` de gpui (rien n'est mis en
    /// forme) : chiffres planchers ; la variante `_coretext` (macOS) passe par CoreText.
    #[gpui::test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_parked_tab_first_frame(cx: &mut TestAppContext) {
        parked_tab_first_frame(cx);
    }

    /// `bench_parked_tab_first_frame`, texte mis en forme par CoreText (système de texte de la plateforme macOS).
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_parked_tab_first_frame_coretext() {
        crate::test_support::with_platform_text(parked_tab_first_frame);
    }

    fn parked_tab_first_frame(cx: &mut TestAppContext) {
        let Some(mut h) = with_tabs(cx, 2) else {
            return;
        };
        let shell = h.shell.clone().unwrap();
        shell.update(h.cx, |s, cx| {
            s.link.update(cx, |l, _| l.park_policy.warm = 0)
        });
        let ids = tabs(&mut h);
        let (a, b) = (ids[0].clone(), ids[1].clone());
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(b.clone(), w, cx));
        let pane = h.pane_of(&b);
        h.ready(&pane);
        // Fenêtre taillée pour une grille de 120 × 40 : taille d'une cellule tirée de deux mesures.
        let grid_at = |h: &mut Harness, w: f32, ht: f32| {
            h.cx.simulate_resize(gpui::size(px(w), px(ht)));
            frame(h.cx);
            h.view(&pane).read_with(h.cx, |v, _| v.grid_size())
        };
        let (c1, r1) = grid_at(&mut h, 1200., 800.);
        let (c2, r2) = grid_at(&mut h, 1600., 1100.);
        let (cw, ch) = (400. / f32::from(c2 - c1), 300. / f32::from(r2 - r1));
        let mut w = 1200. + (120. - f32::from(c1) + 0.5) * cw;
        let mut ht = 800. + (40. - f32::from(r1) + 0.5) * ch;
        let mut grid = grid_at(&mut h, w, ht);
        // Arrondi de la grille : quelques demi-cellules de correction.
        for _ in 0..4 {
            if grid == (120, 40) {
                break;
            }
            w -= (f32::from(grid.0) - 120.) * cw / 2.;
            ht -= (f32::from(grid.1) - 40.) * ch / 2.;
            grid = grid_at(&mut h, w, ht);
        }
        assert_eq!(grid, (120, 40), "fenêtre {w} × {ht}");
        h.type_in(&pane, b"seq 1 5000\r");
        wait(&mut h, "5 000 lignes", |h| {
            h.text(&pane).iter().any(|l| l == "5000")
        });
        h.ready(&pane);
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(a.clone(), w, cx));
        h.cx.executor()
            .advance_clock(std::time::Duration::from_secs(31));
        frame(h.cx);
        let ws = h.ws();
        assert!(
            !ws.read_with(h.cx, |ws, _| ws.views.contains_key(&pane)),
            "B stationné"
        );
        let start = std::time::Instant::now();
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(b.clone(), w, cx));
        let deadline = start + std::time::Duration::from_secs(10);
        loop {
            h.cx.update(|window, cx| window.draw(cx).clear(cx));
            h.cx.run_until_parked();
            let shown = h.ws().read_with(h.cx, |ws, _| ws.views.get(&pane).cloned());
            if shown.is_some_and(|v| {
                v.read_with(h.cx, |v, _| {
                    v.model.visible_text().iter().any(|l| l == "5000")
                })
            }) {
                h.cx.update(|window, cx| window.draw(cx).clear(cx));
                break;
            }
            assert!(std::time::Instant::now() < deadline, "écran jamais rendu");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let first = start.elapsed();
        eprintln!("BANC onglet stationné, première image : {first:?} ({grid:?}, budget 100 ms)");
        assert!(first <= std::time::Duration::from_millis(100));
    }
}

/// Stationnement des onglets cachés (spec J4 §5.5) sur un faux démon qui note les flux ouverts et
/// lâchés ; horloge du test.
#[cfg(test)]
mod parking_tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use gpui::{TestAppContext, VisualTestContext};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;
    use nyris_runtime::Paths;

    use super::*;
    use crate::parking::Policy;
    use crate::shell::Shell;
    use crate::space_doc::Format;

    /// Flux demandés (`attach <terminal>`) et lâchés (`detach`), dans l'ordre.
    type Asked = Arc<Mutex<Vec<String>>>;

    struct Park<'a> {
        shell: Entity<Shell>,
        conn: Arc<Connection>,
        asked: Asked,
        cx: &'a mut VisualTestContext,
        _dir: tempfile::TempDir,
    }

    /// La coquille sur un faux démon qui répond aux attaches ; `policy` imposée.
    fn setup(cx: &mut TestAppContext, policy: Policy) -> Park<'_> {
        cx.update(crate::gpui_tokio::init);
        let asked = Asked::default();
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let noted = asked.clone();
        let conn =
            cx.update(|cx| Tokio::handle(cx))
                .block_on(crate::test_support::fake_daemon_answering(
                    paths,
                    &["mux.v1"],
                    move |method| match method {
                        Some(Method::TerminalAttach(a)) => {
                            noted
                                .lock()
                                .unwrap()
                                .push(format!("attach {}", a.terminal_id));
                            response::Result::TerminalAttached(v1::TerminalAttached {
                                stream_id: a.stream_id,
                            })
                        }
                        Some(Method::TerminalDetach(_)) => {
                            noted.lock().unwrap().push("detach".into());
                            response::Result::Ok(v1::Empty {})
                        }
                        _ => response::Result::Ok(v1::Empty {}),
                    },
                ));
        let (shell, cx) = crate::shell::tests::setup(cx, "[]");
        shell.update(cx, |s, cx| s.link.update(cx, |l, _| l.park_policy = policy));
        Park {
            shell,
            conn: Arc::new(conn),
            asked,
            cx,
            _dir: dir,
        }
    }

    impl Park<'_> {
        fn area(&mut self) -> Entity<TabArea> {
            self.shell
                .read_with(self.cx, |s, _| s.workspace.clone().unwrap())
        }

        /// Onglets `tabs` (un panneau chacun, `t-<id>` sur le terminal `<id>`), le premier actif,
        /// chargés et liés au faux démon.
        fn tabs(&mut self, tabs: &[&str]) {
            let list: Vec<String> = tabs
                .iter()
                .map(|id| {
                    format!(r#"{{"id":"t-{id}","tree":{{"terminal":"{id}","active":true}}}}"#)
                })
                .collect();
            let json = format!(
                r#"{{"v":2,"tabs":[{}],"active":"t-{}"}}"#,
                list.join(","),
                tabs[0]
            );
            let (area, conn) = (self.area(), self.conn.clone());
            area.update(self.cx, |a, cx| {
                a.set_connection(conn, cx);
                a.doc.update(cx, |doc, cx| {
                    doc.set_format(Format::V2);
                    doc.launched = true;
                    doc.doc = nyris_runtime::tabs::parse_doc(&json).unwrap();
                    cx.notify();
                });
            });
            self.frame();
        }

        fn frame(&mut self) {
            self.cx.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.refresh();
            });
            self.cx.run_until_parked();
        }

        fn activate(&mut self, tab: &str) {
            let (area, tab) = (self.area(), format!("t-{tab}"));
            area.update_in(self.cx, |a, window, cx| a.activate(tab, window, cx));
            self.frame();
        }

        fn advance(&mut self, secs: u64) {
            self.cx.executor().advance_clock(Duration::from_secs(secs));
            self.frame();
        }

        fn views(&mut self, area: &Entity<TabArea>) -> Vec<String> {
            let mut ids: Vec<String> =
                area.read_with(self.cx, |a, _| a.views.keys().cloned().collect());
            ids.sort();
            ids
        }

        fn view(&mut self, area: &Entity<TabArea>, id: &str) -> Entity<TerminalView> {
            area.read_with(self.cx, |a, _| a.views[id].clone())
        }

        fn count(&self, what: &str) -> usize {
            self.asked
                .lock()
                .unwrap()
                .iter()
                .filter(|a| *a == what)
                .count()
        }

        /// Attend que le faux démon ait reçu `n` fois `what` (E/S réelles, 10 s au plus).
        fn wait_asked(&mut self, what: &str, n: usize) {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while self.count(what) < n {
                assert!(
                    std::time::Instant::now() < deadline,
                    "jamais {n} × {what} : {:?}",
                    self.asked.lock().unwrap()
                );
                self.cx.run_until_parked();
                std::thread::sleep(Duration::from_millis(10));
            }
            self.frame();
        }

        fn focused(&mut self, area: &Entity<TabArea>, id: &str) -> bool {
            let view = self.view(area, id);
            self.cx
                .update(|window, cx| view.read(cx).focus_handle().is_focused(window))
        }

        /// L'instantané connaît l'espace `w1`.
        fn with_space(&mut self) {
            let projects = self.shell.read_with(self.cx, |s, _| s.projects.clone());
            let snapshot = v1::ProjectSnapshot {
                workspaces: vec![v1::Workspace {
                    id: "w1".into(),
                    path: self._dir.path().to_str().unwrap().into(),
                    ..Default::default()
                }],
                ..Default::default()
            };
            projects.update(self.cx, |m, cx| m.set_snapshot(snapshot, cx));
        }

        /// L'espace `id` montré (`""` : `main`), focus au panneau.
        fn go(&mut self, id: &str) {
            let shell = self.shell.clone();
            shell.update_in(self.cx, |s, window, cx| {
                s.activate_workspace(id, true, window, cx)
            });
            self.frame();
        }
    }

    /// Onglet caché (sans onglet chaud gardé) : ses vues restent à 29 s, sont lâchées (flux
    /// détaché) après 31 s ; on y revient : flux rattaché (instantané), focus à son panneau.
    #[gpui::test]
    fn hidden_tab_parks_after_30s(cx: &mut TestAppContext) {
        let policy = Policy {
            warm: 0,
            ..Policy::default()
        };
        let mut p = setup(cx, policy);
        p.tabs(&["a", "b"]);
        p.wait_asked("attach a", 1);
        p.activate("b");
        p.wait_asked("attach b", 1);
        let area = p.area();
        assert_eq!(p.views(&area), ["a", "b"], "a caché, gardé");
        p.advance(29);
        assert_eq!(p.views(&area), ["a", "b"], "à 29 s, gardé");
        assert_eq!(p.count("detach"), 0);
        p.advance(2);
        assert_eq!(p.views(&area), ["b"], "à 31 s, stationné");
        p.wait_asked("detach", 1);
        p.activate("a");
        p.wait_asked("attach a", 2);
        assert!(p.focused(&area, "a"), "focus au panneau");
    }

    /// Cinq onglets cachés : le premier caché, au-delà des quatre plus récents, stationne à 30 s ;
    /// les quatre autres restent chauds.
    #[gpui::test]
    fn fifth_hidden_tab_parks_first(cx: &mut TestAppContext) {
        let mut p = setup(cx, Policy::default());
        p.tabs(&["a", "b", "c", "d", "e", "f"]);
        for tab in ["b", "c", "d", "e", "f"] {
            p.activate(tab);
            p.advance(1);
        }
        let area = p.area();
        p.wait_asked("attach f", 1);
        assert_eq!(p.views(&area), ["a", "b", "c", "d", "e", "f"]);
        // `a` caché à 0, les autres à 1…4 ; on est à 5.
        p.advance(24);
        assert_eq!(p.views(&area).len(), 6, "à 29 s, rien");
        p.advance(2);
        assert_eq!(
            p.views(&area),
            ["b", "c", "d", "e", "f"],
            "a stationné seul"
        );
        p.wait_asked("detach", 1);
        assert_eq!(p.count("detach"), 1);
    }

    /// Espace quitté puis repris dans les 30 s : mêmes vues, aucun flux rattaché. Quitté plus
    /// longtemps (au-delà des 5 min d'un onglet chaud), ses vues sont lâchées comme celles d'un
    /// onglet caché, et le retour les rattache.
    #[gpui::test]
    fn left_space_follows_rule(cx: &mut TestAppContext) {
        let mut p = setup(cx, Policy::default());
        p.with_space();
        p.tabs(&["a"]);
        p.wait_asked("attach a", 1);
        let main = p.area();
        // Son identifiant seul : l'entité gardée ici garderait la vue (et son flux) en vie.
        let view = p.view(&main, "a").entity_id();
        p.go("w1");
        assert_ne!(p.area(), main, "W montré");
        p.advance(20);
        p.go("");
        assert_eq!(p.area(), main, "la même zone");
        assert_eq!(p.view(&main, "a").entity_id(), view, "la même vue");
        assert_eq!(p.count("attach a"), 1, "aucun flux rattaché");
        assert!(p.focused(&main, "a"), "focus au panneau");
        p.go("w1");
        p.advance(5 * 60 + 1);
        assert!(p.views(&main).is_empty(), "stationné après 5 min");
        p.wait_asked("detach", 1);
        p.go("");
        p.wait_asked("attach a", 2);
        assert!(p.focused(&main, "a"), "focus au panneau");
    }

    /// Espace quitté avant son premier chargement : ce chargement, arrivé pendant l'absence, n'y
    /// ouvre aucun terminal ; le retour, si (jamais d'écran vide).
    #[gpui::test]
    fn left_space_never_launches_while_away(cx: &mut TestAppContext) {
        let mut p = setup(cx, Policy::default());
        p.with_space();
        p.tabs(&["a"]);
        p.go("w1");
        let w = p.area();
        p.go("");
        let (doc, conn) = (w.read_with(p.cx, |a, _| a.doc.clone()), p.conn.clone());
        // Chargement accordé : un terminal demandé ?
        let load = |p: &mut Park| {
            doc.update(p.cx, |d, cx| {
                d.conn = Some(conn.clone());
                let json = d.json();
                d.apply(&json, &[], false, cx);
                d.loaded.created
            })
        };
        assert!(!load(&mut p), "rien pendant l'absence");
        p.go("w1");
        assert!(load(&mut p), "un shell au retour");
    }

    /// Jamais de panneau vide : un espace repris hors ligne, ses vues stationnées, dit « Hors
    /// ligne » dans ses panneaux ; une zone dont le premier chargement n'est pas fait ne se montre
    /// pas (ni vieille disposition, ni panneaux vides).
    #[gpui::test]
    fn reshown_space_never_shows_blank_panes(cx: &mut TestAppContext) {
        let mut p = setup(cx, Policy::default());
        p.with_space();
        p.tabs(&["a"]);
        let main = p.area();
        p.go("w1");
        p.advance(5 * 60 + 1);
        assert!(p.views(&main).is_empty(), "stationné");
        let doc = main.read_with(p.cx, |a, _| a.doc.clone());
        doc.update(p.cx, |d, cx| d.disconnected(cx));
        p.cx.update(|_, cx| {
            let link = crate::daemon_link::Link::global(cx).unwrap();
            link.update(cx, |l, _| l.drop_connection());
        });
        p.go("");
        assert!(
            p.cx.debug_bounds("pane-offline").is_some(),
            "« Hors ligne »"
        );
        let conn = p.conn.clone();
        main.update(p.cx, |a, cx| {
            a.set_connection(conn, cx);
            a.doc.update(cx, |d, cx| {
                d.launched = false;
                cx.notify();
            });
        });
        p.frame();
        assert_eq!(p.views(&main), ["a"]);
        assert!(
            p.cx.debug_bounds("terminal-a").is_none(),
            "pas encore chargé"
        );
        doc.update(p.cx, |d, cx| {
            d.launched = true;
            cx.notify();
        });
        p.frame();
        assert!(
            p.cx.debug_bounds("terminal-a").is_some(),
            "montré une fois chargé"
        );
    }

    /// Banc (spec J4 §5.12) : fenêtre entière redessinée avec 1 puis 200 onglets (barre comprise,
    /// rien en cache) ; budget de la barre 8 ms (erratum du contrôleur, J4a T12 : 4 ms dans la
    /// spec). Médianes sur 21 images.
    /// `#[gpui::test]` met le texte en forme avec le `NoopTextSystem` de gpui (rien n'est mis en
    /// forme) : chiffres planchers ; la variante `_coretext` (macOS) passe par CoreText.
    #[gpui::test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_paint_200_tabs(cx: &mut TestAppContext) {
        paint_200_tabs(cx);
    }

    /// `bench_paint_200_tabs`, texte mis en forme par CoreText (système de texte de la plateforme macOS).
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_paint_200_tabs_coretext() {
        crate::test_support::with_platform_text(paint_200_tabs);
    }

    fn paint_200_tabs(cx: &mut TestAppContext) {
        let mut p = setup(cx, Policy::default());
        let median = |p: &mut Park, n: usize| {
            let ids: Vec<String> = (0..n).map(|i| format!("x{i}")).collect();
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            p.tabs(&ids);
            let mut times: Vec<Duration> = (0..21)
                .map(|_| {
                    p.cx.update(|window, cx| {
                        window.refresh();
                        let start = std::time::Instant::now();
                        window.draw(cx).clear(cx);
                        start.elapsed()
                    })
                })
                .collect();
            times.sort();
            times[times.len() / 2]
        };
        let one = median(&mut p, 1);
        let all = median(&mut p, 200);
        let bar = all.saturating_sub(one);
        eprintln!(
            "BANC 200 onglets : fenêtre {all:?}, 1 onglet {one:?}, barre ≈ {bar:?} (budget 8 ms)"
        );
        // Pour l'estimation de la mémoire de l'app (rapport) : tailles en place, tas non compté.
        eprintln!(
            "TAILLES : Tab {} o, Node {} o, TerminalInfo {} o, Info {} o, Row {} o, StyleRun {} o",
            std::mem::size_of::<Tab>(),
            std::mem::size_of::<Node>(),
            std::mem::size_of::<v1::TerminalInfo>(),
            std::mem::size_of::<crate::space_doc::Info>(),
            std::mem::size_of::<v1::Row>(),
            std::mem::size_of::<v1::StyleRun>(),
        );
        assert!(bar <= Duration::from_millis(8));
    }
}

/// Glisser un onglet sur un panneau (J4b T2), sur un faux démon qui note ses écritures.
#[cfg(test)]
mod drag_tests {
    use std::time::Duration;

    use gpui::{Bounds, Modifiers, MouseButton, Point, TestAppContext, point};
    use gpui_kit::component::WindowExt as _;
    use nyris_runtime::tabs;

    use super::*;
    use crate::tab_drag::{DropHint, HOVER_ACTIVATE, drop_zone};
    use crate::view_slot::daemon_tests::{Fake, fake};

    /// A{a} (actif), B{b}, C{c}.
    const DOC: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"terminal":"a","active":true}},
        {"id":"B","tree":{"terminal":"b","active":true}},
        {"id":"C","tree":{"terminal":"c","active":true}}
    ],"active":"A","mru":["A","B","C"]}"#;

    fn setup<'a>(
        cx: &'a mut TestAppContext,
        doc: &'static str,
        terminals: &'static [&'static str],
    ) -> Fake<'a> {
        let mut f = fake(cx, doc, terminals);
        f.wait("onglets montrés", |f| {
            f.cx.debug_bounds("tab-1").is_some()
                && f.area.read_with(f.cx, |a, _| !a.views.is_empty())
        });
        f
    }

    fn bounds(f: &mut Fake, selector: &'static str) -> Bounds<Pixels> {
        f.frame();
        f.cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} absent"))
    }

    /// Au bord droit (80 % de la largeur) du terminal `selector`.
    fn right_edge(f: &mut Fake, selector: &'static str) -> Point<Pixels> {
        let b = bounds(f, selector);
        point(b.left() + b.size.width * 0.8, b.center().y)
    }

    /// L'onglet `tab` pressé, glissé de 30 px (le glisser compte), puis jusqu'à `to` ; pas relâché.
    fn drag_to(f: &mut Fake, tab: &'static str, to: Point<Pixels>) {
        let from = bounds(f, tab).center();
        f.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        f.frame();
        let past = point(from.x + px(30.), from.y);
        f.cx.simulate_mouse_move(past, MouseButton::Left, Modifiers::default());
        f.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        f.frame();
    }

    fn release(f: &mut Fake, at: Point<Pixels>) {
        f.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        f.frame();
    }

    /// Dispositions écrites au démon.
    fn sets(f: &Fake) -> Vec<String> {
        f.noted()
            .into_iter()
            .filter_map(|n| n.strip_prefix("set ").map(str::to_owned))
            .collect()
    }

    fn hint(f: &mut Fake) -> Option<DropHint> {
        f.area.read_with(f.cx, |a, _| a.drop.clone())
    }

    fn dragging(f: &mut Fake) -> bool {
        f.cx.update(|_, cx| cx.has_active_drag())
    }

    /// Écritures retenues (activation) parties.
    fn settle(f: &mut Fake) {
        f.cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY);
        f.frame();
    }

    /// B glissé de la barre au bord droit du panneau `a` : aperçu à droite ; relâché, **une**
    /// écriture A{a|b}, `b` actif ; aucun terminal créé ni tué.
    #[gpui::test]
    fn drag_tab_onto_edge_merges_once(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC, &["a", "b", "c"]);
        assert!(sets(&f).is_empty(), "rien d'écrit au chargement");
        let to = right_edge(&mut f, "terminal-a");
        drag_to(&mut f, "tab-1", to);
        assert_eq!(
            hint(&mut f),
            Some(DropHint {
                leaf: "a".into(),
                side: Side::Right
            })
        );
        let pane = bounds(&mut f, "terminal-a");
        let shown = bounds(&mut f, "drop-hint-a");
        assert!(shown.left() >= pane.center().x - px(1.), "moitié droite");
        release(&mut f, to);
        f.wait("écrit", |f| !sets(f).is_empty());
        settle(&mut f);
        let written = sets(&f);
        assert_eq!(written.len(), 1, "une écriture : {written:?}");
        let doc = tabs::parse_doc(&written[0]).unwrap().unwrap();
        let ids: Vec<&str> = doc.tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["A", "C"]);
        let a = &doc.tab("A").unwrap().tree;
        assert_eq!((a.leaf_ids(), a.active_leaf()), (vec!["a", "b"], Some("b")));
        assert_eq!(doc.active.as_deref(), Some("A"));
        assert!(
            f.noted().iter().all(|n| n.starts_with("set ")),
            "ni création ni kill : {:?}",
            f.noted()
        );
        assert_eq!(hint(&mut f), None);
        assert!(f.cx.debug_bounds("drop-hint-a").is_none());
    }

    /// B glissé au-dessus de l'onglet C : C montré à 600 ms, pas avant.
    #[gpui::test]
    fn hover_tab_600ms_activates(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC, &["a", "b", "c"]);
        let over = bounds(&mut f, "tab-2").center();
        drag_to(&mut f, "tab-1", over);
        f.cx.executor()
            .advance_clock(HOVER_ACTIVATE - Duration::from_millis(1));
        f.frame();
        assert_eq!(f.doc().active.as_deref(), Some("A"), "à 599 ms");
        f.cx.executor().advance_clock(Duration::from_millis(1));
        f.frame();
        assert_eq!(f.doc().active.as_deref(), Some("C"), "à 600 ms");
        // Relâché au centre du panneau de C : aucune fusion.
        let center = bounds(&mut f, "terminal-c").center();
        f.cx.simulate_mouse_move(center, MouseButton::Left, Modifiers::default());
        release(&mut f, center);
        assert_eq!(f.doc().tabs.len(), 3);
    }

    /// Relâché au centre d'un panneau, hors de la fenêtre dans sa marge (36 px : au-delà, c'est
    /// l'arrachement de J4c), ou l'onglet montré sur ses propres panneaux : aucune écriture, aucun
    /// aperçu, plus de glisser.
    #[gpui::test]
    fn drop_in_margin_or_on_self_writes_nothing(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC, &["a", "b", "c"]);
        let check = |f: &mut Fake, what: &str| {
            assert_eq!(hint(f), None, "{what}");
            assert!(!dragging(f), "{what}");
        };
        let center = bounds(&mut f, "terminal-a").center();
        drag_to(&mut f, "tab-1", center);
        assert_eq!(hint(&mut f), None, "centre : aucun aperçu");
        release(&mut f, center);
        check(&mut f, "centre");

        let edge = right_edge(&mut f, "terminal-a");
        drag_to(&mut f, "tab-1", edge);
        assert!(hint(&mut f).is_some());
        let outside = point(px(-30.), px(-30.));
        f.cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
        f.frame();
        assert_eq!(hint(&mut f), None, "sorti : aperçu effacé");
        release(&mut f, outside);
        check(&mut f, "dans la marge");

        drag_to(&mut f, "tab-0", edge);
        assert_eq!(hint(&mut f), None, "sur soi : aucun aperçu");
        release(&mut f, edge);
        check(&mut f, "sur soi");

        // Onglet d'un autre document (flottant sous la barre principale) : aucun aperçu.
        let pane = bounds(&mut f, "terminal-a");
        f.area.update(f.cx, |a, cx| {
            let stranger = crate::tab_drag::DraggedTab { tab: "Z".into() };
            a.drag_over_leaf("a", pane, edge, &stranger, cx);
            assert_eq!(a.drop, None, "onglet étranger");
        });

        settle(&mut f);
        assert!(sets(&f).is_empty(), "{:?}", f.noted());
        assert_eq!(f.doc().tabs.len(), 3);
    }

    /// B pressé, déplacé de 8 px, relâché : un clic, B actif ; aucune fusion.
    #[gpui::test]
    fn short_drag_is_a_click(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC, &["a", "b", "c"]);
        let from = bounds(&mut f, "tab-1").center();
        let to = point(from.x + px(8.), from.y);
        f.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        f.frame();
        f.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        assert!(dragging(&mut f), "gpui glisse dès 2 px");
        release(&mut f, to);
        assert!(!dragging(&mut f));
        let doc = f.doc();
        assert_eq!(doc.active.as_deref(), Some("B"), "un clic");
        assert_eq!(doc.tabs.len(), 3, "aucune fusion");
        assert_eq!(doc.tab("A").unwrap().tree.leaf_ids(), ["a"]);
    }

    /// B pressé près de son bord droit puis glissé de 8 px dans C avant l'image suivante (la
    /// charge du glisser n'a pas encore l'appui), tenu 600 ms : sous `DRAG_START` depuis l'appui
    /// réel, C n'est pas montré ; relâché, un clic sur B.
    #[gpui::test]
    fn hover_before_12px_does_nothing(cx: &mut TestAppContext) {
        use gpui::{InputEvent as _, MouseDownEvent, MouseMoveEvent};
        let mut f = setup(cx, DOC, &["a", "b", "c"]);
        let b = bounds(&mut f, "tab-1");
        let from = point(b.right() - px(3.), b.center().y);
        let to = point(from.x + px(8.), from.y);
        assert!(bounds(&mut f, "tab-2").contains(&to), "dans C");
        f.cx.update(|window, cx| {
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: from,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            };
            let moved = MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                modifiers: Modifiers::default(),
            };
            window.dispatch_event(down.to_platform_input(), cx);
            window.dispatch_event(moved.clone().to_platform_input(), cx);
            window.dispatch_event(moved.to_platform_input(), cx);
        });
        assert!(dragging(&mut f), "gpui glisse dès 2 px");
        f.cx.executor().advance_clock(HOVER_ACTIVATE);
        f.frame();
        assert_eq!(f.doc().active.as_deref(), Some("A"), "C pas montré");
        release(&mut f, to);
        assert_eq!(f.doc().active.as_deref(), Some("B"), "un clic sur B");
    }

    /// Démon perdu : B glissé sur le bord de A n'est pas fusionné ; le toast hors ligne, rien d'écrit,
    /// le document inchangé (la reconnexion ne déferait rien en silence). Zoom, égaliser et panneau →
    /// onglet passent par la même garde : A a deux panneaux de tailles inégales, chacun des trois
    /// gestes aurait un effet en ligne.
    #[gpui::test]
    fn offline_gestures_refused(cx: &mut TestAppContext) {
        const TWO: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","sizes":[300,100],"children":[
                {"terminal":"a","active":true},{"terminal":"b"}]}},
            {"id":"B","tree":{"terminal":"c","active":true}},
            {"id":"C","tree":{"terminal":"d","active":true}}
        ],"active":"A","mru":["A","B","C"]}"#;
        let mut f = setup(cx, TWO, &["a", "b", "c", "d"]);
        f.area
            .update(f.cx, |a, cx| a.doc.update(cx, |d, cx| d.disconnected(cx)));
        f.cx.update(|window, cx| window.clear_notifications(cx));
        f.frame();
        let edge = right_edge(&mut f, "terminal-a");
        drag_to(&mut f, "tab-1", edge);
        release(&mut f, edge);
        settle(&mut f);
        f.cx.update(|window, cx| assert_eq!(window.notifications(cx).len(), 1, "toast"));
        assert_eq!(f.doc().tabs.len(), 3, "rien fusionné");
        let gestures = f.area.update(f.cx, |a, cx| {
            a.doc.update(cx, |d, cx| {
                [
                    d.toggle_zoom(&Scope::Full, cx),
                    d.equalize(&Scope::Full, cx),
                    d.leaf_to_tab("a", None, cx),
                ]
            })
        });
        assert_eq!(gestures, [false; 3]);
        assert!(sets(&f).is_empty(), "rien d'écrit");
    }

    /// A{33 panneaux} (actif), B{32} : glisser B sur un bord de A dépasserait 64 panneaux ; un
    /// toast, rien d'écrit.
    #[gpui::test]
    fn merge_over_64_panes_refused(cx: &mut TestAppContext) {
        let ids = |p: &str, n: usize| (0..n).map(|i| format!("{p}{i}")).collect::<Vec<_>>();
        let tree = |ids: &[String]| {
            let panes: Vec<String> = ids
                .iter()
                .enumerate()
                .map(|(i, id)| format!(r#"{{"terminal":"{id}","active":{}}}"#, i == 0))
                .collect();
            format!(r#"{{"split":"h","children":[{}]}}"#, panes.join(","))
        };
        let (a, b) = (ids("a", 33), ids("b", 32));
        let doc = format!(
            r#"{{"v":2,"tabs":[{{"id":"A","tree":{}}},{{"id":"B","tree":{}}}],"active":"A","mru":["A","B"]}}"#,
            tree(&a),
            tree(&b)
        );
        let terminals: Vec<&'static str> = a
            .into_iter()
            .chain(b)
            .map(|id| &*Box::leak(id.into_boxed_str()))
            .collect();
        let mut f = setup(cx, Box::leak(doc.into_boxed_str()), terminals.leak());
        assert_eq!(f.doc().tab("A").unwrap().tree.leaf_ids().len(), 33);
        f.cx.update(|window, cx| window.clear_notifications(cx));
        f.frame();
        let edge = right_edge(&mut f, "terminal-a0");
        drag_to(&mut f, "tab-1", edge);
        assert!(hint(&mut f).is_some(), "aperçu montré");
        release(&mut f, edge);
        settle(&mut f);
        f.cx.update(|window, cx| assert_eq!(window.notifications(cx).len(), 1, "toast"));
        assert!(sets(&f).is_empty(), "rien d'écrit");
        assert_eq!(f.doc().tabs.len(), 2);
    }

    /// Arbre en abrégé : `h(b,v(c,a))`.
    fn shape(node: &Node) -> String {
        match node {
            Node::Pane { terminal, .. } => terminal.clone(),
            Node::View { id, .. } => id.clone(),
            Node::Split { axis, children, .. } => {
                let inner: Vec<String> = children.iter().map(shape).collect();
                let axis = if *axis == Axis::H { "h" } else { "v" };
                format!("{axis}({})", inner.join(","))
            }
        }
    }

    /// Un document à un seul onglet : la barre (un onglet) et ses vues montrées.
    fn setup_one<'a>(
        cx: &'a mut TestAppContext,
        doc: &'static str,
        terminals: &'static [&'static str],
    ) -> Fake<'a> {
        let mut f = fake(cx, doc, terminals);
        f.wait("onglet montré", |f| {
            f.cx.debug_bounds("tab-0").is_some()
                && f.area
                    .read_with(f.cx, |a, _| a.views.len() == terminals.len())
        });
        f
    }

    /// L'en-tête du panneau `pane` pressé, glissé de 30 px (le glisser compte), puis jusqu'à `to`.
    fn drag_header(f: &mut Fake, header: &'static str, to: Point<Pixels>) {
        let from = bounds(f, header).center();
        f.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        f.frame();
        let past = point(from.x, from.y + px(30.));
        f.cx.simulate_mouse_move(past, MouseButton::Left, Modifiers::default());
        f.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        f.frame();
    }

    /// A{a|b} (`a` actif).
    const AB: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
            {"terminal":"b"}]}}
    ],"active":"A","mru":["A"]}"#;

    /// A{a|b|c} : l'en-tête de `a` lâché sur le bas de `c` ; **une** écriture A{b | {v: c, a}},
    /// `a` actif ; aucun terminal tué ni créé.
    #[gpui::test]
    fn drag_pane_to_other_edge_moves(cx: &mut TestAppContext) {
        const ABC: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"terminal":"b"},{"terminal":"c"}]}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup_one(cx, ABC, &["a", "b", "c"]);
        let c = bounds(&mut f, "terminal-c");
        let bottom = point(c.center().x, c.top() + c.size.height * 0.9);
        drag_header(&mut f, "pane-header-a", bottom);
        assert_eq!(
            hint(&mut f),
            Some(DropHint {
                leaf: "c".into(),
                side: Side::Bottom
            })
        );
        release(&mut f, bottom);
        f.wait("écrit", |f| !sets(f).is_empty());
        settle(&mut f);
        let written = sets(&f);
        assert_eq!(written.len(), 1, "une écriture : {written:?}");
        let doc = tabs::parse_doc(&written[0]).unwrap().unwrap();
        let a = &doc.tab("A").unwrap().tree;
        assert_eq!(shape(a), "h(b,v(c,a))");
        assert_eq!(a.active_leaf(), Some("a"));
        assert!(
            f.noted().iter().all(|n| n.starts_with("set ")),
            "ni création ni kill : {:?}",
            f.noted()
        );
    }

    /// A{a|b} : l'en-tête de `b` lâché sur la barre après A ; deux onglets, le nouveau `t-b` actif,
    /// A{a} ; une écriture, aucun terminal tué ni créé.
    #[gpui::test]
    fn drag_pane_to_bar_makes_tab(cx: &mut TestAppContext) {
        let mut f = setup_one(cx, AB, &["a", "b"]);
        let tab = bounds(&mut f, "tab-0");
        let after = point(tab.right() + px(40.), tab.center().y);
        drag_header(&mut f, "pane-header-b", after);
        release(&mut f, after);
        f.wait("écrit", |f| !sets(f).is_empty());
        settle(&mut f);
        let written = sets(&f);
        assert_eq!(written.len(), 1, "une écriture : {written:?}");
        let doc = tabs::parse_doc(&written[0]).unwrap().unwrap();
        let ids: Vec<&str> = doc.tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["A", "t-b"]);
        assert_eq!(doc.active.as_deref(), Some("t-b"));
        assert_eq!(doc.tab("A").unwrap().tree.leaf_ids(), ["a"]);
        assert!(
            f.noted().iter().all(|n| n.starts_with("set ")),
            "ni création ni kill : {:?}",
            f.noted()
        );
        assert!(!dragging(&mut f));
    }

    /// A{a|b}, C{c} : `b` survole l'onglet C 600 ms, C montré ; lâché à gauche de `c` : C{b|c},
    /// A{a}.
    #[gpui::test]
    fn drag_pane_to_other_tab_via_hover(cx: &mut TestAppContext) {
        const ABC: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"terminal":"b"}]}},
            {"id":"C","tree":{"terminal":"c","active":true}}
        ],"active":"A","mru":["A","C"]}"#;
        let mut f = setup(cx, ABC, &["a", "b", "c"]);
        let over = bounds(&mut f, "tab-1").center();
        drag_header(&mut f, "pane-header-b", over);
        f.cx.executor().advance_clock(HOVER_ACTIVATE);
        f.frame();
        assert_eq!(f.doc().active.as_deref(), Some("C"), "C montré");
        assert!(dragging(&mut f), "le glisser survit à son en-tête");
        let c = bounds(&mut f, "terminal-c");
        let left = point(c.left() + c.size.width * 0.1, c.center().y);
        f.cx.simulate_mouse_move(left, MouseButton::Left, Modifiers::default());
        f.frame();
        assert_eq!(
            hint(&mut f),
            Some(DropHint {
                leaf: "c".into(),
                side: Side::Left
            })
        );
        release(&mut f, left);
        f.wait("déplacé", |f| {
            f.doc()
                .tab("C")
                .is_some_and(|t| t.tree.leaf_ids().len() == 2)
        });
        let doc = f.doc();
        assert_eq!(shape(&doc.tab("C").unwrap().tree), "h(b,c)");
        assert_eq!(doc.tab("A").unwrap().tree.leaf_ids(), ["a"]);
        assert!(f.noted().iter().all(|n| n.starts_with("set ")));
    }

    /// A{a|b}, B{x}, C{c} : l'en-tête de `b` lâché sur l'onglet C (avant 600 ms) ; un onglet `t-b`
    /// neuf **avant** C, actif ; A{a}.
    #[gpui::test]
    fn drag_pane_onto_tab_inserts_before(cx: &mut TestAppContext) {
        const DOC3: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"terminal":"b"}]}},
            {"id":"B","tree":{"terminal":"x","active":true}},
            {"id":"C","tree":{"terminal":"c","active":true}}
        ],"active":"A","mru":["A","B","C"]}"#;
        let mut f = setup(cx, DOC3, &["a", "b", "x", "c"]);
        let on_c = bounds(&mut f, "tab-2").center();
        drag_header(&mut f, "pane-header-b", on_c);
        release(&mut f, on_c);
        f.wait("écrit", |f| !sets(f).is_empty());
        let doc = f.doc();
        let ids: Vec<&str> = doc.tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["A", "B", "t-b", "C"]);
        assert_eq!(doc.active.as_deref(), Some("t-b"));
        assert_eq!(doc.tab("A").unwrap().tree.leaf_ids(), ["a"]);
    }

    /// A{a | v-1} : la ligne de titre de la vue est sa poignée ; lâchée sur la barre, la vue devient
    /// un onglet `t-<UUIDv7>` actif (pré-vol C18), A{a}.
    #[gpui::test]
    fn drag_view_line_to_bar_makes_tab(cx: &mut TestAppContext) {
        const AV: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"view":"editor","id":"v-1"}]}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup_one(cx, AV, &["a"]);
        let tab = bounds(&mut f, "tab-0");
        let after = point(tab.right() + px(40.), tab.center().y);
        drag_header(&mut f, "pane-header-v-1", after);
        release(&mut f, after);
        f.wait("écrit", |f| !sets(f).is_empty());
        let doc = f.doc();
        assert_eq!(doc.tabs.len(), 2);
        let new = &doc.tabs[1];
        assert!(new.id.starts_with("t-") && new.id != "t-v-1", "{}", new.id);
        assert_eq!(new.tree.leaf_ids(), ["v-1"]);
        assert_eq!(doc.active.as_deref(), Some(new.id.as_str()));
        assert_eq!(doc.tab("A").unwrap().tree.leaf_ids(), ["a"]);
    }

    /// Un seul panneau : aucun en-tête, rien à glisser ; une vue seule n'a pas de ligne de titre.
    #[gpui::test]
    fn single_pane_has_no_drag_handle(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC, &["a", "b", "c"]);
        f.frame();
        assert!(f.cx.debug_bounds("terminal-a").is_some());
        assert_eq!(f.cx.debug_bounds("pane-header-a"), None);
    }

    /// Le seuil de 12 px d'un glisser de panneau part de l'appui réel : `b` pressé à 7 px de son
    /// bord gauche, glissé de 10 px dans le bord droit de `a` avant l'image suivante (la charge du
    /// glisser figée au rendu n'a pas cet appui) ; aucun aperçu, rien de déplacé.
    #[gpui::test]
    fn pane_drag_measures_from_real_press(cx: &mut TestAppContext) {
        use gpui::{InputEvent as _, MouseDownEvent, MouseMoveEvent};
        let mut f = setup_one(cx, AB, &["a", "b"]);
        let header = bounds(&mut f, "pane-header-b");
        // À 7 px du bord : hors de la poignée du séparateur (5 px de son côté).
        let from = point(header.left() + px(7.), header.center().y);
        let to = point(from.x - px(10.), from.y);
        let a = bounds(&mut f, "terminal-a");
        assert_eq!(drop_zone(a, to), Some(Side::Right), "bord droit de a");
        f.cx.update(|window, cx| {
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: from,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            };
            let moved = MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                modifiers: Modifiers::default(),
            };
            window.dispatch_event(down.to_platform_input(), cx);
            window.dispatch_event(moved.clone().to_platform_input(), cx);
            window.dispatch_event(moved.to_platform_input(), cx);
        });
        assert!(dragging(&mut f), "gpui glisse dès 2 px");
        assert_eq!(hint(&mut f), None, "sous 12 px de l'appui réel");
        release(&mut f, to);
        settle(&mut f);
        // L'appui active `b` (son écriture) ; rien n'a bougé.
        for set in sets(&f) {
            let doc = tabs::parse_doc(&set).unwrap().unwrap();
            assert_eq!(shape(&doc.tab("A").unwrap().tree), "h(a,b)", "{set}");
        }
        assert_eq!(shape(&f.doc().tab("A").unwrap().tree), "h(a,b)");
    }

    /// A{a|b} → A{a/b} (`b` déplacé sous `a`) : mêmes feuilles dans le même ordre, mais l'état de la
    /// scission racine est jeté ; il ne garde pas les proportions de l'ancien axe.
    #[gpui::test]
    fn restructure_drops_split_state(cx: &mut TestAppContext) {
        let mut f = setup_one(cx, AB, &["a", "b"]);
        let root = |f: &mut Fake| {
            f.frame();
            f.area.read_with(f.cx, |a, _| {
                a.splits.states[&("A".to_owned(), Vec::new())].entity_id()
            })
        };
        let before = root(&mut f);
        let moved = f.area.update(f.cx, |a, cx| {
            a.doc
                .update(cx, |d, cx| d.move_leaf("b", "A", "a", Side::Bottom, cx))
        });
        assert!(moved);
        assert_eq!(f.doc().tab("A").unwrap().tree.leaf_ids(), ["a", "b"]);
        assert_ne!(root(&mut f), before, "état neuf pour le nouvel axe");
    }

    /// Clic droit sur le terminal `id` : son menu, même sous Windows, qui colle par défaut
    /// (`right_click_paste`).
    fn right_click(f: &mut Fake, id: &str) {
        let view = f.area.read_with(f.cx, |a, _| a.views[id].clone());
        f.cx.update(|window, cx| {
            let settings = crate::settings::TerminalSettings {
                right_click_paste: false,
                ..Default::default()
            };
            view.update(cx, |v, cx| v.set_settings(settings, window, cx));
        });
        let selector: &'static str = Box::leak(format!("terminal-{id}").into_boxed_str());
        let at = bounds(f, selector).center();
        f.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        f.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        f.frame();
    }

    /// A{a|b} (`a` actif) : menu du clic droit de `b`, « Déplacer vers un nouvel onglet » : `t-b`
    /// actif, A{a} ; une écriture. Un panneau seul n'a pas l'entrée.
    #[gpui::test]
    fn pane_menu_moves_to_new_tab(cx: &mut TestAppContext) {
        let mut f = setup_one(cx, AB, &["a", "b"]);
        right_click(&mut f, "b");
        let item = bounds(&mut f, "menu-move-to-tab");
        f.cx.simulate_click(item.center(), Modifiers::default());
        f.wait("écrit", |f| !sets(f).is_empty());
        settle(&mut f);
        let written = sets(&f);
        assert_eq!(written.len(), 1, "une écriture : {written:?}");
        let doc = tabs::parse_doc(&written[0]).unwrap().unwrap();
        let ids: Vec<&str> = doc.tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["A", "t-b"]);
        assert_eq!(doc.active.as_deref(), Some("t-b"));
        assert_eq!(doc.tab("A").unwrap().tree.leaf_ids(), ["a"]);
        assert!(f.noted().iter().all(|n| n.starts_with("set ")));
        // Seul dans son onglet : pas d'entrée.
        f.cx.simulate_keystrokes("escape");
        right_click(&mut f, "b");
        assert!(f.cx.debug_bounds("menu-copy").is_some(), "menu ouvert");
        assert!(f.cx.debug_bounds("menu-move-to-tab").is_none());
    }

    /// Document d'une version plus récente : glisser un onglet sur un bord montre le toast, rien
    /// n'est écrit.
    #[gpui::test]
    fn read_only_merge_refused(cx: &mut TestAppContext) {
        let mut f = setup(cx, r#"{"v":3,"tabs":[]}"#, &["a", "b"]);
        let (read_only, shown) = f.area.read_with(f.cx, |a, cx| {
            let doc = a.doc.read(cx);
            (
                doc.read_only(),
                doc.shown(&Scope::Full)
                    .map(|t| t.tree.leaf_ids()[0].to_owned()),
            )
        });
        assert_eq!(read_only, Some(crate::space_doc::ReadOnly::TooNew));
        let (other, pane) = match shown.as_deref() {
            Some("a") => ("tab-1", "terminal-a"),
            _ => ("tab-0", "terminal-b"),
        };
        f.cx.update(|window, cx| window.clear_notifications(cx));
        f.frame();
        let edge = right_edge(&mut f, pane);
        drag_to(&mut f, other, edge);
        release(&mut f, edge);
        settle(&mut f);
        f.cx.update(|window, cx| assert_eq!(window.notifications(cx).len(), 1, "toast"));
        assert!(sets(&f).is_empty(), "{:?}", f.noted());
        assert_eq!(f.doc().tabs.len(), 2);
    }

    // ---- J4b T4 : séparateurs au clavier, zoom, égaliser, fermeture, refus en lecture seule ----

    /// Séparateur focalisé (onglet, chemin, rang), s'il y en a un.
    fn focused_handle(f: &mut Fake) -> Option<(String, Vec<usize>, usize)> {
        let area = f.area.clone();
        f.cx.update(|window, cx| {
            area.read(cx)
                .splits
                .focus
                .iter()
                .find(|(_, h)| h.is_focused(window))
                .map(|(k, _)| k.clone())
        })
    }

    /// Tailles du kit pour la scission racine de A.
    fn kit_sizes(f: &mut Fake) -> Vec<f32> {
        f.frame();
        let area = f.area.clone();
        f.cx.update(|_, cx| {
            let state = area.read(cx).splits.states[&("A".to_owned(), Vec::new())].clone();
            state
                .read(cx)
                .sizes()
                .iter()
                .map(|s| f32::from(*s))
                .collect()
        })
    }

    /// Document de la dernière écriture.
    fn last_doc(f: &Fake) -> tabs::Doc {
        let set = sets(f).pop().expect("une écriture");
        tabs::parse_doc(&set).unwrap().unwrap()
    }

    fn zoom_keys() -> &'static str {
        if cfg!(target_os = "macos") {
            "cmd-shift-enter"
        } else {
            "ctrl-shift-enter"
        }
    }

    /// Focus au panneau actif (fenêtre activée : les écouteurs de focus suivent).
    fn focus_active(f: &mut Fake) {
        let area = f.area.clone();
        f.cx.update(|window, cx| {
            window.activate_window();
            area.update(cx, |a, cx| a.focus_active(window, cx));
        });
        f.frame();
    }

    fn notes(f: &mut Fake) -> usize {
        f.cx.update(|window, cx| window.notifications(cx).len())
    }

    fn clear_notes(f: &mut Fake) {
        f.cx.update(|window, cx| window.clear_notifications(cx));
        f.frame();
    }

    /// A{a|b} large de 1000 px : Tab depuis la barre focalise le séparateur (rôle `Splitter`,
    /// 50 %) ; → : une écriture, [520, 480] ; Fin : le second à 50 px.
    #[gpui::test]
    fn keyboard_handle_resizes_and_writes(cx: &mut TestAppContext) {
        let mut f = setup_one(cx, AB, &["a", "b"]);
        // Zone des panneaux portée à 1000 px de large.
        let area = f.area.clone();
        let container = f.cx.update(|_, cx| {
            let state = area.read(cx).splits.states[&("A".to_owned(), Vec::new())].clone();
            f32::from(state.read(cx).container_size())
        });
        let window = f.cx.update(|window, _| window.viewport_size());
        f.cx.simulate_resize(gpui::size(
            window.width + px(1000. - container),
            window.height,
        ));
        f.frame();
        f.frame();
        let before = kit_sizes(&mut f);
        assert!((before[0] + before[1] - 1000.).abs() < 1., "{before:?}");
        assert!((before[0] - 500.).abs() < 1., "{before:?}");
        f.cx.simulate_accessibility_activation();
        f.cx.update(|window, cx| {
            window.activate_window();
            let region = area.read(cx).region.clone().expect("région Onglets");
            window.focus(&region, cx);
            window.focus_next(cx);
        });
        f.frame();
        // Les arrêts de la barre (l'onglet actif, « + », ▾), puis le séparateur : le premier hors
        // de la barre, avant tout terminal (Tab y reste au shell).
        let in_bar = |f: &mut Fake| {
            f.cx.update(|window, cx| {
                area.read(cx)
                    .region
                    .as_ref()
                    .is_some_and(|r| r.contains_focused(window, cx))
            })
        };
        assert!(in_bar(&mut f), "barre focalisée");
        for _ in 0..4 {
            f.cx.simulate_keystrokes("tab");
            f.frame();
            if !in_bar(&mut f) {
                break;
            }
        }
        assert_eq!(focused_handle(&mut f), Some(("A".into(), Vec::new(), 0)));
        let json =
            f.cx.update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        let aria = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|n| n["element_id"] == r#"Name("split-handle-[]-0")"#)
            .map(|n| n["aria"].clone())
            .unwrap_or_else(|| panic!("séparateur absent de {tree}"));
        assert_eq!(aria["role"], "Splitter", "{aria}");
        assert_eq!(aria["label"], "Redimensionner la scission", "{aria}");
        assert_eq!(aria["value"], "50 %", "{aria}");
        f.cx.simulate_keystrokes("right");
        f.wait("écrit", |f| !sets(f).is_empty());
        assert_eq!(sets(&f).len(), 1, "une écriture");
        let doc = last_doc(&f);
        let sizes = doc.tab("A").unwrap().tree.valid_sizes().unwrap().to_vec();
        assert!(
            (sizes[0] - 520.).abs() <= 1. && (sizes[1] - 480.).abs() <= 1.,
            "{sizes:?}"
        );
        f.cx.simulate_keystrokes("end");
        f.wait("écrit", |f| sets(f).len() == 2);
        let doc = last_doc(&f);
        let sizes = doc.tab("A").unwrap().tree.valid_sizes().unwrap().to_vec();
        assert!((sizes[1] - 50.).abs() <= 1., "{sizes:?}");
        assert!((sizes[0] + sizes[1] - 1000.).abs() <= 1., "{sizes:?}");
        assert_eq!(focused_handle(&mut f), Some(("A".into(), Vec::new(), 0)));
    }

    /// ⌘⇧↩ dans `a` : une écriture `zoomed: "a"`, seul `a` peint sous le bandeau « Panneau agrandi —
    /// ⌘⇧↩ pour revenir » ; ⌘⇧↩ encore : `zoomed` retiré, `b` repeint.
    #[gpui::test]
    fn zoom_toggles_and_banner(cx: &mut TestAppContext) {
        let mut f = setup_one(cx, AB, &["a", "b"]);
        focus_active(&mut f);
        f.cx.simulate_keystrokes(zoom_keys());
        f.wait("agrandi", |f| !sets(f).is_empty());
        assert_eq!(sets(&f).len(), 1, "une écriture");
        assert_eq!(last_doc(&f).tab("A").unwrap().zoomed.as_deref(), Some("a"));
        f.frame();
        assert!(f.cx.debug_bounds("terminal-a").is_some());
        assert!(f.cx.debug_bounds("terminal-b").is_none(), "seul a peint");
        assert!(f.cx.debug_bounds("zoom-banner").is_some(), "bandeau");
        let area = f.area.clone();
        let keys = f.cx.update(|window, cx| {
            let focus = area.read(cx).views["a"].read(cx).focus_handle().clone();
            shortcut_text(&ToggleZoomPane, &focus, window, cx)
        });
        if cfg!(target_os = "macos") {
            assert_eq!(keys.as_deref(), Some("⌘⇧↩"));
        }
        assert_eq!(
            zoom_banner(Some("⌘⇧↩")),
            "Panneau agrandi — ⌘⇧↩ pour revenir"
        );
        assert_eq!(zoom_banner(None), "Panneau agrandi");
        f.cx.simulate_keystrokes(zoom_keys());
        f.wait("revenu", |f| sets(f).len() == 2);
        assert_eq!(last_doc(&f).tab("A").unwrap().zoomed, None);
        f.frame();
        assert!(f.cx.debug_bounds("terminal-b").is_some());
        assert!(f.cx.debug_bounds("zoom-banner").is_none());
    }

    /// Menu du clic droit de `b` : « Agrandir le panneau » agrandit `b`, puis « Revenir » ;
    /// « Égaliser les panneaux » est là ; un panneau seul n'a aucune des deux.
    #[gpui::test]
    fn pane_menu_zoom_and_equalize(cx: &mut TestAppContext) {
        let mut f = setup_one(cx, AB, &["a", "b"]);
        let zoomed = |f: &mut Fake| f.doc().tab("A").unwrap().zoomed.clone();
        right_click(&mut f, "b");
        assert!(f.cx.debug_bounds("menu-equalize").is_some());
        let item = bounds(&mut f, "menu-zoom");
        f.cx.simulate_click(item.center(), Modifiers::default());
        f.wait("agrandi", |f| zoomed(f).as_deref() == Some("b"));
        assert!(f.area.read_with(f.cx, |a, cx| a.views["b"].read(cx).zoomed));
        right_click(&mut f, "b");
        let item = bounds(&mut f, "menu-zoom");
        f.cx.simulate_click(item.center(), Modifiers::default());
        f.wait("revenu", |f| zoomed(f).is_none());
        settle(&mut f);
        // Seul dans son onglet : ni zoom ni égaliser.
        f.area.update(f.cx, |a, cx| a.close_pane("a", cx));
        f.wait("a fermé", |f| f.cx.debug_bounds("terminal-a").is_none());
        f.cx.simulate_keystrokes("escape");
        right_click(&mut f, "b");
        assert!(f.cx.debug_bounds("menu-copy").is_some(), "menu ouvert");
        assert!(f.cx.debug_bounds("menu-zoom").is_none());
        assert!(f.cx.debug_bounds("menu-equalize").is_none());
    }

    /// A{a|b} zoomé sur `a` : panneau suivant, `b` actif, `zoomed` retiré dans la même écriture.
    #[gpui::test]
    fn focus_change_unzooms(cx: &mut TestAppContext) {
        const ZOOMED: &str = r#"{"v":2,"tabs":[
            {"id":"A","zoomed":"a","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"terminal":"b"}]}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup_one(cx, ZOOMED, &["a", "b"]);
        assert!(sets(&f).is_empty(), "rien d'écrit au chargement");
        assert!(
            f.cx.debug_bounds("terminal-b").is_none(),
            "agrandi au chargement"
        );
        focus_active(&mut f);
        f.cx.dispatch_action(crate::commands::FocusNextPane);
        f.wait("écrit", |f| !sets(f).is_empty());
        settle(&mut f);
        assert_eq!(sets(&f).len(), 1, "une écriture : {:?}", sets(&f));
        let doc = last_doc(&f);
        let a = doc.tab("A").unwrap();
        assert_eq!(
            (a.tree.active_leaf(), a.zoomed.as_deref()),
            (Some("b"), None)
        );
        f.frame();
        assert!(
            f.cx.debug_bounds("terminal-a").is_some() && f.cx.debug_bounds("zoom-banner").is_none()
        );
    }

    /// A{a|b} zoomé sur `a` : le panneau de l'onglet C posé à droite de `a` (geste de scission)
    /// retire le zoom dans la même écriture ; `c`, actif, est peint.
    #[gpui::test]
    fn split_gesture_unzooms(cx: &mut TestAppContext) {
        const ZOOMED: &str = r#"{"v":2,"tabs":[
            {"id":"A","zoomed":"a","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"terminal":"b"}]}},
            {"id":"C","tree":{"split":"h","children":[{"terminal":"c","active":true},
                {"terminal":"d"}]}}
        ],"active":"A","mru":["A","C"]}"#;
        let mut f = setup(cx, ZOOMED, &["a", "b", "c", "d"]);
        assert!(f.cx.debug_bounds("zoom-banner").is_some());
        let moved = f.area.update(f.cx, |area, cx| {
            area.doc
                .update(cx, |d, cx| d.move_leaf("c", "A", "a", Side::Right, cx))
        });
        assert!(moved);
        f.wait("écrit", |f| !sets(f).is_empty());
        let doc = last_doc(&f);
        let a = doc.tab("A").unwrap();
        assert_eq!(
            (a.zoomed.as_deref(), a.tree.active_leaf()),
            (None, Some("c"))
        );
        f.frame();
        assert!(f.cx.debug_bounds("terminal-c").is_some(), "c peint");
        assert!(f.cx.debug_bounds("zoom-banner").is_none());
    }

    /// Tailles [700, 300] : « Égaliser » écrit l'arbre sans `sizes`, les deux panneaux peints à
    /// la même largeur (± 1 px).
    #[gpui::test]
    fn equalize_writes_no_sizes(cx: &mut TestAppContext) {
        const SIZED: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","sizes":[700,300],"children":[
                {"terminal":"a","active":true},{"terminal":"b"}]}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup_one(cx, SIZED, &["a", "b"]);
        let width = |f: &mut Fake, s| bounds(f, s).size.width;
        let (a, b) = (width(&mut f, "terminal-a"), width(&mut f, "terminal-b"));
        assert!(a - b > px(10.), "inégaux au départ : {a:?} {b:?}");
        focus_active(&mut f);
        f.cx.dispatch_action(crate::commands::EqualizePanes);
        f.wait("écrit", |f| !sets(f).is_empty());
        assert_eq!(sets(&f).len(), 1);
        assert_eq!(last_doc(&f).tab("A").unwrap().tree.valid_sizes(), None);
        f.frame();
        f.frame();
        let (a, b) = (width(&mut f, "terminal-a"), width(&mut f, "terminal-b"));
        assert!((a - b).abs() <= px(1.), "égaux : {a:?} {b:?}");
    }

    /// Séparateur focalisé au clavier : ⌘⇧↩ (qui le retire de l'image), puis « Égaliser les
    /// panneaux » depuis la palette (qui lui rend d'abord le focus), laissent le focus au panneau
    /// actif `a`, jamais à un séparateur qui n'est plus peint.
    #[gpui::test]
    fn divider_focus_moves_to_pane(cx: &mut TestAppContext) {
        const SIZED: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","sizes":[700,300],"children":[
                {"terminal":"a","active":true},{"terminal":"b"}]}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup_one(cx, SIZED, &["a", "b"]);
        let area = f.area.clone();
        let focus_divider = |f: &mut Fake| {
            f.cx.update(|window, cx| {
                window.activate_window();
                let handle = area.read(cx).splits.focus.values().next().cloned();
                window.focus(&handle.expect("séparateur"), cx);
            });
            f.frame();
            assert!(focused_handle(f).is_some(), "séparateur focalisé");
        };
        let pane_focused = |f: &mut Fake| {
            f.cx.update(|window, cx| {
                area.read(cx).views["a"]
                    .read(cx)
                    .focus_handle()
                    .is_focused(window)
            })
        };
        focus_divider(&mut f);
        f.cx.simulate_keystrokes(zoom_keys());
        f.wait("agrandi", |f| !sets(f).is_empty());
        assert!(pane_focused(&mut f), "zoom : focus au panneau");
        f.cx.simulate_keystrokes(zoom_keys());
        f.wait("revenu", |f| sets(f).len() == 2);
        f.frame();
        focus_divider(&mut f);
        f.cx.simulate_keystrokes(&crate::keymap::app_key("k"));
        f.frame();
        f.cx.simulate_input("Égaliser les panneaux");
        f.frame();
        f.cx.simulate_keystrokes("enter");
        f.wait("égalisé", |f| sets(f).len() == 3);
        f.frame();
        assert!(pane_focused(&mut f), "égaliser : focus au panneau");
        assert_eq!(focused_handle(&mut f), None);
    }

    /// `[{v: a, b}, c]`, `c` actif fermé : `a` prend la main (voisin du bord libéré, Orca), pas `b`
    /// (le précédent) ; une écriture.
    #[gpui::test]
    fn close_focuses_orca_successor(cx: &mut TestAppContext) {
        const NESTED: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[
                {"split":"v","children":[{"terminal":"a"},{"terminal":"b"}]},
                {"terminal":"c","active":true}]}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup_one(cx, NESTED, &["a", "b", "c"]);
        f.area.update(f.cx, |a, cx| a.close_pane("c", cx));
        f.wait("écrit", |f| !sets(f).is_empty());
        settle(&mut f);
        assert_eq!(sets(&f).len(), 1);
        assert_eq!(last_doc(&f).tab("A").unwrap().tree.active_leaf(), Some("a"));
        assert!(f.noted().contains(&"kill c".to_owned()));
    }

    /// Vue active, ⌘W (`ClosePane`) : sa feuille se ferme (T1), `a` reprend la main ; aucun kill.
    #[gpui::test]
    fn close_pane_on_active_view_closes_it(cx: &mut TestAppContext) {
        const AV: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a"},
                {"view":"editor","id":"v-1","active":true}]}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup_one(cx, AV, &["a"]);
        let area = f.area.clone();
        f.cx.update(|window, cx| {
            let region = area.read(cx).region.clone().expect("région Onglets");
            window.focus(&region, cx);
        });
        f.cx.dispatch_action(crate::commands::ClosePane);
        f.wait("écrit", |f| !sets(f).is_empty());
        let doc = last_doc(&f);
        let a = &doc.tab("A").unwrap().tree;
        assert_eq!((a.leaf_ids(), a.active_leaf()), (vec!["a"], Some("a")));
        assert!(f.noted().iter().all(|n| n.starts_with("set ")));
    }

    /// Document v2 sur un démon sans `layout.tabs.v1` (lecture seule) : glisser un onglet sur un
    /// bord, « Déplacer vers un split », panneau → onglet, ⌘⇧↩, « Égaliser », → sur un séparateur ;
    /// chaque geste montre « Démon trop ancien », aucune écriture, l'arbre ne change pas.
    #[gpui::test]
    fn read_only_refuses_split_gestures(cx: &mut TestAppContext) {
        const RO: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"terminal":"b"}]}},
            {"id":"C","tree":{"terminal":"c","active":true}}
        ],"active":"A","mru":["A","C"]}"#;
        let mut f =
            crate::view_slot::daemon_tests::fake_with(cx, RO, &["a", "b", "c"], &["mux.v1"]);
        f.wait("onglets montrés", |f| {
            f.cx.debug_bounds("tab-1").is_some()
                && f.area.read_with(f.cx, |a, _| a.views.len() == 2)
        });
        let read_only = f.area.read_with(f.cx, |a, cx| a.doc.read(cx).read_only());
        assert_eq!(read_only, Some(crate::space_doc::ReadOnly::OldDaemon));
        let before = f.doc();
        let toasted = |f: &mut Fake, what: &str| {
            settle(f);
            f.cx.executor().advance_clock(Duration::from_millis(500));
            f.frame();
            assert_eq!(notes(f), 1, "toast : {what}");
            // Le seul toast à porter « Redémarrer le démon » : « Démon trop ancien ».
            assert!(
                f.cx.debug_bounds("restart-daemon").is_some(),
                "« Démon trop ancien » : {what}"
            );
            clear_notes(f);
        };
        clear_notes(&mut f);
        // Onglet C glissé sur le bord droit de `a`.
        let edge = right_edge(&mut f, "terminal-a");
        drag_to(&mut f, "tab-1", edge);
        release(&mut f, edge);
        toasted(&mut f, "onglet sur un bord");
        // Menu de C, « Déplacer vers un split › », A, « En bas ».
        let click = |f: &mut Fake, selector: &'static str, button| {
            let at = bounds(f, selector).center();
            f.cx.simulate_mouse_down(at, button, Modifiers::default());
            f.cx.simulate_mouse_up(at, button, Modifiers::default());
            f.frame();
        };
        click(&mut f, "tab-1", MouseButton::Right);
        click(
            &mut f,
            "tab-menu-Déplacer vers un split ›",
            MouseButton::Left,
        );
        click(&mut f, "tab-split-A", MouseButton::Left);
        click(&mut f, "tab-menu-En bas", MouseButton::Left);
        toasted(&mut f, "menu");
        // Panneau → onglet, zoom, égaliser : depuis `a`.
        focus_active(&mut f);
        f.cx.dispatch_action(crate::commands::MovePaneToNewTab);
        toasted(&mut f, "panneau vers un onglet");
        f.cx.simulate_keystrokes(zoom_keys());
        toasted(&mut f, "zoom");
        f.cx.dispatch_action(crate::commands::EqualizePanes);
        toasted(&mut f, "égaliser");
        // → sur le séparateur.
        let area = f.area.clone();
        f.cx.update(|window, cx| {
            let handle = area.read(cx).splits.focus[&("A".to_owned(), Vec::new(), 0)].clone();
            window.focus(&handle, cx);
        });
        f.frame();
        let kit = kit_sizes(&mut f);
        f.cx.simulate_keystrokes("right");
        toasted(&mut f, "séparateur");
        assert_eq!(kit_sizes(&mut f), kit, "rien n'a bougé");
        assert!(sets(&f).is_empty(), "{:?}", f.noted());
        assert!(f.doc() == before, "arbre montré inchangé");
    }

    /// Le panneau glissé n'est plus de ce document (le flottant au-dessus de la barre principale) :
    /// survoler l'onglet C 600 ms ne le montre pas, lâché sur la barre rien n'est écrit.
    #[gpui::test]
    fn foreign_pane_over_bar_does_nothing(cx: &mut TestAppContext) {
        const ABC: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"terminal":"b"}]}},
            {"id":"C","tree":{"terminal":"c","active":true}}
        ],"active":"A","mru":["A","C"]}"#;
        let mut f = setup(cx, ABC, &["a", "b", "c"]);
        let over = bounds(&mut f, "tab-1").center();
        drag_header(&mut f, "pane-header-b", over);
        assert!(dragging(&mut f));
        // `b` quitte ce document pendant le glisser (sans écriture).
        f.area.update(f.cx, |a, cx| {
            a.doc.update(cx, |d, cx| {
                d.doc.as_mut().unwrap().take_leaf("b");
                cx.notify();
            })
        });
        f.frame();
        f.cx.simulate_mouse_move(
            over + point(px(2.), px(0.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        f.frame();
        f.cx.executor().advance_clock(HOVER_ACTIVATE);
        f.frame();
        assert_eq!(f.doc().active.as_deref(), Some("A"), "C pas montré");
        clear_notes(&mut f);
        release(&mut f, over);
        settle(&mut f);
        // L'appui sur l'en-tête a rendu `b` actif (écriture retenue) ; aucun onglet neuf.
        for set in sets(&f) {
            let doc = tabs::parse_doc(&set).unwrap().unwrap();
            let ids: Vec<&str> = doc.tabs.iter().map(|t| t.id.as_str()).collect();
            assert_eq!(ids, ["A", "C"], "{set}");
            assert_eq!(doc.active.as_deref(), Some("A"), "{set}");
        }
        assert_eq!(notes(&mut f), 0);
    }

    /// 200 onglets (A{a|b} puis 199 seuls) : sortir un panneau seul ne dit rien ; sortir `b`
    /// montre « 200 onglets au plus ». Rien d'écrit.
    #[gpui::test]
    fn tabs_full_toast_only_for_real_refusal(cx: &mut TestAppContext) {
        let mut list = vec![
            r#"{"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},{"terminal":"b"}]}}"#
                .to_owned(),
        ];
        let mut terminals = vec!["a".to_owned(), "b".to_owned()];
        for i in 1..tabs::MAX_TABS {
            list.push(format!(
                r#"{{"id":"T{i}","tree":{{"terminal":"t{i}","active":true}}}}"#
            ));
            terminals.push(format!("t{i}"));
        }
        let doc = format!(
            r#"{{"v":2,"tabs":[{}],"active":"A","mru":["A"]}}"#,
            list.join(",")
        );
        let terminals: Vec<&'static str> = terminals
            .into_iter()
            .map(|id| &*Box::leak(id.into_boxed_str()))
            .collect();
        let mut f = setup(cx, Box::leak(doc.into_boxed_str()), terminals.leak());
        clear_notes(&mut f);
        let lone = f.area.update(f.cx, |a, cx| {
            a.doc.update(cx, |d, cx| d.leaf_to_tab("t5", None, cx))
        });
        assert!(!lone);
        settle(&mut f);
        assert_eq!(notes(&mut f), 0, "panneau seul : pas de toast");
        let full = f.area.update(f.cx, |a, cx| {
            a.doc.update(cx, |d, cx| d.leaf_to_tab("b", None, cx))
        });
        assert!(!full);
        settle(&mut f);
        assert_eq!(notes(&mut f), 1, "barre pleine : le toast");
        assert!(sets(&f).is_empty());
    }

    /// A{64 panneaux}, B{b0|b1} : `b0` vers A refusé (toast, rien d'écrit) ; un panneau de A
    /// déplacé dans A lui-même passe (64 feuilles, rien ne grandit) : une écriture.
    #[gpui::test]
    fn move_leaf_same_tab_exempt_from_64(cx: &mut TestAppContext) {
        let a: Vec<String> = (0..64).map(|i| format!("a{i}")).collect();
        let panes: Vec<String> = a
            .iter()
            .enumerate()
            .map(|(i, id)| format!(r#"{{"terminal":"{id}","active":{}}}"#, i == 0))
            .collect();
        let doc = format!(
            r#"{{"v":2,"tabs":[{{"id":"A","tree":{{"split":"h","children":[{}]}}}},{{"id":"B","tree":{{"split":"h","children":[{{"terminal":"b0","active":true}},{{"terminal":"b1"}}]}}}}],"active":"A","mru":["A","B"]}}"#,
            panes.join(",")
        );
        let terminals: Vec<&'static str> = a
            .into_iter()
            .chain(["b0".to_owned(), "b1".to_owned()])
            .map(|id| &*Box::leak(id.into_boxed_str()))
            .collect();
        let mut f = setup(cx, Box::leak(doc.into_boxed_str()), terminals.leak());
        clear_notes(&mut f);
        let moved = |f: &mut Fake, leaf: &'static str, target: &'static str| {
            f.area.update(f.cx, |area, cx| {
                area.doc
                    .update(cx, |d, cx| d.move_leaf(leaf, "A", target, Side::Right, cx))
            })
        };
        assert!(!moved(&mut f, "b0", "a0"), "A est plein");
        settle(&mut f);
        assert_eq!(notes(&mut f), 1, "« 64 panneaux au plus »");
        assert!(sets(&f).is_empty());
        clear_notes(&mut f);
        assert!(moved(&mut f, "a1", "a5"), "dans A lui-même");
        f.wait("écrit", |f| !sets(f).is_empty());
        settle(&mut f);
        assert_eq!(notes(&mut f), 0);
        assert_eq!(sets(&f).len(), 1);
        let doc = last_doc(&f);
        let a = &doc.tab("A").unwrap().tree;
        assert_eq!(a.leaf_ids().len(), 64);
        assert_eq!(a.active_leaf(), Some("a1"));
    }

    // ---- J4b T8 : accessibilité des onglets, des séparateurs et des glisser ----

    /// Touches de `macos` sous macOS, de `other` ailleurs.
    fn keys(macos: &'static str, other: &'static str) -> &'static str {
        if cfg!(target_os = "macos") {
            macos
        } else {
            other
        }
    }

    /// Panneau suivant (⌘], Ctrl-Alt-↓ ailleurs).
    fn next_pane_keys() -> &'static str {
        keys("cmd-]", "ctrl-alt-down")
    }

    /// Le nœud `key` de `nodes` ou l'un de ses descendants satisfait `pred`.
    fn has_descendant(
        nodes: &serde_json::Map<String, serde_json::Value>,
        key: &str,
        pred: &dyn Fn(&serde_json::Value) -> bool,
    ) -> bool {
        let node = &nodes[key];
        pred(&node["aria"])
            || node["children"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_str())
                .any(|c| has_descendant(nodes, c, pred))
    }

    /// Clé du nœud à l'`aria` qui satisfait `pred`.
    fn node_key(
        nodes: &serde_json::Map<String, serde_json::Value>,
        pred: impl Fn(&serde_json::Value) -> bool,
    ) -> Option<String> {
        nodes
            .iter()
            .find(|(_, n)| pred(&n["aria"]))
            .map(|(k, _)| k.clone())
    }

    /// A{a | v-1} (`a` actif), B{v-2}.
    const AV2: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
            {"view":"editor","id":"v-1"}]}},
        {"id":"B","tree":{"view":"chat","id":"v-2","active":true}}
    ],"active":"A","mru":["B","A"]}"#;

    /// Arbre AccessKit de A{a|v-1} : un séparateur (50 %, pas de 2, frontière verticale), la vue en
    /// `Group` nommé avec son bouton « Fermer » ; `v-1` agrandi : un `Status` « Panneau agrandi… »
    /// et l'onglet lu « …, panneau agrandi » ; Ctrl-Tab : une `ListBox`, une option choisie.
    #[gpui::test]
    fn j4b_accessibility_tree(cx: &mut TestAppContext) {
        use crate::test_support::{a11y_role, a11y_tree};
        let mut f = fake(cx, AV2, &["a"]);
        f.wait("onglets et vue montrés", |f| {
            f.cx.debug_bounds("tab-1").is_some() && f.cx.debug_bounds("view-slot-v-1").is_some()
        });
        f.cx.simulate_accessibility_activation();
        f.frame();
        f.frame();
        let (nodes, _) = a11y_tree(f.cx);
        let splitters = a11y_role(&nodes, "Splitter");
        assert_eq!(splitters.len(), 1, "{splitters:?}");
        let s = splitters[0];
        assert_eq!(s["numeric_value"], 50.0, "{s}");
        assert_eq!(s["numeric_value_step"], 2.0, "{s}");
        assert_eq!(s["orientation"], "Vertical", "{s}");
        let slot = crate::view_slot::slot_text("editor");
        let group = node_key(&nodes, |a| {
            a["role"] == "Group" && a["label"] == slot.as_str()
        })
        .unwrap_or_else(|| panic!("groupe « {slot} » absent : {nodes:?}"));
        assert!(
            has_descendant(&nodes, &group, &|a| a["role"] == "Button"
                && a["label"] == "Fermer"),
            "bouton « Fermer » dans le groupe"
        );
        assert!(a11y_role(&nodes, "Status").is_empty(), "pas de bandeau");
        let tab_a = |nodes: &serde_json::Map<String, serde_json::Value>| {
            a11y_role(nodes, "Tab")
                .into_iter()
                // B s'appelle « Chat ».
                .find(|t| t["label"].as_str().is_some_and(|l| !l.starts_with("Chat")))
                .map(|t| t["label"].as_str().unwrap().to_owned())
                .expect("onglet A")
        };
        assert!(
            !tab_a(&nodes).ends_with("panneau agrandi"),
            "{}",
            tab_a(&nodes)
        );
        // `v-1` actif, agrandi.
        let area = f.area.clone();
        area.update(f.cx, |a, cx| {
            a.doc
                .update(cx, |d, cx| d.set_active_pane(&Scope::Full, "v-1", cx))
        });
        area.update_in(f.cx, |a, window, cx| a.toggle_zoom(window, cx));
        f.frame();
        f.frame();
        let (nodes, _) = a11y_tree(f.cx);
        let status = a11y_role(&nodes, "Status");
        assert_eq!(status.len(), 1, "{status:?}");
        assert!(
            status[0]["label"]
                .as_str()
                .is_some_and(|l| l.starts_with("Panneau agrandi")),
            "{status:?}"
        );
        assert!(
            tab_a(&nodes).ends_with(", panneau agrandi"),
            "{}",
            tab_a(&nodes)
        );
        assert!(
            node_key(&nodes, |a| a["role"] == "Group"
                && a["label"] == slot.as_str())
            .is_some(),
            "la vue agrandie reste nommée"
        );
        // Revenu : plus de bandeau, l'onglet ne le dit plus.
        area.update_in(f.cx, |a, window, cx| a.toggle_zoom(window, cx));
        f.frame();
        let (nodes, _) = a11y_tree(f.cx);
        assert!(a11y_role(&nodes, "Status").is_empty());
        assert!(!tab_a(&nodes).ends_with("panneau agrandi"));
        // Ctrl-Tab tenu : la liste, une option choisie.
        focus_active(&mut f);
        f.cx.simulate_modifiers_change(Modifiers::control());
        f.cx.simulate_keystrokes("ctrl-tab");
        f.frame();
        let (nodes, _) = a11y_tree(f.cx);
        assert_eq!(a11y_role(&nodes, "ListBox").len(), 1);
        let options = a11y_role(&nodes, "ListBoxOption");
        assert_eq!(options.len(), 2, "{options:?}");
        assert_eq!(
            options.iter().filter(|o| o["selected"] == true).count(),
            1,
            "{options:?}"
        );
        // Le lecteur d'écran suit l'option choisie (`aria_active_descendant`, focus sur la liste).
        let json =
            f.cx.update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        let chosen = node_key(&nodes, |a| {
            a["role"] == "ListBoxOption" && a["selected"] == true
        });
        assert_eq!(
            tree["active_descendant_focus"].as_str(),
            chosen.as_deref(),
            "descendant actif"
        );
    }

    /// « Fermer » cliqué sur une vue qui n'est pas active, fenêtre active : le focus entré dans la
    /// place la rend active (écriture retenue), puis la ferme ; **une** écriture au total, A{a}.
    #[gpui::test]
    fn close_click_on_inactive_view_writes_once(cx: &mut TestAppContext) {
        const AV: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"view":"editor","id":"v-1"}]}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup_one(cx, AV, &["a"]);
        focus_active(&mut f);
        let close = bounds(&mut f, "view-slot-close-v-1");
        f.cx.simulate_click(close.center(), Modifiers::default());
        f.wait("écrit", |f| !sets(f).is_empty());
        settle(&mut f);
        f.cx.executor().advance_clock(Duration::from_secs(1));
        f.frame();
        assert_eq!(sets(&f).len(), 1, "une écriture : {:?}", sets(&f));
        let doc = last_doc(&f);
        let a = &doc.tab("A").unwrap().tree;
        assert_eq!((a.leaf_ids(), a.active_leaf()), (vec!["a"], Some("a")));
    }

    /// A{a | v-1} : ⌘] met le focus dans la vue (le `Group`), ⌘] encore revient à `a`, puis Tab
    /// depuis la vue atteint « Fermer ». Focus dans la vue alors que `a` est redevenu actif : ⌘W
    /// ferme la vue seule (une écriture, A{a}, aucun terminal tué), jamais l'onglet ni `a`.
    #[gpui::test]
    fn view_slot_keyboard_focus_and_close(cx: &mut TestAppContext) {
        use crate::test_support::a11y_tree;
        const AV: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"view":"editor","id":"v-1"}]}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup_one(cx, AV, &["a"]);
        f.cx.simulate_accessibility_activation();
        focus_active(&mut f);
        let slot = crate::view_slot::slot_text("editor");
        let focused = |f: &mut Fake| {
            f.frame();
            let (nodes, focus) = a11y_tree(f.cx);
            focus.map(|k| nodes[&k]["aria"].clone())
        };
        f.cx.simulate_keystrokes(next_pane_keys());
        let aria = focused(&mut f).expect("un focus");
        assert_eq!(
            (&aria["role"], &aria["label"]),
            (&"Group".into(), &slot.as_str().into())
        );
        f.cx.simulate_keystrokes(next_pane_keys());
        f.frame();
        assert_eq!(
            f.doc().tab("A").unwrap().tree.active_leaf(),
            Some("a"),
            "⌘] depuis la vue"
        );
        f.cx.simulate_keystrokes(next_pane_keys());
        f.cx.simulate_keystrokes("tab");
        let aria = focused(&mut f).expect("un focus");
        assert_eq!(
            (&aria["role"], &aria["label"]),
            (&"Button".into(), &"Fermer".into())
        );
        // `a` actif, le focus reste dans la vue.
        f.area.update(f.cx, |a, cx| {
            a.doc
                .update(cx, |d, cx| d.set_active_pane(&Scope::Full, "a", cx))
        });
        settle(&mut f);
        let before = sets(&f).len();
        f.cx.simulate_keystrokes(keys("cmd-w", "ctrl-shift-w"));
        f.wait("écrit", |f| sets(f).len() > before);
        settle(&mut f);
        assert_eq!(sets(&f).len(), before + 1, "une écriture");
        let doc = last_doc(&f);
        assert_eq!(doc.tabs.len(), 1, "l'onglet reste");
        let a = &doc.tab("A").unwrap().tree;
        assert_eq!((a.leaf_ids(), a.active_leaf()), (vec!["a"], Some("a")));
        assert!(
            f.noted().iter().all(|n| n.starts_with("set ")),
            "{:?}",
            f.noted()
        );
    }

    /// Chaque glisser a son chemin au clavier, sans souris, avec les écritures et les documents des
    /// tests de glisser (une écriture par geste, deux pour le chemin en deux gestes) : redimensionner (→ sur le séparateur), panneau → onglet
    /// (`MovePaneToNewTab`), fusion (`MoveTabToSplit`, niveaux du menu au clavier), panneau sur un
    /// panneau d'un autre onglet (les deux à la suite, deux écritures), réordonner (Alt-← dans la
    /// barre).
    #[gpui::test]
    fn every_drag_has_keyboard_path(cx: &mut TestAppContext) {
        const ABC: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"terminal":"b"}]}},
            {"id":"C","tree":{"terminal":"c","active":true}}
        ],"active":"A","mru":["C","A"]}"#;
        let mut f = setup(cx, ABC, &["a", "b", "c"]);
        let area = f.area.clone();
        let one_write = |f: &mut Fake, before: usize, what: &str| {
            f.wait(what, |f| sets(f).len() > before);
            settle(f);
            assert_eq!(sets(f).len(), before + 1, "une écriture : {what}");
            last_doc(f)
        };
        let ids =
            |doc: &tabs::Doc| -> Vec<String> { doc.tabs.iter().map(|t| t.id.clone()).collect() };
        let in_bar = |f: &mut Fake| {
            f.cx.update(|window, cx| {
                area.read(cx)
                    .region
                    .as_ref()
                    .is_some_and(|r| r.contains_focused(window, cx))
            })
        };
        let to_bar = |f: &mut Fake| {
            f.cx.update(|window, cx| {
                window.activate_window();
                let region = area.read(cx).region.clone().expect("région Onglets");
                window.focus(&region, cx);
                window.focus_next(cx);
            });
            f.frame();
        };
        // Redimensionner : Tab depuis la barre jusqu'au séparateur, →.
        to_bar(&mut f);
        assert!(in_bar(&mut f), "barre focalisée");
        for _ in 0..4 {
            f.cx.simulate_keystrokes("tab");
            f.frame();
            if !in_bar(&mut f) {
                break;
            }
        }
        assert_eq!(focused_handle(&mut f), Some(("A".into(), Vec::new(), 0)));
        let before = sets(&f).len();
        f.cx.simulate_keystrokes("right");
        let doc = one_write(&mut f, before, "redimensionné");
        let sizes = doc.tab("A").unwrap().tree.valid_sizes().unwrap().to_vec();
        let total = sizes[0] + sizes[1];
        assert!((sizes[0] / total - 0.52).abs() < 0.01, "{sizes:?}");
        // Panneau → onglet : ⌘] jusqu'à `b`, puis la commande.
        focus_active(&mut f);
        f.cx.simulate_keystrokes(next_pane_keys());
        settle(&mut f);
        assert_eq!(f.doc().tab("A").unwrap().tree.active_leaf(), Some("b"));
        let before = sets(&f).len();
        f.cx.dispatch_action(crate::commands::MovePaneToNewTab);
        let doc = one_write(&mut f, before, "panneau → onglet");
        assert!(ids(&doc).contains(&"t-b".to_owned()), "{:?}", ids(&doc));
        assert_eq!(doc.active.as_deref(), Some("t-b"));
        assert_eq!(doc.tab("A").unwrap().tree.leaf_ids(), ["a"]);
        // Fusion : t-b à droite de `a`, au menu, Entrée à chaque niveau (A, puis « À droite »).
        let before = sets(&f).len();
        f.cx.dispatch_action(crate::commands::MoveTabToSplit);
        f.frame();
        assert!(
            f.cx.debug_bounds("tab-split-A").is_some(),
            "niveau des onglets"
        );
        f.cx.simulate_keystrokes("enter");
        f.frame();
        assert!(
            f.cx.debug_bounds("tab-menu-À droite").is_some(),
            "niveau des côtés"
        );
        f.cx.simulate_keystrokes("enter");
        let doc = one_write(&mut f, before, "fusionné");
        assert_eq!(ids(&doc), ["A", "C"]);
        let a = &doc.tab("A").unwrap().tree;
        assert_eq!((a.leaf_ids(), a.active_leaf()), (vec!["a", "b"], Some("b")));
        assert_eq!(doc.active.as_deref(), Some("A"));
        // Panneau sur un panneau d'un autre onglet : en deux écritures, `b` vers un onglet puis à
        // gauche de `c` (C{b|c}, A{a}, comme le glisser au survol de la tâche 3).
        focus_active(&mut f);
        let before = sets(&f).len();
        f.cx.dispatch_action(crate::commands::MovePaneToNewTab);
        one_write(&mut f, before, "b vers un onglet");
        f.cx.dispatch_action(crate::commands::MoveTabToSplit);
        f.frame();
        f.cx.simulate_keystrokes("down enter");
        f.frame();
        assert!(
            f.cx.debug_bounds("tab-menu-À gauche").is_some(),
            "côtés de C"
        );
        f.cx.simulate_keystrokes("down down enter");
        let doc = one_write(&mut f, before + 1, "b à gauche de c");
        assert_eq!(ids(&doc), ["A", "C"]);
        assert_eq!(shape(&doc.tab("C").unwrap().tree), "h(b,c)");
        assert_eq!(doc.tab("A").unwrap().tree.leaf_ids(), ["a"]);
        // Réordonner : Alt-← sur l'onglet focalisé de la barre (C, actif après la fusion).
        to_bar(&mut f);
        let before = sets(&f).len();
        f.cx.simulate_keystrokes("alt-left");
        let doc = one_write(&mut f, before, "réordonné");
        assert_eq!(ids(&doc), ["C", "A"]);
        assert!(
            f.noted().iter().all(|n| n.starts_with("set ")),
            "ni création ni kill : {:?}",
            f.noted()
        );
    }

    /// Un champ tient l'onglet C montré alors que le démon a A actif : ⌘⌥] compte depuis C (A),
    /// pas depuis A (C, déjà montré).
    #[gpui::test]
    fn same_kind_counts_from_shown(cx: &mut TestAppContext) {
        const KINDS: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"terminal":"a","active":true}},
            {"id":"B","tree":{"view":"editor","id":"v-1","active":true}},
            {"id":"C","tree":{"terminal":"c","active":true}}
        ],"active":"A","mru":["C","B","A"]}"#;
        let mut f = setup(cx, KINDS, &["a", "c"]);
        let area = f.area.clone();
        // Sans image entre les deux : `sync` oublierait l'onglet local.
        area.update_in(f.cx, |a, window, cx| {
            a.doc
                .update(cx, |d, _| d.set_active_local(&Scope::Full, "C", "c"));
            assert_eq!(
                a.doc.read(cx).shown(&Scope::Full).map(|t| t.id.as_str()),
                Some("C")
            );
            a.step_same_kind(true, window, cx);
        });
        assert_eq!(f.doc().active.as_deref(), Some("A"));
        let shown = area.read_with(f.cx, |a, cx| {
            a.doc.read(cx).shown(&Scope::Full).map(|t| t.id.clone())
        });
        assert_eq!(shown.as_deref(), Some("A"));
    }
}

/// Glisser un onglet stationné sur un panneau, au démon réel.
#[cfg(all(test, unix))]
mod drag_daemon_tests {
    use std::time::Duration;

    use gpui::{Modifiers, MouseButton, TestAppContext, point};

    use super::harness::{Harness, frame, init, open_shell, wait};
    use super::*;

    /// A actif, B (un panneau) stationné après 31 s, vues lâchées ; B glissé sur le bord droit du
    /// panneau de A : le démon a A{a|b}, la vue de `b` est rattachée et montre son texte d'avant ;
    /// aucun terminal créé ni tué.
    #[gpui::test]
    fn merging_parked_tab_reattaches(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        shell.update(h.cx, |s, cx| {
            s.link.update(cx, |l, _| l.park_policy.warm = 0)
        });
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        h.ws().update_in(h.cx, |ws, w, cx| ws.new_tab(w, cx));
        let tabs = |h: &mut Harness| {
            h.doc().read_with(h.cx, |d, _| {
                let d = d.doc.as_ref().unwrap();
                let ids: Vec<String> = d.tabs.iter().map(|t| t.id.clone()).collect();
                (ids, d.active.clone())
            })
        };
        wait(&mut h, "B montré", |h| {
            let (ids, active) = tabs(h);
            ids.len() == 2 && active.as_ref() == Some(&ids[1]) && h.panes().len() == 1
        });
        let (ids, _) = tabs(&mut h);
        let (a, b) = (ids[0].clone(), ids[1].clone());
        let (pa, pb) = (h.pane_of(&a), h.pane_of(&b));
        h.ready(&pb);
        h.type_in(&pb, b"echo MARQUE-$((6*7))\r");
        wait(&mut h, "texte de B", |h| {
            h.text(&pb).iter().any(|l| l.contains("MARQUE-42"))
        });
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(a.clone(), w, cx));
        frame(h.cx);
        h.cx.executor().advance_clock(Duration::from_secs(31));
        frame(h.cx);
        let ws = h.ws();
        assert!(
            !ws.read_with(h.cx, |ws, _| ws.views.contains_key(&pb)),
            "B stationné"
        );
        let terminals = |h: &mut Harness| {
            let mut ids: Vec<String> = h.list().into_iter().map(|t| t.terminal_id).collect();
            ids.sort();
            ids
        };
        let before = terminals(&mut h);

        let tab = h.cx.debug_bounds("tab-1").expect("tab-1").center();
        let pane: &'static str = Box::leak(format!("terminal-{pa}").into_boxed_str());
        let target = h.cx.debug_bounds(pane).expect("panneau de A");
        let to = point(target.left() + target.size.width * 0.8, target.center().y);
        h.cx.simulate_mouse_down(tab, MouseButton::Left, Modifiers::default());
        frame(h.cx);
        let past = point(tab.x + px(30.), tab.y);
        h.cx.simulate_mouse_move(past, MouseButton::Left, Modifiers::default());
        h.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        frame(h.cx);
        h.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        wait(&mut h, "A{a|b} écrit", |h| {
            h.stored_doc(layout::MAIN).is_some_and(|d| {
                d.tabs.len() == 1
                    && d.tab(&a)
                        .is_some_and(|t| t.tree.leaf_ids() == [pa.as_str(), &pb])
            })
        });
        wait(&mut h, "vue de b rattachée, texte d'avant", |h| {
            h.ws().read_with(h.cx, |ws, _| ws.views.contains_key(&pb))
                && h.view(&pb).read_with(h.cx, |v, _| v.is_linked())
                && h.text(&pb).iter().any(|l| l.contains("MARQUE-42"))
        });
        assert_eq!(terminals(&mut h), before, "aucun terminal créé ni tué");
    }
}

/// Vues des feuilles (`leaf_views`) : gardées quand leur onglet est caché, retirées à la fermeture.
#[cfg(test)]
mod leaf_view_tests {
    use gpui::TestAppContext;
    use nyris_protocol::v1::response;

    use crate::daemon_link::tests::until;
    use crate::diff::tests::{LEAF, diff_fake, reads, tab, text_patch};

    /// Onglet de diff caché puis remontré : même entité, aucun second `GitDiffFile`.
    #[gpui::test]
    fn leaf_view_kept_while_tab_hidden(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        until(cx, "lu", |cx| t.read_with(cx, |t, _| t.patch.is_some()));
        let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let doc = area.read_with(cx, |a, _| a.doc.clone());
        for shown in ["t-l1", "t-v-1"] {
            doc.update(cx, |d, cx| d.activate(shown, cx));
            cx.run_until_parked();
            let same = area.read_with(cx, |a, _| {
                a.leaf_views.get("v-1").map(|v| v.entity_id()) == Some(t.entity_id())
            });
            assert!(same, "{shown}");
        }
        assert_eq!(reads(&d.fake).len(), 1);
    }

    /// Feuille fermée : son entrée retirée.
    #[gpui::test]
    fn leaf_view_dropped_on_close(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        tab(cx, &d);
        let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let doc = area.read_with(cx, |a, _| a.doc.clone());
        doc.update(cx, |d, cx| d.close_view("v-1", cx));
        until(cx, "retirée", |cx| {
            area.read_with(cx, |a, _| !a.leaf_views.contains_key("v-1"))
        });
    }
}
