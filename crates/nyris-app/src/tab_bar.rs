//! Barre d'onglets d'un espace : le `TabBar` de gpui-component sur les onglets du `SpaceDoc`, son
//! menu (clic droit, Maj-F10, touche menu), le renommage en place et le glisser pour réordonner.
//! La barre ne fait que lire le document : chaque geste passe par `TabArea`, puis `SpaceDoc`.
//!
//! D'après Orca (MIT, commit `aa011193`) : largeurs de `tab-bar/strip/tab-width-rules.ts` (88 à
//! 220 px, les plus larges rétrécissent d'abord), couleurs dans l'ordre de `TabColorPickerRow.tsx`,
//! carte au survol d'un titre coupé (`TabHoverCard.tsx`) après 600 ms
//! (`TabStripTooltipProvider.tsx`), bouton du milieu sans action par défaut à l'appui ni au
//! relâchement (`middle-button-default-guard.ts`), puces des fenêtres d'onglets de la complète
//! (`TabWindowStripChips.tsx`). Valeurs et comportement seulement, code écrit pour Nyris.
//!
//! J6b (spec J6 §5.7, §5.20) : un onglet dont un agent a été relancé après un redémarrage
//! (`AgentState.resumed_at`) prend le style « relancé » de J1 (fond ambre sourd, texte ambre, icône et
//! infobulle « Relancé après le redémarrage du <date> ») jusqu'à ce qu'il soit montré dans cette
//! fenêtre ; le menu d'un onglet d'agent propose « Copier l'identifiant de session ».

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use gpui::{
    Anchor, AnyElement, App, ClipboardItem, Context, DragMoveEvent, Entity, FocusHandle, Hsla,
    InteractiveElement, IntoElement, KeyContext, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    StyleRefinement, Styled, Subscription, TextRun, Window, actions, anchored, deferred, div,
    prelude::*, px, rems,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, ThemeStyled as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::layout::{self, Axis};
use nyris_runtime::tabs::{Side, Tab as DocTab};
use nyris_ui::TAB_TONES;

use crate::agent_badge::{AgentStates, Badge, badge};
use crate::commands::{NewTerminal, OpenQuickCommands};
use crate::space_doc::Scope;
use crate::tab_area::{TabArea, zoomed_leaf};
use crate::tab_drag::{DraggedPane, DraggedTab, Preview, started};
use crate::terminal::close_guard;
use crate::terminal::header::BannerAction;
use crate::terminal::model::sanitize_title;

actions!(tab_bar, [OpenMenu]);

/// Survol d'un onglet au titre tronqué avant sa carte (Orca : `TabStripTooltipProvider.tsx:4`).
pub(crate) const TAB_CARD_DELAY: std::time::Duration = std::time::Duration::from_millis(600);
/// Hauteur de la barre à 100 % (peinte au zoom de l'interface).
pub(crate) const BAR_HEIGHT: f32 = 32.;
/// Largeur d'un onglet : jamais moins (la barre défile au-delà), jamais plus. Ces largeurs et
/// `CHROME` valent à 100 % : multipliées par le zoom de l'interface, comme le titre qu'elles bordent.
const MIN_WIDTH: f32 = 88.;
const MAX_WIDTH: f32 = 220.;
/// Autour du titre : marges intérieures, pastille ✕, écart.
const CHROME: f32 = 24. + 20. + 4.;
/// Pastille d'agent : point de 6 px et son écart ; icône du motif en plus.
const BADGE_WIDTH: f32 = 10.;
const ICON_WIDTH: f32 = 14.;

/// Ton de la couleur `name` pour le thème courant.
fn tone(name: &str, cx: &App) -> Option<Hsla> {
    let (.., dark, light) = TAB_TONES.iter().find(|c| c.0 == name)?;
    let hex = if cx.theme().mode.is_dark() {
        dark
    } else {
        light
    };
    let [r, g, b] = nyris_ui::contrast::parse_hex(hex)?;
    Some(gpui::rgb(u32::from_be_bytes([0, r, g, b])).into())
}

/// État de la barre d'un `TabArea`.
pub(crate) struct BarState {
    pub(crate) menu: Option<Menu>,
    /// Onglet renommé en place, et son champ.
    pub(crate) renaming: Option<(String, Entity<InputState>)>,
    /// Défilement des onglets (un enfant par onglet).
    pub(crate) scroll: ScrollHandle,
    /// Entrée et perte de focus du champ de renommage.
    pub(crate) rename_events: Option<Subscription>,
    /// Titre affiché proposé dans le champ quand l'onglet n'en a pas de choisi : rendu tel quel,
    /// rien n'est choisi.
    pub(crate) unchanged: String,
    /// Onglets où la dernière sonde (carte ouverte, focus entré dans la barre) a trouvé une
    /// commande en cours : la carte et le libellé lu le disent, souris ou clavier.
    pub(crate) busy: HashSet<String>,
    /// Largeur mise en forme de chaque titre, pour la police et la taille où elle l'a été : un titre
    /// est mis en forme une fois, pas à chaque image (200 onglets).
    widths: RefCell<Widths>,
    /// Terminaux relancés déjà montrés dans cette fenêtre (onglet actif), avec la marque
    /// `resumed_at` vue : une nouvelle reprise rallume le style. Noté au rendu de la barre.
    seen_resumed: RefCell<HashMap<String, i64>>,
}

/// Cache des largeurs de titre : police et taille de la mesure, puis largeur du texte seul par titre
/// (les marges suivent le zoom, hors du cache).
#[derive(Default)]
struct Widths {
    font: Option<(gpui::Font, gpui::Pixels)>,
    by_title: HashMap<String, f32>,
}

impl BarState {
    pub(crate) fn new() -> Self {
        Self {
            menu: None,
            renaming: None,
            scroll: ScrollHandle::new(),
            rename_events: None,
            unchanged: String::new(),
            busy: HashSet::new(),
            widths: RefCell::default(),
            seen_resumed: RefCell::default(),
        }
    }
}

/// Menu de l'onglet `tab` : son niveau, ses entrées, un focus par entrée, et le focus d'avant,
/// rendu à la fermeture.
pub(crate) struct Menu {
    tab: String,
    level: MenuLevel,
    items: Vec<Item>,
    focus: Vec<FocusHandle>,
    back: Option<FocusHandle>,
}

/// Niveau du menu d'un onglet. Le menu maison n'a pas de sous-menu : un niveau en remplace le
/// contenu ; ← ou Échap remonte d'un niveau.
#[derive(Clone, PartialEq)]
pub(crate) enum MenuLevel {
    Root,
    /// « Déplacer vers un split › » : les autres onglets, par leur titre.
    Tabs,
    /// Les côtés de l'onglet choisi.
    Sides(String),
    /// « Déplacer vers la fenêtre › » : la fenêtre principale et les autres fenêtres d'onglets de
    /// l'espace.
    Windows,
}

/// Entrées du menu d'un onglet.
#[derive(Clone, PartialEq)]
pub(crate) enum Item {
    Rename,
    /// Vrai : l'onglet est épinglé (« Désépingler »).
    Pin(bool),
    Color(Option<&'static str>),
    Close,
    CloseOthers,
    CloseRight,
    SplitRight,
    SplitDown,
    /// « Déplacer vers un split › » : niveau `Tabs`.
    MoveToSplit,
    /// Onglet visé (niveau `Tabs`) : son identifiant, son titre.
    ToTab(String, String),
    /// Côté de l'onglet visé (niveau `Sides`).
    Side(Side),
    /// « Déplacer vers une nouvelle fenêtre » : une fenêtre d'onglets.
    MoveToNewWindow,
    /// « Déplacer vers la fenêtre › » : niveau `Windows`.
    MoveToWindow,
    /// Fenêtre visée (niveau `Windows`) : son identifiant (vide : la fenêtre principale), son titre.
    ToWindow(String, String),
    /// Fenêtre d'onglets : « Revenir à la fenêtre principale ».
    ReturnToMain,
    CopyId,
    /// « Copier l'identifiant de session » d'un onglet d'agent : la session.
    CopySession(String),
    /// Bouton du bandeau d'agent du panneau actif (J6b, au clavier) : le terminal, l'action.
    Banner(String, BannerAction),
}

impl Item {
    fn label(&self) -> &str {
        match self {
            Item::Rename => "Renommer",
            Item::Pin(false) => "Épingler",
            Item::Pin(true) => "Désépingler",
            Item::Color(None) => "Aucune",
            Item::Color(Some(name)) => TAB_TONES
                .iter()
                .find(|c| c.0 == *name)
                .map_or(name, |c| c.1),
            Item::Close => "Fermer",
            Item::CloseOthers => "Fermer les autres",
            Item::CloseRight => "Fermer à droite",
            Item::SplitRight => "Scinder à droite",
            Item::SplitDown => "Scinder en bas",
            Item::MoveToSplit => "Déplacer vers un split ›",
            Item::ToTab(_, title) => title,
            Item::Side(Side::Right) => "À droite",
            Item::Side(Side::Bottom) => "En bas",
            Item::Side(Side::Left) => "À gauche",
            Item::Side(Side::Top) => "En haut",
            Item::MoveToNewWindow => "Déplacer vers une nouvelle fenêtre",
            Item::MoveToWindow => "Déplacer vers la fenêtre ›",
            Item::ToWindow(_, title) => title,
            Item::ReturnToMain => "Revenir à la fenêtre principale",
            Item::CopyId => "Copier l'identifiant",
            Item::CopySession(_) => "Copier l'identifiant de session",
            Item::Banner(_, BannerAction::Retry) => "Réessayer",
            Item::Banner(_, BannerAction::LaunchNow) => "Lancer quand même",
            Item::Banner(_, BannerAction::Dismiss) => "Fermer le bandeau",
        }
    }

    /// Sélecteur des tests : `tab-color-green`, `tab-split-<onglet>`, `tab-menu-Renommer`…
    fn selector(&self) -> String {
        match self {
            Item::Color(c) => format!("tab-color-{}", c.unwrap_or("none")),
            Item::ToTab(tab, _) => format!("tab-split-{tab}"),
            Item::ToWindow(w, _) => format!("tab-window-{}", if w.is_empty() { "main" } else { w }),
            other => format!("tab-menu-{}", other.label()),
        }
    }
}

/// Largeurs des onglets dans `available` : chacun à sa largeur naturelle bornée à 88–220 px (au
/// zoom `zoom`) ; à l'étroit, les plus larges rétrécissent d'abord (parts égales plafonnées au
/// contenu), jamais sous 88 px : la barre défile au-delà.
pub(crate) fn tab_widths(natural: &[f32], available: f32, zoom: f32) -> Vec<f32> {
    let (min, max) = (MIN_WIDTH * zoom, MAX_WIDTH * zoom);
    let widths: Vec<f32> = natural.iter().map(|w| w.clamp(min, max)).collect();
    let mut sorted = widths.clone();
    sorted.sort_by(f32::total_cmp);
    let mut rest = available;
    let mut cap = max;
    for (i, &w) in sorted.iter().enumerate() {
        let left = (sorted.len() - i) as f32;
        if w * left > rest {
            cap = rest / left;
            break;
        }
        rest -= w;
    }
    widths.iter().map(|w| w.min(cap).max(min)).collect()
}

/// Session de l'agent de l'onglet `tab` : celle de son panneau actif, sinon du premier panneau qui
/// en a une ; aucune sans agent ou sans session connue.
fn session_of(tab: &DocTab, cx: &App) -> Option<String> {
    let states = AgentStates::global(cx)?;
    let states = states.read(cx);
    tab.tree
        .active()
        .into_iter()
        .chain(tab.tree.leaf_ids())
        .filter_map(|id| states.get(id))
        .find(|s| !s.agent.is_empty() && !s.session_id.is_empty())
        .map(|s| s.session_id.clone())
}

/// Boutons du bandeau d'agent du panneau actif de `tab`, en entrées du menu : le menu s'ouvre au
/// clavier (`OpenMenu`), le bandeau du terminal non (le terminal garde Tab).
fn banner_items(tab: &DocTab, cx: &App) -> Vec<Item> {
    let Some(id) = tab.tree.active() else {
        return Vec::new();
    };
    let Some(states) = AgentStates::global(cx) else {
        return Vec::new();
    };
    let Some(kind) = states.read(cx).banner(id).map(|b| b.kind()) else {
        return Vec::new();
    };
    crate::terminal::header::banner_buttons(kind)
        .into_iter()
        .map(|(.., action)| Item::Banner(id.to_owned(), action))
        .collect()
}

/// « 28/12/2026 à 14:05 » de l'instant `ms` (ms Unix), à l'heure locale décalée de `offset` secondes ;
/// décalage inconnu : « … UTC ».
fn short_date(ms: i64, offset: Option<i64>) -> String {
    let (y, m, d, h, min) = crate::graph::civil(ms.div_euclid(1000) + offset.unwrap_or(0));
    let utc = if offset.is_some() { "" } else { " UTC" };
    format!("{d:02}/{m:02}/{y:04} à {h:02}:{min:02}{utc}")
}

/// Infobulle du style « relancé » : « Relancé après le redémarrage du 28/12/2026 à 14:05 ».
fn resumed_tip(ms: i64) -> String {
    let offset = nyris_runtime::clock::utc_offset(ms.div_euclid(1000));
    format!("Relancé après le redémarrage du {}", short_date(ms, offset))
}

/// Libellé lu de l'onglet : « Serveur, épinglé, non lu, 2 panneaux, dossier /code/api, commande en
/// cours, panneau agrandi » (le nombre de panneaux à partir de deux). Tout ce que montre sa carte y
/// est aussi (spec §5.14).
fn bar_label(t: &Shown) -> String {
    let mut label = t.title.clone();
    if let Some(agent) = &t.agent {
        label.push_str(", ");
        label.push_str(&agent.label);
    }
    if let Some(at) = t.resumed {
        label.push_str(", ");
        label.push_str(&resumed_tip(at).replacen('R', "r", 1));
    }
    if let Some(banner) = &t.banner {
        label.push_str(", ");
        label.push_str(banner);
    }
    if t.pinned {
        label.push_str(", épinglé");
    }
    if t.unread {
        label.push_str(", non lu");
    }
    if t.panes >= 2 {
        label.push_str(&format!(", {} panneaux", t.panes));
    }
    if let Some(folder) = &t.folder {
        label.push_str(&format!(", dossier {folder}"));
    }
    if t.busy {
        label.push_str(", commande en cours");
    }
    if t.zoomed {
        label.push_str(", panneau agrandi");
    }
    label
}

impl TabArea {
    /// Menu de l'onglet `tab`, ancré sous lui ; focus sur sa première entrée, ou sur la couleur de
    /// l'onglet si `colors` (« Couleur de l'onglet… »).
    pub(crate) fn open_menu(
        &mut self,
        tab: String,
        colors: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let doc = self.doc.read(cx).doc.as_ref();
        let color = doc.and_then(|d| d.tab(&tab)).and_then(|t| t.color);
        self.show_menu(
            tab,
            MenuLevel::Root,
            |items| match colors {
                true => items.iter().position(|i| *i == Item::Color(color)),
                false => None,
            },
            window,
            cx,
        );
    }

    /// « Déplacer l'onglet vers un split… » : menu de `tab` au niveau des autres onglets ; rien
    /// sous deux onglets.
    pub(crate) fn open_split_menu(
        &mut self,
        tab: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_menu(tab, MenuLevel::Tabs, |_| None, window, cx);
    }

    /// Fenêtres où `tab` peut aller (niveau `Windows`) : la fenêtre principale (une fenêtre
    /// complète montre l'espace) depuis une fenêtre d'onglets, puis les autres fenêtres d'onglets
    /// de l'espace, par le titre de leur onglet montré.
    fn window_items(&self, cx: &App) -> Vec<Item> {
        let doc = self.doc.read(cx);
        let mut items = Vec::new();
        let space = layout::layout_workspace_id(&doc.name).unwrap_or_default();
        let main = crate::daemon_link::Link::global(cx)
            .is_some_and(|l| l.read(cx).window_showing(space).is_some());
        if main && self.scope != Scope::Full {
            items.push(Item::ToWindow(String::new(), "Fenêtre principale".into()));
        }
        let titles = doc.tab_titles();
        let mut others: Vec<&String> = doc
            .windows
            .keys()
            .filter(|w| self.scope.window() != Some(w.as_str()))
            .collect();
        others.sort();
        for w in others {
            let title = doc
                .shown(&Scope::Window(w.clone()))
                .and_then(|t| {
                    let at = doc.doc.as_ref()?.tabs.iter().position(|x| x.id == t.id)?;
                    titles.get(at).cloned()
                })
                .unwrap_or_else(|| "Fenêtre d'onglets".into());
            items.push(Item::ToWindow(w.clone(), title));
        }
        items
    }

    /// Entrées du niveau `level` du menu de `tab` ; `None` s'il n'existe plus ou n'est pas de la
    /// portée.
    pub(crate) fn menu_items(&self, tab: &str, level: &MenuLevel, cx: &App) -> Option<Vec<Item>> {
        let doc = self.doc.read(cx);
        let tabs = doc.tabs_in(&self.scope);
        let at = tabs.iter().position(|t| t.id == tab)?;
        let items = match level {
            MenuLevel::Root => {
                let this = tabs[at];
                let mut items = vec![Item::Rename, Item::Pin(this.pinned), Item::Color(None)];
                items.extend(TAB_TONES.iter().map(|c| Item::Color(Some(c.0))));
                items.push(Item::Close);
                if tabs.iter().any(|t| t.id != tab && !t.pinned) {
                    items.push(Item::CloseOthers);
                }
                if tabs[at + 1..].iter().any(|t| !t.pinned) {
                    items.push(Item::CloseRight);
                }
                items.extend([Item::SplitRight, Item::SplitDown]);
                if tabs.len() > 1 {
                    items.push(Item::MoveToSplit);
                }
                if !self.full_last(cx) {
                    items.push(Item::MoveToNewWindow);
                    if !self.window_items(cx).is_empty() {
                        items.push(Item::MoveToWindow);
                    }
                }
                if self.scope != Scope::Full {
                    items.push(Item::ReturnToMain);
                }
                items.push(Item::CopyId);
                items.extend(session_of(this, cx).map(Item::CopySession));
                items.extend(banner_items(this, cx));
                items
            }
            MenuLevel::Tabs => {
                let titles = doc.tab_titles();
                let d = doc.doc.as_ref()?;
                tabs.iter()
                    .filter(|t| t.id != tab)
                    .map(|t| {
                        let at = d.tabs.iter().position(|x| x.id == t.id);
                        let title = at.and_then(|at| titles.get(at)).cloned();
                        Item::ToTab(t.id.clone(), title.unwrap_or_default())
                    })
                    .collect()
            }
            MenuLevel::Sides(_) => [Side::Right, Side::Bottom, Side::Left, Side::Top]
                .map(Item::Side)
                .into(),
            MenuLevel::Windows => self.window_items(cx),
        };
        Some(items)
    }

    /// Menu de `tab` montré au niveau `level` (ouvert, ou son contenu remplacé : le focus d'avant
    /// est gardé) ; focus sur l'entrée que `first` choisit, sinon la première. Niveau vide : rien.
    fn show_menu(
        &mut self,
        tab: String,
        level: MenuLevel,
        first: impl FnOnce(&[Item]) -> Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(items) = self.menu_items(&tab, &level, cx).filter(|i| !i.is_empty()) else {
            return;
        };
        let first = first(&items).unwrap_or(0);
        self.bar.renaming = None;
        self.bar.rename_events = None;
        let focus: Vec<FocusHandle> = items.iter().map(|_| cx.focus_handle()).collect();
        let back = match self.bar.menu.take() {
            Some(menu) => menu.back,
            None => window.focused(cx),
        };
        window.focus(&focus[first], cx);
        self.bar.menu = Some(Menu {
            tab,
            level,
            items,
            focus,
            back,
        });
        cx.notify();
    }

    /// ← ou Échap : le niveau d'avant, l'entrée qui y a mené focalisée ; à la racine, Échap ferme.
    fn menu_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &self.bar.menu else {
            return;
        };
        let (tab, level) = (menu.tab.clone(), menu.level.clone());
        match level {
            MenuLevel::Root => self.close_menu(window, cx),
            MenuLevel::Tabs => self.show_menu(
                tab,
                MenuLevel::Root,
                |items| items.iter().position(|i| *i == Item::MoveToSplit),
                window,
                cx,
            ),
            MenuLevel::Windows => self.show_menu(
                tab,
                MenuLevel::Root,
                |items| items.iter().position(|i| *i == Item::MoveToWindow),
                window,
                cx,
            ),
            MenuLevel::Sides(into) => self.show_menu(
                tab,
                MenuLevel::Tabs,
                |items| {
                    items
                        .iter()
                        .position(|i| matches!(i, Item::ToTab(t, _) if *t == into))
                },
                window,
                cx,
            ),
        }
    }

    /// Onglet `from` fondu au côté `side` de la feuille active de `into` (menu) : une écriture,
    /// `into` montré, son panneau actif focalisé.
    fn merge_from_menu(
        &mut self,
        from: String,
        into: String,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self
            .doc
            .read(cx)
            .doc
            .as_ref()
            .and_then(|d| d.tab(&into))
            .and_then(|t| {
                t.tree
                    .active_leaf()
                    .or_else(|| t.tree.leaf_ids().first().copied())
            })
            .map(str::to_owned);
        let Some(target) = target else {
            return;
        };
        if self
            .doc
            .update(cx, |doc, cx| doc.merge_tab(&from, &into, &target, side, cx))
        {
            self.sync(window, cx);
            self.focus_active(window, cx);
        }
    }

    /// Carte de l'onglet `tab` ouverte : il est sondé (`probe_tabs`).
    fn card_changed(&mut self, tab: String, open: bool, cx: &mut Context<Self>) {
        if open {
            self.probe_tabs(vec![tab], cx);
        }
    }

    /// Focus entré dans la barre (F6, clic) : tous les onglets de l'espace montré sont sondés, le
    /// libellé lu de chacun dit s'il a une commande en cours.
    pub(crate) fn probe_bar(&mut self, cx: &mut Context<Self>) {
        if self.away || self.parked || !self.show_bar(cx) {
            return;
        }
        let tabs = self.tab_ids_in_scope(cx);
        self.probe_tabs(tabs, cx);
    }

    /// Panneaux vivants des onglets `tabs` sondés (`close_guard`) : un « occupé » les marque
    /// `bar.busy` (« Commande en cours »), sinon la marque s'efface.
    /// ponytail: la marque date de la dernière sonde (survol, focus entré dans la barre) ; un suivi
    /// en continu demanderait un état « occupé » poussé par le démon.
    fn probe_tabs(&mut self, tabs: Vec<String>, cx: &mut Context<Self>) {
        let Some(conn) = self.connection(cx) else {
            return;
        };
        let doc = self.doc.read(cx);
        let exited = |id: &str| doc.list.iter().any(|t| t.terminal_id == id && t.exited);
        let probes: Vec<(String, Vec<_>)> = tabs
            .into_iter()
            .map(|tab| {
                let probes = doc
                    .doc
                    .as_ref()
                    .and_then(|d| d.tab(&tab))
                    .map(|t| t.tree.panes())
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|p| !exited(p))
                    .map(|p| close_guard::probe(conn.clone(), p.to_owned(), cx))
                    .collect();
                (tab, probes)
            })
            .collect();
        cx.spawn(async move |this, cx| {
            let mut found = Vec::new();
            for (tab, probes) in probes {
                let mut busy = false;
                for probe in probes {
                    busy |= probe.await.0 == v1::ProbeState::Busy;
                }
                found.push((tab, busy));
            }
            this.update(cx, |area, cx| {
                let before = area.bar.busy.clone();
                for (tab, busy) in found {
                    match busy {
                        true => area.bar.busy.insert(tab),
                        false => area.bar.busy.remove(&tab),
                    };
                }
                let doc = area.doc.read(cx).doc.as_ref();
                area.bar
                    .busy
                    .retain(|t| doc.is_some_and(|d| d.tab(t).is_some()));
                if area.bar.busy != before {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Ferme le menu ; le focus revient où il était s'il était dans le menu (Échap, entrée choisie).
    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.bar.menu.take()
            && menu.focus.iter().any(|f| f.is_focused(window))
        {
            match menu.back {
                Some(back) => window.focus(&back, cx),
                None => {
                    self.focus_active(window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Entrée `i` du menu, sur son onglet ; « Déplacer vers un split › » et un onglet visé ouvrent
    /// le niveau suivant.
    fn run_item(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((tab, level, item)) = self
            .bar
            .menu
            .as_ref()
            .and_then(|m| Some((m.tab.clone(), m.level.clone(), m.items.get(i)?.clone())))
        else {
            return;
        };
        match item {
            Item::MoveToSplit => return self.show_menu(tab, MenuLevel::Tabs, |_| None, window, cx),
            Item::MoveToWindow => {
                return self.show_menu(tab, MenuLevel::Windows, |_| None, window, cx);
            }
            Item::ToTab(into, _) => {
                return self.show_menu(tab, MenuLevel::Sides(into), |_| None, window, cx);
            }
            _ => {}
        }
        self.close_menu(window, cx);
        match item {
            Item::Rename => self.rename_tab(tab, window, cx),
            Item::Pin(_) => self.toggle_pin(tab, cx),
            Item::Color(color) => self.set_color(tab, color, cx),
            Item::Close => self.close_tab(tab, window, cx),
            Item::CloseOthers => self.close_others(tab, window, cx),
            Item::CloseRight => self.close_to_right(tab, window, cx),
            Item::SplitRight | Item::SplitDown => {
                self.activate(tab, window, cx);
                let axis = if item == Item::SplitRight {
                    Axis::H
                } else {
                    Axis::V
                };
                self.new_terminal(axis, cx);
            }
            Item::Side(side) => {
                if let MenuLevel::Sides(into) = level {
                    self.merge_from_menu(tab, into, side, window, cx);
                }
            }
            Item::MoveToNewWindow => self.move_to_new_window(tab, cx),
            Item::ToWindow(to, _) => self.move_to_window(tab, to, cx),
            Item::ReturnToMain => self.move_to_window(tab, String::new(), cx),
            Item::MoveToSplit | Item::ToTab(..) | Item::MoveToWindow => {}
            Item::CopyId => cx.write_to_clipboard(ClipboardItem::new_string(tab)),
            Item::CopySession(session) => cx.write_to_clipboard(ClipboardItem::new_string(session)),
            Item::Banner(id, action) => self.banner_action(&id, action, cx),
        }
    }

    /// Espace de la zone (`""` : « Hors projet »).
    pub(crate) fn space(&self, cx: &App) -> String {
        layout::layout_workspace_id(&self.doc.read(cx).name)
            .unwrap_or_default()
            .to_owned()
    }

    /// Le dernier onglet de la fenêtre complète y reste (menu, commande, arrachement) : jamais
    /// d'écran vide.
    pub(crate) fn full_last(&self, cx: &App) -> bool {
        self.scope == Scope::Full && self.doc.read(cx).tabs_in(&Scope::Full).len() < 2
    }

    /// « Déplacer vers une nouvelle fenêtre » : `tab` dans une fenêtre d'onglets, à côté de
    /// celle-ci.
    /// Dernier onglet de la complète : rien (jamais d'écran vide).
    pub(crate) fn move_to_new_window(&mut self, tab: String, cx: &mut Context<Self>) {
        if self.full_last(cx) {
            return;
        }
        let space = self.space(cx);
        crate::windows::open_tab_window(&space, &tab, None, None, cx).detach();
    }

    /// « Revenir à la fenêtre principale » (commande) : l'onglet montré d'une fenêtre d'onglets ;
    /// rien ailleurs.
    pub(crate) fn return_to_main(&mut self, cx: &mut Context<Self>) {
        if self.scope == Scope::Full {
            return;
        }
        let Some(tab) = self.shown_id(cx) else {
            return;
        };
        self.move_to_window(tab, String::new(), cx);
    }

    /// `tab` vers la fenêtre `to` (vide : la principale), mise au premier plan. Vers la principale
    /// sans complète sur l'espace : une neuve s'ouvre dessus, `tab` y est l'actif (décision 28).
    pub(crate) fn move_to_window(&mut self, tab: String, to: String, cx: &mut Context<Self>) {
        let window = (!to.is_empty()).then_some(to.as_str());
        if self
            .doc
            .update(cx, |doc, cx| doc.set_window(&tab, window, cx))
        {
            let space = self.space(cx);
            cx.defer(move |cx| {
                if crate::windows::reveal(&space, Some(&tab), cx) || !to.is_empty() {
                    return;
                }
                let full = crate::windows::full_window_of(&space, cx);
                cx.spawn(async move |cx| {
                    if let Some(handle) = full.await {
                        cx.update(|cx| crate::windows::activate(handle, cx));
                    }
                })
                .detach();
            });
        }
    }

    /// Clavier du menu : ↑/↓, ←/→ et Tab passent d'une entrée à l'autre (en boucle), Début/Fin aux
    /// bouts, Entrée ou Espace lance l'entrée focalisée, Échap ferme. Sous la racine, ← et Échap
    /// remontent d'un niveau.
    fn menu_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &self.bar.menu else {
            return;
        };
        let len = menu.focus.len();
        let at = menu.focus.iter().position(|f| f.is_focused(window));
        let nested = menu.level != MenuLevel::Root;
        let shift = e.keystroke.modifiers.shift;
        let to = match (e.keystroke.key.as_str(), at) {
            ("escape", _) => {
                cx.stop_propagation();
                return self.menu_up(window, cx);
            }
            ("left", _) if nested => {
                cx.stop_propagation();
                return self.menu_up(window, cx);
            }
            ("enter" | "space", Some(i)) => {
                cx.stop_propagation();
                return self.run_item(i, window, cx);
            }
            ("down" | "right", _) | ("tab", _) if !shift => at.map_or(0, |i| (i + 1) % len),
            ("up" | "left", _) | ("tab", _) => at.map_or(len - 1, |i| (i + len - 1) % len),
            ("home", _) => 0,
            ("end", _) => len - 1,
            _ => return,
        };
        cx.stop_propagation();
        window.focus(&menu.focus[to], cx);
        cx.notify();
    }
}

/// Un onglet tel que la barre le montre.
struct Shown {
    id: String,
    title: String,
    pinned: bool,
    unread: bool,
    color: Option<&'static str>,
    panes: usize,
    /// Dossier courant de son panneau actif.
    folder: Option<String>,
    /// La dernière sonde y a trouvé une commande en cours.
    busy: bool,
    /// Un panneau y est agrandi (et montré seul).
    zoomed: bool,
    /// Titre coupé : la carte au survol le montre en entier.
    truncated: bool,
    /// Pastille de l'agent le plus urgent de ses panneaux (J6a).
    agent: Option<Badge>,
    /// Un agent de ses panneaux a été relancé (`resumed_at`, ms) et l'onglet n'a pas été montré
    /// depuis : style « relancé » (J6b).
    resumed: Option<i64>,
    /// Texte du bandeau d'agent d'un de ses panneaux (le panneau actif d'abord), lu avec l'onglet.
    banner: Option<String>,
}

/// Largeur naturelle de chaque titre (texte mesuré, plus les marges et la pastille ✕). Mise en
/// forme seulement pour un titre neuf, ou quand la police ou la taille change (la taille suit le
/// zoom de l'interface, `zoom`, qui multiplie aussi les marges).
fn natural_widths(
    titles: &[&str],
    cache: &RefCell<Widths>,
    zoom: f32,
    window: &mut Window,
) -> Vec<f32> {
    let font = window.text_style().font();
    let size = rems(0.875).to_pixels(window.rem_size());
    let mut cache = cache.borrow_mut();
    let measured = Some((font.clone(), size));
    if cache.font != measured {
        cache.font = measured;
        cache.by_title.clear();
    }
    // Hors du cache : le zoom change les marges sans changer forcément la taille du texte.
    let chrome = CHROME * zoom;
    // Titres disparus oubliés, sans tout parcourir à chaque image.
    if cache.by_title.len() > 2 * titles.len() + 16 {
        let shown: HashSet<&str> = titles.iter().copied().collect();
        cache.by_title.retain(|t, _| shown.contains(t.as_str()));
    }
    titles
        .iter()
        .map(|&title| {
            if let Some(&w) = cache.by_title.get(title) {
                return w + chrome;
            }
            let run = TextRun {
                len: title.len(),
                font: font.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(
                SharedString::from(title.to_string()),
                size,
                &[run],
                None,
            );
            let w = f32::from(line.width);
            cache.by_title.insert(title.to_owned(), w);
            w + chrome
        })
        .collect()
}

/// La barre de `area` : onglets (32 px), « + » et ▾, menu ouvert. Contexte `TabBar` ; région F6
/// « Onglets ».
pub(crate) fn render_bar(
    area: &TabArea,
    window: &mut Window,
    cx: &mut Context<TabArea>,
) -> AnyElement {
    let (chips, chip_focus) = chips(area, window, cx);
    let doc = area.doc.read(cx);
    let Some(d) = doc.doc.as_ref() else {
        return div().into_any_element();
    };
    // Le document entier d'abord (titres dédupliqués sur lui, même longueur), puis la portée.
    let titles = doc.tab_titles();
    let agents = AgentStates::global(cx);
    let agents = agents.as_ref().map(|a| a.read(cx));
    let tokens = nyris_ui::tokens(cx);
    let shown = doc.shown(&area.scope).map(|t| t.id.clone());
    // L'onglet montré : ses agents relancés sont vus (dans cette fenêtre, en mémoire).
    let mut seen = area.bar.seen_resumed.borrow_mut();
    // Élagué : terminal oublié ou marque effacée par le démon.
    seen.retain(|id, _| {
        agents
            .and_then(|a| a.get(id))
            .is_some_and(|s| s.resumed_at != 0)
    });
    if let (Some(a), Some(tab)) = (agents, shown.as_ref().and_then(|id| d.tab(id))) {
        for leaf in tab.tree.leaf_ids() {
            if let Some(at) = a.get(leaf).map(|s| s.resumed_at).filter(|at| *at != 0) {
                seen.insert(leaf.to_owned(), at);
            }
        }
    }
    let resumed = |t: &DocTab| {
        let a = agents?;
        t.tree
            .leaf_ids()
            .into_iter()
            .filter_map(|id| {
                let at = a.get(id)?.resumed_at;
                (at != 0 && seen.get(id) != Some(&at)).then_some(at)
            })
            .max()
    };
    let tabs: Vec<Shown> = d
        .tabs
        .iter()
        .zip(titles)
        .filter(|(t, _)| doc.scope_of(&t.id) == area.scope)
        .map(|(t, title)| Shown {
            id: t.id.clone(),
            title,
            pinned: t.pinned,
            unread: t.unread,
            color: t.color,
            panes: t.tree.leaf_ids().len(),
            folder: t
                .tree
                .active()
                .and_then(|p| doc.infos.get(p))
                .map(|i| sanitize_title(&i.cwd))
                .filter(|c| !c.is_empty()),
            busy: area.bar.busy.contains(&t.id),
            zoomed: zoomed_leaf(t).is_some(),
            truncated: false,
            agent: agents
                .and_then(|a| a.most_urgent(t.tree.leaf_ids()))
                .and_then(|s| badge(s, tokens)),
            resumed: resumed(t),
            banner: agents.and_then(|a| {
                let leaves = t.tree.leaf_ids();
                t.tree
                    .active()
                    .into_iter()
                    .chain(leaves.iter().copied())
                    .find_map(|id| a.banner(id))
                    .map(|b| crate::terminal::hyperlink::display(&b.text))
                    .filter(|text| !text.is_empty())
            }),
        })
        .collect();
    drop(seen);
    let selected = tabs
        .iter()
        .position(|t| shown.as_ref() == Some(&t.id))
        .unwrap_or(0);
    let titles: Vec<&str> = tabs.iter().map(|t| t.title.as_str()).collect();
    // Épingle et pastille non lu prennent aussi leur place.
    let zoom = nyris_ui::zoom::ui_zoom(cx);
    let natural: Vec<f32> = natural_widths(&titles, &area.bar.widths, zoom, window)
        .into_iter()
        .zip(&tabs)
        .map(|(w, t)| {
            let agent = match &t.agent {
                Some(Badge { icon: Some(_), .. }) => BADGE_WIDTH + ICON_WIDTH,
                Some(_) => BADGE_WIDTH,
                None => 0.,
            };
            let resumed = if t.resumed.is_some() { ICON_WIDTH } else { 0. };
            let unread = if t.unread { 10. } else { 0. };
            w + zoom * (if t.pinned { 16. } else { 0. } + unread + agent + resumed)
        })
        .collect();
    // Viewport de la dernière image ; aucune encore : largeurs naturelles, bornées.
    let available = f32::from(area.bar.scroll.bounds().size.width);
    let widths = tab_widths(
        &natural,
        if available > 0. { available } else { f32::MAX },
        zoom,
    );
    let ring = cx.theme().ring;
    let ids: Vec<String> = tabs.iter().map(|t| t.id.clone()).collect();
    let last = ids.last().cloned();
    let mut children = Vec::with_capacity(tabs.len());
    for (ix, ((mut t, w), natural)) in tabs.into_iter().zip(widths).zip(natural).enumerate() {
        t.truncated = natural > w + 0.5;
        children.push(tab(area, t, ix, ix == selected, w, ring, cx));
    }
    let bar = TabBar::new("tab-bar")
        .track_scroll(&area.bar.scroll)
        .max_width(px(MAX_WIDTH * zoom))
        .selected_index(selected)
        .on_click(cx.listener(move |area, ix: &usize, window, cx| {
            if let Some(id) = ids.get(*ix) {
                area.activate(id.clone(), window, cx);
            }
        }))
        .children(children)
        .suffix(
            h_flex()
                .flex_shrink_0()
                .px_1()
                .gap_0p5()
                .children(chips)
                .child(
                    Button::new("tab-new")
                        .debug_selector(|| "tab-new".into())
                        .icon(IconName::Plus)
                        .accessibility_label("Nouvel onglet")
                        .ghost()
                        .xsmall()
                        .on_click(cx.listener(|area, _, window, cx| area.new_tab(window, cx))),
                )
                .child(
                    Button::new("tab-new-more")
                        .debug_selector(|| "tab-new-more".into())
                        .icon(IconName::ChevronDown)
                        .accessibility_label("Nouveau…")
                        .ghost()
                        .xsmall()
                        .dropdown_menu({
                            let area = cx.weak_entity();
                            move |menu, _, cx| {
                                let menu = menu
                                    .menu("Nouvel onglet", Box::new(NewTerminal))
                                    .menu("Commandes rapides…", Box::new(OpenQuickCommands));
                                // J6b : un élément par agent installé et activé, « Nouvel agent… ».
                                crate::agents::menu::extend(menu, area.clone(), cx)
                            }
                        }),
                ),
        );
    // → sur le dernier onglet : la première puce (le `TabBar` reboucle sinon).
    let first_chip = chip_focus.first().cloned();
    div()
        .id("tab-bar-region")
        .debug_selector(|| "tab-bar-region".into())
        .key_context("TabBar")
        .capture_key_down(move |e: &KeyDownEvent, window, cx| {
            let on_last = last.as_ref().is_some_and(|last| {
                window
                    .context_stack()
                    .iter()
                    .any(|c| c.get("tab").is_some_and(|t| t == last))
            });
            if e.keystroke.key == "right"
                && !e.keystroke.modifiers.modified()
                && on_last
                && let Some(chip) = &first_chip
            {
                cx.stop_propagation();
                window.focus(chip, cx);
            }
        })
        .when_some(area.region.as_ref(), |d, region| d.track_focus(region))
        .relative()
        .flex_shrink_0()
        .w_full()
        .h(nyris_ui::zoom::scaled(BAR_HEIGHT, cx))
        .child(bar.h(nyris_ui::zoom::scaled(BAR_HEIGHT, cx)))
        .children(menu_el(area, cx))
        .into_any_element()
}

/// Puces de la fenêtre complète (Orca `TabWindowStripChips.tsx`) : une par fenêtre d'onglets vivante
/// de l'espace, pour l'onglet qu'elle montre. Dans le suffixe de la barre, avant « + » : les rangs
/// des onglets (`on_click`, focus ←/→ du `TabBar`) ne bougent pas. Clic, Entrée : sa fenêtre au
/// premier plan ; clic droit : « Afficher la fenêtre », « Revenir à la fenêtre principale ». ←/→
/// passent d'une puce à l'autre ; ← sur la première rend le focus à la liste d'onglets. Rend les
/// puces et leurs focus.
fn chips(
    area: &TabArea,
    window: &mut Window,
    cx: &mut Context<TabArea>,
) -> (Vec<AnyElement>, Vec<FocusHandle>) {
    let doc = area.doc.read(cx);
    let Some(d) = doc.doc.as_ref().filter(|_| area.scope == Scope::Full) else {
        return (Vec::new(), Vec::new());
    };
    let titles = doc.tab_titles();
    let mut windows: Vec<&String> = doc.windows.keys().collect();
    windows.sort();
    let shown: Vec<(String, String, String)> = windows
        .into_iter()
        .filter_map(|w| {
            let tab = doc.shown(&Scope::Window(w.clone()))?;
            let at = d.tabs.iter().position(|t| t.id == tab.id)?;
            Some((
                w.clone(),
                tab.id.clone(),
                titles.get(at).cloned().unwrap_or_default(),
            ))
        })
        .collect();
    if shown.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let space = area.space(cx);
    let zoom = nyris_ui::zoom::ui_zoom(cx);
    let names: Vec<&str> = shown.iter().map(|(_, _, t)| t.as_str()).collect();
    // L'icône de fenêtre prend la place de la pastille ✕ d'un onglet.
    let natural = natural_widths(&names, &area.bar.widths, zoom, window);
    let widths = tab_widths(&natural, f32::MAX, zoom);
    let focus: Vec<FocusHandle> = shown
        .iter()
        .map(|(w, ..)| {
            let key = SharedString::from(format!("tab-chip-{w}"));
            window
                .use_keyed_state(key, cx, |_, cx| cx.focus_handle())
                .read(cx)
                .clone()
        })
        .collect();
    let height = nyris_ui::zoom::scaled(BAR_HEIGHT, cx);
    let muted = cx.theme().muted_foreground;
    let mut out = Vec::new();
    for (ix, ((_, tab, title), width)) in shown.into_iter().zip(widths).enumerate() {
        let (prev, next) = (
            ix.checked_sub(1).map(|i| focus[i].clone()),
            focus.get(ix + 1).cloned(),
        );
        let (click_space, click_tab) = (space.clone(), tab.clone());
        let (show_space, show_tab) = (space.clone(), tab.clone());
        let back = cx.entity().downgrade();
        let back_tab = tab.clone();
        let chip = div()
            .id(SharedString::from(format!("tab-chip-{ix}")))
            .debug_selector(move || format!("tab-chip-{ix}"))
            .track_focus(&focus[ix].clone().tab_stop(true))
            .role(Role::Button)
            .aria_label(format!("{title}, dans une autre fenêtre"))
            .flex_shrink_0()
            .w(px(width))
            .h(height)
            .px_2()
            .gap_1()
            .flex()
            .items_center()
            .rounded_md()
            .text_sm()
            .text_color(muted)
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().secondary_hover))
            .child(Icon::new(IconName::AppWindow).xsmall())
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(title),
            )
            .on_click(move |_, _, cx| {
                crate::windows::reveal(&click_space, Some(&click_tab), cx);
            })
            .on_key_down(move |e: &KeyDownEvent, window, cx| {
                if e.keystroke.modifiers.modified() {
                    return;
                }
                match e.keystroke.key.as_str() {
                    "enter" | "space" => {
                        crate::windows::reveal(&show_space, Some(&show_tab), cx);
                    }
                    "right" => {
                        if let Some(next) = &next {
                            window.focus(next, cx);
                        }
                    }
                    "left" => match &prev {
                        Some(prev) => window.focus(prev, cx),
                        None => window.focus_prev(cx),
                    },
                    _ => return,
                }
                cx.stop_propagation();
            })
            .context_menu({
                let space = space.clone();
                move |menu, _, _| {
                    let (space, tab) = (space.clone(), tab.clone());
                    let (back, back_tab) = (back.clone(), back_tab.clone());
                    menu.item(PopupMenuItem::new("Afficher la fenêtre").on_click(
                        move |_, _, cx| {
                            crate::windows::reveal(&space, Some(&tab), cx);
                        },
                    ))
                    .item(
                        PopupMenuItem::new("Revenir à la fenêtre principale").on_click(
                            move |_, _, cx| {
                                back.update(cx, |area, cx| {
                                    area.doc
                                        .update(cx, |doc, cx| doc.set_window(&back_tab, None, cx));
                                })
                                .ok();
                            },
                        ),
                    )
                }
            });
        out.push(chip.into_any_element());
    }
    (out, focus)
}

/// L'onglet `t`, de rang `ix`, large de `width`.
fn tab(
    area: &TabArea,
    t: Shown,
    ix: usize,
    active: bool,
    width: f32,
    ring: Hsla,
    cx: &mut Context<TabArea>,
) -> Tab {
    // `tab` : lu par `TabArea::bar_target`, l'onglet focalisé dans la barre.
    let mut context = KeyContext::default();
    context.add("BarTab");
    context.set("tab", t.id.clone());
    let group = SharedString::from(format!("tab-{ix}"));
    // Style « relancé » (J1) : fond ambre sourd, texte ambre, icône et infobulle.
    let relaunched = t.resumed.map(|at| {
        let tokens = nyris_ui::tokens(cx);
        (at, tokens.relaunched_bg, tokens.relaunched_fg)
    });
    let label: AnyElement = match &area.bar.renaming {
        // Contexte à lui : les touches de la barre ne visent jamais le champ ; Échap annule.
        Some((id, input)) if *id == t.id => div()
            .flex_1()
            .min_w_0()
            .key_context("TabRename")
            .on_key_down(cx.listener(|area, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    area.end_rename(false, window, cx);
                }
            }))
            .child(Input::new(input).xsmall().aria_label("Titre de l'onglet"))
            .into_any_element(),
        _ => {
            let text = div()
                .debug_selector(move || format!("tab-title-{ix}"))
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .when_some(relaunched, |d, (_, _, fg)| d.text_color(fg))
                .child(t.title.clone());
            if t.truncated {
                card(&t, text, cx)
            } else {
                text.into_any_element()
            }
        }
    };
    let stripe = t.color.and_then(|c| tone(c, cx)).map(|color| {
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(2.))
            .bg(color)
    });
    // Points de 6 px au zoom de l'interface, comme la place réservée à la pastille.
    let dot = nyris_ui::zoom::scaled(6., cx);
    let unread = t.unread.then(|| {
        div()
            .debug_selector(move || format!("tab-unread-{ix}"))
            .flex_shrink_0()
            .size(dot)
            .rounded_full()
            .bg(cx.theme().ring)
    });
    // Point de 6 px à gauche du titre, icône du motif à sa droite ; lus par le libellé de l'onglet.
    // Info-bulle : le libellé de l'état, déjà lu avec celui de l'onglet.
    let agent = t.agent.as_ref().map(|b| {
        let tip = b.label.clone();
        h_flex()
            .id(SharedString::from(format!("tab-agent-{ix}")))
            .debug_selector(move || format!("tab-agent-{ix}"))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .flex_shrink_0()
            .gap_0p5()
            .child(div().size(dot).rounded_full().bg(b.color))
            .children(
                b.icon
                    .map(|icon| Icon::new(icon).xsmall().text_color(b.color)),
            )
    });
    let (resumed_bg, resumed_icon) = match relaunched {
        Some((at, bg, fg)) => {
            let tip = SharedString::from(resumed_tip(at));
            (
                Some(div().absolute().inset_0().bg(bg)),
                Some(
                    div()
                        .id(SharedString::from(format!("tab-resumed-{ix}")))
                        .debug_selector(move || format!("tab-resumed-{ix}"))
                        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                        .flex_shrink_0()
                        .child(Icon::new(IconName::RotateCw).xsmall().text_color(fg)),
                ),
            )
        }
        None => (None, None),
    };
    let close = {
        let id = t.id.clone();
        div()
            .flex_shrink_0()
            .when(!active, |d| {
                d.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.))
            })
            .child(
                Button::new(SharedString::from(format!("tab-close-{ix}")))
                    .debug_selector(move || format!("tab-close-{ix}"))
                    .icon(IconName::X)
                    .accessibility_label("Fermer l'onglet")
                    // Hors de l'ordre de tabulation : la liste d'onglets n'a qu'un arrêt.
                    .tab_stop(false)
                    .ghost()
                    .xsmall()
                    .on_click(cx.listener(move |area, _, window, cx| {
                        cx.stop_propagation();
                        area.close_tab(id.clone(), window, cx);
                    })),
            )
    };
    let (menu_id, middle_id) = (t.id.clone(), t.id.clone());
    let pinned = t.pinned;
    // Dernier appui : origine du glisser, et son rang place le trait de dépôt des autres. Lu au
    // glisser, pas au rendu : il peut partir avant l'image qui suit l'appui.
    let pressed = area.drag.pressed.clone();
    let dragged = DraggedTab { tab: t.id.clone() };
    let (line, pane_line) = (pressed.clone(), pressed.clone());
    let doc = area.doc.clone();
    let title: SharedString = t.title.clone().into();
    let (press_id, hover_tab, hover_pane) = (t.id.clone(), t.id.clone(), t.id.clone());
    Tab::new()
        .aria_label(bar_label(&t))
        .key_context(context)
        .group(group)
        .debug_selector(move || format!("tab-{ix}"))
        .w(px(width))
        .children(resumed_bg)
        .children(stripe)
        .children(unread)
        .children(agent)
        .children(resumed_icon)
        .when(t.pinned, |tab| {
            tab.prefix(
                Icon::new(IconName::Pin)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            )
        })
        .child(label)
        .suffix(close)
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |area, _, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                area.open_menu(menu_id.clone(), false, window, cx);
            }),
        )
        // Le bouton du milieu ne colle rien (Linux) : il ferme l'onglet, sauf épinglé.
        .on_mouse_down(MouseButton::Middle, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_mouse_up(
            MouseButton::Middle,
            cx.listener(move |area, _, window, cx| {
                cx.stop_propagation();
                if !pinned {
                    area.close_tab(middle_id.clone(), window, cx);
                }
            }),
        )
        // Capture : le `Tab` de gpui-base arrête l'appui gauche à la remontée.
        .capture_any_mouse_down(cx.listener(move |area, e: &MouseDownEvent, _, cx| {
            if e.button == MouseButton::Left {
                area.press_tab(press_id.clone(), ix, e.position, cx);
            }
        }))
        .on_drag(dragged, move |_, _, _, cx| {
            let (title, pressed) = (title.clone(), pressed.clone());
            cx.new(|_| Preview { title, pressed })
        })
        .drag_over::<DraggedTab>(move |style, _, window, _| {
            let (from, origin) = line.get();
            if !started(origin, window.mouse_position()) {
                return style;
            }
            // Trait de dépôt ambre, du côté où l'onglet glissé se placera.
            if from < ix {
                style.border_r_2().border_color(ring)
            } else {
                style.border_l_2().border_color(ring)
            }
        })
        .on_drop(cx.listener(move |area, dragged: &DraggedTab, window, cx| {
            if started(area.press_origin(), window.mouse_position()) {
                area.move_tab_to(&dragged.tab, ix, cx);
            }
        }))
        // Panneau lâché sur un onglet : un onglet neuf avant lui (trait ambre à sa gauche). Un
        // panneau d'un autre document (le flottant) n'y vise rien.
        .drag_over::<DraggedPane>(move |style, dragged, window, cx| {
            let ours = dragged.in_doc(doc.read(cx));
            match ours && started(pane_line.get().1, window.mouse_position()) {
                true => style.border_l_2().border_color(ring),
                false => style,
            }
        })
        .on_drop(cx.listener(move |area, dragged: &DraggedPane, window, cx| {
            area.drop_pane_on_bar(dragged, ix, window, cx);
        }))
        // Survolé pendant un glisser d'onglet (pas le sien) ou de panneau : montré après
        // `HOVER_ACTIVATE`.
        .on_drag_move(
            cx.listener(move |area, e: &DragMoveEvent<DraggedTab>, window, cx| {
                let d = e.drag(cx);
                let over = d.tab != hover_tab
                    && started(area.press_origin(), e.event.position)
                    && e.bounds.contains(&e.event.position);
                area.hover_tab(&hover_tab, over, window, cx);
            }),
        )
        .on_drag_move(
            cx.listener(move |area, e: &DragMoveEvent<DraggedPane>, window, cx| {
                let over = e.drag(cx).in_doc(area.doc.read(cx))
                    && started(area.press_origin(), e.event.position)
                    && e.bounds.contains(&e.event.position);
                area.hover_tab(&hover_pane, over, window, cx);
            }),
        )
}

