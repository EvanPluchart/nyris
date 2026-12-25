//! Barre d'onglets d'un espace : le `TabBar` de gpui-component sur les onglets du `SpaceDoc`, son
//! menu (clic droit, Maj-F10, touche menu), le renommage en place et le glisser pour réordonner.
//! La barre ne fait que lire le document : chaque geste passe par `TabArea`, puis `SpaceDoc`.
//!
//! D'après Orca (MIT, commit `aa011193`) : largeurs de `tab-bar/strip/tab-width-rules.ts` (88 à
//! 220 px, les plus larges rétrécissent d'abord), couleurs dans l'ordre de `TabColorPickerRow.tsx`,
//! carte au survol d'un titre coupé (`TabHoverCard.tsx`) après 600 ms
//! (`TabStripTooltipProvider.tsx`), bouton du milieu sans action par défaut à l'appui ni au
//! relâchement (`middle-button-default-guard.ts`). Valeurs et comportement seulement, code écrit
//! pour Nyris.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use gpui::{
    Anchor, AnyElement, App, ClipboardItem, Context, Entity, FocusHandle, Hsla, InteractiveElement,
    IntoElement, KeyContext, KeyDownEvent, MouseButton, ParentElement, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Subscription, TextRun,
    Window, actions, anchored, deferred, div, prelude::*, px, rems,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, ThemeStyled as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::layout::Axis;

use crate::commands::{NewTerminal, OpenQuickCommands};
use crate::tab_area::TabArea;
use crate::terminal::close_guard;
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

/// Couleurs d'onglet : nom écrit, nom montré, ton sur la barre sombre, ton sur la barre claire
/// (3:1 au moins contre son fond, `tab_colors_contrast`).
pub(crate) const COLORS: [(&str, &str, &str, &str); 9] = [
    ("blue", "Bleu", "#5b9cf5", "#2563eb"),
    ("purple", "Violet", "#a78bfa", "#7c3aed"),
    ("pink", "Rose", "#f472b6", "#be185d"),
    ("red", "Rouge", "#f87171", "#dc2626"),
    ("orange", "Orange", "#fb923c", "#c2410c"),
    ("yellow", "Jaune", "#facc15", "#a16207"),
    ("green", "Vert", "#4ade80", "#15803d"),
    ("teal", "Sarcelle", "#2dd4bf", "#0f766e"),
    ("gray", "Gris", "#9ca3af", "#6b7280"),
];

/// Ton de la couleur `name` pour le thème courant.
fn tone(name: &str, cx: &App) -> Option<Hsla> {
    let (.., dark, light) = COLORS.iter().find(|c| c.0 == name)?;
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
        }
    }
}

/// Menu de l'onglet `tab` : ses entrées, un focus par entrée, et le focus d'avant, rendu à la
/// fermeture.
pub(crate) struct Menu {
    tab: String,
    items: Vec<Item>,
    focus: Vec<FocusHandle>,
    back: Option<FocusHandle>,
}

/// Entrées du menu d'un onglet (J4a seulement : les déplacements vers un split ou une fenêtre
/// arrivent avec leur plan).
#[derive(Clone, Copy, PartialEq)]
enum Item {
    Rename,
    /// Vrai : l'onglet est épinglé (« Désépingler »).
    Pin(bool),
    Color(Option<&'static str>),
    Close,
    CloseOthers,
    CloseRight,
    SplitRight,
    SplitDown,
    CopyId,
}

impl Item {
    fn label(self) -> &'static str {
        match self {
            Item::Rename => "Renommer",
            Item::Pin(false) => "Épingler",
            Item::Pin(true) => "Désépingler",
            Item::Color(None) => "Aucune",
            Item::Color(Some(name)) => COLORS.iter().find(|c| c.0 == name).map_or(name, |c| c.1),
            Item::Close => "Fermer",
            Item::CloseOthers => "Fermer les autres",
            Item::CloseRight => "Fermer à droite",
            Item::SplitRight => "Scinder à droite",
            Item::SplitDown => "Scinder en bas",
            Item::CopyId => "Copier l'identifiant",
        }
    }

    /// Sélecteur des tests : `tab-color-green`, `tab-menu-Renommer`…
    fn selector(self) -> String {
        match self {
            Item::Color(c) => format!("tab-color-{}", c.unwrap_or("none")),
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

/// Libellé lu de l'onglet : « Serveur, épinglé, non lu, 2 panneaux, dossier /code/api, commande en
/// cours » (le nombre de panneaux à partir de deux). Tout ce que montre sa carte y est aussi (spec
/// §5.14).
fn bar_label(t: &Shown) -> String {
    let mut label = t.title.clone();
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
    label
}

/// Onglet glissé dans la barre ; son aperçu suit la souris.
#[derive(Clone)]
pub(crate) struct Dragged {
    id: String,
    ix: usize,
    title: SharedString,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .text_sm()
            .rounded_md()
            .bg(cx.theme().tab_active)
            .text_color(cx.theme().tab_active_foreground)
            .border_1()
            .border_color(cx.theme().border)
            .child(self.title.clone())
    }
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
        let doc = self.doc.read(cx);
        let Some(d) = doc.doc.as_ref() else {
            return;
        };
        let Some(at) = d.tabs.iter().position(|t| t.id == tab) else {
            return;
        };
        let this = &d.tabs[at];
        let mut items = vec![Item::Rename, Item::Pin(this.pinned), Item::Color(None)];
        items.extend(COLORS.iter().map(|c| Item::Color(Some(c.0))));
        items.push(Item::Close);
        if d.tabs.iter().any(|t| t.id != tab && !t.pinned) {
            items.push(Item::CloseOthers);
        }
        if d.tabs[at + 1..].iter().any(|t| !t.pinned) {
            items.push(Item::CloseRight);
        }
        items.extend([Item::SplitRight, Item::SplitDown, Item::CopyId]);
        let first = if colors {
            items
                .iter()
                .position(|i| *i == Item::Color(this.color))
                .unwrap_or(0)
        } else {
            0
        };
        self.bar.renaming = None;
        self.bar.rename_events = None;
        let focus: Vec<FocusHandle> = items.iter().map(|_| cx.focus_handle()).collect();
        let back = window.focused(cx);
        window.focus(&focus[first], cx);
        self.bar.menu = Some(Menu {
            tab,
            items,
            focus,
            back,
        });
        cx.notify();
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
        let tabs = self
            .doc
            .read(cx)
            .doc
            .as_ref()
            .map(|d| d.tabs.iter().map(|t| t.id.clone()).collect::<Vec<_>>());
        self.probe_tabs(tabs.unwrap_or_default(), cx);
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
                    busy |= probe.await == v1::ProbeState::Busy;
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

    /// Entrée `i` du menu, sur son onglet.
    fn run_item(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((tab, item)) = self
            .bar
            .menu
            .as_ref()
            .and_then(|m| Some((m.tab.clone(), *m.items.get(i)?)))
        else {
            return;
        };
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
            Item::CopyId => cx.write_to_clipboard(ClipboardItem::new_string(tab)),
        }
    }

    /// Clavier du menu : ↑/↓, ←/→ et Tab passent d'une entrée à l'autre (en boucle), Début/Fin aux
    /// bouts, Entrée ou Espace lance l'entrée focalisée, Échap ferme.
    fn menu_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &self.bar.menu else {
            return;
        };
        let len = menu.focus.len();
        let at = menu.focus.iter().position(|f| f.is_focused(window));
        let shift = e.keystroke.modifiers.shift;
        let to = match (e.keystroke.key.as_str(), at) {
            ("escape", _) => {
                cx.stop_propagation();
                return self.close_menu(window, cx);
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
    /// Titre coupé : la carte au survol le montre en entier.
    truncated: bool,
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
    let doc = area.doc.read(cx);
    let Some(d) = doc.doc.as_ref() else {
        return div().into_any_element();
    };
    let tabs: Vec<Shown> = d
        .tabs
        .iter()
        .zip(doc.tab_titles())
        .map(|(t, title)| Shown {
            id: t.id.clone(),
            title,
            pinned: t.pinned,
            unread: t.unread,
            color: t.color,
            panes: t.tree.panes().len(),
            folder: t
                .tree
                .active()
                .and_then(|p| doc.infos.get(p))
                .map(|i| sanitize_title(&i.cwd))
                .filter(|c| !c.is_empty()),
            busy: area.bar.busy.contains(&t.id),
            truncated: false,
        })
        .collect();
    let selected = tabs
        .iter()
        .position(|t| d.active.as_ref() == Some(&t.id))
        .unwrap_or(0);
    let titles: Vec<&str> = tabs.iter().map(|t| t.title.as_str()).collect();
    // Épingle et pastille non lu prennent aussi leur place.
    let zoom = nyris_ui::zoom::ui_zoom(cx);
    let natural: Vec<f32> = natural_widths(&titles, &area.bar.widths, zoom, window)
        .into_iter()
        .zip(&tabs)
        .map(|(w, t)| {
            w + zoom * (if t.pinned { 16. } else { 0. } + if t.unread { 10. } else { 0. })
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
                        .dropdown_menu(|menu, _, _| {
                            menu.menu("Nouvel onglet", Box::new(NewTerminal))
                                .menu("Commandes rapides…", Box::new(OpenQuickCommands))
                        }),
                ),
        );
    div()
        .id("tab-bar-region")
        .key_context("TabBar")
        .when_some(area.region.as_ref(), |d, region| d.track_focus(region))
        .relative()
        .flex_shrink_0()
        .w_full()
        .h(nyris_ui::zoom::scaled(BAR_HEIGHT, cx))
        .child(bar.h(nyris_ui::zoom::scaled(BAR_HEIGHT, cx)))
        .children(menu_el(area, cx))
        .into_any_element()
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
    let unread = t.unread.then(|| {
        div()
            .debug_selector(move || format!("tab-unread-{ix}"))
            .flex_shrink_0()
            .size(px(6.))
            .rounded_full()
            .bg(cx.theme().primary)
    });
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
    let dragged = Dragged {
        id: t.id.clone(),
        ix,
        title: t.title.clone().into(),
    };
    Tab::new()
        .aria_label(bar_label(&t))
        .key_context(context)
        .group(group)
        .debug_selector(move || format!("tab-{ix}"))
        .w(px(width))
        .children(stripe)
        .children(unread)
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
        .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
        .drag_over::<Dragged>(move |style, dragged, _, _| {
            // Trait de dépôt ambre, du côté où l'onglet glissé se placera.
            if dragged.ix < ix {
                style.border_r_2().border_color(ring)
            } else {
                style.border_l_2().border_color(ring)
            }
        })
        .on_drop(cx.listener(move |area, dragged: &Dragged, _, cx| {
            area.move_tab_to(&dragged.id, ix, cx);
        }))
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
        .doc
        .read(cx)
        .doc
        .as_ref()?
        .tabs
        .iter()
        .position(|t| t.id == menu.tab)?;
    let at = area.bar.scroll.bounds_for_item(ix)?;
    let button = |i: usize, item: Item, focus: &FocusHandle, cx: &mut Context<TabArea>| {
        let selector = item.selector();
        Button::new(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .accessibility_label(item.label())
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
                button(i, *item, focus, cx)
                    .label(item.label())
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
        swatches.push(button(i, *item, focus, cx).child(swatch));
        // Dernière pastille : la rangée « Couleur » entière.
        if name == Some(COLORS[COLORS.len() - 1].0) {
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
            truncated: false,
        };
        assert_eq!(
            bar_label(&shown(true, None, false)),
            "Serveur, épinglé, non lu, 2 panneaux"
        );
        assert_eq!(bar_label(&shown(false, None, false)), "Serveur");
        assert_eq!(
            bar_label(&shown(false, Some("/code/api"), true)),
            "Serveur, dossier /code/api, commande en cours"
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
            for (name, _, on_dark, on_light) in COLORS {
                let tone = parse_hex(if dark { on_dark } else { on_light }).unwrap();
                let r = ratio(tone, bar);
                assert!(r >= 3.0, "{name} sur {} : {r:.2}", theme["name"]);
            }
        }
        assert_eq!(
            COLORS.map(|c| c.0),
            nyris_runtime::tabs::TAB_COLORS,
            "mêmes noms, même ordre"
        );
    }
}