/// Titre `text` de l'onglet `t` dans sa carte au survol (`TAB_CARD_DELAY`) : titre entier, dossier,
/// « Commande en cours », nombre de panneaux à partir de deux ; rien qui ne soit aussi dans son
/// libellé lu (`bar_label`).
fn card(t: &Shown, text: gpui::Div, cx: &mut Context<TabArea>) -> AnyElement {
    let weak = cx.entity().downgrade();
    let id = t.id.clone();
    let (title, folder, busy, panes) = (t.title.clone(), t.folder.clone(), t.busy, t.panes);
    HoverCard::new(SharedString::from(format!("tab-card-{}", t.id)))
        .open_delay(TAB_CARD_DELAY)
        .trigger_style(StyleRefinement::default().min_w_0().overflow_hidden())
        .trigger(text)
        .on_open_change(move |open, _, cx| {
            weak.update(cx, |area, cx| area.card_changed(id.clone(), *open, cx))
                .ok();
        })
        .content(move |_, _, cx| {
            let muted = cx.theme().muted_foreground;
            v_flex()
                .debug_selector(|| "tab-hover-card".into())
                .max_w(px(360.))
                .gap_0p5()
                .text_sm()
                .child(div().child(title.clone()))
                .children(
                    folder
                        .clone()
                        .map(|f| div().text_xs().text_color(muted).child(f)),
                )
                .when(busy, |d| {
                    d.child(
                        div()
                            .debug_selector(|| "tab-hover-busy".into())
                            .text_xs()
                            .child("Commande en cours"),
                    )
                })
                .when(panes >= 2, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(format!("{panes} panneaux")),
                    )
                })
        })
        .into_any_element()
}

/// Le menu ouvert, sous son onglet (même forme que celui de la barre de gauche).
fn menu_el(area: &TabArea, cx: &mut Context<TabArea>) -> Option<AnyElement> {
    let menu = area.bar.menu.as_ref()?;
    let ix = area
        .tab_ids_in_scope(cx)
        .iter()
        .position(|t| *t == menu.tab)?;
    let at = area.bar.scroll.bounds_for_item(ix)?;
    let button = |i: usize, item: &Item, focus: &FocusHandle, cx: &mut Context<TabArea>| {
        let selector = item.selector();
        Button::new(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .accessibility_label(item.label().to_owned())
            .ghost()
            .xsmall()
            .track_focus(focus)
            .on_click(cx.listener(move |area, _, window, cx| area.run_item(i, window, cx)))
    };
    let mut body = v_flex()
        .id("tab-menu")
        .role(Role::Menu)
        .aria_label("Menu de l'onglet")
        .debug_selector(|| "tab-menu".into())
        .key_context("TabMenu")
        .occlude()
        .on_key_down(cx.listener(|area, e: &KeyDownEvent, window, cx| area.menu_key(e, window, cx)))
        .on_mouse_down_out(cx.listener(|area, _, window, cx| area.close_menu(window, cx)))
        .popover_style(cx)
        .p_1()
        .gap_0p5()
        .min_w(px(220.));
    let mut swatches = Vec::new();
    for (i, (item, focus)) in menu.items.iter().zip(&menu.focus).enumerate() {
        let Item::Color(name) = *item else {
            body = body.child(
                button(i, item, focus, cx)
                    .label(item.label().to_owned())
                    .w_full()
                    .justify_start(),
            );
            continue;
        };
        let swatch = div().size(px(12.)).rounded_full();
        let swatch = match name.and_then(|n| tone(n, cx)) {
            Some(color) => swatch.bg(color),
            None => swatch.border_1().border_color(cx.theme().muted_foreground),
        };
        swatches.push(button(i, item, focus, cx).child(swatch));
        // Dernière pastille : la rangée « Couleur » entière.
        if name == Some(TAB_TONES[TAB_TONES.len() - 1].0) {
            body = body
                .child(
                    div()
                        .px_2()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Couleur"),
                )
                .child(
                    h_flex()
                        .gap_0p5()
                        .px_1()
                        .children(std::mem::take(&mut swatches)),
                );
        }
    }
    let place = anchored()
        .snap_to_window_with_margin(px(8.))
        .anchor(Anchor::TopLeft)
        .attach(at, Anchor::BottomLeft);
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .child(deferred(place.child(body)))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_shrink_widest_first() {
        assert_eq!(tab_widths(&[300., 100., 90.], 400., 1.), [210., 100., 90.]);
        assert_eq!(tab_widths(&[300., 300.], 100., 1.), [88., 88.]);
        // De la place : largeurs naturelles, bornées.
        assert_eq!(tab_widths(&[50., 100.], 1000., 1.), [88., 100.]);
        // Au zoom de 200 % : bornes 176–440 px.
        assert_eq!(tab_widths(&[50., 600.], 10_000., 2.), [176., 440.]);
    }

    /// Même police et même taille, zoom changé : la largeur suit (le cache ne garde que le texte).
    #[gpui::test]
    fn width_cache_follows_zoom(cx: &mut gpui::TestAppContext) {
        let cx = cx.add_empty_window();
        let cache = RefCell::new(Widths::default());
        let (one, two) = cx.update(|window, _| {
            (
                natural_widths(&["Serveur"], &cache, 1., window)[0],
                natural_widths(&["Serveur"], &cache, 2., window)[0],
            )
        });
        assert!((two - one - CHROME).abs() < 1e-3, "{one} puis {two}");
    }

    #[test]
    fn bar_label_reads_state() {
        let shown = |pinned, folder: Option<&str>, busy| Shown {
            id: "t-a".into(),
            title: "Serveur".into(),
            pinned,
            unread: pinned,
            color: None,
            panes: if pinned { 2 } else { 1 },
            folder: folder.map(str::to_owned),
            busy,
            // Agrandi avec la commande en cours : dit en dernier.
            zoomed: busy,
            truncated: false,
            agent: None,
            resumed: None,
            banner: None,
        };
        assert_eq!(
            bar_label(&shown(true, None, false)),
            "Serveur, épinglé, non lu, 2 panneaux"
        );
        assert_eq!(bar_label(&shown(false, None, false)), "Serveur");
        assert_eq!(
            bar_label(&shown(false, Some("/code/api"), true)),
            "Serveur, dossier /code/api, commande en cours, panneau agrandi"
        );
        let mut agent = shown(true, None, false);
        agent.agent = Some(Badge {
            color: gpui::black(),
            icon: None,
            label: "Claude travaille".into(),
        });
        assert_eq!(
            bar_label(&agent),
            "Serveur, Claude travaille, épinglé, non lu, 2 panneaux"
        );
        agent.banner = Some("Reprise échouée".into());
        assert_eq!(
            bar_label(&agent),
            "Serveur, Claude travaille, Reprise échouée, épinglé, non lu, 2 panneaux"
        );
    }

    /// Les neuf tons contre le fond de la barre, 3:1 au moins, thèmes clair et sombre.
    #[test]
    fn tab_colors_contrast() {
        use nyris_ui::contrast::{parse_hex, ratio};
        let set: serde_json::Value = serde_json::from_str(nyris_ui::ATELIER_THEMES).unwrap();
        for theme in set["themes"].as_array().unwrap() {
            let dark = theme["mode"] == "dark";
            let bar = theme["colors"]["tab_bar.background"].as_str().unwrap();
            let bar = parse_hex(bar).unwrap();
            for (name, _, on_dark, on_light) in TAB_TONES {
                let tone = parse_hex(if dark { on_dark } else { on_light }).unwrap();
                let r = ratio(tone, bar);
                assert!(r >= 3.0, "{name} sur {} : {r:.2}", theme["name"]);
            }
            // Couloirs du graphe (les 8 premiers tons), sur le fond du graphe.
            let bg = parse_hex(theme["colors"]["background"].as_str().unwrap()).unwrap();
            for (name, _, on_dark, on_light) in &TAB_TONES[..8] {
                let tone = parse_hex(if dark { on_dark } else { on_light }).unwrap();
                let r = ratio(tone, bg);
                assert!(r >= 3.0, "couloir {name} sur {} : {r:.2}", theme["name"]);
            }
        }
        assert_eq!(
            TAB_TONES.map(|c| c.0),
            nyris_runtime::tabs::TAB_COLORS,
            "mêmes noms, même ordre"
        );
    }

    /// Les neuf tons sur l'onglet actif et sur l'onglet survolé (fond translucide composé sur
    /// `background`), 3:1 au moins, thèmes clair et sombre.
    #[test]
    fn tab_colors_contrast_on_states() {
        use nyris_ui::contrast::{blend, parse_hex, parse_hex_alpha, ratio};
        let set: serde_json::Value = serde_json::from_str(nyris_ui::ATELIER_THEMES).unwrap();
        for theme in set["themes"].as_array().unwrap() {
            let dark = theme["mode"] == "dark";
            let color = |key: &str| theme["colors"][key].as_str().unwrap();
            let base = parse_hex(color("background")).unwrap();
            for state in ["tab.active.background", "list.hover.background"] {
                let bg = blend(parse_hex_alpha(color(state)).unwrap(), base);
                for (name, _, on_dark, on_light) in TAB_TONES {
                    let tone = parse_hex(if dark { on_dark } else { on_light }).unwrap();
                    let r = ratio(tone, bg);
                    assert!(r >= 3.0, "{name} sur {state} de {} : {r:.2}", theme["name"]);
                }
            }
        }
    }
}

/// Menu de l'onglet, « Déplacer vers un split › », sur un faux démon.
#[cfg(test)]
mod menu_tests {
    use gpui::{Modifiers, MouseButton, TestAppContext};
    use nyris_protocol::v1;
    use nyris_runtime::tabs;

    use crate::agent_badge::AgentStates;

    use crate::view_slot::daemon_tests::{Fake, fake};

    /// A{a} (actif), B{b}, C{c}.
    const ABC: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"terminal":"a","active":true}},
        {"id":"B","tree":{"terminal":"b","active":true}},
        {"id":"C","tree":{"terminal":"c","active":true}}
    ],"active":"A","mru":["A","B","C"]}"#;

    /// `doc` sur les terminaux `a`, `b`, `c` (tous dans le document : aucun orphelin adopté),
    /// `tabs` onglets montrés.
    fn setup<'a>(cx: &'a mut TestAppContext, doc: &'static str, tabs: usize) -> Fake<'a> {
        let mut f = fake(cx, doc, &["a", "b", "c"]);
        let last: &'static str = ["tab-0", "tab-1", "tab-2"][tabs - 1];
        f.wait("onglets montrés", |f| {
            f.cx.debug_bounds(last).is_some() && f.area.read_with(f.cx, |a, _| !a.views.is_empty())
        });
        f
    }

    fn shown(f: &mut Fake, selector: &'static str) -> bool {
        f.frame();
        f.cx.debug_bounds(selector).is_some()
    }

    fn click(f: &mut Fake, selector: &'static str) {
        f.frame();
        let at =
            f.cx.debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} absent"))
                .center();
        f.cx.simulate_click(at, Modifiers::default());
        f.frame();
    }

    fn right_click(f: &mut Fake, selector: &'static str) {
        f.frame();
        let at = f.cx.debug_bounds(selector).unwrap().center();
        f.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        f.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        f.frame();
    }

    const MOVE: &str = "tab-menu-Déplacer vers un split ›";

    /// Menu de C, « Déplacer vers un split › » : A et B à sa place ; Échap revient à la racine.
    /// A, puis « En bas » (← remonte d'abord d'un niveau) : une écriture A{a / c}, sans C.
    #[gpui::test]
    fn menu_move_to_split_levels(cx: &mut TestAppContext) {
        let mut f = setup(cx, ABC, 3);
        right_click(&mut f, "tab-2");
        click(&mut f, MOVE);
        assert!(shown(&mut f, "tab-split-A") && shown(&mut f, "tab-split-B"));
        assert!(!shown(&mut f, "tab-split-C"), "pas lui-même");
        assert!(!shown(&mut f, "tab-menu-Renommer"), "contenu remplacé");
        f.cx.simulate_keystrokes("escape");
        assert!(shown(&mut f, "tab-menu-Renommer"), "Échap : la racine");
        assert!(!shown(&mut f, "tab-split-A"));
        click(&mut f, MOVE);
        click(&mut f, "tab-split-A");
        assert!(shown(&mut f, "tab-menu-En bas") && shown(&mut f, "tab-menu-À gauche"));
        f.cx.simulate_keystrokes("left");
        assert!(shown(&mut f, "tab-split-A"), "← : les onglets");
        click(&mut f, "tab-split-A");
        assert!(f.noted().is_empty(), "rien d'écrit avant le côté");
        click(&mut f, "tab-menu-En bas");
        f.wait("écrit", |f| !f.noted().is_empty());
        let noted = f.noted();
        assert_eq!(noted.len(), 1, "une écriture : {noted:?}");
        let doc = tabs::parse_doc(noted[0].strip_prefix("set ").unwrap())
            .unwrap()
            .unwrap();
        let ids: Vec<&str> = doc.tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["A", "B"]);
        let a = &doc.tab("A").unwrap().tree;
        assert_eq!(a.leaf_ids(), ["a", "c"]);
        assert!(
            matches!(a, nyris_runtime::layout::Node::Split { axis, .. } if *axis == nyris_runtime::layout::Axis::V),
            "en bas : {a:?}"
        );
        assert_eq!(doc.active.as_deref(), Some("A"));
        assert!(!shown(&mut f, "tab-menu"), "menu fermé");
    }

    /// Un seul onglet : pas d'entrée « Déplacer vers un split › » ; la commande n'ouvre rien.
    #[gpui::test]
    fn menu_entry_absent_with_one_tab(cx: &mut TestAppContext) {
        const ONE: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"terminal":"b"},{"terminal":"c"}]}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup(cx, ONE, 1);
        right_click(&mut f, "tab-0");
        assert!(shown(&mut f, "tab-menu-Renommer"));
        assert!(!shown(&mut f, MOVE));
        f.cx.simulate_keystrokes("escape");
        assert!(!shown(&mut f, "tab-menu"));
        let area = f.area.clone();
        area.update_in(f.cx, |a, window, cx| {
            a.open_split_menu("A".into(), window, cx)
        });
        assert!(!shown(&mut f, "tab-menu"), "rien sous deux onglets");
    }

    /// A{a} (actif), B{b} tenu par la fenêtre d'onglets `w1`, C{c}.
    const ABC_W1: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"terminal":"a","active":true}},
        {"id":"B","window":"w1","tree":{"terminal":"b","active":true}},
        {"id":"C","tree":{"terminal":"c","active":true}}
    ],"active":"A","mru":["A","B","C"]}"#;

    /// `ABC_W1`, `w1` vivante : la complète montre A et C, et la puce de B.
    fn with_chip(cx: &mut TestAppContext) -> Fake<'_> {
        let mut f = fake(cx, ABC_W1, &["a", "b", "c"]);
        f.wait("chargé", |f| {
            f.area
                .read_with(f.cx, |a, cx| a.doc.read(cx).loaded.count > 0)
        });
        f.area.update(f.cx, |a, cx| {
            a.doc.update(cx, |d, cx| {
                d.attach_window("w1".into(), Some("B".into()), cx)
            })
        });
        f.wait("puce montrée", |f| {
            f.frame();
            f.cx.debug_bounds("tab-chip-0").is_some() && f.cx.debug_bounds("tab-1").is_some()
        });
        f
    }

    /// La puce est un bouton « <titre de B>, dans une autre fenêtre ».
    #[gpui::test]
    fn chip_roles(cx: &mut TestAppContext) {
        use crate::test_support::{a11y_role, a11y_tree};
        let mut f = with_chip(cx);
        let title = f
            .area
            .read_with(f.cx, |a, cx| a.doc.read(cx).tab_titles()[1].clone());
        f.cx.simulate_accessibility_activation();
        f.frame();
        f.frame();
        let (nodes, _) = a11y_tree(f.cx);
        let want = format!("{title}, dans une autre fenêtre");
        let chips: Vec<_> = a11y_role(&nodes, "Button")
            .into_iter()
            .filter(|b| b["label"].as_str() == Some(want.as_str()))
            .collect();
        assert_eq!(chips.len(), 1, "{want}");
        assert!(f.cx.debug_bounds("tab-2").is_none(), "B hors de la barre");
    }

    /// État d'agent du terminal `id`.
    fn agent(id: &str, status: v1::AgentStatus, kind: v1::BlockKind) -> v1::TerminalAgent {
        v1::TerminalAgent {
            terminal_id: id.into(),
            state: Some(v1::AgentState {
                agent: "claude".into(),
                status: status as i32,
                kind: kind as i32,
                ..Default::default()
            }),
        }
    }

    /// Libellé lu de l'onglet de rang 0.
    fn first_tab_label(f: &mut Fake) -> String {
        use crate::test_support::{a11y_role, a11y_tree};
        f.frame();
        let (nodes, _) = a11y_tree(f.cx);
        let tabs = a11y_role(&nodes, "Tab");
        let title = f
            .area
            .read_with(f.cx, |a, cx| a.doc.read(cx).tab_titles()[0].clone());
        tabs.iter()
            .filter_map(|t| t["label"].as_str())
            .find(|l| l.starts_with(title.as_str()))
            .unwrap_or_default()
            .to_owned()
    }

    /// Faux démon avec `agent.v1` : états relus à la connexion (`working` : point `agent_working`, libellé
    /// « <titre>, Claude travaille »), puis à chaque `AgentChanged` (`blocked{permission}`).
    #[gpui::test]
    fn tab_shows_agent_badge(cx: &mut TestAppContext) {
        use crate::view_slot::daemon_tests::fake_with;
        use std::sync::atomic::Ordering::SeqCst;
        let caps = [
            "mux.v1",
            nyris_protocol::CAP_LAYOUT_TABS,
            nyris_protocol::CAP_AGENT,
        ];
        let mut f = fake_with(cx, ABC, &["a", "b", "c"], &caps);
        f.wait("onglets montrés", |f| f.cx.debug_bounds("tab-2").is_some());
        f.cx.simulate_accessibility_activation();
        *f.agents.lock().unwrap() = vec![agent("a", v1::AgentStatus::Working, v1::BlockKind::None)];
        let states = f.cx.update(|_, cx| AgentStates::global(cx).unwrap());
        let conn = f.conn.clone();
        states.update(f.cx, |s, cx| s.connected(conn, cx));
        f.wait("pastille", |f| f.cx.debug_bounds("tab-agent-0").is_some());
        assert!(f.cx.debug_bounds("tab-agent-1").is_none(), "B sans agent");
        let title = f
            .area
            .read_with(f.cx, |a, cx| a.doc.read(cx).tab_titles()[0].clone());
        assert_eq!(
            first_tab_label(&mut f),
            format!("{title}, Claude travaille")
        );
        let color = states.read_with(f.cx, |s, cx| {
            crate::agent_badge::badge(s.get("a").unwrap(), nyris_ui::tokens(cx))
                .unwrap()
                .color
        });
        use gpui_kit::component::ActiveTheme as _;
        let (working, ring) =
            f.cx.update(|_, cx| (nyris_ui::tokens(cx).agent_working, cx.theme().ring));
        assert_eq!(color, working);
        assert_ne!(color, ring, "jamais l'ambre du point non-lu");
        *f.agents.lock().unwrap() = vec![agent(
            "a",
            v1::AgentStatus::Blocked,
            v1::BlockKind::Permission,
        )];
        let changed = v1::Event {
            kind: Some(v1::event::Kind::AgentChanged(v1::AgentChanged {
                terminal_ids: vec!["a".into()],
            })),
        };
        states.update(f.cx, |s, cx| s.on_event(&changed, cx));
        f.wait("permission", |f| {
            first_tab_label(f) == format!("{title}, Claude attend votre permission")
        });
        assert_eq!(f.agent_reads.load(SeqCst), 2);
    }

    /// Faux démon sans `agent.v1` : aucune requête 87, aucun point.
    #[gpui::test]
    fn no_badge_without_capability(cx: &mut TestAppContext) {
        use std::sync::atomic::Ordering::SeqCst;
        let mut f = setup(cx, ABC, 3);
        *f.agents.lock().unwrap() = vec![agent("a", v1::AgentStatus::Working, v1::BlockKind::None)];
        let states = f.cx.update(|_, cx| AgentStates::global(cx).unwrap());
        let conn = f.conn.clone();
        states.update(f.cx, |s, cx| {
            s.connected(conn, cx);
            s.refresh(cx);
        });
        for _ in 0..5 {
            f.frame();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(f.cx.debug_bounds("tab-agent-0").is_none());
        assert!(states.read_with(f.cx, |s, _| s.get("a").is_none()));
        assert_eq!(f.agent_reads.load(SeqCst), 0);
    }

    /// État d'agent `claude` posé sans démon sur le terminal `id`.
    fn set_state(f: &mut Fake, id: &str, state: v1::AgentState) {
        let states = f.cx.update(|_, cx| AgentStates::global(cx).unwrap());
        let state = v1::AgentState {
            agent: "claude".into(),
            status: v1::AgentStatus::Idle as i32,
            ..state
        };
        states.update(f.cx, |s, cx| s.set(id, state, cx));
        f.frame();
    }

    /// Libellé lu de l'onglet de rang `ix`.
    fn tab_label(f: &mut Fake, ix: usize) -> String {
        use crate::test_support::{a11y_role, a11y_tree};
        f.frame();
        let (nodes, _) = a11y_tree(f.cx);
        a11y_role(&nodes, "Tab")[ix]["label"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    /// Date courte de l'infobulle, à l'heure locale (décalage connu) ou en UTC.
    #[test]
    fn resumed_date_is_short_french() {
        let ms = 1_798_303_500_000;
        assert_eq!(super::short_date(ms, Some(3_600)), "26/12/2026 à 17:45");
        assert_eq!(super::short_date(ms, None), "26/12/2026 à 16:45 UTC");
    }

    /// Agent relancé (`resumed_at`) dans B, non montré : style « relancé » (icône, libellé lu) ; A,
    /// montré, jamais. B montré une fois : le style s'éteint, même revenu sur A ; une nouvelle reprise
    /// le rallume.
    #[gpui::test]
    fn resumed_style_until_shown(cx: &mut TestAppContext) {
        let mut f = setup(cx, ABC, 3);
        f.cx.simulate_accessibility_activation();
        let resumed = |at| v1::AgentState {
            resumed_at: at,
            ..Default::default()
        };
        set_state(&mut f, "a", resumed(1_798_303_500_000));
        set_state(&mut f, "b", resumed(1_798_303_500_000));
        assert!(shown(&mut f, "tab-resumed-1"), "B relancé, pas montré");
        assert!(!shown(&mut f, "tab-resumed-0"), "A montré");
        assert!(
            tab_label(&mut f, 1).contains(", relancé après le redémarrage du 26/12/2026 à "),
            "{}",
            tab_label(&mut f, 1)
        );
        click(&mut f, "tab-1");
        assert!(!shown(&mut f, "tab-resumed-1"), "B montré");
        click(&mut f, "tab-0");
        assert!(!shown(&mut f, "tab-resumed-1"), "vu une fois suffit");
        assert!(!tab_label(&mut f, 1).contains("relancé"));
        set_state(&mut f, "b", resumed(1_798_303_600_000));
        assert!(shown(&mut f, "tab-resumed-1"), "nouvelle reprise");
        set_state(&mut f, "b", resumed(0));
        assert!(
            !shown(&mut f, "tab-resumed-1"),
            "marque effacée par le démon"
        );
        let seen = f
            .area
            .read_with(f.cx, |a, _| a.bar.seen_resumed.borrow().contains_key("b"));
        assert!(!seen, "élagué avec la marque");
    }

    /// Menu de l'onglet ouvert au clavier (`OpenMenu`) : les boutons du bandeau du panneau actif y
    /// sont, selon son genre, et envoient leurs requêtes ; sans bandeau, aucun.
    #[gpui::test]
    fn banner_actions_in_tab_menu(cx: &mut TestAppContext) {
        let caps = [
            "mux.v1",
            nyris_protocol::CAP_LAYOUT_TABS,
            nyris_protocol::CAP_AGENT,
        ];
        let mut f = crate::view_slot::daemon_tests::fake_with(cx, ABC, &["a", "b", "c"], &caps);
        f.wait("onglets montrés", |f| {
            f.cx.debug_bounds("tab-2").is_some()
                && f.area.read_with(f.cx, |a, _| !a.views.is_empty())
        });
        let states = f.cx.update(|_, cx| AgentStates::global(cx).unwrap());
        let set = |f: &mut Fake, kind: Option<v1::BannerKind>| {
            let banner = kind.map(|kind| v1::AgentBanner {
                kind: kind as i32,
                text: "x".into(),
            });
            states.update(f.cx, |s, cx| s.set_extra("a", banner, false, cx));
            f.frame();
        };
        let open = |f: &mut Fake| {
            f.cx.dispatch_action(super::OpenMenu);
            f.frame();
            assert!(shown(f, "tab-menu"), "menu ouvert au clavier");
        };
        let requests = |f: &Fake| {
            f.noted()
                .into_iter()
                .filter(|n| !n.starts_with("set ") && n != "create")
                .collect::<Vec<_>>()
        };
        open(&mut f);
        assert!(!shown(&mut f, "tab-menu-Fermer le bandeau"), "sans bandeau");
        f.cx.simulate_keystrokes("escape");
        set(&mut f, Some(v1::BannerKind::ResumeFailed));
        open(&mut f);
        assert!(!shown(&mut f, "tab-menu-Lancer quand même"));
        // Dernières entrées : « Réessayer », « Fermer le bandeau ».
        f.cx.simulate_keystrokes("end up enter");
        f.wait("reprise", |f| requests(f).len() == 1);
        open(&mut f);
        f.cx.simulate_keystrokes("end enter");
        f.wait("fermeture", |f| requests(f).len() == 2);
        set(&mut f, Some(v1::BannerKind::SetupFailed));
        open(&mut f);
        assert!(!shown(&mut f, "tab-menu-Réessayer"));
        f.cx.simulate_keystrokes("end up enter");
        f.wait("lancement", |f| requests(f).len() == 3);
        assert_eq!(requests(&f), ["resume a", "dismiss a", "launch-now a"]);
    }

    /// Menu d'un onglet d'agent avec session : « Copier l'identifiant de session » la copie ; onglet
    /// sans agent, ou agent sans session : pas d'entrée.
    #[gpui::test]
    fn copy_session_id(cx: &mut TestAppContext) {
        const SESSION: &str = "0b6f9a3e-8c1d-4e2f-9a7b-3c5d6e7f8a9b";
        const COPY: &str = "tab-menu-Copier l'identifiant de session";
        let mut f = setup(cx, ABC, 3);
        set_state(
            &mut f,
            "b",
            v1::AgentState {
                session_id: SESSION.into(),
                ..Default::default()
            },
        );
        set_state(&mut f, "c", v1::AgentState::default());
        right_click(&mut f, "tab-0");
        assert!(shown(&mut f, "tab-menu-Renommer"));
        assert!(!shown(&mut f, COPY), "A sans agent");
        f.cx.simulate_keystrokes("escape");
        right_click(&mut f, "tab-2");
        assert!(!shown(&mut f, COPY), "C sans session");
        f.cx.simulate_keystrokes("escape");
        right_click(&mut f, "tab-1");
        click(&mut f, COPY);
        let copied = f.cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some(SESSION));
        assert!(!shown(&mut f, "tab-menu"), "menu fermé");
    }

    /// Avec une puce, un clic sur l'onglet de rang 1 (C) active toujours C.
    #[gpui::test]
    fn chips_keep_click_index(cx: &mut TestAppContext) {
        let mut f = with_chip(cx);
        click(&mut f, "tab-1");
        f.wait("C actif", |f| {
            f.area
                .read_with(f.cx, |a, cx| {
                    a.doc.read(cx).doc.as_ref().unwrap().active.clone()
                })
                .as_deref()
                == Some("C")
        });
    }
}
