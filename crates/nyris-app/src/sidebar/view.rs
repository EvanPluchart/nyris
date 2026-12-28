//! Vue de la barre de projets : en-tête « PROJETS », lignes du plan (en-têtes, « Hors projet »,
//! cartes v2 ou compactes, projets masqués), états vides, puis la section « Agents » repliée.
//!
//! Ligne d'un projet masqué et son bouton « Afficher » d'après Orca (MIT, « Copyright (c) 2026
//! Lovecast Inc. ») :
//! `src/renderer/src/components/sidebar/hidden-projects/HiddenProjectsSectionSurface.tsx`.

use std::collections::HashMap;
use std::path::{MAIN_SEPARATOR, Path};

use gpui::{
    Anchor, AnyElement, App, Context, Div, DragMoveEvent, Entity, EventEmitter, FocusHandle,
    FontWeight, KeyDownEvent, MouseButton, Pixels, Point, Role, ScrollHandle, SharedString,
    Stateful, Subscription, Window, anchored, deferred, div, img, point, prelude::*, px, svg,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, Theme, ThemeStyled as _, h_flex, v_flex,
};
use nyris_protocol::v1;

use super::agents;
use super::card::{self, CARD_HEIGHT, COMPACT_HEIGHT, Dot, HEADER_HEIGHT, Mark};
use super::drag::{self, Dragged, DropEffect, Ghost, Zone};
use super::empty::empty_state;
use super::icon;
use super::lineage::{self, fold_key};
use super::menu::{self, MenuItem};
use super::model::{ProjectsModel, ProjectsStatus};
use super::nav::{
    self, CollapseOrParent, Confirm, DeleteSelected, ExpandOrChild, Move, MoveDown, MoveUp,
    OpenMenu, SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev, Side,
    ToggleCollapse,
};
use super::options::{self, Opt};
use super::pending::{self, PendingAction};
use super::plan::{HeaderKind, Plan, PlanInput, Row, label, plan};
use super::state::{CardStyle, SidebarState, status_color};
use super::{external, filters, hex, org};
use crate::commands::{AddFolder, AddProject, CloneRepository, CreateRepository};
use crate::keymap::shortcut_text;

pub enum SidebarEvent {
    /// Espace à afficher (`""` : hors projet).
    Activate(String),
    /// Nom validé dans la carte (`""` : nom automatique).
    Rename {
        id: String,
        name: String,
    },
    /// Projet masqué à remontrer (« Afficher », Entrée sur sa ligne).
    ShowProject(String),
    /// Bouton d'une ligne en attente, ou d'une suppression sur sa carte (J3c).
    Pending(Box<PendingAction>),
    /// « Revoir » et « Ignorer » de l'invite de setup du projet (J3c).
    ReviewSetup(String),
    IgnoreSetup(String),
    /// Suppr (⌫ sous macOS) sur la carte de l'espace : un dialogue suit toujours (C11).
    Delete(String),
    /// Ligne lâchée sur une autre, ou Alt-↑/↓ (J3d) : l'effet à envoyer au démon.
    Drop(DropEffect),
}

/// Menu contextuel ouvert sur la ligne `key` : ses entrées, un focus par entrée.
struct Menu {
    key: String,
    items: Vec<MenuItem>,
    focus: Vec<FocusHandle>,
}

/// Popover d'options ouvert : un focus par entrée de `options::all()`, montrée ou non (un choix
/// peut en montrer ou en cacher sans que le focus se perde).
struct OptionsMenu {
    focus: Vec<FocusHandle>,
}

/// Popover de filtres ouvert : un focus par entrée (`filters::Entry::id`), ajouté quand un projet
/// apparaît.
struct FiltersMenu {
    focus: HashMap<String, FocusHandle>,
}

/// Renommage en place de l'espace `id` : la ligne 1 de sa carte devient ce champ.
struct Editing {
    id: String,
    input: Entity<InputState>,
    _events: Subscription,
}

pub struct SidebarView {
    model: Entity<ProjectsModel>,
    focus_handle: FocusHandle,
    /// Ligne choisie au clavier (`Row::key`) ; suit `nav::reselect` quand le plan change.
    pub(crate) selected: Option<String>,
    /// Plan de la dernière relecture du modèle, pour `reselect`.
    last: Plan,
    /// Défilement de la liste, une ligne du plan par enfant.
    scroll: ScrollHandle,
    /// Ligne (`Row::key`) et zone visées par le glisser en cours, quand le dépôt y ferait quelque
    /// chose ; la clé survit à une relecture du plan qui décale les lignes.
    drop_hint: Option<(String, Zone)>,
    /// Section « Agents » (J6c) : sa liste focalisable et le rang choisi au clavier.
    agents_focus: FocusHandle,
    /// Terminal du rang choisi : la sélection suit l'agent quand la liste se retrie.
    agents_selected: Option<String>,
    menu: Option<Menu>,
    editing: Option<Editing>,
    options: Option<OptionsMenu>,
    /// Bouton ⋯, qui reprend le focus quand le popover se ferme au clavier.
    options_button: FocusHandle,
    filters: Option<FiltersMenu>,
    /// Bouton de filtre, qui reprend le focus quand son popover se ferme au clavier.
    filter_button: FocusHandle,
    /// Marque de chaque projet (`icon::marks`), relue quand le modèle change.
    marks: HashMap<String, Mark>,
    /// Images d'icône normalisées une fois par `(id, icon_json)`, hors du fil de l'interface ;
    /// oubliées avec leur projet ou leur icône.
    images: icon::Images,
    /// Normalisations en cours.
    normalizing: std::collections::HashSet<(String, String)>,
    /// Espace affiché par la fenêtre de cette barre (`""` : « Hors projet ») ; `None` : l'état vide.
    /// Posé par la coquille à chaque montage (`set_active`).
    pub(crate) active: Option<String>,
    /// Identifiant de sa fenêtre dans `ui.windows` (les espaces des autres fenêtres sont marqués).
    pub(crate) window_id: String,
    _observe: Subscription,
    /// États des agents (J6c) : points des cartes.
    _agents: Subscription,
}

impl EventEmitter<SidebarEvent> for SidebarView {}

/// Ce que chaque ligne lit pour se peindre.
struct Paint<'a> {
    snap: &'a v1::ProjectSnapshot,
    state: &'a SidebarState,
    /// Clé de la ligne de l'espace affiché.
    active: String,
    /// Espaces montrés par les autres fenêtres complètes : « Dans une autre fenêtre ».
    elsewhere: std::collections::HashSet<String>,
    /// Clé de la ligne sélectionnée, liste focalisée seulement.
    ring: Option<&'a str>,
    light: bool,
    /// Démon injoignable : lignes estompées.
    offline: bool,
    marks: &'a HashMap<String, Mark>,
    /// Ligne visée par le glisser en cours (clé) et sa zone.
    hint: Option<(String, Zone)>,
}

impl SidebarView {
    pub fn new(model: Entity<ProjectsModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe_in(&model, window, |v, _, window, cx| {
            let new = v.plan(cx);
            let key = v
                .selected
                .as_deref()
                .and_then(|k| nav::reselect(&v.last, &new, k));
            if key != v.selected {
                v.select(key, &new, cx);
            }
            // Ligne du menu ou du champ partie (espace oublié, projet retiré) : fermés. Le menu d'une
            // opération aussi quand ses boutons changent (elle échoue).
            v.refresh_marks(cx);
            let snap = v.model.read(cx).snapshot();
            if v.menu.as_ref().is_some_and(|m| {
                let buttons = m.items.iter().filter(|i| matches!(i, MenuItem::Pending(_)));
                nav::index(&new, &m.key).is_none()
                    || !buttons.eq(&pending::menu_items(&m.key, snap))
            }) {
                v.close_menu(window, cx);
            }
            if v.editing
                .as_ref()
                .is_some_and(|e| nav::index(&new, &format!("ws:{}", e.id)).is_none())
            {
                v.editing = None;
            }
            v.prune_filters(window, cx);
            v.last = new;
            cx.notify();
        });
        let mut view = Self {
            model,
            focus_handle: cx.focus_handle(),
            selected: None,
            last: Plan::default(),
            scroll: ScrollHandle::new(),
            drop_hint: None,
            agents_focus: cx.focus_handle().tab_stop(true),
            agents_selected: None,
            menu: None,
            editing: None,
            options: None,
            options_button: cx.focus_handle(),
            filters: None,
            filter_button: cx.focus_handle(),
            marks: HashMap::new(),
            images: icon::Images::new(),
            normalizing: Default::default(),
            active: Some(String::new()),
            window_id: String::new(),
            _observe: observe,
            _agents: {
                let agents = crate::agent_badge::AgentStates::install(cx);
                cx.observe(&agents, |_, _, cx| cx.notify())
            },
        };
        view.last = view.plan(cx);
        view.refresh_marks(cx);
        view
    }

    /// Marques relues. Une image d'icône pas encore vue est normalisée une fois, sur l'exécuteur
    /// d'arrière-plan ; la marque d'avant en attendant (`icon::marks`).
    fn refresh_marks(&mut self, cx: &mut Context<Self>) {
        let wanted: std::collections::HashSet<(String, String)> = self
            .model
            .read(cx)
            .snapshot()
            .map(|s| s.projects.iter().filter_map(icon::image_key).collect())
            .unwrap_or_default();
        self.images.retain(|k, _| wanted.contains(k));
        for key in wanted {
            if self.images.contains_key(&key) || !self.normalizing.insert(key.clone()) {
                continue;
            }
            let json = key.1.clone();
            let image = cx
                .background_executor()
                .spawn(async move { icon::stored_image(&json) });
            cx.spawn(async move |this, cx| {
                let image = image.await;
                this.update(cx, |v, cx| {
                    v.normalizing.remove(&key);
                    v.images.insert(key, image);
                    v.refresh_marks(cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        let snap = self.model.read(cx).snapshot();
        self.marks = snap
            .map(|s| icon::marks(s, &self.images, &self.marks))
            .unwrap_or_default();
    }

    /// Espace dont le champ de renommage est ouvert.
    pub(crate) fn editing_id(&self) -> Option<&str> {
        self.editing.as_ref().map(|e| e.id.as_str())
    }

    /// Texte du champ de renommage ouvert.
    #[cfg(test)]
    pub(crate) fn editing_text(&self, cx: &App) -> Option<String> {
        let editing = self.editing.as_ref()?;
        Some(editing.input.read(cx).value().to_string())
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// La liste peint des lignes de projets : instantané lu, démon compatible, au moins un projet.
    /// Sinon F6 et la fermeture du dernier panneau s'arrêtent à la région.
    pub fn shows_projects(&self, cx: &App) -> bool {
        let m = self.model.read(cx);
        m.status() != ProjectsStatus::Unsupported
            && m.snapshot().is_some_and(|s| !s.projects.is_empty())
    }

    /// Espace affiché par la fenêtre (`None` : l'état vide).
    pub(crate) fn set_active(&mut self, active: Option<String>, cx: &mut Context<Self>) {
        if self.active != active {
            self.active = active;
            cx.notify();
        }
    }

    /// Lignes de l'instantané (vide s'il n'y en a pas encore), de l'état, de l'espace affiché.
    pub fn plan(&self, cx: &App) -> Plan {
        let m = self.model.read(cx);
        let none = v1::ProjectSnapshot::default();
        plan(&PlanInput {
            snapshot: m.snapshot().unwrap_or(&none),
            state: &m.state(),
            // État vide : aucune ligne n'est l'affichée (« Hors projet » non plus).
            active: self.active.as_deref().unwrap_or(crate::history::NO_SPACE),
            main_terminals: m.main_terminals(),
        })
    }

    /// Sélectionne `key` et la fait défiler en vue.
    fn select(&mut self, key: Option<String>, plan: &Plan, cx: &mut Context<Self>) {
        if let Some(i) = key.as_deref().and_then(|k| nav::index(plan, k)) {
            self.scroll.scroll_to_item(i);
        }
        self.selected = key;
        cx.notify();
    }

    /// Les actions de la barre ne valent que pour la liste focalisée elle-même : focus sur un
    /// enfant (bouton de l'état vide), la touche continue vers lui.
    fn mine(&self, window: &Window, cx: &mut Context<Self>) -> bool {
        let mine = self.focus_handle.is_focused(window);
        if !mine {
            cx.propagate();
        }
        mine
    }

    fn go(&mut self, m: Move, window: &mut Window, cx: &mut Context<Self>) {
        if !self.mine(window, cx) {
            return;
        }
        let plan = self.plan(cx);
        let key = nav::step(&plan, self.selected.as_deref(), m);
        self.select(key, &plan, cx);
    }

    /// Entrée : un espace s'active (le focus va ensuite à son panneau), un en-tête se replie ou se
    /// déplie, un projet masqué se remontre.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.mine(window, cx) {
            return;
        }
        let plan = self.plan(cx);
        let Some(key) = self.selected.clone() else {
            return;
        };
        match nav::index(&plan, &key).map(|i| &plan.rows[i]) {
            Some(Row::OutOfProject) => cx.emit(SidebarEvent::Activate(String::new())),
            Some(Row::Workspace { id, .. }) => cx.emit(SidebarEvent::Activate(id.clone())),
            Some(Row::HiddenProject { id }) => cx.emit(SidebarEvent::ShowProject(id.clone())),
            Some(Row::HiddenWorktree { id, .. }) => external::show_space(&self.model, id, cx),
            Some(row) if nav::folded(row).is_some() => self.toggle(&key, cx),
            _ => {}
        }
    }

    /// ← et → : replier, déplier, ou aller au parent, au premier enfant.
    fn side(&mut self, right: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.mine(window, cx) {
            return;
        }
        let plan = self.plan(cx);
        let Some(key) = self.selected.as_deref() else {
            return;
        };
        let card = self.card_folded(&plan, key, cx);
        let side = if right {
            nav::right(&plan, key, card)
        } else {
            nav::left(&plan, key, card)
        };
        match side {
            Side::Collapse(k) | Side::Expand(k) => self.toggle(&toggle_key(&k), cx),
            Side::Select(k) => self.select(Some(k), &plan, cx),
            Side::Nothing => {}
        }
    }

    /// Espace : replie ou déplie l'en-tête sélectionné, ou les enfants de la carte sélectionnée ;
    /// rien sur une autre ligne.
    fn toggle_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.mine(window, cx) {
            return;
        }
        let plan = self.plan(cx);
        let Some(key) = self.selected.clone() else {
            return;
        };
        let header = nav::index(&plan, &key).is_some_and(|i| nav::folded(&plan.rows[i]).is_some());
        if header || self.card_folded(&plan, &key, cx).is_some() {
            self.toggle(&toggle_key(&key), cx);
        }
    }

    /// Carte `key` repliable : `lineage::folded`.
    fn card_folded(&self, plan: &Plan, key: &str, cx: &App) -> Option<bool> {
        let m = self.model.read(cx);
        let i = nav::index(plan, key)?;
        lineage::folded(plan, i, m.snapshot()?, &m.state().collapsed)
    }

    /// Replie ou déplie l'en-tête `key` ; part des replis lus (ceux d'Orca compris). Une ligne
    /// « N worktrees masqués », fermée par défaut, s'ouvre dans `expanded`.
    fn toggle(&mut self, key: &str, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            let state = m.state();
            let (field, mut set) = if key.starts_with("external:") {
                ("expanded", state.expanded)
            } else {
                ("collapsed", state.collapsed)
            };
            if !set.remove(key) {
                set.insert(key.to_owned());
            }
            m.update_doc(cx, |d| d.set(field, Some(set)));
        });
    }

    /// Effet de `dragged` lâché sur la ligne `row` de `plan` dans `zone` (`drag::resolve`).
    fn resolve(
        &self,
        plan: &Plan,
        dragged: &Dragged,
        (row, zone): (usize, Zone),
        cx: &App,
    ) -> Option<DropEffect> {
        let m = self.model.read(cx);
        let snap = m.snapshot()?;
        drag::resolve(plan, snap, &m.state(), dragged, row, zone, drag::now())
    }

    /// Alt-↑/↓ : la ligne sélectionnée monte ou descend d'un rang parmi ses frères.
    fn shift(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        if !self.mine(window, cx) {
            return;
        }
        let plan = self.plan(cx);
        let m = self.model.read(cx);
        let effect = self
            .selected
            .as_deref()
            .and_then(|k| nav::index(&plan, k))
            .zip(m.snapshot())
            .and_then(|(i, snap)| drag::step(&plan, snap, &m.state(), i, delta, drag::now()));
        if let Some(effect) = effect {
            cx.emit(SidebarEvent::Drop(effect));
        }
    }

    /// Ligne sous `pos` (bornes de la liste, défilement compris) et sa zone.
    fn under(&self, pos: Point<Pixels>, rows: usize) -> Option<(usize, Zone)> {
        let offset = self.scroll.offset();
        (0..rows).find_map(|i| {
            let mut b = self.scroll.bounds_for_item(i)?;
            b.origin += offset;
            let y = (pos.y - b.top()).as_f32();
            b.contains(&pos)
                .then(|| (i, drag::zone(y, b.size.height.as_f32())))
        })
    }

    /// La ligne `i` est peinte en entier dans la partie visible de la liste.
    fn shown(&self, i: usize) -> bool {
        let list = self.scroll.bounds();
        self.scroll.bounds_for_item(i).is_some_and(|mut b| {
            b.origin += self.scroll.offset();
            b.top() >= list.top() && b.bottom() <= list.bottom()
        })
    }

    /// Glisser au-dessus de la liste : défilement près des bords, indice posé sur la ligne visée
    /// si le dépôt y ferait quelque chose.
    fn drag_move(&mut self, e: &DragMoveEvent<Dragged>, cx: &mut Context<Self>) {
        let (pos, list) = (e.event.position, e.bounds);
        let mut hint = None;
        if list.contains(&pos) {
            // Visée d'après les lignes peintes, avant de faire défiler.
            let (dragged, plan) = (e.drag(cx).clone(), self.plan(cx));
            // Épingler ou changer de statut n'a pas de place : le contour, jamais une ligne.
            hint = self
                .under(pos, plan.rows.len())
                .and_then(|at| Some((at, self.resolve(&plan, &dragged, at, cx)?)))
                .map(|((i, z), e)| {
                    let place = !matches!(e, DropEffect::Pin(_) | DropEffect::Status { .. });
                    (plan.rows[i].key(), if place { z } else { Zone::Nest })
                });
            let dy = drag::autoscroll((pos.y - list.top()).as_f32(), list.size.height.as_f32());
            let (o, max) = (self.scroll.offset(), self.scroll.max_offset());
            let y = (o.y - px(dy)).clamp(-max.y, px(0.));
            if y != o.y {
                self.scroll.set_offset(point(o.x, y));
                cx.notify();
            }
        }
        if hint != self.drop_hint {
            self.drop_hint = hint;
            cx.notify();
        }
    }

    /// Dépôt : l'effet de la ligne visée, cherchée par sa clé dans le plan du moment ; partie entre
    /// le dernier mouvement et le lâcher, rien.
    fn drop(&mut self, dragged: &Dragged, cx: &mut Context<Self>) {
        let plan = self.plan(cx);
        if let Some((key, z)) = self.drop_hint.take()
            && let Some(i) = nav::index(&plan, &key)
            && let Some(effect) = self.resolve(&plan, dragged, (i, z), cx)
        {
            cx.emit(SidebarEvent::Drop(effect));
        }
        cx.notify();
    }

    /// Ouvre le menu de la ligne `key` puis rend ses entrées (tests).
    #[cfg(test)]
    pub(crate) fn menu_items(
        &mut self,
        key: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        self.open_menu(key, window, cx);
        self.menu
            .as_ref()
            .map(|m| m.items.clone())
            .unwrap_or_default()
    }

    /// Ouvre le menu de la ligne `key` (carte, en-tête de projet ou de groupe, ligne en attente,
    /// worktree masqué ; rien sur une autre), ancré sous elle, focus sur sa première entrée.
    fn open_menu(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let as_menu = |items: Vec<org::Item>| items.into_iter().map(MenuItem::Org);
        let items = match (key.strip_prefix("ws:"), m.snapshot()) {
            (Some(id), Some(snap)) => match snap.workspaces.iter().find(|w| w.id == id) {
                Some(ws) => {
                    let mut items = menu::workspace_items(ws, snap);
                    let link = crate::daemon_link::Link::global(cx);
                    let elsewhere = link.as_ref().is_some_and(|link| {
                        link.read(cx).spaces_elsewhere(&self.window_id).contains(id)
                    });
                    let here = self.active.as_deref() == Some(id);
                    items.extend(menu::window_items(ws, here, elsewhere));
                    let shown = link
                        .as_ref()
                        .map(|link| link.read(cx).shown_spaces())
                        .unwrap_or_default();
                    items.extend(as_menu(org::workspace_items(ws, snap, &shown)));
                    items.extend(pending::menu_items(&key, Some(snap)));
                    items
                }
                None => return,
            },
            (_, Some(snap)) if key.starts_with("ext:") => {
                let id = key.strip_prefix("ext:").unwrap_or_default();
                if !snap.workspaces.iter().any(|w| w.id == id) {
                    return;
                }
                vec![MenuItem::ShowWorktree, MenuItem::KeepHidden]
            }
            (_, Some(snap)) if key.starts_with("group:") => {
                let id = key.strip_prefix("group:").unwrap_or_default();
                match snap.groups.iter().find(|g| g.id == id) {
                    Some(g) => as_menu(org::group_items(g, snap)).collect(),
                    None => return,
                }
            }
            (_, snap) if key.starts_with("project:") => {
                let mut items = menu::project_items();
                let project = snap.and_then(|s| {
                    let id = key.strip_prefix("project:")?;
                    Some((s.projects.iter().find(|p| p.id == id)?, s))
                });
                if let Some((p, snap)) = project {
                    items.extend(as_menu(org::project_items(p, snap)));
                }
                items
            }
            (_, snap) => pending::menu_items(&key, snap),
        };
        if items.is_empty() {
            return;
        }
        self.editing = None;
        self.options = None;
        self.filters = None;
        let plan = self.plan(cx);
        self.select(Some(key.clone()), &plan, cx);
        let focus: Vec<FocusHandle> = items.iter().map(|_| cx.focus_handle()).collect();
        window.focus(&focus[0], cx);
        self.menu = Some(Menu { key, items, focus });
        cx.notify();
    }

    /// Clic droit sur la ligne `key` : son menu, qui garde le focus. Sans `prevent_default`, la
    /// liste (focalisable, parente de la ligne) le reprendrait sur le même clic, et Échap ou ↑/↓
    /// n'atteindraient pas le menu.
    fn menu_on_right_click(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        window.prevent_default();
        self.open_menu(key, window, cx);
    }

    /// Ferme le menu ; la liste reprend le focus s'il était dans le menu (Échap, entrée choisie),
    /// pas après un clic ailleurs.
    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.menu.take()
            && menu.focus.iter().any(|f| f.is_focused(window))
        {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    /// Entrée `i` du menu : la commande « Projets » qui la fait, envoyée depuis la liste focalisée
    /// sur sa ligne (elle vise donc cette ligne) ; celle d'une ligne en attente, à la coquille.
    fn run_item(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, item)) = self
            .menu
            .as_ref()
            .and_then(|m| Some((m.key.clone(), *m.items.get(i)?)))
        else {
            return;
        };
        self.close_menu(window, cx);
        window.focus(&self.focus_handle, cx);
        if let MenuItem::Pending(button) = item {
            let action = pending::menu_action(&key, button, self.model.read(cx).snapshot());
            return cx.emit(SidebarEvent::Pending(Box::new(action)));
        }
        if let Some(id) = key.strip_prefix("ext:") {
            return match item {
                MenuItem::ShowWorktree => external::show_space(&self.model, id, cx),
                _ => external::keep_space(&self.model, id, cx),
            };
        }
        // La fenêtre qui montre l'espace passe devant (`activate_workspace`).
        if let (MenuItem::ShowWindow, Some(id)) = (item, key.strip_prefix("ws:")) {
            return cx.emit(SidebarEvent::Activate(id.to_owned()));
        }
        window.dispatch_action(item.command(), cx);
    }

    /// Clavier du menu : ↑/↓ et Tab passent d'une entrée à l'autre (en boucle), Début/Fin aux
    /// bouts, Entrée ou Espace lance l'entrée focalisée, Échap ferme.
    fn menu_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &self.menu else {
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
            ("down", _) | ("tab", _) if !shift => at.map_or(0, |i| (i + 1) % len),
            ("up", _) | ("tab", _) => at.map_or(len - 1, |i| (i + len - 1) % len),
            ("home" | "pageup", _) => 0,
            ("end" | "pagedown", _) => len - 1,
            _ => return,
        };
        cx.stop_propagation();
        window.focus(&menu.focus[to], cx);
        cx.notify();
    }

    /// Ouvre le renommage en place de `ws` : liste focalisée, sa ligne sélectionnée, champ
    /// prérempli et tout sélectionné. Faux si la ligne n'est pas dans le plan.
    pub(crate) fn start_rename(
        &mut self,
        ws: &v1::Workspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = format!("ws:{}", ws.id);
        let plan = self.plan(cx);
        if nav::index(&plan, &key).is_none() {
            return false;
        }
        self.menu = None;
        self.options = None;
        self.filters = None;
        self.select(Some(key), &plan, cx);
        if self.editing.as_ref().is_some_and(|e| e.id == ws.id) {
            return true;
        }
        let name = label(ws);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        input.update(cx, |i, cx| {
            i.select_all(window, cx);
            i.focus(window, cx);
        });
        let events = cx.subscribe_in(&input, window, |v, _, e: &InputEvent, window, cx| {
            match e {
                InputEvent::PressEnter { .. } => v.end_rename(true, window, cx),
                // Focus parti ailleurs (clic hors de la carte) : abandon.
                InputEvent::Blur => v.end_rename(false, window, cx),
                _ => {}
            }
        });
        self.editing = Some(Editing {
            id: ws.id.clone(),
            input,
            _events: events,
        });
        cx.notify();
        true
    }

    /// Fin du renommage : `commit` (Entrée) envoie le nom s'il a changé, sinon (Échap) rien ; la
    /// liste reprend le focus s'il était encore chez elle (dans le champ).
    fn end_rename(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        let input = editing.input.read(cx);
        let name = input.value().trim().to_owned();
        let unchanged = self
            .model
            .read(cx)
            .snapshot()
            .and_then(|s| s.workspaces.iter().find(|w| w.id == editing.id))
            .is_some_and(|ws| label(ws) == name);
        if self.focus_handle.contains_focused(window, cx) {
            window.focus(&self.focus_handle, cx);
        }
        if commit && !unchanged {
            cx.emit(SidebarEvent::Rename {
                id: editing.id,
                name,
            });
        }
        cx.notify();
    }

    /// Ouvre le popover d'options, focus sur sa première entrée.
    fn open_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.editing = None;
        self.filters = None;
        let focus: Vec<FocusHandle> = options::all().map(|_| cx.focus_handle()).collect();
        window.focus(&focus[0], cx);
        self.options = Some(OptionsMenu { focus });
        cx.notify();
    }

    /// Ferme le popover ; ⋯ reprend le focus s'il était dedans (Échap), pas après un clic ailleurs.
    fn close_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.options.take()
            && menu.focus.iter().any(|f| f.is_focused(window))
        {
            window.focus(&self.options_button, cx);
        }
        cx.notify();
    }

    /// Choix ou case : sa clé posée ; le popover reste ouvert.
    fn choose(&mut self, opt: Opt, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            let state = m.state();
            m.update_doc(cx, |d| opt.apply(&state, d));
        });
    }

    /// Clavier du popover : ↑/↓ et Tab passent d'une entrée montrée à l'autre (en boucle),
    /// Début/Fin aux bouts, Échap ferme. Entrée et Espace restent au bouton focalisé, qui se
    /// clique au relâchement : le popover reste ouvert, les prendre ici choisirait deux fois.
    fn options_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &self.options else {
            return;
        };
        let state = self.model.read(cx).state();
        let shown: Vec<&FocusHandle> = options::sections(&state)
            .flat_map(|(_, opts)| opts.iter())
            .filter_map(|o| options::all().position(|a| a == *o))
            .map(|i| &menu.focus[i])
            .collect();
        let len = shown.len();
        let at = shown.iter().position(|f| f.is_focused(window));
        let shift = e.keystroke.modifiers.shift;
        let to = match e.keystroke.key.as_str() {
            "escape" => {
                cx.stop_propagation();
                return self.close_options(window, cx);
            }
            "down" | "tab" if !shift => at.map_or(0, |i| (i + 1) % len),
            "up" | "tab" => at.map_or(len - 1, |i| (i + len - 1) % len),
            "home" | "pageup" => 0,
            "end" | "pagedown" => len - 1,
            _ => return,
        };
        cx.stop_propagation();
        window.focus(shown[to], cx);
        cx.notify();
    }

    /// Le popover ouvert, sous ⋯, son bord droit sur celui du bouton (même forme que le menu).
    fn options_el(
        &self,
        state: &SidebarState,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let menu = self.options.as_ref()?;
        let muted = cx.theme().muted_foreground;
        let mut body = v_flex()
            .id("sidebar-options-popover")
            .role(Role::Menu)
            .aria_label("Options de la barre")
            .debug_selector(|| "sidebar-options-popover".into())
            // Contexte du menu (C7) : ses touches de liste y sont liées à `NoAction`.
            .key_context("SidebarMenu")
            .occlude()
            .on_key_down(
                cx.listener(|v, e: &KeyDownEvent, window, cx| v.options_key(e, window, cx)),
            )
            .on_mouse_down_out(cx.listener(|v, _, window, cx| v.close_options(window, cx)))
            .popover_style(cx)
            .p_1()
            .gap_0p5()
            .min_w(px(200.));
        for (title, opts) in options::sections(state) {
            body = body.child(
                div()
                    .px_2()
                    .pt_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(title),
            );
            for &opt in opts {
                let i = options::all().position(|a| a == opt)?;
                let checked = opt.checked(state);
                let selector = format!("sidebar-option-{}", opt.id());
                body = body.child(
                    Button::new(SharedString::from(selector.clone()))
                        .debug_selector(move || selector)
                        .accessibility_label(opt.label())
                        .toggled(checked)
                        .ghost()
                        .xsmall()
                        .w_full()
                        .justify_start()
                        .track_focus(&menu.focus[i])
                        .child(
                            h_flex()
                                .gap_1p5()
                                .child(div().w(px(10.)).child(if checked { "✓" } else { "" }))
                                .child(opt.label()),
                        )
                        .on_click(cx.listener(move |v, _, _, cx| v.choose(opt, cx))),
                );
            }
        }
        let place = anchored()
            .snap_to_window_with_margin(px(8.))
            .anchor(Anchor::TopRight);
        Some(
            div()
                .absolute()
                .top_full()
                .right_0()
                .child(deferred(place.child(body))),
        )
    }

    /// Ouvre le popover de filtres, focus sur sa première entrée (bouton de la barre, commande
    /// « Filtrer la barre… »).
    pub(crate) fn open_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.editing = None;
        self.options = None;
        self.filters = Some(FiltersMenu {
            focus: HashMap::new(),
        });
        if let Some((_, first)) = self.filter_entries(cx).into_iter().next() {
            window.focus(&first, cx);
        }
        cx.notify();
    }

    /// Ferme le popover ; le bouton reprend le focus s'il était dedans (Échap), pas après un clic
    /// ailleurs.
    fn close_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.filters.take()
            && menu.focus.values().any(|f| f.is_focused(window))
        {
            window.focus(&self.filter_button, cx);
        }
        cx.notify();
    }

    /// Entrées du popover ouvert et leur focus, créé pour un projet apparu depuis l'ouverture.
    fn filter_entries(&mut self, cx: &mut Context<Self>) -> Vec<(filters::Entry, FocusHandle)> {
        let entries = filters::entries(self.model.read(cx).snapshot());
        let Some(menu) = self.filters.as_mut() else {
            return Vec::new();
        };
        entries
            .into_iter()
            .map(|e| {
                let focus = menu
                    .focus
                    .entry(e.id())
                    .or_insert_with(|| cx.focus_handle());
                let focus = focus.clone();
                (e, focus)
            })
            .collect()
    }

    /// Popover ouvert : la poignée d'une case partie (projet masqué, retiré) est oubliée ; si elle
    /// avait le focus, la première entrée le prend (le clavier reste au popover).
    fn prune_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Popover fermé (le cas courant, à chaque notification du modèle) : rien à trier.
        if self.filters.is_none() {
            return;
        }
        let ids: std::collections::HashSet<String> =
            filters::entries(self.model.read(cx).snapshot())
                .iter()
                .map(filters::Entry::id)
                .collect();
        let Some(menu) = self.filters.as_mut() else {
            return;
        };
        let lost = menu
            .focus
            .iter()
            .any(|(id, f)| !ids.contains(id) && f.is_focused(window));
        menu.focus.retain(|id, _| ids.contains(id));
        if lost && let Some((_, first)) = self.filter_entries(cx).into_iter().next() {
            window.focus(&first, cx);
        }
    }

    /// Case cliquée : `filters` réécrit (sauf case grisée) ; le popover reste ouvert.
    fn pick_filter(&mut self, entry: &filters::Entry, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            let f = m.state().filters;
            if !entry.disabled(&f) {
                m.update_doc(cx, |d| d.set("filters", entry.apply(&f)));
            }
        });
    }

    /// Clavier du popover : comme celui des options, la case grisée sautée.
    fn filters_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let f = self.model.read(cx).state().filters;
        let shown: Vec<FocusHandle> = self
            .filter_entries(cx)
            .into_iter()
            .filter(|(e, _)| !e.disabled(&f))
            .map(|(_, focus)| focus)
            .collect();
        let len = shown.len();
        let at = shown.iter().position(|f| f.is_focused(window));
        let shift = e.keystroke.modifiers.shift;
        let to = match e.keystroke.key.as_str() {
            "escape" => {
                cx.stop_propagation();
                return self.close_filters(window, cx);
            }
            _ if len == 0 => return,
            "down" | "tab" if !shift => at.map_or(0, |i| (i + 1) % len),
            "up" | "tab" => at.map_or(len - 1, |i| (i + len - 1) % len),
            "home" | "pageup" => 0,
            "end" | "pagedown" => len - 1,
            _ => return,
        };
        cx.stop_propagation();
        window.focus(&shown[to], cx);
        cx.notify();
    }

    /// Le popover de filtres ouvert, sous son bouton (même forme que celui des options) : les
    /// projets visibles, puis veille, branche par défaut, HEAD détachée, « Effacer les filtres ».
    fn filters_el(
        &mut self,
        state: &SidebarState,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        self.filters.as_ref()?;
        let entries = self.filter_entries(cx);
        let f = &state.filters;
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let mut body = v_flex()
            .id("sidebar-filter-popover")
            .role(Role::Menu)
            .aria_label("Filtres")
            .debug_selector(|| "sidebar-filter-popover".into())
            // Contexte du menu (C14) : ses touches de liste y sont liées à `NoAction`.
            .key_context("SidebarMenu")
            .occlude()
            .on_key_down(
                cx.listener(|v, e: &KeyDownEvent, window, cx| v.filters_key(e, window, cx)),
            )
            .on_mouse_down_out(cx.listener(|v, _, window, cx| v.close_filters(window, cx)))
            .popover_style(cx)
            .p_1()
            .gap_0p5()
            .min_w(px(220.))
            .child(
                div()
                    .px_2()
                    .pt_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child("Projets"),
            );
        for (entry, focus) in entries {
            use filters::Entry;
            if matches!(entry, Entry::HideSleeping | Entry::Clear) {
                body = body.child(div().my_0p5().h(px(1.)).bg(border));
            }
            let checked = entry.checked(f);
            let selector = format!("sidebar-filter-{}", entry.id());
            let label = SharedString::from(entry.label().to_owned());
            let tick = div().w(px(10.)).child(if checked { "✓" } else { "" });
            let clear = entry == Entry::Clear;
            let indent = entry == Entry::ExceptDefault;
            body = body.child(
                Button::new(SharedString::from(selector.clone()))
                    .debug_selector(move || selector)
                    .accessibility_label(label.clone())
                    .when(!clear, |b| b.toggled(checked))
                    .disabled(entry.disabled(f))
                    .ghost()
                    .xsmall()
                    .w_full()
                    .justify_start()
                    .track_focus(&focus)
                    .child(
                        h_flex()
                            .gap_1p5()
                            .when(indent, |r| r.pl_4())
                            .when(!clear, |r| r.child(tick))
                            .child(label),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.pick_filter(&entry, cx))),
            );
        }
        let place = anchored()
            .snap_to_window_with_margin(px(8.))
            .anchor(Anchor::TopRight);
        Some(
            div()
                .absolute()
                .top_full()
                .right_0()
                .child(deferred(place.child(body))),
        )
    }

    /// Bouton de filtre de l'en-tête : « Filtres », ou « Filtres (N) » et la pastille du nombre de
    /// filtres actifs ; son popover dessous.
    fn filter_button_el(
        &mut self,
        state: &SidebarState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let popover = self.filters_el(state, cx);
        let count = match self.model.read(cx).snapshot() {
            Some(snap) => filters::active_count(&filters::effective(&state.filters, snap)),
            None => filters::active_count(&state.filters),
        };
        let name: SharedString = match count {
            0 => "Filtres".into(),
            n => format!("Filtres ({n})").into(),
        };
        let theme = cx.theme();
        let badge = (count > 0).then(|| {
            div()
                .debug_selector(|| "sidebar-filter-count".into())
                .px_1()
                .rounded_full()
                // Neutre : l'ambre (`primary`) est réservé au focus, au non-lu, au setup et au glisser.
                .bg(theme.secondary)
                .text_color(theme.secondary_foreground)
                .text_xs()
                .child(count.to_string())
        });
        div()
            .relative()
            .child(
                Button::new("sidebar-filter")
                    .debug_selector(|| "sidebar-filter".into())
                    .ghost()
                    .xsmall()
                    .tooltip(name.clone())
                    .accessibility_label(name)
                    .track_focus(&self.filter_button)
                    .child(h_flex().gap_0p5().child("▽").children(badge))
                    .on_click(cx.listener(|v, _, window, cx| v.open_filters(window, cx))),
            )
            .children(popover)
    }

    /// Le menu ouvert, sous sa ligne (même forme que celui du terminal).
    fn menu_el(&self, plan: &Plan, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let menu = self.menu.as_ref()?;
        let row = self.scroll.bounds_for_item(nav::index(plan, &menu.key)?)?;
        let items = menu
            .items
            .iter()
            .zip(&menu.focus)
            .enumerate()
            .map(|(i, (item, focus))| {
                let selector = format!("sidebar-menu-{i}");
                Button::new(SharedString::from(selector.clone()))
                    .debug_selector(move || selector)
                    .label(item.label())
                    .accessibility_label(item.label())
                    .ghost()
                    .xsmall()
                    .w_full()
                    .justify_start()
                    .track_focus(focus)
                    .on_click(cx.listener(move |v, _, window, cx| v.run_item(i, window, cx)))
            });
        let items: Vec<_> = items.collect();
        let body = v_flex()
            .id("sidebar-menu")
            .role(Role::Menu)
            .aria_label("Menu de la ligne")
            .debug_selector(|| "sidebar-menu".into())
            .key_context("SidebarMenu")
            .occlude()
            .on_key_down(cx.listener(|v, e: &KeyDownEvent, window, cx| v.menu_key(e, window, cx)))
            .on_mouse_down_out(cx.listener(|v, _, window, cx| v.close_menu(window, cx)))
            .popover_style(cx)
            .p_1()
            .gap_0p5()
            .min_w(px(200.))
            .children(items);
        let place = anchored()
            .snap_to_window_with_margin(px(8.))
            .anchor(Anchor::TopLeft)
            .attach(row, Anchor::BottomLeft);
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(deferred(place.child(body))),
        )
    }

    /// Conteneur commun : hauteur fixe, retrait, fond de l'espace affiché, anneau de sélection
    /// (bordure transparente au repos : rien ne bouge) ; élément de l'arbre lu sous `label`.
    fn base(
        &self,
        key: String,
        label: String,
        height: f32,
        depth: usize,
        p: &Paint,
        cx: &App,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let ring = p.ring == Some(key.as_str());
        let active = p.active == key;
        let selected = self.selected.as_deref() == Some(key.as_str());
        let hint = p.hint.as_ref().filter(|(k, _)| *k == key).map(|(_, z)| *z);
        div()
            .id(SharedString::from(key.clone()))
            .role(Role::TreeItem)
            .aria_label(label)
            .aria_level(depth + 1)
            .aria_selected(selected)
            // Liste focalisée : le lecteur d'écran annonce la ligne choisie, pas la liste.
            .when(selected, |row| row.aria_active_descendant())
            .debug_selector(move || format!("sidebar-row-{key}"))
            .flex_shrink_0()
            .h(nyris_ui::zoom::scaled(height, cx))
            .w_full()
            .pl(px(card::indent(depth)))
            .pr_2()
            .flex()
            .items_center()
            .gap_1p5()
            .text_sm()
            .border_1()
            .border_color(if ring || hint == Some(Zone::Nest) {
                theme.ring
            } else {
                theme.transparent
            })
            .when(active, |row| row.bg(theme.sidebar_accent))
            .when(p.offline, |row| row.opacity(0.5))
            // Ligne d'insertion de 2 px au-dessus ou au-dessous.
            .when_some(hint.filter(|z| *z != Zone::Nest), |row, z| {
                let line = div().absolute().left_0().right_0().h(px(2.)).bg(theme.ring);
                row.relative().child(match z {
                    Zone::Before => line.top_0(),
                    _ => line.bottom_0(),
                })
            })
    }

    fn row(&self, plan: &Plan, i: usize, p: &Paint, cx: &Context<Self>) -> Option<AnyElement> {
        let row = &plan.rows[i];
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let main_terminals = self.model.read(cx).main_terminals();
        let read = row_label(row, p.snap, main_terminals);
        let el = match row {
            Row::OutOfProject => {
                let dot = if main_terminals > 0 {
                    Dot::Live
                } else {
                    Dot::Asleep
                };
                self.base(row.key(), read, COMPACT_HEIGHT, 0, p, cx)
                    .cursor_pointer()
                    .child(dot_el(dot, theme))
                    .child(div().flex_1().min_w_0().truncate().child("Hors projet"))
                    .on_click(
                        cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::Activate(String::new()))),
                    )
            }
            Row::Header {
                key,
                label,
                count,
                depth,
                collapsed,
                kind,
            } => {
                let icon = match kind {
                    HeaderKind::Group => {
                        Some(div().text_color(muted).child("▣").into_any_element())
                    }
                    HeaderKind::Project => key
                        .strip_prefix("project:")
                        .and_then(|id| p.snap.projects.iter().find(|pr| pr.id == id))
                        .map(|pr| mark_el(pr, p)),
                    HeaderKind::Status => key
                        .strip_prefix("status:")
                        .and_then(|id| p.state.statuses.iter().find(|s| s.id == id))
                        .map(|s| {
                            div()
                                .text_xs()
                                .text_color(hex(status_color(&s.color, p.light)))
                                .child("●")
                                .into_any_element()
                        }),
                    HeaderKind::Pinned | HeaderKind::All => None,
                };
                let (target, menu_key) = (key.clone(), key.clone());
                let ghost = label.clone();
                self.base(key.clone(), read, HEADER_HEIGHT, *depth, p, cx)
                    .when_some(Dragged::of(row), |h, dragged| {
                        h.on_drag(dragged, move |_, _, _, cx| {
                            cx.new(|_| Ghost(ghost.clone().into()))
                        })
                    })
                    .aria_expanded(!collapsed)
                    .cursor_pointer()
                    .child(chevron(*collapsed, theme))
                    .children(icon)
                    .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                    .child(div().text_xs().text_color(muted).child(count.to_string()))
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle(&target, cx)))
                    .when(
                        matches!(kind, HeaderKind::Project | HeaderKind::Group),
                        |h| {
                            h.on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |v, _, window, cx| {
                                    v.menu_on_right_click(menu_key.clone(), window, cx)
                                }),
                            )
                        },
                    )
            }
            Row::Workspace { id, depth } => {
                let ws = p.snap.workspaces.iter().find(|w| w.id == *id)?;
                let level = lineage::level(plan, i);
                let folded = lineage::folded(plan, i, p.snap, &p.state.collapsed);
                return Some(self.card(ws, (*depth, level), folded, p, cx));
            }
            Row::Pending { depth, .. } => {
                let base = self.base(row.key(), read, CARD_HEIGHT, *depth, p, cx);
                return Some(pending::paint(base, row, p.snap, cx));
            }
            Row::HiddenProjects { count, collapsed } => self
                .base(row.key(), read, HEADER_HEIGHT, 0, p, cx)
                .aria_expanded(!collapsed)
                .cursor_pointer()
                .child(chevron(*collapsed, theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(format!("Projets masqués ({count})")),
                )
                .on_click(cx.listener(|v, _, _, cx| v.toggle("hidden", cx))),
            Row::HiddenProject { id } => {
                let project = p.snap.projects.iter().find(|pr| pr.id == *id)?;
                let (selector, show) = (format!("sidebar-show-{id}"), id.clone());
                self.base(row.key(), read, HEADER_HEIGHT, 1, p, cx)
                    .text_color(muted)
                    .child(mark_el(project, p))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(project.name.clone()),
                    )
                    .child(
                        Button::new(SharedString::from(selector.clone()))
                            .debug_selector(move || selector)
                            .label("Afficher")
                            .accessibility_label(format!("Afficher le projet {}", project.name))
                            .ghost()
                            .xsmall()
                            // Au clavier : Entrée sur la ligne (la liste est un seul arrêt de Tab).
                            .tab_stop(false)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(SidebarEvent::ShowProject(show.clone()))
                            })),
                    )
            }
            Row::HiddenWorktrees { .. } | Row::HiddenWorktree { .. } => {
                self.external_row(row, read, p, cx)?
            }
        };
        Some(el.into_any_element())
    }

    /// Ligne « N worktrees masqués » (clic : ouvre ou ferme) ou worktree masqué, avec « Afficher »
    /// et « Garder masqué ».
    fn external_row(
        &self,
        row: &Row,
        read: String,
        p: &Paint,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let el = match row {
            Row::HiddenWorktrees { open, depth, .. } => {
                let key = row.key();
                self.base(key.clone(), read.clone(), HEADER_HEIGHT, *depth, p, cx)
                    .aria_expanded(*open)
                    .cursor_pointer()
                    .text_color(muted)
                    .child(chevron(!open, theme))
                    .child(div().flex_1().min_w_0().truncate().child(read))
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle(&key, cx)))
            }
            Row::HiddenWorktree { id, depth } => {
                let ws = p.snap.workspaces.iter().find(|w| w.id == *id)?;
                let name = external::name(ws);
                let button = |kind: &str, text: &'static str, read: String| {
                    let selector = format!("sidebar-{kind}-{id}");
                    Button::new(SharedString::from(selector.clone()))
                        .debug_selector(move || selector)
                        .label(text)
                        .accessibility_label(read)
                        .ghost()
                        .xsmall()
                        // Au clavier : Entrée (« Afficher ») ou Maj-F10 sur la ligne.
                        .tab_stop(false)
                };
                let (show, keep, menu_key) = (id.clone(), id.clone(), row.key());
                let show = button(
                    "showext",
                    "Afficher",
                    format!("Afficher le worktree {name}"),
                )
                .on_click(
                    cx.listener(move |v, _, _, cx| external::show_space(&v.model, &show, cx)),
                );
                let keep = button(
                    "keephidden",
                    "Garder masqué",
                    format!("Garder masqué le worktree {name}"),
                )
                .on_click(
                    cx.listener(move |v, _, _, cx| external::keep_space(&v.model, &keep, cx)),
                );
                self.base(row.key(), read, HEADER_HEIGHT, *depth, p, cx)
                    .text_color(muted)
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(show)
                    .child(keep)
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, _, window, cx| {
                            v.menu_on_right_click(menu_key.clone(), window, cx)
                        }),
                    )
            }
            _ => return None,
        };
        Some(el)
    }

    /// Carte v2 (deux lignes) ou compacte (une ligne, détails en infobulle) ; `(depth, level)` :
    /// profondeur dans le plan, dont `level` niveaux de lignée (18 px chacun) ; `folded` :
    /// `lineage::folded`.
    fn card(
        &self,
        ws: &v1::Workspace,
        (depth, level): (usize, usize),
        folded: Option<bool>,
        p: &Paint,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let dot = card::dot(ws);
        let compact = p.state.card_style == CardStyle::Compact;
        let deletion = pending::deletion(p.snap, &ws.id);
        let title_tip: SharedString = [label(ws), ws.path.clone(), ws.comment.trim().to_owned()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
            .into();
        let editing = self.editing.as_ref().filter(|e| e.id == ws.id);
        let title = div()
            .id(SharedString::from(format!("card-title-{}", ws.id)))
            .flex_1()
            .min_w_0()
            .truncate()
            .when(dot == Dot::Asleep, |t| t.text_color(muted))
            .child(label(ws))
            .when(!compact, |t| {
                t.tooltip(move |window, cx| Tooltip::new(title_tip.clone()).build(window, cx))
            });
        // Contexte à lui (C7) : les touches de la liste ne visent jamais le champ ; Échap annule.
        let title = match editing {
            Some(e) => div()
                .flex_1()
                .min_w_0()
                .key_context("SidebarEdit")
                .on_key_down(cx.listener(|v, e: &KeyDownEvent, window, cx| {
                    if e.keystroke.key == "escape" {
                        cx.stop_propagation();
                        v.end_rename(false, window, cx);
                    }
                }))
                .child(Input::new(&e.input).xsmall().aria_label("Nom de l'espace"))
                .into_any_element(),
            None => title.into_any_element(),
        };
        // Compteur de ports (J5e), en fin du bloc : ligne 2, ou ligne 1 d'une carte compacte.
        let ports = card::ports_label(ws.ports.len()).map(|text| {
            let key = format!("card-ports-ws:{}", ws.id);
            div()
                .debug_selector(move || key)
                .flex_shrink_0()
                .text_xs()
                .text_color(muted)
                .child(text)
        });
        let (ports1, ports2) = if compact {
            (ports, None)
        } else {
            (None, ports)
        };
        // Agents de l'espace (J6c) : un point par rang présent ; rien sans `agent.v1`.
        let agent_counts = crate::agent_badge::AgentStates::global(cx)
            .map(|m| crate::attention::space_counts(m.read(cx), &ws.id))
            .unwrap_or_default();
        let tokens = nyris_ui::tokens(cx);
        let agent_dots = card::agent_dots(&agent_counts)
            .into_iter()
            .map(|(rank, n)| {
                let key = format!("card-agent-{rank}-ws:{}", ws.id);
                // L'infobulle dit l'état en mots : la couleur ne le porte jamais seule.
                let tip: SharedString = crate::attention::model::rank_label(rank, n).into();
                div()
                    .id(SharedString::from(key.clone()))
                    .debug_selector(move || key)
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(card::agent_dot_color(rank, tokens))
                    .child(card::agent_dot_text(rank, n))
            });
        let line1 = h_flex()
            .w_full()
            .min_w_0()
            .gap_1p5()
            .child(dot_el(dot, theme))
            .children(agent_dots)
            .child(title)
            .children(card::review_badge(ws).map(|b| badge_el(&ws.id, b, theme, cx)))
            .children(card::hooks_text(ws).map(|text| {
                let key = format!("card-hooks-ws:{}", ws.id);
                div()
                    .id(SharedString::from(key.clone()))
                    .debug_selector(move || key)
                    .flex_none()
                    .text_xs()
                    .text_color(muted)
                    .child(text)
                    .tooltip(|window, cx| Tooltip::new(card::HOOKS_TIP).build(window, cx))
            }))
            .when(ws.kind == "main", |l| {
                l.child(div().text_xs().text_color(muted).child("★"))
            })
            .when(ws.unread, |l| {
                l.child(div().text_xs().text_color(theme.ring).child("●"))
            })
            .children(ports1);
        let line2 = (!compact).then(|| {
            let key = format!("card-line2-ws:{}", ws.id);
            let line = div().debug_selector(move || key).w_full().min_w_0();
            match deletion {
                Some(op) => line.child(pending::state_line(
                    &op.op_id,
                    &op.kind,
                    &op.phase,
                    op.error.as_ref(),
                    cx,
                )),
                None => line
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .text_xs()
                    .text_color(muted)
                    .child(div().min_w_0().truncate().child(line2(ws, p.state)))
                    .children(chip(ws, p.snap, p.state).map(|text| {
                        let (sel, fold) = (format!("card-chip-ws:{}", ws.id), fold_key(&ws.id));
                        let action = if folded == Some(true) {
                            "déplier"
                        } else {
                            "replier"
                        };
                        div()
                            .id(SharedString::from(sel.clone()))
                            .debug_selector(move || sel)
                            .role(Role::Button)
                            .aria_label(format!("{text}, {action}"))
                            .flex_shrink_0()
                            .px_1()
                            .rounded_sm()
                            .border_1()
                            .border_color(theme.border)
                            .cursor_pointer()
                            .child(text)
                            // La carte ne s'active pas.
                            .on_click(cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.toggle(&fold, cx);
                            }))
                    }))
                    .children(ports2),
            }
        });
        let compact_tip: Option<SharedString> = compact
            .then(|| {
                let place = compact_tip(ws, p.state);
                deletion.map_or(place.clone(), |op| {
                    format!("{}\n{place}", pending::read_deletion(op))
                })
            })
            .filter(|t| !t.is_empty())
            .map(Into::into);
        let id = ws.id.clone();
        let key = format!("ws:{}", ws.id);
        let is_editing = editing.is_some();
        let elsewhere = p.elsewhere.contains(&ws.id);
        let height = if compact { COMPACT_HEIGHT } else { CARD_HEIGHT }
            + if elsewhere {
                card::ELSEWHERE_HEIGHT
            } else {
                0.
            };
        let mut read = with_agents(card_label(ws, p.snap), &agent_counts);
        if ws.muted {
            read.push_str(", notifications coupées");
        }
        if elsewhere {
            read.push_str(", dans une autre fenêtre");
        }
        self.base(format!("ws:{}", ws.id), read, height, depth, p, cx)
            // Lignée : 18 px par niveau au lieu du pas des en-têtes.
            .pl(px(
                card::indent(depth.saturating_sub(level)) + lineage::INDENT * level as f32
            ))
            .when_some(folded, |c, folded| c.aria_expanded(!folded))
            .cursor_pointer()
            .when(ws.gone_at.is_some(), |c| c.opacity(0.5))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(line1)
                    .children(line2)
                    .when(elsewhere, |col| {
                        let key = format!("card-elsewhere-ws:{}", ws.id);
                        col.child(
                            div()
                                .debug_selector(move || key)
                                .text_xs()
                                .text_color(muted)
                                .line_height(nyris_ui::zoom::scaled(card::ELSEWHERE_HEIGHT, cx))
                                .child("Dans une autre fenêtre"),
                        )
                    }),
            )
            .children(
                deletion
                    .map(|op| pending::buttons_el(op, cx))
                    .unwrap_or_default(),
            )
            .when_some(compact_tip, |c, tip| {
                c.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            // En édition, un clic dans le champ ne doit pas activer l'espace, ni la carte glisser.
            .when(!is_editing, |c| {
                let (dragged, ghost) = (Dragged::Workspace(ws.id.clone()), label(ws));
                c.on_click(
                    cx.listener(move |_, _, _, cx| cx.emit(SidebarEvent::Activate(id.clone()))),
                )
                .on_drag(dragged, move |_, _, _, cx| {
                    cx.new(|_| Ghost(ghost.clone().into()))
                })
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, _, window, cx| v.menu_on_right_click(key.clone(), window, cx)),
            )
            .into_any_element()
    }

    /// Section « Agents » (J6c, spec §5.8) : un rang par terminal d'agent vivant, trié comme Orca ;
    /// clic ou Entrée : aller au terminal ; ↑/↓ dans la liste focalisable. Masquée sans `agent.v1`.
    /// Repli gardé dans `ui.sidebar` (`agentsOpen`).
    fn agents(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let model = crate::agent_badge::AgentStates::global(cx)?;
        let model = model.read(cx);
        model.conn()?;
        let theme = cx.theme();
        let tokens = nyris_ui::tokens(cx);
        let open = self.model.read(cx).state().agents_open;
        let snap = self.model.read(cx).snapshot();
        let rows = agents::rows(model, snap);
        let now = crate::review::now_ms();
        let selected = agents_index(&rows, self.agents_selected.as_deref());
        let focused = self.agents_focus.is_focused(window);
        let list = (open && !rows.is_empty()).then(|| {
            v_flex()
                .id("sidebar-agents-list")
                .track_focus(&self.agents_focus)
                .role(Role::List)
                .aria_label("Agents")
                .key_context("SidebarAgents")
                .on_key_down(cx.listener(|v, e: &KeyDownEvent, window, cx| {
                    v.agents_key(&e.keystroke.key, window, cx)
                }))
                .pb_1()
                .children(rows.iter().enumerate().map(|(ix, r)| {
                    let chosen = ix == selected;
                    let terminal = r.terminal.clone();
                    let badge = crate::agent_badge::badge(&r.state, tokens);
                    let color = badge.as_ref().map_or(theme.muted_foreground, |b| b.color);
                    let icon = badge.and_then(|b| b.icon);
                    let name = if r.title.is_empty() {
                        r.name.clone()
                    } else {
                        format!("{} — {}", r.name, r.title)
                    };
                    let second = [
                        format!("{} · {}", r.status, agents::ago(now, r.since_ms)),
                        r.line.clone(),
                    ]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                    let key = format!("sidebar-agent-{ix}");
                    h_flex()
                        .id(SharedString::from(key.clone()))
                        .debug_selector(move || key)
                        .role(Role::ListItem)
                        .aria_label(agents::row_label(r, now))
                        .aria_selected(chosen)
                        .when(chosen && focused, |r| r.aria_active_descendant())
                        .when(chosen && focused, |row| row.bg(theme.list_active))
                        .px_3()
                        .py_0p5()
                        .gap_1p5()
                        .items_start()
                        .cursor_pointer()
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .gap_0p5()
                                .text_color(color)
                                .child(div().text_xs().child("●"))
                                .children(icon.map(|i| {
                                    gpui_kit::component::Icon::new(i).xsmall().text_color(color)
                                })),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_sm().truncate().child(name))
                                .child(
                                    div()
                                        .text_xs()
                                        .truncate()
                                        .text_color(theme.muted_foreground)
                                        .child(second),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(r.space_label.clone()),
                        )
                        .on_click(cx.listener(move |v, _, window, cx| {
                            window.focus(&v.agents_focus, cx);
                            v.agents_selected = Some(terminal.clone());
                            crate::attention::reveal_terminal(&terminal, cx);
                        }))
                }))
        });
        Some(
            v_flex()
                .flex_shrink_0()
                .border_t_1()
                .border_color(theme.sidebar_border)
                .child(
                    section_text(agents::heading(rows.len()).into(), cx)
                        .id("sidebar-agents")
                        .debug_selector(|| "sidebar-agents".into())
                        .role(Role::Button)
                        .aria_expanded(open)
                        .cursor_pointer()
                        .gap_1p5()
                        .child(chevron(!open, theme))
                        .on_click(cx.listener(|v, _, _, cx| v.toggle_agents(cx))),
                )
                .when(open && rows.is_empty(), |col| {
                    col.child(
                        div()
                            .px_3()
                            .pb_2()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child("Aucun agent en cours"),
                    )
                })
                .children(list)
                .into_any_element(),
        )
    }

    /// Section « Agents » repliée ou dépliée (`agentsOpen` de `ui.sidebar`).
    pub(crate) fn toggle_agents(&mut self, cx: &mut Context<Self>) {
        let open = self.model.read(cx).state().agents_open;
        self.model.update(cx, |m, cx| {
            m.update_doc(cx, |d| d.set("agentsOpen", Some(!open)))
        });
        cx.notify();
    }

    /// ↑/↓ : rang choisi ; Entrée ou Espace : aller à son terminal.
    fn agents_key(&mut self, key: &str, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(model) = crate::agent_badge::AgentStates::global(cx) else {
            return;
        };
        let rows = agents::rows(model.read(cx), self.model.read(cx).snapshot());
        if rows.is_empty() {
            return;
        }
        let last = rows.len() - 1;
        let at = agents_index(&rows, self.agents_selected.as_deref());
        match key {
            "down" => self.agents_selected = Some(rows[(at + 1).min(last)].terminal.clone()),
            "up" => self.agents_selected = Some(rows[at.saturating_sub(1)].terminal.clone()),
            "enter" | "space" => {
                let terminal = rows[at].terminal.clone();
                crate::attention::reveal_terminal(&terminal, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for SidebarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.model.read(cx);
        let status = m.status();
        let snap = m.snapshot().cloned();
        let state = m.state();
        let active = match self.active.as_deref() {
            None => String::new(),
            Some("") => super::plan::OUT_OF_PROJECT.to_owned(),
            Some(id) => format!("ws:{id}"),
        };
        let elsewhere = crate::daemon_link::Link::global(cx)
            .map(|link| link.read(cx).spaces_elsewhere(&self.window_id))
            .unwrap_or_default();
        let plan = self.plan(cx);
        let focused = self.focus_handle.is_focused(window);
        let ring = self.selected.as_deref().filter(|_| focused);
        let light = !cx.theme().mode.is_dark();
        // ponytail: pas de liste virtuelle, une centaine de lignes au plus ; `gpui::list` au-delà.
        // Une ligne du plan par enfant de la liste (vide si introuvable) : `scroll_to_item` les
        // compte.
        let rows: Vec<AnyElement> = match &snap {
            Some(snap) if status != ProjectsStatus::Unsupported => {
                let p = Paint {
                    snap,
                    state: &state,
                    active,
                    elsewhere,
                    ring,
                    light,
                    offline: status == ProjectsStatus::Offline,
                    marks: &self.marks,
                    // Indice d'un glisser lâché hors de la liste : plus rien à montrer.
                    hint: (self.drop_hint.clone())
                        .filter(|_| cx.has_active_drag())
                        .map(|h| drag::painted(&plan, h, |i| self.shown(i))),
                };
                (0..plan.rows.len())
                    .map(|i| {
                        self.row(&plan, i, &p, cx)
                            .unwrap_or_else(|| div().into_any_element())
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        let add_keys = shortcut_text(&AddProject, &self.focus_handle, window, cx);
        let new_button = super::new_workspace::header_button(&self.focus_handle, window, cx);
        let empty = empty_state(
            status,
            plan.empty,
            snap.is_some(),
            &self.model,
            add_keys,
            cx,
        );
        let keyboard_focus =
            focused && window.is_window_active() && window.last_input_was_keyboard();
        let menu = self.menu_el(&plan, cx);
        let options = self.options_el(&state, cx);
        let filter = self.filter_button_el(&state, cx);
        let invite = self
            .active
            .as_deref()
            .and_then(|space| super::setup_invite::card(self.model.read(cx), space, cx));
        let theme = cx.theme();
        // Largeur : celle du panneau de la coquille, que sa poignée règle.
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .child(
                section("PROJETS", cx).justify_between().child(
                    h_flex()
                        .child(new_button)
                        .child(
                            div().debug_selector(|| "sidebar-add".into()).child(
                                Button::new("sidebar-add")
                                    .label("⊕")
                                    .accessibility_label("Ajouter un projet")
                                    .ghost()
                                    .xsmall()
                                    .tooltip("Ajouter un projet")
                                    .dropdown_menu(|menu, _, _| {
                                        menu.menu("Ajouter un projet…", Box::new(AddProject))
                                            .menu("Créer un dépôt…", Box::new(CreateRepository))
                                            .menu("Cloner un dépôt…", Box::new(CloneRepository))
                                            .menu("Ajouter un dossier…", Box::new(AddFolder))
                                    }),
                            ),
                        )
                        .child(filter)
                        .child(
                            div()
                                .relative()
                                .debug_selector(|| "sidebar-options".into())
                                .child(
                                    Button::new("sidebar-options-button")
                                        .label("⋯")
                                        .ghost()
                                        .xsmall()
                                        .tooltip("Options de la barre")
                                        .accessibility_label("Options de la barre")
                                        .track_focus(&self.options_button)
                                        .on_click(cx.listener(|v, _, window, cx| {
                                            v.open_options(window, cx)
                                        })),
                                )
                                .children(options),
                        ),
                ),
            )
            .child(
                // Anneau de la liste focalisée au clavier, comme celui des régions F6 ; autour d'elle :
                // sur la liste même, la bordure rognerait la ligne qu'on fait défiler en vue.
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(if keyboard_focus {
                        theme.ring
                    } else {
                        theme.transparent
                    })
                    .child(
                        div()
                            .id("sidebar-list")
                            .role(Role::Tree)
                            .aria_label("Projets")
                            .debug_selector(|| "sidebar-list".into())
                            .key_context("Sidebar")
                            .track_focus(&self.focus_handle)
                            .track_scroll(&self.scroll)
                            .on_action(
                                cx.listener(|v, _: &SelectPrev, w, cx| v.go(Move::Prev, w, cx)),
                            )
                            .on_action(
                                cx.listener(|v, _: &SelectNext, w, cx| v.go(Move::Next, w, cx)),
                            )
                            .on_action(
                                cx.listener(|v, _: &SelectFirst, w, cx| v.go(Move::First, w, cx)),
                            )
                            .on_action(
                                cx.listener(|v, _: &SelectLast, w, cx| v.go(Move::Last, w, cx)),
                            )
                            .on_action(
                                cx.listener(|v, _: &SelectPageUp, w, cx| v.go(Move::PageUp, w, cx)),
                            )
                            .on_action(cx.listener(|v, _: &SelectPageDown, w, cx| {
                                v.go(Move::PageDown, w, cx)
                            }))
                            .on_action(cx.listener(|v, _: &Confirm, w, cx| v.confirm(w, cx)))
                            .on_action(
                                cx.listener(|v, _: &CollapseOrParent, w, cx| v.side(false, w, cx)),
                            )
                            .on_action(
                                cx.listener(|v, _: &ExpandOrChild, w, cx| v.side(true, w, cx)),
                            )
                            .on_action(
                                cx.listener(|v, _: &ToggleCollapse, w, cx| {
                                    v.toggle_selected(w, cx)
                                }),
                            )
                            .on_action(cx.listener(|v, _: &OpenMenu, w, cx| {
                                if v.mine(w, cx)
                                    && let Some(key) = v.selected.clone()
                                {
                                    v.open_menu(key, w, cx)
                                }
                            }))
                            // Liste focalisée elle-même et carte choisie : ⌫ sur un bouton de la
                            // barre ne supprime rien (C12).
                            .on_action(cx.listener(|v, _: &DeleteSelected, w, cx| {
                                if v.mine(w, cx)
                                    && let Some(id) =
                                        v.selected.as_deref().and_then(|k| k.strip_prefix("ws:"))
                                {
                                    cx.emit(SidebarEvent::Delete(id.to_owned()))
                                }
                            }))
                            .on_action(cx.listener(|v, _: &MoveUp, w, cx| v.shift(-1, w, cx)))
                            .on_action(cx.listener(|v, _: &MoveDown, w, cx| v.shift(1, w, cx)))
                            .on_drag_move(cx.listener(|v, e: &DragMoveEvent<Dragged>, _, cx| {
                                v.drag_move(e, cx)
                            }))
                            .on_drop(cx.listener(|v, d: &Dragged, _, cx| v.drop(d, cx)))
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .children(rows)
                            .children(empty),
                    ),
            )
            .children(invite)
            .children(self.agents(window, cx))
            .children(menu)
    }
}

/// Titre de section (« PROJETS », « AGENTS »).
fn section(title: &'static str, cx: &App) -> Div {
    section_text(title.into(), cx)
}

/// `section` d'un texte calculé (« AGENTS 3 »).
fn section_text(title: SharedString, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .flex_shrink_0()
        .h(nyris_ui::zoom::scaled(HEADER_HEIGHT, cx))
        .px(px(card::indent(0)))
        .flex()
        .items_center()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.muted_foreground)
        .child(title)
}

fn chevron(collapsed: bool, theme: &Theme) -> impl IntoElement {
    div()
        .w(px(10.))
        .flex_shrink_0()
        .text_xs()
        .text_color(theme.muted_foreground)
        .child(if collapsed { "▸" } else { "▾" })
}

/// Pastille de PR (`card::review_badge`) : couleurs d'état et de vérifications, jamais l'ambre de
/// l'accent ; grisée hors ligne. Infobulle : titre, état et vérifications.
fn badge_el(id: &str, b: card::ReviewBadge, theme: &Theme, cx: &App) -> impl IntoElement {
    let muted = theme.muted_foreground;
    let tone = |c| if b.stale { muted } else { c };
    let state = match b.state {
        "○" => tone(theme.success),
        "✓" => tone(theme.info),
        "✕" => tone(theme.danger),
        _ => muted,
    };
    let checks = b.checks.map(|g| {
        let color = match g {
            "●" => theme.info,
            "✓" => theme.success,
            _ => theme.danger,
        };
        div().text_color(tone(color)).child(g)
    });
    let sel = format!("card-review-ws:{id}");
    let tip = SharedString::from(b.tip);
    h_flex()
        .id(SharedString::from(sel.clone()))
        .debug_selector(move || sel)
        .flex_shrink_0()
        .gap(nyris_ui::zoom::scaled(2., cx))
        .px(nyris_ui::zoom::scaled(3., cx))
        .rounded_sm()
        .border_1()
        .border_color(theme.border)
        .text_xs()
        .text_color(muted)
        .when(b.stale, |b| b.opacity(0.6))
        .child(div().text_color(state).child(b.state))
        .child(b.text)
        .children(checks)
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
}

fn dot_el(dot: Dot, theme: &Theme) -> impl IntoElement {
    let color = match dot {
        Dot::Live => theme.success,
        Dot::Asleep => theme.muted_foreground,
        Dot::SetupRunning => theme.ring,
        Dot::SetupFailed => theme.danger,
    };
    div()
        .flex_shrink_0()
        .text_xs()
        .text_color(color)
        .child(dot.glyph())
}

/// Marque du projet : son emoji, son icône dans sa couleur, son image, ou ses lettres sur sa
/// couleur.
fn mark_el(project: &v1::Project, p: &Paint) -> AnyElement {
    let fill = hex(if p.light {
        card::badge_color_light(&project.badge_color)
    } else {
        card::badge_color(&project.badge_color)
    });
    let letters = match p.marks.get(&project.id) {
        Some(Mark::Emoji(emoji)) => {
            return div()
                .w(px(16.))
                .flex_shrink_0()
                // Texte long tapé dans « Emoji » : coupé à la marque.
                .overflow_hidden()
                .text_sm()
                .child(emoji.clone())
                .into_any_element();
        }
        Some(Mark::Icon(icon)) => {
            return svg()
                .path(icon.path())
                .size(px(16.))
                .flex_shrink_0()
                .text_color(fill)
                .into_any_element();
        }
        Some(Mark::Image(image)) => {
            let id = project.id.clone();
            return img(image.clone())
                .debug_selector(move || format!("sidebar-mark-image-{id}"))
                .size(px(16.))
                .flex_shrink_0()
                .rounded_sm()
                .into_any_element();
        }
        Some(Mark::Letters(letters)) => letters.clone(),
        // Image en attente, sans marque d'avant : la pastille seule.
        None => String::new(),
    };
    div()
        .size(px(16.))
        .flex_shrink_0()
        .rounded_sm()
        .bg(fill)
        .text_color(hex(card::badge_letters(p.light)))
        .text_size(px(9.))
        .font_weight(FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(letters)
        .into_any_element()
}

/// Branche, « HEAD détachée », ou chemin d'un espace dossier (dossier personnel abrégé en `~`).
fn place(ws: &v1::Workspace) -> String {
    if ws.kind == "folder" {
        tilde(&ws.path)
    } else if ws.detached {
        "HEAD détachée".into()
    } else {
        ws.branch.clone()
    }
}

fn tilde(path: &str) -> String {
    let home = std::env::home_dir().filter(|h| h.parent().is_some());
    match home.and_then(|h| Path::new(path).strip_prefix(h).ok().map(Path::to_owned)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~{MAIN_SEPARATOR}{}", rest.display()),
        None => path.into(),
    }
}

/// Libellé du statut posé ; inconnu : le premier.
fn status_label(ws: &v1::Workspace, state: &SidebarState) -> Option<String> {
    if ws.status.is_empty() {
        return None;
    }
    let statuses = &state.statuses;
    statuses
        .iter()
        .find(|s| s.id == ws.status)
        .or(statuses.first())
        .map(|s| s.label.clone())
}

/// Infobulle d'une carte compacte : « Dossier introuvable » d'abord si l'espace a disparu, puis
/// lieu, note, statut.
fn compact_tip(ws: &v1::Workspace, state: &SidebarState) -> String {
    [
        ws.gone_at.map(|_| "Dossier introuvable".to_owned()),
        Some(place(ws)),
        Some(ws.comment.trim().to_owned()),
        status_label(ws, state),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("\n")
}

/// « 1 espace », « 3 espaces » (0 et 1 au singulier, en français).
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n > 1 { many } else { one })
}

/// Ce que le lecteur d'écran lit d'une ligne (les cartes : `card_label`).
fn row_label(row: &Row, snap: &v1::ProjectSnapshot, main_terminals: usize) -> String {
    let project = |id: &str| snap.projects.iter().find(|p| p.id == id);
    match row {
        Row::OutOfProject => format!(
            "Hors projet, {}",
            count(main_terminals, "terminal", "terminaux")
        ),
        Row::Header {
            label, count: n, ..
        } => {
            format!("{label}, {}", count(*n, "espace", "espaces"))
        }
        Row::Workspace { id, .. } => snap
            .workspaces
            .iter()
            .find(|w| w.id == *id)
            .map(|ws| card_label(ws, snap))
            .unwrap_or_default(),
        Row::HiddenProjects { count: n, .. } => {
            format!("Projets masqués, {}", count(*n, "projet", "projets"))
        }
        Row::HiddenProject { id } => project(id)
            .map(|p| format!("{}, masqué", p.name))
            .unwrap_or_default(),
        Row::Pending { .. } => pending::read(row),
        Row::HiddenWorktrees { count: n, .. } => count(*n, "worktree masqué", "worktrees masqués"),
        Row::HiddenWorktree { id, .. } => snap
            .workspaces
            .iter()
            .find(|w| w.id == *id)
            .map(|ws| format!("{}, worktree masqué", external::name(ws)))
            .unwrap_or_default(),
    }
}

/// Carte lue : nom, projet (groupe d'un espace dossier), lieu, terminaux, non lu, disparu.
fn card_label(ws: &v1::Workspace, snap: &v1::ProjectSnapshot) -> String {
    let owner = match snap.projects.iter().find(|p| p.id == ws.project_id) {
        Some(p) => p.name.clone(),
        None => snap
            .groups
            .iter()
            .find(|g| g.id == ws.group_id)
            .map(|g| g.name.clone())
            .unwrap_or_default(),
    };
    let place = match place(ws) {
        p if ws.kind == "folder" => format!("dossier {p}"),
        p if ws.detached || p.is_empty() => p,
        b => format!("branche {b}"),
    };
    let live = ws.live_terminals as usize;
    [
        label(ws),
        owner,
        place,
        if live > 0 {
            count(live, "terminal actif", "terminaux actifs")
        } else {
            "en veille".into()
        },
        // Ce que disent ◐ et ✕ (`card::dot`).
        match ws.setup_state.as_str() {
            "running" => "setup en cours".into(),
            "failed" => "setup en échec".into(),
            _ => String::new(),
        },
        if ws.unread {
            "non lu".into()
        } else {
            String::new()
        },
        card::review_badge(ws).map(|b| b.aria).unwrap_or_default(),
        card::hooks_text(ws).unwrap_or_default().into(),
        card::ports_label(ws.ports.len())
            .map(|n| format!("{n} à l'écoute"))
            .unwrap_or_default(),
        ws.gone_at
            .map(|_| "dossier introuvable".into())
            .unwrap_or_default(),
        pending::deletion(snap, &ws.id)
            .map(pending::read_deletion)
            .unwrap_or_default(),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(", ")
}

/// Rang du terminal choisi dans la section Agents ; parti ou aucun : le premier.
fn agents_index(rows: &[agents::AgentRow], selected: Option<&str>) -> usize {
    selected
        .and_then(|t| rows.iter().position(|r| r.terminal == t))
        .unwrap_or(0)
}

/// Libellé lu d'une carte complété par ses agents (J6c) : « api, …, 1 agent travaille ».
fn with_agents(mut read: String, c: &crate::attention::model::Counts) -> String {
    if let Some(agents) = crate::attention::model::counts_label(c) {
        read.push_str(", ");
        read.push_str(&agents);
    }
    read
}

/// Ligne 2 d'une carte v2 : lieu, note, statut (chacun masquable) ; les enfants : `chip`.
fn line2(ws: &v1::Workspace, state: &SidebarState) -> String {
    if ws.gone_at.is_some() {
        return "Dossier introuvable".into();
    }
    let show = &state.card;
    [
        show.branch.then(|| place(ws)),
        (show.note && !ws.comment.trim().is_empty()).then(|| "✎".into()),
        show.status.then(|| status_label(ws, state)).flatten(),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" · ")
}

/// Clé repliée pour la ligne `key` : les enfants d'une carte, sinon la ligne elle-même.
fn toggle_key(key: &str) -> String {
    key.strip_prefix("ws:")
        .map_or_else(|| key.to_owned(), fold_key)
}

/// Puce de la ligne 2 : « 1 enfant », « N enfants » (`lineage::children`), masquable.
fn chip(ws: &v1::Workspace, snap: &v1::ProjectSnapshot, state: &SidebarState) -> Option<String> {
    let n = lineage::children(ws, snap);
    (state.card.children && n > 0).then(|| count(n, "enfant", "enfants"))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::sidebar::empty::empty_text;
    use crate::sidebar::options;
    use crate::sidebar::plan::{Empty, fixture, link};
    use crate::sidebar::state::{CardStyle, Filters, GroupBy, ProjectOrder, SidebarDoc};

    /// Setup en cours ou en échec (◐, ✕) : lu aussi, juste après l'état des terminaux.
    #[test]
    fn card_label_tells_the_setup_state() {
        let snap = v1::ProjectSnapshot::default();
        let ws = |setup: &str| v1::Workspace {
            display_name: "x".into(),
            branch: "b".into(),
            live_terminals: 1,
            setup_state: setup.into(),
            ..Default::default()
        };
        for (setup, want) in [
            ("running", "x, branche b, 1 terminal actif, setup en cours"),
            ("failed", "x, branche b, 1 terminal actif, setup en échec"),
            ("succeeded", "x, branche b, 1 terminal actif"),
            ("", "x, branche b, 1 terminal actif"),
        ] {
            assert_eq!(card_label(&ws(setup), &snap), want);
        }
    }

    /// Ports de l'espace lus par AccessKit : « 3 ports à l'écoute » ; aucun : rien.
    #[test]
    fn card_label_tells_the_ports() {
        let snap = v1::ProjectSnapshot::default();
        let ws = |ports: Vec<u32>| v1::Workspace {
            display_name: "x".into(),
            branch: "b".into(),
            live_terminals: 1,
            ports,
            ..Default::default()
        };
        assert_eq!(
            card_label(&ws(vec![3000, 5173, 8080]), &snap),
            "x, branche b, 1 terminal actif, 3 ports à l'écoute"
        );
        assert_eq!(
            card_label(&ws(Vec::new()), &snap),
            "x, branche b, 1 terminal actif"
        );
    }

    struct S<'a> {
        view: Entity<SidebarView>,
        model: Entity<ProjectsModel>,
        cx: &'a mut VisualTestContext,
        /// `Activate` reçus.
        activated: Rc<RefCell<Vec<String>>>,
        /// `Drop` reçus.
        dropped: Rc<RefCell<Vec<DropEffect>>>,
    }

    impl S<'_> {
        fn frame(&mut self) {
            self.cx.update(|window, _| window.refresh());
            self.cx.run_until_parked();
        }

        fn bounds(&mut self, key: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
            self.cx.debug_bounds(format!("sidebar-row-{key}").leak())
        }

        fn click(&mut self, key: &str) {
            let b = self.bounds(key).unwrap_or_else(|| panic!("{key} absent"));
            self.cx.simulate_click(b.center(), Modifiers::none());
            self.frame();
        }

        fn update_doc(&mut self, f: impl FnOnce(&mut SidebarDoc)) {
            self.model.update(self.cx, |m, cx| m.update_doc(cx, f));
            self.frame();
        }

        /// Fenêtre active, focus sur la liste.
        fn focus_list(&mut self) {
            let view = self.view.clone();
            self.cx.update(|window, cx| {
                window.activate_window();
                window.focus(&view.read(cx).focus_handle().clone(), cx);
            });
            self.frame();
        }

        fn keys(&mut self, keys: &str) {
            self.cx.simulate_keystrokes(keys);
            self.frame();
        }

        fn selected(&mut self) -> Option<String> {
            self.view.read_with(self.cx, |v, _| v.selected.clone())
        }

        /// Arbre d'accessibilité de la dernière image.
        fn a11y(&mut self) -> serde_json::Value {
            let json = self
                .cx
                .update(|window, _| window.debug_a11y_tree_json())
                .expect("accessibilité activée");
            serde_json::from_str(&json).unwrap()
        }

        /// Clé du nœud de l'élément `id` dans `tree`.
        fn node<'t>(tree: &'t serde_json::Value, id: &str) -> Option<&'t String> {
            let name = format!("Name(\"{id}\")");
            tree["nodes"]
                .as_object()?
                .iter()
                .find(|(_, n)| n["element_id"] == name.as_str())
                .map(|(k, _)| k)
        }

        /// Propriétés d'accessibilité de l'élément `id`.
        fn aria(&mut self, id: &str) -> serde_json::Value {
            let tree = self.a11y();
            let key = Self::node(&tree, id).unwrap_or_else(|| panic!("{id} absent de {tree}"));
            tree["nodes"][key]["aria"].clone()
        }

        fn collapsed(&mut self) -> std::collections::BTreeSet<String> {
            self.model.read_with(self.cx, |m, _| m.state().collapsed)
        }

        /// Glisser à la souris du centre de la ligne `from` jusqu'à `to`, bouton gauche tenu : un
        /// premier mouvement passe le seuil (le glisser part), le second vise, puis on lâche.
        fn drag(&mut self, from: &str, to: Point<Pixels>) {
            let start = self
                .bounds(from)
                .unwrap_or_else(|| panic!("{from} absent"))
                .center();
            let none = Modifiers::none();
            self.cx.simulate_mouse_down(start, MouseButton::Left, none);
            let past = start + point(px(0.), px(4.));
            self.cx.simulate_mouse_move(past, MouseButton::Left, none);
            self.frame();
            self.cx.simulate_mouse_move(to, MouseButton::Left, none);
            self.frame();
            self.cx.simulate_mouse_up(to, MouseButton::Left, none);
            self.frame();
        }
    }

    /// Barre seule dans une fenêtre, sans démon ; instantané de la tâche 2.
    fn setup(cx: &mut TestAppContext) -> S<'_> {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            nyris_ui::init(cx, ThemeChoice::System, &dir.path().join("themes"));
            crate::keymap::install_defaults(cx);
        });
        let model = cx.new(|_| ProjectsModel::new());
        let m = model.clone();
        let (view, cx) = cx.add_window_view(|window, cx| SidebarView::new(m, window, cx));
        let activated = Rc::new(RefCell::new(Vec::new()));
        let dropped = Rc::new(RefCell::new(Vec::new()));
        let (seen, drops) = (activated.clone(), dropped.clone());
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, e: &SidebarEvent, _| match e {
                SidebarEvent::Activate(id) => seen.borrow_mut().push(id.clone()),
                SidebarEvent::Drop(effect) => drops.borrow_mut().push(effect.clone()),
                _ => {}
            })
            .detach()
        });
        let mut s = S {
            view,
            model,
            cx,
            activated,
            dropped,
        };
        s.model.update(s.cx, |m, cx| m.set_snapshot(fixture(), cx));
        s.frame();
        s
    }

    /// Carte `w10` lâchée 3 px sous le haut de `w2` : `w10` passe avant `w2` (rang au-dessus du
    /// sien), sans activer d'espace.
    #[gpui::test]
    fn drag_card_between_cards_emits_ranks(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_resize(gpui::size(px(320.), px(800.)));
        s.frame();
        let w2 = s.bounds("ws:w2").unwrap();
        s.drag("ws:w10", point(w2.center().x, w2.top() + px(3.)));
        let dropped = s.dropped.borrow().clone();
        let [DropEffect::Ranks { ranks, switch }] = &dropped[..] else {
            panic!("un dépôt attendu : {dropped:?}");
        };
        assert_eq!(*switch, None, "tri déjà manuel");
        assert_eq!(ranks.len(), 1, "{ranks:?}");
        assert_eq!(
            (ranks[0].kind.as_str(), ranks[0].id.as_str()),
            ("workspace", "w10")
        );
        assert!(ranks[0].value > 1000., "au-dessus de w2 (1000)");
        assert!(s.activated.borrow().is_empty());
    }

    #[gpui::test]
    fn drag_card_onto_pinned_header_emits_pin(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_resize(gpui::size(px(320.), px(800.)));
        s.frame();
        let pinned = s.bounds("pinned").unwrap().center();
        s.drag("ws:w2", pinned);
        assert_eq!(*s.dropped.borrow(), [DropEffect::Pin("w2".into())]);
    }

    /// Review Important 1 : l'instantané change entre le dernier mouvement et le lâcher. Une ligne
    /// insérée au-dessus décale les index : le dépôt va quand même sur la carte visée ; la carte
    /// visée partie : aucun dépôt.
    #[gpui::test]
    fn drop_after_refresh_follows_the_aimed_key(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_resize(gpui::size(px(320.), px(800.)));
        s.frame();
        let none = Modifiers::none();
        let aim_then = |s: &mut S, change: &dyn Fn(&mut v1::ProjectSnapshot)| {
            let start = s.bounds("ws:w10").unwrap().center();
            s.cx.simulate_mouse_down(start, MouseButton::Left, none);
            s.cx.simulate_mouse_move(start + point(px(0.), px(4.)), MouseButton::Left, none);
            s.frame();
            let w2 = s.bounds("ws:w2").unwrap();
            let aim = point(w2.center().x, w2.top() + px(3.));
            s.cx.simulate_mouse_move(aim, MouseButton::Left, none);
            s.frame();
            let mut snap = fixture();
            change(&mut snap);
            s.model.update(s.cx, |m, cx| m.set_snapshot(snap, cx));
            s.cx.simulate_mouse_up(aim, MouseButton::Left, none);
            s.frame();
        };
        // Un espace épinglé de plus : une ligne de plus au-dessus de w2.
        aim_then(&mut s, &|snap| {
            let mut extra = snap
                .workspaces
                .iter()
                .find(|w| w.id == "feat-a")
                .unwrap()
                .clone();
            extra.id = "new".into();
            extra.pinned = true;
            snap.workspaces.push(extra);
        });
        let dropped = s.dropped.borrow().clone();
        let [DropEffect::Ranks { ranks, .. }] = &dropped[..] else {
            panic!("un dépôt attendu : {dropped:?}");
        };
        assert_eq!(ranks[0].id, "w10");
        assert!(ranks[0].value > 1000., "au-dessus de w2 : {ranks:?}");
        s.dropped.borrow_mut().clear();
        s.model.update(s.cx, |m, cx| m.set_snapshot(fixture(), cx));
        s.frame();
        // w2 partie avant le lâcher : rien.
        aim_then(&mut s, &|snap| snap.workspaces.retain(|w| w.id != "w2"));
        assert!(s.dropped.borrow().is_empty(), "{:?}", s.dropped.borrow());
    }

    /// Final I1 : une carte au bord bas de « Épinglés » ou d'un en-tête de statut : le contour, pas
    /// de ligne d'insertion (ni l'épinglage ni le statut n'ont de place) ; le dépôt épingle ou pose
    /// le statut.
    #[gpui::test]
    fn drag_on_pinned_or_status_header_edge_shows_outline(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        // Assez haute pour que les en-têtes visés soient loin de la bande de défilement du bas.
        s.cx.simulate_resize(gpui::size(px(320.), px(1400.)));
        s.frame();
        let aim = |s: &mut S, header: &str| {
            let start = s.bounds("ws:w10").unwrap().center();
            let b = s.bounds(header).unwrap();
            let aim = point(b.center().x, b.bottom() - px(1.));
            let none = Modifiers::none();
            s.cx.simulate_mouse_down(start, MouseButton::Left, none);
            s.cx.simulate_mouse_move(start + point(px(0.), px(4.)), MouseButton::Left, none);
            s.frame();
            s.cx.simulate_mouse_move(aim, MouseButton::Left, none);
            s.frame();
            let hint = s.view.read_with(s.cx, |v, _| v.drop_hint.clone());
            s.cx.simulate_mouse_up(aim, MouseButton::Left, none);
            s.frame();
            hint
        };
        assert_eq!(aim(&mut s, "pinned"), Some(("pinned".into(), Zone::Nest)));
        assert_eq!(*s.dropped.borrow(), [DropEffect::Pin("w10".into())]);
        s.dropped.borrow_mut().clear();
        s.model.update(s.cx, |m, cx| {
            m.update_doc(cx, |d| d.set("groupBy", Some("status")))
        });
        s.frame();
        let header = "status:in-review";
        assert_eq!(aim(&mut s, header), Some((header.into(), Zone::Nest)));
        let status = DropEffect::Status {
            workspace_id: "w10".into(),
            status: "in-review".into(),
        };
        assert_eq!(*s.dropped.borrow(), [status]);
    }

    /// Lâchée sur elle-même : ni dépôt, ni activation, ni indice resté peint.
    #[gpui::test]
    fn drag_onto_self_emits_nothing(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_resize(gpui::size(px(320.), px(800.)));
        s.frame();
        let w2 = s.bounds("ws:w2").unwrap();
        s.drag("ws:w2", point(w2.center().x, w2.top() + px(2.)));
        assert!(s.dropped.borrow().is_empty());
        assert!(s.activated.borrow().is_empty());
        assert_eq!(s.view.read_with(s.cx, |v, _| v.drop_hint.clone()), None);
    }

    /// Fenêtre plus courte que la liste (C20) : un glisser au bas de la liste la fait défiler.
    #[gpui::test]
    fn drag_near_bottom_scrolls(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_resize(gpui::size(px(320.), px(400.)));
        s.frame();
        let list = s.cx.debug_bounds("sidebar-list").unwrap();
        let offset = |s: &mut S| s.view.read_with(s.cx, |v, _| v.scroll.offset().y);
        assert_eq!(offset(&mut s), px(0.));
        // Une carte peinte dans la partie visible (C20).
        let start = s.bounds("ws:feat-a").unwrap().center();
        assert!(start.y < list.bottom());
        let none = Modifiers::none();
        s.cx.simulate_mouse_down(start, MouseButton::Left, none);
        s.cx.simulate_mouse_move(start + point(px(0.), px(4.)), MouseButton::Left, none);
        s.frame();
        let bottom = point(list.center().x, list.bottom() - px(2.));
        s.cx.simulate_mouse_move(bottom, MouseButton::Left, none);
        s.frame();
        assert!(offset(&mut s) < px(0.), "défilé vers le bas");
        for _ in 0..3 {
            s.cx.simulate_mouse_move(bottom, MouseButton::Left, none);
            s.frame();
        }
        // Défilée, la ligne visée est celle peinte sous la souris.
        let target = s.bounds("ws:gitlab-mr").unwrap();
        let aim = point(target.center().x, target.top() + px(3.));
        s.cx.simulate_mouse_move(aim, MouseButton::Left, none);
        s.frame();
        assert!(offset(&mut s) < px(-30.));
        assert_eq!(
            s.view.read_with(s.cx, |v, _| v.drop_hint.clone()),
            Some(("ws:gitlab-mr".into(), Zone::Before))
        );
        s.cx.simulate_mouse_up(aim, MouseButton::Left, none);
        s.frame();
    }

    /// Alt-↓ sur `w2` sélectionnée : un dépôt de rangs (elle passe sous `w10`).
    #[gpui::test]
    fn alt_down_emits_ranks(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.focus_list();
        s.view
            .update(s.cx, |v, _| v.selected = Some("ws:w2".into()));
        s.keys("alt-down");
        let dropped = s.dropped.borrow().clone();
        let [DropEffect::Ranks { ranks, .. }] = &dropped[..] else {
            panic!("un dépôt attendu : {dropped:?}");
        };
        let ids: Vec<&str> = ranks.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["w10", "w2", "gone", "orca", "Zeta"]);
        // Premier de ses frères : Alt-↑ ne fait rien ; sur `w10`, il la remonte.
        s.keys("alt-up");
        assert_eq!(s.dropped.borrow().len(), 1, "au bord");
        s.view
            .update(s.cx, |v, _| v.selected = Some("ws:w10".into()));
        s.keys("alt-up");
        assert_eq!(s.dropped.borrow().len(), 2, "Alt-↑");
    }

    /// Review Focus 5 (C14) : Alt-↑/↓ dans le champ de renommage et dans le menu ne font rien ;
    /// le champ garde son texte et sa sélection (tout), le menu reste ouvert.
    #[gpui::test]
    fn alt_arrows_inert_in_rename_and_menu(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.focus_list();
        let ws = fixture()
            .workspaces
            .into_iter()
            .find(|w| w.id == "w2")
            .unwrap();
        s.view.update_in(s.cx, |v, window, cx| {
            assert!(v.start_rename(&ws, window, cx))
        });
        s.frame();
        s.keys("alt-up alt-down");
        assert!(s.dropped.borrow().is_empty());
        let text = |s: &mut S| s.view.read_with(s.cx, |v, cx| v.editing_text(cx));
        assert_eq!(
            text(&mut s).as_deref(),
            Some("w2"),
            "champ ouvert, texte gardé"
        );
        s.cx.simulate_input("z");
        s.frame();
        assert_eq!(
            text(&mut s).as_deref(),
            Some("z"),
            "tout encore sélectionné"
        );
        s.keys("escape");
        assert_eq!(s.selected().as_deref(), Some("ws:w2"));
        s.keys("shift-f10");
        assert!(s.cx.debug_bounds("sidebar-menu").is_some());
        s.keys("alt-down alt-up");
        assert!(s.dropped.borrow().is_empty());
        assert!(s.cx.debug_bounds("sidebar-menu").is_some(), "menu ouvert");
    }

    /// Lecteur d'écran : arbre « Projets », cartes et en-têtes nommés, niveaux, état replié, ligne
    /// sélectionnée.
    #[gpui::test]
    fn a11y_tree_reads_cards(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_accessibility_activation();
        s.focus_list();
        s.keys("down");
        let list = s.aria("sidebar-list");
        assert_eq!(list["role"], "Tree");
        assert_eq!(list["label"], "Projets");
        let w2 = s.aria("ws:w2");
        assert_eq!(w2["role"], "TreeItem");
        assert_eq!(
            w2["label"],
            "w2, orca, branche w2, 2 terminaux actifs, non lu"
        );
        assert_eq!(w2["level"], 3);
        assert_eq!(w2["selected"], false);
        let orca = s.aria("project:p-orca");
        assert_eq!(orca["role"], "TreeItem");
        assert_eq!(orca["label"], "orca, 5 espaces");
        assert_eq!(orca["level"], 2);
        assert_eq!(orca["expanded"], true);
        let out = s.aria("out");
        assert_eq!(out["label"], "Hors projet, 0 terminal");
        assert_eq!(out["selected"], true, "sélection au clavier");
        let tree = s.a11y();
        assert_eq!(
            tree["active_descendant_focus"].as_str(),
            S::node(&tree, "out").map(String::as_str),
            "ligne sélectionnée annoncée"
        );
        assert_eq!(
            s.aria("ws:w10")["label"],
            "w10, orca, HEAD détachée, en veille"
        );
        assert_eq!(
            s.aria("ws:gone")["label"],
            "gone, orca, branche gone, en veille, dossier introuvable"
        );
        assert_eq!(
            s.aria("ws:notes")["label"],
            "notes, Folders, dossier /r/notes, en veille"
        );
        assert_eq!(s.aria("hidden")["expanded"], true);
        assert_eq!(s.aria("sidebar-add")["label"], "Ajouter un projet");
        assert_eq!(
            s.aria("sidebar-show-p-old")["label"],
            "Afficher le projet old"
        );
        s.click("project:p-orca");
        let orca = s.aria("project:p-orca");
        assert_eq!(orca["label"], "orca, 5 espaces");
        assert_eq!(orca["expanded"], false, "replié");
    }

    /// Chaque ligne du golden de référence est peinte, dans son ordre, de haut en bas.
    #[gpui::test]
    fn rows_follow_plan(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let plan = s.view.read_with(s.cx, |v, cx| v.plan(cx));
        assert_eq!(
            plan.dump(),
            crate::sidebar::plan::golden("group-by-project")
        );
        let mut above = None;
        for row in &plan.rows {
            let key = row.key();
            let y = s
                .bounds(&key)
                .unwrap_or_else(|| panic!("{key} absent"))
                .origin
                .y;
            assert!(
                above.is_none_or(|above| y > above),
                "{key} pas sous la précédente"
            );
            above = Some(y);
        }
    }

    #[gpui::test]
    fn row_heights(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let height = |s: &mut S, key| s.bounds(key).unwrap().size.height;
        assert_eq!(height(&mut s, "project:p-orca"), px(HEADER_HEIGHT));
        assert_eq!(height(&mut s, "ws:w2"), px(CARD_HEIGHT));
        s.update_doc(|d| d.set("cardStyle", Some(CardStyle::Compact)));
        assert_eq!(height(&mut s, "ws:w2"), px(COMPACT_HEIGHT));
        assert!(s.cx.debug_bounds("card-line2-ws:w2").is_none());
    }

    #[gpui::test]
    fn gone_card_says_folder_missing(cx: &mut TestAppContext) {
        let s = setup(cx);
        assert!(s.cx.debug_bounds("card-line2-ws:gone").is_some());
        let snap = fixture();
        let state = SidebarDoc::default().resolve();
        let ws = |id: &str| snap.workspaces.iter().find(|w| w.id == id).unwrap();
        assert_eq!(line2(ws("gone"), &state), "Dossier introuvable");
        assert_eq!(line2(ws("w2"), &state), "w2 · En revue");
        assert_eq!(line2(ws("w10"), &state), "HEAD détachée");
        assert_eq!(compact_tip(ws("gone"), &state), "Dossier introuvable\ngone");
        assert_eq!(compact_tip(ws("w2"), &state), "w2\nEn revue");
    }

    /// Puce « N enfants » : enfants dont le lien vise l'instance courante du parent ; un lien
    /// périmé (parent recréé, autre `instance_id`) ou deux instances vides ne comptent pas. La
    /// ligne 2 n'en dit plus rien.
    #[test]
    fn children_need_matching_instance() {
        let mut snap = fixture();
        let state = SidebarDoc::default().resolve();
        for w in &mut snap.workspaces {
            match w.id.as_str() {
                "api" => w.instance_id = "i-api".into(),
                "api-y" => {
                    w.parent_id = "api".into();
                    w.parent_instance_id = "i-api".into();
                }
                "w2" => {
                    w.parent_id = "api".into();
                    w.parent_instance_id = "i-old".into();
                }
                // Deux instances vides.
                "w10" => w.parent_id = "Zeta".into(),
                _ => {}
            }
        }
        let ws = |id: &str| snap.workspaces.iter().find(|w| w.id == id).unwrap();
        assert_eq!(line2(ws("api"), &state), "api");
        assert_eq!(chip(ws("api"), &snap, &state).as_deref(), Some("1 enfant"));
        assert_eq!(chip(ws("Zeta"), &snap, &state), None);
        link(
            &mut snap,
            &[("api-y", "api"), ("w10", "w2"), ("Zeta", "w2")],
        );
        let ws = |id: &str| snap.workspaces.iter().find(|w| w.id == id).unwrap();
        assert_eq!(chip(ws("w2"), &snap, &state).as_deref(), Some("2 enfants"));
        let mut hidden = state.clone();
        hidden.card.children = false;
        assert_eq!(chip(ws("w2"), &snap, &hidden), None, "masquée par l'option");
    }

    /// Instantané lié : `w10` enfant de `w2`, `Zeta` enfant de `w10`.
    fn lineage_setup(cx: &mut TestAppContext) -> S<'_> {
        let mut s = setup(cx);
        let mut snap = fixture();
        link(&mut snap, &[("w10", "w2"), ("Zeta", "w10")]);
        s.model.update(s.cx, |m, cx| m.set_snapshot(snap, cx));
        s.frame();
        s
    }

    fn select_key(s: &mut S, key: &str) {
        s.focus_list();
        let key = key.to_owned();
        s.view.update(s.cx, |v, _| v.selected = Some(key));
        s.frame();
    }

    /// Retrait de la carte : 18 px par niveau de lignée (Orca, `SIDEBAR_TREE_INDENT`). Les lignes
    /// prennent toute la largeur (`pl`) : l'écart se lit sur leur contenu.
    #[gpui::test]
    fn child_indent_is_18px_per_level(cx: &mut TestAppContext) {
        let mut s = lineage_setup(cx);
        let x = |s: &mut S, id: &str| {
            s.cx.debug_bounds(format!("card-line2-ws:{id}").leak())
                .unwrap_or_else(|| panic!("{id} absent"))
                .origin
                .x
        };
        assert_eq!(x(&mut s, "Zeta") - x(&mut s, "w2"), px(36.));
        assert_eq!(x(&mut s, "w10") - x(&mut s, "w2"), px(18.));
        assert_eq!(x(&mut s, "gone"), x(&mut s, "w2"));
    }

    #[gpui::test]
    fn chip_counts_children(cx: &mut TestAppContext) {
        let mut s = lineage_setup(cx);
        let (snap, state) = s
            .model
            .read_with(s.cx, |m, _| (m.snapshot().cloned().unwrap(), m.state()));
        let ws = |id: &str| snap.workspaces.iter().find(|w| w.id == id).unwrap();
        assert_eq!(chip(ws("w2"), &snap, &state).as_deref(), Some("1 enfant"));
        assert!(s.cx.debug_bounds("card-chip-ws:w2").is_some());
        assert!(s.cx.debug_bounds("card-chip-ws:Zeta").is_none());
        s.update_doc(|d| d.set("cardStyle", Some(CardStyle::Compact)));
        assert!(
            s.cx.debug_bounds("card-chip-ws:w2").is_none(),
            "compacte : pas de puce"
        );
    }

    /// Clic sur la puce : `children:w2` replié dans `ui.sidebar`, descendants ôtés, sans activer
    /// l'espace ; second clic : dépliés.
    #[gpui::test]
    fn chip_click_collapses_children(cx: &mut TestAppContext) {
        let mut s = lineage_setup(cx);
        let click = |s: &mut S| {
            let b = s.cx.debug_bounds("card-chip-ws:w2").expect("puce");
            s.cx.simulate_click(b.center(), Modifiers::none());
            s.frame();
        };
        click(&mut s);
        assert!(s.collapsed().contains("children:w2"));
        assert!(s.bounds("ws:w10").is_none() && s.bounds("ws:Zeta").is_none());
        assert!(s.activated.borrow().is_empty(), "la carte ne s'active pas");
        click(&mut s);
        assert!(s.collapsed().is_empty());
        assert!(s.bounds("ws:Zeta").is_some());
    }

    #[gpui::test]
    fn left_on_child_selects_parent(cx: &mut TestAppContext) {
        let mut s = lineage_setup(cx);
        select_key(&mut s, "ws:Zeta");
        s.keys("left");
        assert_eq!(s.selected().as_deref(), Some("ws:w10"));
    }

    /// C15 : ← replie une carte aux enfants posés, puis va au parent ; → déplie, puis va au
    /// premier enfant ; Espace bascule.
    #[gpui::test]
    fn left_folds_then_goes_to_parent(cx: &mut TestAppContext) {
        let mut s = lineage_setup(cx);
        select_key(&mut s, "ws:w10");
        s.keys("left");
        assert!(s.collapsed().contains("children:w10"), "← replie");
        assert!(s.bounds("ws:Zeta").is_none());
        assert_eq!(s.selected().as_deref(), Some("ws:w10"));
        s.keys("left");
        assert_eq!(s.selected().as_deref(), Some("ws:w2"), "← parent");
        s.keys("down right");
        assert!(s.collapsed().is_empty(), "→ déplie");
        s.keys("right");
        assert_eq!(s.selected().as_deref(), Some("ws:Zeta"), "→ premier enfant");
        s.keys("left space");
        assert_eq!(s.selected().as_deref(), Some("ws:w10"));
        assert!(s.collapsed().contains("children:w10"), "Espace replie");
        s.keys("space");
        assert!(s.collapsed().is_empty(), "Espace déplie");
        assert!(s.activated.borrow().is_empty());
    }

    #[gpui::test]
    fn click_card_emits_activate(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.click("ws:api");
        s.click("out");
        assert_eq!(*s.activated.borrow(), ["api", ""]);
    }

    #[gpui::test]
    fn click_header_collapses(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        assert!(s.bounds("ws:w2").is_some());
        s.click("project:p-orca");
        let collapsed = s.model.read_with(s.cx, |m, _| m.state().collapsed);
        assert!(collapsed.contains("project:p-orca"), "{collapsed:?}");
        assert!(s.bounds("ws:w2").is_none());
        s.click("project:p-orca");
        assert!(s.bounds("ws:w2").is_some());
    }

    #[gpui::test]
    fn empty_states(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        assert!(s.cx.debug_bounds("sidebar-empty").is_none());
        // Liste jamais focalisée avant la tâche 4.
        s.cx.update(|window, cx| {
            assert!(!s.view.read(cx).focus_handle().is_focused(window));
        });

        s.update_doc(|d| {
            d.set(
                "filters",
                Some(serde_json::json!({"projects": ["p-empty"]})),
            )
        });
        assert_eq!(
            s.view.read_with(s.cx, |v, cx| v.plan(cx).empty),
            Some(Empty::Filtered)
        );
        assert!(s.cx.debug_bounds("sidebar-empty").is_some());
        let button = s.cx.debug_bounds("sidebar-clear-filters").expect("bouton");
        s.cx.simulate_click(button.center(), Modifiers::none());
        s.frame();
        let filters = s.model.read_with(s.cx, |m, _| m.state().filters);
        assert_eq!(filters, Filters::default());
        assert!(s.cx.debug_bounds("sidebar-empty").is_none());

        s.model
            .update(s.cx, |m, cx| m.set_status(ProjectsStatus::Unsupported, cx));
        s.frame();
        assert!(s.cx.debug_bounds("sidebar-empty").is_some());
        assert!(s.cx.debug_bounds("sidebar-clear-filters").is_none());
        assert!(s.bounds("out").is_none(), "aucune ligne");
        let text = empty_text(ProjectsStatus::Unsupported, Some(Empty::Filtered), true);
        assert!(text.unwrap().starts_with("Démon trop ancien"));
        assert_eq!(
            empty_text(ProjectsStatus::Connecting, None, false),
            Some("Chargement des projets…")
        );
        assert_eq!(empty_text(ProjectsStatus::Ready, None, true), None);
    }

    /// Espace replie et déplie l'en-tête sélectionné, rien sur un espace ; Entrée sur un en-tête
    /// aussi ; ← / → replient, déplient, vont au parent ou au premier enfant.
    #[gpui::test]
    fn space_toggles_header(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.focus_list();
        s.keys("down down");
        assert_eq!(s.selected().as_deref(), Some("pinned"));
        s.keys("space");
        assert!(s.collapsed().contains("pinned"));
        assert!(s.bounds("ws:feat-a").is_none());
        s.keys("space");
        assert!(s.collapsed().is_empty());
        s.keys("enter");
        assert!(s.collapsed().contains("pinned"), "Entrée sur un en-tête");
        s.keys("right");
        assert!(s.collapsed().is_empty(), "→ déplie");
        s.keys("right");
        assert_eq!(
            s.selected().as_deref(),
            Some("ws:feat-a"),
            "→ premier enfant"
        );
        s.keys("space");
        assert!(s.collapsed().is_empty(), "rien sur un espace");
        s.keys("left");
        assert_eq!(s.selected().as_deref(), Some("pinned"), "← parent");
        s.keys("left");
        assert!(s.collapsed().contains("pinned"), "← replie");
        assert!(s.activated.borrow().is_empty());
        s.keys("up enter");
        assert_eq!(*s.activated.borrow(), [""], "Entrée sur « Hors projet »");
    }

    /// Fin sur une barre courte : la dernière ligne défile en vue.
    #[gpui::test]
    fn selection_scrolls_into_view(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_resize(gpui::size(px(300.), px(400.)));
        s.frame();
        let list = |s: &mut S| s.cx.debug_bounds("sidebar-list").unwrap();
        let bottom = list(&mut s).bottom();
        assert!(
            s.bounds("hidden:p-old").unwrap().bottom() > bottom,
            "hors vue"
        );
        s.focus_list();
        s.keys("end");
        assert_eq!(s.selected().as_deref(), Some("hidden:p-old"));
        let row = s.bounds("hidden:p-old").unwrap();
        assert!(row.bottom() <= list(&mut s).bottom(), "{row:?}");
        s.keys("home");
        assert!(s.bounds("out").unwrap().top() >= list(&mut s).top());
    }

    /// Plan relu sans la ligne sélectionnée : la sélection passe à celle qui la suivait.
    #[gpui::test]
    fn selection_follows_replan(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.view
            .update(s.cx, |v, _| v.selected = Some("ws:w10".into()));
        let mut snap = fixture();
        snap.workspaces.retain(|w| w.id != "w10");
        s.model.update(s.cx, |m, cx| m.set_snapshot(snap, cx));
        s.frame();
        assert_eq!(s.selected().as_deref(), Some("ws:gone"));
    }

    /// Aucun projet : « Ajouter un projet » avec son raccourci, « Importer depuis Orca » seulement
    /// si un profil existe ; chaque bouton (et ⊕ de l'en-tête) envoie sa commande.
    #[gpui::test]
    fn empty_offers_add_and_import(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let sent = Rc::new(RefCell::new(Vec::new()));
        let seen = sent.clone();
        s.cx.update(|_, cx| {
            let add = seen.clone();
            cx.on_action(move |_: &AddProject, _| add.borrow_mut().push("add"));
            cx.on_action(move |_: &crate::commands::ImportFromOrca, _| {
                seen.borrow_mut().push("orca")
            });
        });
        let mut snap = fixture();
        snap.projects.clear();
        snap.workspaces.clear();
        snap.groups.clear();
        s.model.update(s.cx, |m, cx| m.set_snapshot(snap, cx));
        s.frame();
        assert!(s.cx.debug_bounds("sidebar-empty").is_some());
        assert!(s.cx.debug_bounds("sidebar-empty-add").is_some());
        assert!(
            s.cx.debug_bounds("sidebar-empty-orca").is_none(),
            "profil inconnu"
        );
        let keys = s.cx.update(|window, cx| {
            let focus = s.view.read(cx).focus_handle().clone();
            shortcut_text(&AddProject, &focus, window, cx)
        });
        assert!(keys.is_some(), "⌘O / Ctrl+Maj+O lu dans le keymap");
        s.model
            .update(s.cx, |m, cx| m.set_orca_profile(Some(false), cx));
        s.frame();
        assert!(
            s.cx.debug_bounds("sidebar-empty-orca").is_none(),
            "pas de profil"
        );
        s.model
            .update(s.cx, |m, cx| m.set_orca_profile(Some(true), cx));
        s.frame();
        for selector in ["sidebar-empty-add", "sidebar-empty-orca"] {
            let b = s.cx.debug_bounds(selector).expect(selector);
            // Le bouton est à gauche de sa ligne (le raccourci suit).
            s.cx.simulate_click(
                gpui::point(b.origin.x + px(12.), b.center().y),
                Modifiers::none(),
            );
            s.frame();
        }
        assert_eq!(*sent.borrow(), ["add", "orca"]);
    }

    /// ⊕ : un menu qui ajoute, crée, clone ou parcourt un dossier.
    #[gpui::test]
    fn add_button_opens_menu(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let sent = Rc::new(RefCell::new(Vec::new()));
        let seen = sent.clone();
        s.cx.update(|_, cx| {
            let (add, create, clone) = (seen.clone(), seen.clone(), seen.clone());
            cx.on_action(move |_: &AddProject, _| add.borrow_mut().push("add"));
            cx.on_action(move |_: &CreateRepository, _| create.borrow_mut().push("create"));
            cx.on_action(move |_: &CloneRepository, _| clone.borrow_mut().push("clone"));
            cx.on_action(move |_: &AddFolder, _| seen.borrow_mut().push("folder"));
        });
        for (n, name) in ["add", "create", "clone", "folder"].into_iter().enumerate() {
            let b = s.cx.debug_bounds("sidebar-add").unwrap();
            s.cx.simulate_click(b.center(), Modifiers::none());
            s.frame();
            assert!(sent.borrow().is_empty(), "le clic ouvre seulement");
            for _ in 0..=n {
                s.keys("down");
            }
            s.keys("enter");
            assert_eq!(std::mem::take(&mut *sent.borrow_mut()), [name]);
        }
    }

    /// Focus sur le bouton de l'état vide : Entrée le presse, la barre ne la prend pas.
    #[gpui::test]
    fn child_button_keeps_enter(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.update_doc(|d| {
            d.set(
                "filters",
                Some(serde_json::json!({"projects": ["p-empty"]})),
            )
        });
        s.focus_list();
        s.keys("down");
        assert_eq!(s.selected().as_deref(), Some("out"));
        s.cx.update(|window, cx| window.focus_next(cx));
        s.frame();
        let view = s.view.clone();
        s.cx.update(|window, cx| {
            let list = view.read(cx).focus_handle();
            assert!(!list.is_focused(window) && list.contains_focused(window, cx));
        });
        // Le clic au clavier de gpui part au relâchement, que `simulate_keystrokes` n'envoie pas.
        s.keys("enter");
        s.cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        s.frame();
        let filters = s.model.read_with(s.cx, |m, _| m.state().filters);
        assert_eq!(filters, Filters::default(), "bouton pressé");
        assert!(s.activated.borrow().is_empty(), "rien activé");
    }

    /// Entrée focalisée du menu ouvert.
    fn menu_at(s: &mut S) -> Option<usize> {
        let view = s.view.clone();
        s.cx.update(|window, cx| {
            let v = view.read(cx);
            v.menu
                .as_ref()?
                .focus
                .iter()
                .position(|f| f.is_focused(window))
        })
    }

    fn list_focused(s: &mut S) -> bool {
        let view = s.view.clone();
        s.cx.update(|window, cx| view.read(cx).focus_handle().is_focused(window))
    }

    /// « 1 worktree masqué » fermé ; Entrée l'ouvre (`expanded`), → va au worktree, Maj-F10 y
    /// ouvre « Afficher » et « Garder masqué », ← revient à la ligne, ← la ferme.
    #[gpui::test]
    fn external_line_keyboard(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_accessibility_activation();
        s.frame();
        let line = "external:p-orca";
        assert!(s.bounds(line).is_some());
        assert_eq!(s.aria(line)["expanded"], false);
        assert!(s.a11y().to_string().contains("1 worktree masqué"));
        assert!(s.bounds("ext:ext-hidden").is_none(), "fermée par défaut");
        select_key(&mut s, line);
        s.keys("enter");
        let expanded = |s: &mut S| s.model.read_with(s.cx, |m, _| m.state().expanded);
        assert!(expanded(&mut s).contains(line));
        assert!(s.bounds("ext:ext-hidden").is_some());
        s.keys("right");
        assert_eq!(s.selected().as_deref(), Some("ext:ext-hidden"));
        s.keys("shift-f10");
        let labels = s.view.read_with(s.cx, |v, _| {
            v.menu
                .as_ref()
                .map(|m| m.items.iter().map(|i| i.label()).collect::<Vec<_>>())
        });
        assert_eq!(labels.unwrap(), ["Afficher", "Garder masqué"]);
        s.keys("escape");
        s.keys("left");
        assert_eq!(s.selected().as_deref(), Some(line), "← parent");
        s.keys("left");
        assert!(expanded(&mut s).is_empty(), "← ferme");
        assert!(s.collapsed().is_empty(), "jamais dans `collapsed`");
        assert!(s.activated.borrow().is_empty());
    }

    /// Maj-F10 (ou la touche menu) sur la ligne sélectionnée : le menu s'ouvre sous elle, focus
    /// sur sa première entrée ; Échap le ferme et rend le focus à la liste.
    #[gpui::test]
    fn shift_f10_opens_menu_on_selection(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.focus_list();
        s.keys("down down down");
        assert_eq!(s.selected().as_deref(), Some("ws:feat-a"));
        for key in ["shift-f10", "menu"] {
            s.keys(key);
            let menu = s.cx.debug_bounds("sidebar-menu").expect("menu ouvert");
            let row = s.bounds("ws:feat-a").unwrap();
            assert!(
                menu.top() >= row.bottom() - px(1.) && menu.top() <= row.bottom() + px(8.),
                "sous la ligne : {menu:?} {row:?}"
            );
            assert!(
                menu.left() >= row.left() && menu.left() <= row.left() + px(8.),
                "{menu:?} {row:?}"
            );
            assert_eq!(menu_at(&mut s), Some(0), "focus sur la première entrée");
            assert!(s.cx.debug_bounds("sidebar-menu-0").is_some());
            s.keys("escape");
            assert!(s.cx.debug_bounds("sidebar-menu").is_none(), "{key} : fermé");
            assert!(list_focused(&mut s), "{key} : focus rendu à la liste");
        }
        // Ligne sans menu (« Hors projet ») : rien.
        s.keys("home shift-f10");
        assert!(s.cx.debug_bounds("sidebar-menu").is_none());
    }

    /// Dans le menu, les touches de la liste restent au menu (C7) : ↑/↓, Tab et Maj-Tab bouclent
    /// sur les entrées ; ↓ puis Entrée lance la deuxième (`feat-a` épinglé : « Désépingler »).
    #[gpui::test]
    fn menu_keys_stay_in_menu(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let sent = Rc::new(RefCell::new(0));
        let seen = sent.clone();
        s.cx.update(|_, cx| {
            cx.on_action(move |_: &crate::commands::TogglePinWorkspace, _| *seen.borrow_mut() += 1);
        });
        s.focus_list();
        s.keys("down down down shift-f10");
        let items = s
            .view
            .read_with(s.cx, |v, _| v.menu.as_ref().unwrap().items.clone());
        assert_eq!(items[1], MenuItem::Unpin);
        let last = items.len() - 1;
        for (key, at) in [
            ("down", 1),
            ("up", 0),
            ("shift-tab", last),
            ("tab", 0),
            ("end", last),
            ("home", 0),
        ] {
            s.keys(key);
            assert_eq!(menu_at(&mut s), Some(at), "{key}");
        }
        assert_eq!(s.selected().as_deref(), Some("ws:feat-a"), "liste immobile");
        s.keys("down enter");
        assert_eq!(*sent.borrow(), 1, "deuxième entrée lancée");
        assert!(s.cx.debug_bounds("sidebar-menu").is_none());
        assert!(list_focused(&mut s));
        assert_eq!(s.selected().as_deref(), Some("ws:feat-a"));
        assert!(s.activated.borrow().is_empty(), "rien activé");
        assert!(s.collapsed().is_empty(), "rien replié");
    }

    /// Champ de renommage et menu : aucune touche de la liste n'y est liée (C7) ; elles vont au
    /// champ ou au menu.
    #[gpui::test]
    fn list_keys_stop_at_edit_and_menu(cx: &mut TestAppContext) {
        let s = setup(cx);
        s.cx.update(|_, cx| {
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            let stack = |inner: Option<&str>| -> Vec<gpui::KeyContext> {
                ["Workspace", "Sidebar"]
                    .into_iter()
                    .chain(inner)
                    .map(|c| gpui::KeyContext::parse(c).unwrap())
                    .collect()
            };
            for key in [
                "up", "down", "home", "end", "pageup", "pagedown", "enter", "left", "right",
                "space",
            ] {
                let input = [gpui::Keystroke::parse(key).unwrap()];
                let (list, _) = keymap.bindings_for_input(&input, &stack(None));
                assert!(!list.is_empty(), "{key} liée dans la liste");
                for inner in ["SidebarEdit", "SidebarMenu"] {
                    let (found, _) = keymap.bindings_for_input(&input, &stack(Some(inner)));
                    let names: Vec<&str> = found.iter().map(|b| b.action().name()).collect();
                    assert!(names.is_empty(), "{key} dans {inner} : {names:?}");
                }
            }
        });
    }

    fn right_click(s: &mut S, key: &str) {
        let position = s.bounds(key).unwrap().center();
        s.cx.simulate_event(gpui::MouseDownEvent {
            position,
            modifiers: Modifiers::none(),
            button: gpui::MouseButton::Right,
            click_count: 1,
            first_mouse: false,
        });
        s.cx.simulate_event(gpui::MouseUpEvent {
            position,
            modifiers: Modifiers::none(),
            button: gpui::MouseButton::Right,
            click_count: 1,
        });
        s.frame();
    }

    /// Projet à icône `data:` PNG : son image est peinte dans son en-tête, à la taille de la marque.
    #[gpui::test]
    fn image_mark_painted(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        assert!(s.cx.debug_bounds("sidebar-mark-image-p-orca").is_none());
        let mut snap = fixture();
        let orca = snap.projects.iter_mut().find(|p| p.id == "p-orca").unwrap();
        orca.icon_json = icon::image_icon(&icon::tests::PNG).unwrap();
        s.model.update(s.cx, |m, cx| m.set_snapshot(snap, cx));
        s.frame();
        let row = s.bounds("project:p-orca").expect("en-tête peint");
        let mark =
            s.cx.debug_bounds("sidebar-mark-image-p-orca")
                .expect("image peinte");
        assert!(row.contains(&mark.center()), "{mark:?} hors de {row:?}");
        assert_eq!(mark.size, gpui::size(px(16.), px(16.)));
        // Normalisée une fois : une autre notification du modèle reprend la même image.
        let image = |s: &mut S| {
            s.view.read_with(s.cx, |v, _| {
                assert!(v.normalizing.is_empty());
                assert_eq!(v.images.len(), 1);
                v.images.values().next().cloned().flatten().expect("image")
            })
        };
        let first = image(&mut s);
        let again = s
            .model
            .read_with(s.cx, |m, _| m.snapshot().cloned().unwrap());
        s.model.update(s.cx, |m, cx| m.set_snapshot(again, cx));
        s.frame();
        assert!(
            std::sync::Arc::ptr_eq(&first, &image(&mut s)),
            "cache par (id, icon_json)"
        );
        assert!(s.cx.debug_bounds("sidebar-mark-image-p-orca").is_some());
        // Icône retirée : l'image est oubliée.
        let mut plain = fixture();
        plain.projects.retain(|p| p.id != "p-orca");
        s.model.update(s.cx, |m, cx| m.set_snapshot(plain, cx));
        s.frame();
        assert!(s.view.read_with(s.cx, |v, _| v.images.is_empty()));
    }

    /// Clic droit sur un en-tête de projet ou une carte : le menu de la ligne, sélectionnée.
    #[gpui::test]
    fn right_click_opens_menu(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let items = |s: &mut S| {
            s.view
                .read_with(s.cx, |v, _| v.menu.as_ref().map(|m| m.items.clone()))
        };
        right_click(&mut s, "project:p-orca");
        let mut project = menu::project_items();
        project.extend([
            MenuItem::Org(org::Item::MoveToGroup),
            MenuItem::Org(org::Item::NewGroupFromProject),
            MenuItem::Org(org::Item::RemoveFromGroup),
            MenuItem::Org(org::Item::ToggleExternal { shown: false }),
            MenuItem::Org(org::Item::Icon),
        ]);
        assert_eq!(items(&mut s), Some(project));
        assert_eq!(s.selected().as_deref(), Some("project:p-orca"));
        s.keys("escape");
        right_click(&mut s, "ws:gone");
        assert!(items(&mut s).unwrap().contains(&MenuItem::Forget));
        assert_eq!(s.selected().as_deref(), Some("ws:gone"));
    }

    /// Clic droit (carte, en-tête de projet, de groupe) : le menu prend le focus, Échap et ↑/↓ y
    /// vont ; fermé par Échap ou par une entrée, le focus revient à la liste, sur la ligne.
    #[gpui::test]
    fn right_click_menu_takes_and_returns_focus(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.update(|window, _| window.activate_window());
        for key in ["ws:feat-a", "project:p-orca", "group:g-work"] {
            right_click(&mut s, key);
            assert_eq!(menu_at(&mut s), Some(0), "{key} : menu focalisé");
            s.keys("down");
            assert_eq!(menu_at(&mut s), Some(1), "{key} : ↓ au menu");
            s.keys("escape");
            assert!(s.cx.debug_bounds("sidebar-menu").is_none(), "{key} : fermé");
            assert!(list_focused(&mut s), "{key} : focus rendu");
            assert_eq!(s.selected().as_deref(), Some(key));
        }
        let sent = Rc::new(RefCell::new(0));
        let seen = sent.clone();
        s.cx.update(|_, cx| {
            cx.on_action(move |_: &crate::commands::TogglePinWorkspace, _| *seen.borrow_mut() += 1);
        });
        right_click(&mut s, "ws:feat-a");
        s.keys("down enter");
        assert_eq!(*sent.borrow(), 1, "entrée lancée");
        assert!(s.cx.debug_bounds("sidebar-menu").is_none());
        assert!(list_focused(&mut s), "focus rendu après l'entrée");
        assert_eq!(s.selected().as_deref(), Some("ws:feat-a"));
    }

    /// Clic droit sur un en-tête de groupe peint : le menu du groupe, entrées dans l'ordre ;
    /// Maj-F10 sur la ligne sélectionnée aussi.
    #[gpui::test]
    fn right_click_group_header_opens_group_menu(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.focus_list();
        assert!(s.bounds("group:g-work").is_some(), "en-tête peint");
        right_click(&mut s, "group:g-work");
        let labels = |s: &mut S| {
            s.view.read_with(s.cx, |v, _| {
                v.menu
                    .as_ref()
                    .map(|m| m.items.iter().map(|i| i.label()).collect::<Vec<_>>())
            })
        };
        let expected = vec![
            "Nouveau groupe…",
            "Renommer le groupe…",
            "Déplacer vers le groupe…",
            "Supprimer le groupe…",
        ];
        assert_eq!(labels(&mut s), Some(expected.clone()));
        assert_eq!(s.selected().as_deref(), Some("group:g-work"));
        // Le clic droit laisse le focus à la liste (J3b) : Maj-F10 rouvre le menu, focalisé.
        s.keys("shift-f10");
        assert_eq!(labels(&mut s), Some(expected));
        assert_eq!(menu_at(&mut s), Some(0));
        s.keys("escape");
        assert_eq!(labels(&mut s), None);
    }

    /// Replier un groupe n'écrit que `collapsed` de `ui.sidebar` (vert dès l'écriture, C4).
    #[gpui::test]
    fn toggle_collapse_on_group_writes_ui_sidebar_only(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.focus_list();
        s.view
            .update(s.cx, |v, _| v.selected = Some("group:g-work".into()));
        s.keys("space");
        assert!(
            s.collapsed().contains("group:g-work"),
            "{:?}",
            s.collapsed()
        );
        // `GroupRow.collapsed` intact : vérifié au vrai démon (`create_nest_and_remove_group`).
    }

    fn option(s: &mut S, id: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
        s.cx.debug_bounds(format!("sidebar-option-{id}").leak())
    }

    fn open_options(s: &mut S) {
        let b = s.cx.debug_bounds("sidebar-options").expect("⋯");
        s.cx.simulate_click(b.center(), Modifiers::none());
        s.frame();
        assert!(s.cx.debug_bounds("sidebar-options-popover").is_some());
    }

    fn choose(s: &mut S, id: &str) {
        let b = option(s, id).unwrap_or_else(|| panic!("{id} absente"));
        s.cx.simulate_click(b.center(), Modifiers::none());
        s.frame();
    }

    /// Appui puis relâchement : le bouton focalisé se clique au relâchement.
    fn press(s: &mut S, key: &'static str) {
        s.keys(key);
        s.cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
        });
        s.frame();
    }

    /// Entrée focalisée du popover d'options.
    fn option_at(s: &mut S) -> Option<&'static str> {
        let view = s.view.clone();
        s.cx.update(|window, cx| {
            let v = view.read(cx);
            let focus = &v.options.as_ref()?.focus;
            options::all()
                .zip(focus)
                .find(|(_, f)| f.is_focused(window))
                .map(|(o, _)| o.id())
        })
    }

    /// « Statut » : `groupBy` posé à `status`, en-têtes de statut peints ; le popover reste ouvert.
    #[gpui::test]
    fn options_regroup_by_status(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        assert!(s.bounds("status:todo").is_none());
        open_options(&mut s);
        choose(&mut s, "group-status");
        let doc = s
            .model
            .read_with(s.cx, |m, _| m.doc().raw.get("groupBy").cloned());
        assert_eq!(doc, Some(serde_json::json!("status")));
        assert!(s.bounds("status:todo").is_some(), "en-tête « À faire »");
        assert!(s.cx.debug_bounds("sidebar-options-popover").is_some());
    }

    #[gpui::test]
    fn project_order_hidden_unless_grouped_by_project(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        open_options(&mut s);
        assert!(option(&mut s, "order-manual").is_some());
        choose(&mut s, "group-none");
        assert!(option(&mut s, "order-manual").is_none());
        assert!(option(&mut s, "order-recent").is_none());
        choose(&mut s, "group-status");
        assert!(option(&mut s, "order-manual").is_none());
        choose(&mut s, "group-project");
        assert!(option(&mut s, "order-recent").is_some());
        choose(&mut s, "order-recent");
        let order = s.model.read_with(s.cx, |m, _| m.state().project_order);
        assert_eq!(order, ProjectOrder::Recent);
    }

    #[gpui::test]
    fn compact_cards_from_options(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        open_options(&mut s);
        choose(&mut s, "cards-compact");
        assert_eq!(s.bounds("ws:w2").unwrap().size.height, px(28.));
        choose(&mut s, "cards-v2");
        assert_eq!(s.bounds("ws:w2").unwrap().size.height, px(CARD_HEIGHT));
    }

    /// Case « Branche » décochée : la ligne 2 de `w2` perd sa branche, garde son statut.
    #[gpui::test]
    fn card_display_hides_branch(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let line = |s: &mut S| {
            s.model.read_with(s.cx, |m, _| {
                let snap = m.snapshot().unwrap();
                let ws = snap.workspaces.iter().find(|w| w.id == "w2").unwrap();
                line2(ws, &m.state())
            })
        };
        assert_eq!(line(&mut s), "w2 · En revue");
        open_options(&mut s);
        choose(&mut s, "show-branch");
        assert!(!s.model.read_with(s.cx, |m, _| m.state().card.branch));
        assert_eq!(line(&mut s), "En revue");
        choose(&mut s, "show-branch");
        assert_eq!(line(&mut s), "w2 · En revue");
    }

    /// Section « Agents » masquée sans connexion `agent.v1` (états seuls posés : toujours masquée).
    #[gpui::test]
    fn section_hidden_without_capability(cx: &mut TestAppContext) {
        use crate::attention::model::tests::st;
        let mut s = setup(cx);
        let agents =
            s.cx.update(|_, cx| crate::agent_badge::AgentStates::install(cx));
        agents.update(s.cx, |m, cx| {
            m.set("t", st(v1::AgentStatus::Working, false), cx)
        });
        s.frame();
        assert!(s.cx.debug_bounds("sidebar-agents").is_none());
    }

    /// La sélection de la section Agents suit le terminal choisi ; parti : le premier rang.
    #[test]
    fn agents_selection_follows_terminal() {
        let row = |t: &str| agents::AgentRow {
            terminal: t.into(),
            space_label: String::new(),
            name: String::new(),
            title: String::new(),
            status: String::new(),
            line: String::new(),
            rank: 0,
            since_ms: 0,
            state: v1::AgentState::default(),
        };
        let rows = [row("a"), row("b"), row("c")];
        assert_eq!(agents_index(&rows, Some("c")), 2);
        assert_eq!(agents_index(&rows, Some("parti")), 0);
        assert_eq!(agents_index(&rows, None), 0);
    }

    /// Libellé lu : « api, …, 1 agent travaille ».
    #[test]
    fn card_label_lists_agents() {
        use crate::attention::model::{counts, tests::st};
        let snap = v1::ProjectSnapshot::default();
        let ws = v1::Workspace {
            display_name: "api".into(),
            branch: "b".into(),
            live_terminals: 1,
            ..Default::default()
        };
        let working = [st(v1::AgentStatus::Working, false)];
        assert_eq!(
            with_agents(card_label(&ws, &snap), &counts(working.iter())),
            "api, branche b, 1 terminal actif, 1 agent travaille"
        );
        assert_eq!(
            with_agents(card_label(&ws, &snap), &counts(std::iter::empty())),
            "api, branche b, 1 terminal actif"
        );
    }

    /// Un agent qui travaille dans un terminal de `w2` : point ambre sur sa carte ; sans état
    /// (démon sans `agent.v1`), aucun point.
    #[gpui::test]
    fn agent_dots_on_card(cx: &mut TestAppContext) {
        use crate::attention::model::tests::st;
        let mut s = setup(cx);
        s.frame();
        assert!(
            s.cx.debug_bounds("card-agent-2-ws:w2").is_none(),
            "aucun état"
        );
        let agents =
            s.cx.update(|_, cx| crate::agent_badge::AgentStates::install(cx));
        agents.update(s.cx, |m, cx| {
            m.set_space("t", "w2");
            m.set("t", st(v1::AgentStatus::Working, false), cx);
        });
        s.frame();
        assert!(s.cx.debug_bounds("card-agent-2-ws:w2").is_some());
        assert!(s.cx.debug_bounds("card-agent-0-ws:w2").is_none());
    }

    /// Au clavier (C7) : Entrée sur ⋯ ouvre, focus sur la première entrée sans la choisir ;
    /// ↓/↑, Tab, Début/Fin passent d'une entrée montrée à l'autre ; Entrée et Espace choisissent une
    /// seule fois ; Échap ferme et rend le focus à ⋯. La liste n'a pas bougé.
    #[gpui::test]
    fn options_keyboard(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.focus_list();
        s.keys("down");
        let view = s.view.clone();
        s.cx.update(|window, cx| window.focus(&view.read(cx).options_button.clone(), cx));
        s.frame();
        press(&mut s, "enter");
        assert_eq!(option_at(&mut s), Some("group-project"));
        assert!(
            s.model
                .read_with(s.cx, |m, _| !m.doc().raw.contains_key("groupBy")),
            "rien choisi à l'ouverture"
        );
        s.keys("down");
        assert_eq!(option_at(&mut s), Some("group-status"));
        press(&mut s, "enter");
        let group = s.model.read_with(s.cx, |m, _| m.state().group_by);
        assert_eq!(group, GroupBy::Status);
        assert_eq!(option_at(&mut s), Some("group-status"), "focus gardé");
        // « Ordre des projets » masqué : ↓ passe de « Aucun » au tri.
        s.keys("down down");
        assert_eq!(option_at(&mut s), Some("sort-manual"));
        for (key, at) in [
            ("shift-tab", "group-none"),
            ("tab", "sort-manual"),
            ("end", "show-children"),
            ("down", "group-project"),
            ("up", "show-children"),
            ("home", "group-project"),
        ] {
            s.keys(key);
            assert_eq!(option_at(&mut s), Some(at), "{key}");
        }
        s.keys("end");
        press(&mut s, "space");
        let card = s.model.read_with(s.cx, |m, _| m.state().card);
        assert!(!card.children, "Espace bascule une fois");
        s.keys("escape");
        assert!(s.cx.debug_bounds("sidebar-options-popover").is_none());
        s.cx.update(|window, cx| {
            assert!(
                view.read(cx).options_button.is_focused(window),
                "focus rendu à ⋯"
            );
        });
        assert_eq!(s.selected().as_deref(), Some("out"), "liste immobile");
        assert!(s.activated.borrow().is_empty());
        assert!(s.collapsed().is_empty());
    }

    fn open_filters(s: &mut S) {
        let b =
            s.cx.debug_bounds("sidebar-filter")
                .expect("bouton de filtre");
        s.cx.simulate_click(b.center(), Modifiers::none());
        s.frame();
        assert!(s.cx.debug_bounds("sidebar-filter-popover").is_some());
    }

    fn filter(s: &mut S, id: &str) {
        let b = s.cx.debug_bounds(format!("sidebar-filter-{id}").leak());
        let b = b.unwrap_or_else(|| panic!("{id} absente"));
        s.cx.simulate_click(b.center(), Modifiers::none());
        s.frame();
    }

    fn filters_of(s: &mut S) -> Filters {
        s.model.read_with(s.cx, |m, _| m.state().filters)
    }

    /// Entrée focalisée du popover de filtres.
    fn filter_at(s: &mut S) -> Option<String> {
        let view = s.view.clone();
        s.cx.update(|window, cx| {
            let menu = view.read(cx).filters.as_ref()?;
            let (id, _) = menu.focus.iter().find(|(_, f)| f.is_focused(window))?;
            Some(id.clone())
        })
    }

    /// Projets (un) et HEAD détachée : « Filtres (2) » et sa pastille ; sans filtre, « Filtres ».
    #[gpui::test]
    fn filter_button_shows_count(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_accessibility_activation();
        s.frame();
        assert_eq!(s.aria("sidebar-filter")["label"], "Filtres");
        assert!(s.cx.debug_bounds("sidebar-filter-count").is_none());
        s.update_doc(|d| {
            let f = serde_json::json!({"projects": ["p-api", "p-orca"], "hideDetached": true});
            d.set("filters", Some(f))
        });
        assert_eq!(s.aria("sidebar-filter")["label"], "Filtres (2)");
        assert!(s.cx.debug_bounds("sidebar-filter-count").is_some());
    }

    /// Case `p-api` : `filters.projects == ["p-api"]`, le popover reste ouvert ; une case par projet
    /// visible (`p-old` masqué n'en a pas).
    #[gpui::test]
    fn project_checkbox_writes_doc(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        open_filters(&mut s);
        assert!(s.cx.debug_bounds("sidebar-filter-project-p-orca").is_some());
        assert!(s.cx.debug_bounds("sidebar-filter-project-p-old").is_none());
        filter(&mut s, "project-p-api");
        assert_eq!(filters_of(&mut s).projects, vec!["p-api".to_owned()]);
        assert!(s.cx.debug_bounds("sidebar-filter-popover").is_some());
        assert!(s.bounds("ws:api").is_some());
        assert!(s.bounds("ws:lab").is_none(), "projet filtré");
    }

    /// « Sauf la branche par défaut » grisée tant que la veille n'est pas masquée : un clic n'y
    /// change rien ; après « Masquer les espaces en veille », il la décoche.
    #[gpui::test]
    fn except_default_disabled_without_sleeping(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        open_filters(&mut s);
        filter(&mut s, "except-default");
        assert!(filters_of(&mut s).except_default_branch);
        assert!(
            !s.model
                .read_with(s.cx, |m, _| m.doc().raw.contains_key("filters"))
        );
        filter(&mut s, "hide-sleeping");
        assert!(filters_of(&mut s).hide_sleeping);
        assert!(s.bounds("ws:lab").is_some(), "branche par défaut gardée");
        assert!(s.bounds("ws:Zeta").is_none(), "en veille");
        filter(&mut s, "except-default");
        assert!(!filters_of(&mut s).except_default_branch);
        assert!(s.bounds("ws:lab").is_none(), "branche par défaut en veille");
    }

    /// « Effacer les filtres » : la clé retirée, tous à leur défaut, compte à zéro.
    #[gpui::test]
    fn clear_filters_resets_all(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        open_filters(&mut s);
        for id in ["project-p-api", "hide-sleeping", "except-default"] {
            filter(&mut s, id);
        }
        filter(&mut s, "hide-default");
        filter(&mut s, "hide-detached");
        assert_eq!(filters::active_count(&filters_of(&mut s)), 4);
        filter(&mut s, "clear");
        assert_eq!(filters_of(&mut s), Filters::default());
        assert!(
            !s.model
                .read_with(s.cx, |m, _| m.doc().raw.contains_key("filters"))
        );
        assert!(s.cx.debug_bounds("sidebar-filter-count").is_none());
    }

    /// Vert dès l'écriture (C4, règle de J3b) : sous « Masquer les HEAD détachées », l'espace
    /// affiché (`w10`, détaché) reste peint, l'autre HEAD détachée (`Zeta`) part.
    #[gpui::test]
    fn active_space_survives_new_filters(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let mut snap = fixture();
        let zeta = snap.workspaces.iter_mut().find(|w| w.id == "Zeta").unwrap();
        zeta.detached = true;
        s.model.update(s.cx, |m, cx| m.set_snapshot(snap, cx));
        // L'espace affiché est celui de la fenêtre (J4c) : la barre le tient.
        s.view
            .update(s.cx, |v, cx| v.set_active(Some("w10".into()), cx));
        s.frame();
        assert!(s.bounds("ws:Zeta").is_some());
        open_filters(&mut s);
        filter(&mut s, "hide-detached");
        assert!(filters_of(&mut s).hide_detached);
        assert!(s.bounds("ws:w10").is_some(), "espace affiché gardé");
        assert!(s.bounds("ws:Zeta").is_none(), "autre HEAD détachée masquée");
    }

    /// Au clavier : Entrée sur le bouton ouvre, focus sur la première case ; ↓/↑ sautent la case
    /// grisée ; Espace coche une fois ; Échap ferme et rend le focus au bouton.
    #[gpui::test]
    fn filters_keyboard(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let view = s.view.clone();
        s.cx.update(|window, cx| {
            window.activate_window();
            window.focus(&view.read(cx).filter_button.clone(), cx)
        });
        s.frame();
        press(&mut s, "enter");
        assert_eq!(filter_at(&mut s).as_deref(), Some("project-p-api"));
        s.keys("end");
        assert_eq!(filter_at(&mut s).as_deref(), Some("clear"));
        s.keys("up up up");
        assert_eq!(
            filter_at(&mut s).as_deref(),
            Some("hide-sleeping"),
            "grisée sautée"
        );
        press(&mut s, "space");
        assert!(filters_of(&mut s).hide_sleeping, "Espace coche une fois");
        s.keys("down");
        assert_eq!(filter_at(&mut s).as_deref(), Some("except-default"));
        s.keys("escape");
        assert!(s.cx.debug_bounds("sidebar-filter-popover").is_none());
        s.cx.update(|window, cx| {
            assert!(
                view.read(cx).filter_button.is_focused(window),
                "focus rendu"
            );
        });
    }

    /// La case focalisée disparaît (projet retiré) popover ouvert : la première entrée reprend le
    /// focus, le clavier y marche encore ; la poignée de la case partie est oubliée.
    #[gpui::test]
    fn filter_focus_survives_vanished_project(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let view = s.view.clone();
        s.cx.update(|window, cx| {
            window.activate_window();
            window.focus(&view.read(cx).filter_button.clone(), cx)
        });
        s.frame();
        press(&mut s, "enter");
        assert_eq!(filter_at(&mut s).as_deref(), Some("project-p-api"));
        let mut snap = fixture();
        snap.projects.retain(|p| p.id != "p-api");
        s.model.update(s.cx, |m, cx| m.set_snapshot(snap, cx));
        s.frame();
        let first = filter_at(&mut s).expect("focus perdu");
        assert_ne!(first, "project-p-api");
        assert!(s.view.read_with(s.cx, |v, _| {
            !v.filters
                .as_ref()
                .unwrap()
                .focus
                .contains_key("project-p-api")
        }));
        s.keys("down");
        assert_ne!(filter_at(&mut s), Some(first), "le clavier suit");
    }

    /// Projet masqué : ses espaces partent, même l'espace affiché.
    #[gpui::test]
    fn hidden_project_hides_active_space(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.view
            .update(s.cx, |v, cx| v.set_active(Some("old".into()), cx));
        s.frame();
        assert!(s.bounds("ws:old").is_none());
        assert!(s.bounds("hidden:p-old").is_some());
        let plan = s.view.read_with(s.cx, |v, cx| v.plan(cx));
        assert!(
            !plan
                .rows
                .iter()
                .any(|r| matches!(r, Row::Workspace { id, .. } if id == "old"))
        );
    }

    /// Ligne d'un projet masqué : « Afficher » et Entrée demandent à la coquille de le remontrer.
    #[gpui::test]
    fn hidden_row_show_and_enter(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let shown = Rc::new(RefCell::new(Vec::new()));
        let seen = shown.clone();
        let view = s.view.clone();
        s.cx.update(|_, cx| {
            cx.subscribe(&view, move |_, e: &SidebarEvent, _| {
                if let SidebarEvent::ShowProject(id) = e {
                    seen.borrow_mut().push(id.clone());
                }
            })
            .detach()
        });
        let b = s.cx.debug_bounds("sidebar-show-p-old").expect("Afficher");
        s.cx.simulate_click(b.center(), Modifiers::none());
        s.frame();
        s.focus_list();
        s.keys("end");
        assert_eq!(s.selected().as_deref(), Some("hidden:p-old"));
        s.keys("enter");
        assert_eq!(*shown.borrow(), ["p-old", "p-old"]);
        assert!(s.activated.borrow().is_empty());
    }

    fn retry() -> v1::WorkspaceCreate {
        v1::WorkspaceCreate {
            project_id: "p-orca".into(),
            ..Default::default()
        }
    }

    /// Instantané de la tâche 2, une création en cours (`a`) et une en échec (`b`).
    fn with_operations() -> v1::ProjectSnapshot {
        let mut snap = fixture();
        snap.operations = vec![
            v1::Operation {
                op_id: "a".into(),
                kind: "create".into(),
                project_id: "p-api".into(),
                label: "crabe".into(),
                phase: "Création".into(),
                percent: Some(40),
                ..Default::default()
            },
            v1::Operation {
                op_id: "b".into(),
                kind: "create".into(),
                project_id: "p-orca".into(),
                label: "homard".into(),
                error: Some(v1::Error {
                    code: "branch_exists".into(),
                    message: String::new(),
                }),
                retry: Some(retry()),
                ..Default::default()
            },
        ];
        snap
    }

    /// Actions demandées par les lignes en attente.
    fn pending_actions(s: &mut S) -> Rc<RefCell<Vec<PendingAction>>> {
        let actions = Rc::new(RefCell::new(Vec::new()));
        let seen = actions.clone();
        let view = s.view.clone();
        s.cx.update(|_, cx| {
            cx.subscribe(&view, move |_, e: &SidebarEvent, _| {
                if let SidebarEvent::Pending(a) = e {
                    seen.borrow_mut().push((**a).clone());
                }
            })
            .detach()
        });
        actions
    }

    /// Lignes en attente (J3c) : une création à 40 % dans `api` (« Annuler »), une en échec dans
    /// `orca` (« Réessayer », « Fermer ») ; les boutons émettent leur action, Entrée sur la ligne ne
    /// fait rien, ⌘1–9 les sautent.
    #[gpui::test]
    fn pending_rows_paint_and_emit(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.cx.simulate_accessibility_activation();
        let retry = retry();
        let snap = with_operations();
        s.model.update(s.cx, |m, cx| m.set_snapshot(snap, cx));
        s.frame();
        let actions = pending_actions(&mut s);
        assert!(s.bounds("op:a").is_some() && s.bounds("op:b").is_some());
        assert!(s.cx.debug_bounds("pending-retry-a").is_none());
        for selector in ["pending-cancel-a", "pending-retry-b", "pending-close-b"] {
            let b = s.cx.debug_bounds(selector).expect(selector);
            s.cx.simulate_click(b.center(), Modifiers::none());
            s.frame();
        }
        assert_eq!(
            *actions.borrow(),
            [
                PendingAction::Cancel("a".into()),
                PendingAction::Retry(retry, "b".into()),
                PendingAction::Cancel("b".into()),
            ]
        );
        assert_eq!(
            s.aria("op:b")["label"],
            "homard, échec : Cette branche existe déjà ou est extraite ailleurs"
        );
        s.focus_list();
        let view = s.view.clone();
        view.update(s.cx, |v, cx| {
            let plan = v.plan(cx);
            v.select(Some("op:a".into()), &plan, cx)
        });
        s.keys("enter");
        assert!(s.activated.borrow().is_empty(), "Entrée sans effet");
        assert_eq!(
            view.read_with(s.cx, |v, cx| v.plan(cx).jump(2).map(String::from)),
            Some("feat-a".into())
        );
    }

    /// Maj-F10 sur une ligne en attente : le menu de ses actions (les boutons sont hors de Tab),
    /// lancées à Entrée. Ligne partie, menu ouvert : fermé, la liste reprend le focus.
    #[gpui::test]
    fn pending_row_menu(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.model
            .update(s.cx, |m, cx| m.set_snapshot(with_operations(), cx));
        s.frame();
        let actions = pending_actions(&mut s);
        s.focus_list();
        let select = |s: &mut S, key: &str| {
            let view = s.view.clone();
            view.update(s.cx, |v, cx| {
                let plan = v.plan(cx);
                v.select(Some(key.into()), &plan, cx)
            });
            s.frame();
        };
        let labels = |s: &mut S| -> Vec<&'static str> {
            s.view.read_with(s.cx, |v, _| {
                let items = v.menu.as_ref().map(|m| m.items.clone());
                items
                    .unwrap_or_default()
                    .iter()
                    .map(|i| i.label())
                    .collect()
            })
        };
        select(&mut s, "op:a");
        s.keys("shift-f10");
        assert_eq!(labels(&mut s), ["Annuler"]);
        s.keys("enter");
        assert!(list_focused(&mut s));
        select(&mut s, "op:b");
        s.keys("shift-f10");
        assert_eq!(labels(&mut s), ["Réessayer", "Fermer"]);
        s.keys("enter");
        s.keys("shift-f10 down enter");
        assert_eq!(
            *actions.borrow(),
            [
                PendingAction::Cancel("a".into()),
                PendingAction::Retry(retry(), "b".into()),
                PendingAction::Cancel("b".into()),
            ]
        );
        s.keys("shift-f10");
        assert_eq!(menu_at(&mut s), Some(0));
        s.model.update(s.cx, |m, cx| m.set_snapshot(fixture(), cx));
        s.frame();
        assert!(s.cx.debug_bounds("sidebar-menu").is_none());
        assert!(list_focused(&mut s), "focus rendu à la liste");
    }

    /// Opération qui échoue, son menu ouvert : « Annuler » n'y vaut plus, le menu se ferme et la
    /// liste reprend le focus. Une progression, elle, le laisse ouvert.
    #[gpui::test]
    fn pending_menu_closes_when_its_buttons_change(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.model
            .update(s.cx, |m, cx| m.set_snapshot(with_operations(), cx));
        s.frame();
        s.focus_list();
        let view = s.view.clone();
        view.update_in(s.cx, |v, window, cx| v.open_menu("op:a".into(), window, cx));
        s.frame();
        let mut snap = with_operations();
        snap.operations[0].percent = Some(80);
        s.model
            .update(s.cx, |m, cx| m.set_snapshot(snap.clone(), cx));
        s.frame();
        assert_eq!(menu_at(&mut s), Some(0), "progression");
        snap.operations[0].error = Some(v1::Error::default());
        s.model.update(s.cx, |m, cx| m.set_snapshot(snap, cx));
        s.frame();
        assert!(s.cx.debug_bounds("sidebar-menu").is_none());
        assert!(list_focused(&mut s), "focus rendu à la liste");
    }

    /// Suppression (C26) : sa phase, puis son erreur, à la ligne 2 de la carte, sans autre ligne ;
    /// « Réessayer » et « Fermer » au clic et dans le menu, sans activer l'espace ; lue par le
    /// lecteur d'écran. Carte compacte : les boutons aussi.
    #[gpui::test]
    fn deletion_shows_on_its_card(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let actions = pending_actions(&mut s);
        let rows = s.view.read_with(s.cx, |v, cx| v.plan(cx).rows.len());
        let mut snap = fixture();
        let mut op = v1::Operation {
            op_id: "d".into(),
            kind: "delete".into(),
            project_id: "p-orca".into(),
            workspace_id: "w10".into(),
            phase: "Archive".into(),
            ..Default::default()
        };
        snap.operations = vec![op.clone()];
        s.model
            .update(s.cx, |m, cx| m.set_snapshot(snap.clone(), cx));
        s.cx.simulate_accessibility_activation();
        s.focus_list();
        assert_eq!(s.view.read_with(s.cx, |v, cx| v.plan(cx).rows.len()), rows);
        let read = |s: &mut S| s.aria("ws:w10")["label"].to_string();
        assert!(read(&mut s).contains("suppression : Archive"));
        assert!(s.cx.debug_bounds("pending-cancel-d").is_none());

        op.error = Some(v1::Error {
            code: "conflict".into(),
            ..Default::default()
        });
        // Un échec plus ancien ne cache pas la suppression en cours, et l'inverse non plus.
        let mut running = op.clone();
        (running.op_id, running.error) = ("e".into(), None);
        snap.operations = vec![running, op.clone()];
        assert_eq!(pending::deletion(&snap, "w10").unwrap().op_id, "e");
        snap.operations = vec![op];
        s.model
            .update(s.cx, |m, cx| m.set_snapshot(snap.clone(), cx));
        s.frame();
        assert!(read(&mut s).contains("échec de la suppression : Changé ailleurs"));
        for compact in [false, true] {
            if compact {
                s.update_doc(|d| d.set("cardStyle", Some(CardStyle::Compact)));
            }
            actions.borrow_mut().clear();
            for button in ["pending-retry-d", "pending-close-d"] {
                let b = s.cx.debug_bounds(button).expect(button);
                s.cx.simulate_click(b.center(), Modifiers::none());
                s.frame();
            }
            let asked = [
                PendingAction::Delete("w10".into()),
                PendingAction::Cancel("d".into()),
            ];
            assert_eq!(*actions.borrow(), asked);
        }
        assert!(s.activated.borrow().is_empty(), "espace pas activé");
        // Au clavier : les deux dernières entrées du menu de la carte.
        actions.borrow_mut().clear();
        let view = s.view.clone();
        view.update_in(s.cx, |v, window, cx| {
            v.open_menu("ws:w10".into(), window, cx)
        });
        s.frame();
        s.keys("end enter");
        assert_eq!(*actions.borrow(), [PendingAction::Cancel("d".into())]);
    }

    /// Erreur coupée à une ligne : entière en infobulle.
    #[gpui::test]
    fn pending_error_tooltip(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        s.model
            .update(s.cx, |m, cx| m.set_snapshot(with_operations(), cx));
        s.frame();
        let row = s.bounds("op:b").unwrap();
        // Seconde ligne, à gauche des boutons.
        let at = gpui::point(row.left() + px(60.), row.bottom() - px(14.));
        s.cx.simulate_mouse_move(at, None, Modifiers::none());
        s.cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        s.frame();
        assert!(s.cx.debug_bounds("pending-error-tip").is_some());
    }

    /// Statuts de `settings.json` relus à l'ouverture du sélecteur : fichier réécrit après le
    /// montage, le sélecteur montre les nouveaux libellés.
    #[gpui::test]
    fn picker_rereads_settings(cx: &mut TestAppContext) {
        use gpui::EmptyView;
        use gpui_kit::component::Root;

        use crate::sidebar::statuses;

        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| nyris_ui::init(cx, ThemeChoice::System, &dir.path().join("themes")));
        let path = dir.path().join("settings.json");
        let write = |label: &str| {
            let statuses = serde_json::json!([{"id": "x", "label": label, "color": "#112233"}]);
            let json = serde_json::json!({"workspaces": {"statuses": statuses}});
            std::fs::write(&path, json.to_string()).unwrap();
        };
        write("Avant");
        let model = cx.new(|_| ProjectsModel::new());
        cx.update(|cx| {
            cx.set_global(crate::settings::SettingsPath(path.clone()));
            statuses::load(&model, cx);
        });
        let labels = |cx: &mut TestAppContext| -> Vec<String> {
            model.read_with(cx, |m, _| {
                m.state().statuses.into_iter().map(|s| s.label).collect()
            })
        };
        assert_eq!(labels(cx), ["Avant"], "lu au montage");

        write("Après");
        let ws = fixture()
            .workspaces
            .into_iter()
            .find(|w| w.id == "w2")
            .unwrap();
        let (_, vcx) =
            cx.add_window_view(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        vcx.update(|window, cx| statuses::open(&model, &ws, window, cx));
        vcx.simulate_accessibility_activation();
        vcx.update(|window, _| window.refresh());
        vcx.run_until_parked();
        assert!(
            vcx.debug_bounds("sidebar-picker").is_some(),
            "sélecteur ouvert"
        );
        let tree = vcx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(
            tree.contains("Après") && !tree.contains("Avant"),
            "nouveaux libellés : {tree}"
        );
        assert_eq!(labels(cx), ["Après"]);
    }
}

/// Renommer, masquer, retirer, sur un vrai démon, par la coquille.
#[cfg(all(test, unix))]
pub(super) mod daemon_tests {
    use std::path::Path;

    use gpui::{Modifiers, TestAppContext};
    use gpui_kit::component::WindowExt as _;

    use super::*;
    use crate::commands::{
        HideProject, MoveToGroup, NewGroup, NewGroupFromProject, OpenPalette, RemoveFromGroup,
        RemoveGroup, RemoveProject, RemoveWorkspaceParent, SetWorkspaceParent, SetWorkspaceStatus,
        ShowHiddenWorktrees,
    };
    use crate::shell::Shell;
    use crate::sidebar::root_workspace;
    use crate::test_support::{Harness, frame, git_repo, init, open_shell, sh_git, wait};

    /// Espace `id` de l'instantané de la barre.
    fn ws(h: &mut Harness, shell: &Entity<Shell>, id: &str) -> Option<v1::Workspace> {
        shell.read_with(h.cx, |s, cx| {
            let snap = s.projects.read(cx).snapshot()?;
            snap.workspaces.iter().find(|w| w.id == id).cloned()
        })
    }

    fn project(h: &mut Harness, shell: &Entity<Shell>, id: &str) -> Option<v1::Project> {
        shell.read_with(h.cx, |s, cx| {
            let snap = s.projects.read(cx).snapshot()?;
            snap.projects.iter().find(|p| p.id == id).cloned()
        })
    }

    fn editing(h: &mut Harness, shell: &Entity<Shell>) -> bool {
        shell.read_with(h.cx, |s, cx| s.sidebar.read(cx).editing.is_some())
    }

    fn list_focused(h: &mut Harness, shell: &Entity<Shell>) -> bool {
        h.cx.update(|window, cx| {
            let s = shell.read(cx);
            s.sidebar.read(cx).focus_handle().is_focused(window)
        })
    }

    /// Coquille au démon du test, dépôt `<dir>/repo` déclaré ; la liste focalisée sélectionne la
    /// carte de sa racine. Rend aussi le projet et sa racine.
    pub(crate) fn with_repo<'a>(
        cx: &'a mut TestAppContext,
        dir: &Path,
    ) -> Option<(Harness<'a>, Entity<Shell>, String, String)> {
        let repo = git_repo(dir);
        let (daemon, conn) = init(cx)?;
        let (mut h, shell) = open_shell(cx, daemon, conn);
        // Le premier panneau de « Hors projet » prend le focus à son chargement : attendu.
        wait(&mut h, "premier panneau", |h| h.panes().len() == 1);
        let first = h.panes()[0].clone();
        wait(&mut h, "premier panneau focalisé", |h| h.focused(&first));
        let conn = h.conn.clone();
        let path = repo.display().to_string();
        let created = h
            .block(async move { conn.project_add(&path, false).await })
            .unwrap();
        let root = |h: &mut Harness| {
            shell.read_with(h.cx, |s, cx| {
                let snap = s.projects.read(cx).snapshot()?;
                root_workspace(snap, &created.id).map(|w| w.id.clone())
            })
        };
        wait(&mut h, "racine dans la barre", |h| root(h).is_some());
        let root = root(&mut h).unwrap();
        let sidebar = shell.read_with(h.cx, |s, _| s.sidebar.clone());
        let key = format!("ws:{root}");
        h.cx.update(|window, cx| {
            window.focus(&sidebar.read(cx).focus_handle().clone(), cx);
            sidebar.update(cx, |v, _| v.selected = Some(key));
        });
        wait(&mut h, "liste focalisée", |h| list_focused(h, &shell));
        Some((h, shell, created.id, root))
    }

    /// F2 sur la carte, « tâche », Entrée : nom posé et épinglé, sans activer l'espace (Entrée
    /// reste au champ). L'espace se tape (C7) : « a b ».
    #[gpui::test]
    fn rename_in_place(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, _, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        let before = shell.read_with(h.cx, |s, cx| s.current_space(cx));
        for (typed, name) in [("tâche", "tâche"), ("a b", "a b")] {
            h.cx.simulate_keystrokes("f2");
            wait(&mut h, "champ ouvert", |h| editing(h, &shell));
            if typed.contains(' ') {
                h.cx.simulate_keystrokes("a space b");
            } else {
                h.cx.simulate_input(typed);
            }
            h.cx.simulate_keystrokes("enter");
            wait(&mut h, "nom posé", |h| {
                ws(h, &shell, &root)
                    .is_some_and(|w| w.display_name == name && w.display_name_pinned)
            });
            assert!(!editing(&mut h, &shell));
            assert!(list_focused(&mut h, &shell), "focus rendu à la liste");
            assert_eq!(
                shell.read_with(h.cx, |s, cx| s.current_space(cx)),
                before,
                "Entrée n'active pas l'espace"
            );
        }
    }

    /// F2 / « Renommer l'espace » hors de la barre : l'espace affiché ; la barre fermée s'ouvre,
    /// la liste prend le focus, le champ s'ouvre sur sa ligne. Ligne absente du plan (projet
    /// replié) : un toast, rien d'ouvert.
    #[gpui::test]
    fn rename_from_outside_opens_bar(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, id, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        h.cx.update(|window, cx| {
            shell.update(cx, |s, cx| s.activate_workspace(&root, false, window, cx))
        });
        wait(&mut h, "racine affichée", |h| {
            shell.read_with(h.cx, |s, cx| s.current_space(cx)) == root
        });
        let outside = |h: &mut Harness| {
            h.cx.update(|window, cx| window.focus(&shell.read(cx).focus_handle.clone(), cx));
            frame(h.cx);
        };
        outside(&mut h);
        h.cx.dispatch_action(crate::commands::ToggleSidebar);
        frame(h.cx);
        assert!(
            !shell.read_with(h.cx, |s, _| s.sidebar_open),
            "barre fermée"
        );
        h.cx.dispatch_action(crate::commands::RenameWorkspace);
        wait(&mut h, "champ ouvert", |h| editing(h, &shell));
        assert!(
            shell.read_with(h.cx, |s, _| s.sidebar_open),
            "barre rouverte"
        );
        let in_list = h.cx.update(|window, cx| {
            let s = shell.read(cx);
            s.sidebar
                .read(cx)
                .focus_handle()
                .contains_focused(window, cx)
        });
        assert!(in_list, "focus dans la liste");
        h.cx.simulate_input("x");
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "nom posé", |h| {
            ws(h, &shell, &root).is_some_and(|w| w.display_name == "x")
        });

        let projects = shell.read_with(h.cx, |s, _| s.projects.clone());
        let collapsed: std::collections::BTreeSet<String> = [format!("project:{id}")].into();
        projects.update(h.cx, |m, cx| {
            m.update_doc(cx, |d| d.set("collapsed", Some(collapsed)))
        });
        outside(&mut h);
        let toasts = |h: &mut Harness| h.cx.update(|window, cx| window.notifications(cx).len());
        let before = toasts(&mut h);
        h.cx.dispatch_action(crate::commands::RenameWorkspace);
        wait(&mut h, "toast « Espace absent »", |h| {
            toasts(h) == before + 1
        });
        assert!(!editing(&mut h, &shell));
    }

    /// Échap annule : rien d'envoyé, focus rendu à la liste.
    #[gpui::test]
    fn escape_cancels_rename(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, _, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        // Noms validés par la barre (émis tout de suite, avant toute requête).
        let renamed = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = renamed.clone();
        let sidebar = shell.read_with(h.cx, |s, _| s.sidebar.clone());
        h.cx.update(|_, cx| {
            cx.subscribe(&sidebar, move |_, e: &SidebarEvent, _| {
                if let SidebarEvent::Rename { name, .. } = e {
                    seen.borrow_mut().push(name.clone());
                }
            })
            .detach()
        });
        h.cx.simulate_keystrokes("f2");
        wait(&mut h, "champ ouvert", |h| editing(h, &shell));
        h.cx.simulate_input("x");
        h.cx.simulate_keystrokes("escape");
        wait(&mut h, "champ fermé", |h| !editing(h, &shell));
        assert!(list_focused(&mut h, &shell));
        assert!(
            renamed.borrow().is_empty(),
            "Échap envoie {:?}",
            renamed.borrow()
        );
        // Le renommage suivant passe : seul lui est envoyé.
        h.cx.simulate_keystrokes("f2");
        wait(&mut h, "champ rouvert", |h| editing(h, &shell));
        h.cx.simulate_input("y");
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "nom posé", |h| {
            ws(h, &shell, &root).is_some_and(|w| w.display_name == "y")
        });
        assert_eq!(*renamed.borrow(), ["y"]);
    }

    /// Nom vidé : `display_name: ""` avec `display_name_pinned: false`, le nom redevient
    /// automatique (C22).
    #[gpui::test]
    fn empty_rename_unpins_name(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, _, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        let (conn, id) = (h.conn.clone(), root.clone());
        h.block(async move {
            conn.workspace_update(v1::WorkspaceUpdate {
                workspace_id: id,
                display_name: Some("tâche".into()),
                display_name_pinned: Some(true),
                ..Default::default()
            })
            .await
        })
        .unwrap();
        wait(&mut h, "nom posé", |h| {
            ws(h, &shell, &root).is_some_and(|w| w.display_name_pinned)
        });
        h.cx.simulate_keystrokes("f2");
        wait(&mut h, "champ ouvert", |h| editing(h, &shell));
        h.cx.simulate_keystrokes("backspace enter");
        wait(&mut h, "nom automatique", |h| {
            ws(h, &shell, &root)
                .is_some_and(|w| w.display_name.is_empty() && !w.display_name_pinned)
        });
    }

    /// « Masquer le projet » : `hidden_at` posé, le projet retiré du filtre (remontré, il ne le
    /// réduit plus) ; « Annuler » du toast : effacé.
    #[gpui::test]
    fn hide_then_undo(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, id, _)) = with_repo(cx, dir.path()) else {
            return;
        };
        let model = shell.read_with(h.cx, |s, _| s.projects.clone());
        let filtered =
            |h: &mut Harness| model.read_with(h.cx, |m, _| m.doc().resolve().filters.projects);
        let only = vec![id.clone()];
        h.cx.update(|_, cx| {
            model.update(cx, |m, cx| {
                m.update_doc(cx, |d| {
                    let f = crate::sidebar::state::Filters {
                        projects: only.clone(),
                        ..Default::default()
                    };
                    d.set("filters", Some(f));
                })
            })
        });
        assert_eq!(filtered(&mut h), only);
        h.cx.dispatch_action(HideProject);
        wait(&mut h, "projet masqué", |h| {
            project(h, &shell, &id).is_some_and(|p| p.hidden_at.is_some())
        });
        // Le toast glisse depuis le haut (horloge de test) : cliqué une fois immobile.
        let mut last = None;
        wait(&mut h, "toast « Projet masqué » en place", |h| {
            h.cx.executor()
                .advance_clock(std::time::Duration::from_millis(100));
            let now = h.cx.debug_bounds("sidebar-hidden-undo");
            let still = now.is_some() && now == last;
            last = now;
            still
        });
        let b = h.cx.debug_bounds("sidebar-hidden-undo").unwrap();
        h.cx.simulate_click(b.center(), Modifiers::none());
        wait(&mut h, "projet remontré", |h| {
            project(h, &shell, &id).is_some_and(|p| p.hidden_at.is_none())
        });
        assert!(filtered(&mut h).is_empty(), "filtre ravivé");
    }

    /// « Retirer le projet… », confirmé : projet absent, terminal de sa racine fermé, dossier
    /// intact.
    #[gpui::test]
    fn remove_project_closes_its_terminals(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, id, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        let (conn, ws_id) = (h.conn.clone(), root.clone());
        let terminal = h
            .block(async move {
                conn.terminal_create(v1::TerminalCreate {
                    workspace_id: ws_id,
                    background: true,
                    ..Default::default()
                })
                .await
            })
            .unwrap();
        assert!(h.known(&terminal));
        h.cx.dispatch_action(RemoveProject);
        wait(&mut h, "confirmation", |h| {
            h.cx.debug_bounds("sidebar-confirm-ok").is_some()
        });
        let b = h.cx.debug_bounds("sidebar-confirm-ok").unwrap();
        h.cx.simulate_click(b.center(), Modifiers::none());
        wait(&mut h, "projet retiré", |h| {
            project(h, &shell, &id).is_none()
        });
        wait(&mut h, "terminal fermé", |h| !h.known(&terminal));
        assert!(dir.path().join("repo/.git").exists(), "dossier intact");
    }

    fn hide(h: &mut Harness, id: &str) {
        let (conn, id) = (h.conn.clone(), id.to_owned());
        h.block(async move {
            conn.project_update(v1::ProjectUpdate {
                project_id: id,
                hidden: Some(true),
                ..Default::default()
            })
            .await
        })
        .unwrap();
    }

    fn painted(h: &mut Harness, key: &str) -> bool {
        h.cx.debug_bounds(format!("sidebar-row-{key}").leak())
            .is_some()
    }

    /// Projet masqué par une autre connexion : « Projets masqués (1) », sa ligne, plus ses
    /// espaces ; « Afficher » le remontre et la section part. Entrée sur sa ligne aussi.
    #[gpui::test]
    fn hidden_project_section_and_show(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, id, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        let row = format!("hidden:{id}");
        let sidebar = shell.read_with(h.cx, |s, _| s.sidebar.clone());
        let section = |h: &mut Harness| {
            sidebar.read_with(h.cx, |v, cx| {
                v.plan(cx).rows.iter().find_map(|r| match r {
                    Row::HiddenProjects { count, .. } => Some(*count),
                    _ => None,
                })
            })
        };
        hide(&mut h, &id);
        wait(&mut h, "section « Projets masqués (1) »", |h| {
            section(h) == Some(1) && painted(h, "hidden") && painted(h, &row)
        });
        assert_eq!(project(&mut h, &shell, &id).unwrap().name, "repo");
        assert!(!painted(&mut h, &format!("ws:{root}")), "espaces masqués");

        let b =
            h.cx.debug_bounds(format!("sidebar-show-{id}").leak())
                .unwrap();
        h.cx.simulate_click(b.center(), Modifiers::none());
        wait(&mut h, "projet remontré", |h| {
            project(h, &shell, &id).is_some_and(|p| p.hidden_at.is_none()) && !painted(h, "hidden")
        });
        assert_eq!(section(&mut h), None);

        hide(&mut h, &id);
        wait(&mut h, "remasqué", |h| painted(h, &row));
        h.cx.update(|window, cx| {
            window.focus(&sidebar.read(cx).focus_handle().clone(), cx);
            sidebar.update(cx, |v, _| v.selected = Some(row.clone()));
        });
        wait(&mut h, "liste focalisée", |h| list_focused(h, &shell));
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "remontré par Entrée", |h| {
            project(h, &shell, &id).is_some_and(|p| p.hidden_at.is_none())
        });
    }

    fn group_named(h: &mut Harness, shell: &Entity<Shell>, name: &str) -> Option<v1::ProjectGroup> {
        shell.read_with(h.cx, |s, cx| {
            let snap = s.projects.read(cx).snapshot()?;
            snap.groups.iter().find(|g| g.name == name).cloned()
        })
    }

    /// Liste focalisée, `key` sélectionnée.
    fn select(h: &mut Harness, shell: &Entity<Shell>, key: &str) {
        let sidebar = shell.read_with(h.cx, |s, _| s.sidebar.clone());
        let key = key.to_owned();
        h.cx.update(|window, cx| {
            window.focus(&sidebar.read(cx).focus_handle().clone(), cx);
            sidebar.update(cx, |v, _| v.selected = Some(key));
        });
        wait(h, "liste focalisée", |h| list_focused(h, shell));
    }

    /// « Nouveau groupe… » nommé `name` (Entrée dans le champ).
    fn new_group(h: &mut Harness, shell: &Entity<Shell>, name: &str) -> v1::ProjectGroup {
        h.cx.dispatch_action(NewGroup);
        wait(h, "dialogue « Nouveau groupe »", |h| {
            h.cx.debug_bounds("group-name-submit").is_some()
        });
        h.cx.simulate_input(name);
        h.cx.simulate_keystrokes("enter");
        wait(h, "groupe créé", |h| {
            group_named(h, shell, name).is_some()
        });
        group_named(h, shell, name).unwrap()
    }

    /// « Nouveau groupe… » A, puis B sous A, le projet rangé dans B par le sélecteur ; A
    /// supprimé : B remonte à la racine avec son projet. Replier B n'écrit que `ui.sidebar`.
    #[gpui::test]
    fn create_nest_and_remove_group(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, id, _)) = with_repo(cx, dir.path()) else {
            return;
        };
        let a = new_group(&mut h, &shell, "A");
        assert!(a.parent_group_id.is_empty(), "A à la racine : {a:?}");
        select(&mut h, &shell, &format!("group:{}", a.id));
        let b = new_group(&mut h, &shell, "B");
        assert_eq!(b.parent_group_id, a.id, "B sous A");

        select(&mut h, &shell, &format!("project:{id}"));
        let open_picker = |h: &mut Harness| {
            h.cx.dispatch_action(MoveToGroup);
            wait(h, "sélecteur", |h| {
                h.cx.debug_bounds("sidebar-picker").is_some()
            });
        };
        // Échap ferme le sélecteur et rend le focus à la liste.
        open_picker(&mut h);
        h.cx.simulate_keystrokes("escape");
        wait(&mut h, "sélecteur fermé, liste focalisée", |h| {
            h.cx.debug_bounds("sidebar-picker").is_none() && list_focused(h, &shell)
        });
        open_picker(&mut h);
        h.cx.simulate_input("b");
        frame(h.cx);
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "projet dans B", |h| {
            project(h, &shell, &id).is_some_and(|p| p.group_id == b.id)
        });

        select(&mut h, &shell, &format!("group:{}", a.id));
        h.cx.dispatch_action(RemoveGroup);
        wait(&mut h, "confirmation", |h| {
            h.cx.debug_bounds("sidebar-confirm-ok").is_some()
        });
        let ok = h.cx.debug_bounds("sidebar-confirm-ok").unwrap();
        h.cx.simulate_click(ok.center(), Modifiers::none());
        wait(&mut h, "A supprimé, B à la racine", |h| {
            group_named(h, &shell, "A").is_none()
                && group_named(h, &shell, "B").is_some_and(|g| g.parent_group_id.is_empty())
        });
        assert_eq!(project(&mut h, &shell, &id).unwrap().group_id, b.id);

        let key = format!("group:{}", b.id);
        wait(&mut h, "en-tête de B peint", |h| painted(h, &key));
        let header =
            h.cx.debug_bounds(format!("sidebar-row-{key}").leak())
                .unwrap();
        h.cx.simulate_click(header.center(), Modifiers::none());
        let projects = shell.read_with(h.cx, |s, _| s.projects.clone());
        wait(&mut h, "B replié dans ui.sidebar", |h| {
            projects.read_with(h.cx, |m, _| m.state().collapsed.contains(&key))
        });
        let conn = h.conn.clone();
        let snap = h.block(async move { conn.project_list().await }).unwrap();
        let stored = snap.groups.iter().find(|g| g.id == b.id).unwrap();
        assert!(!stored.collapsed, "GroupRow.collapsed intact : {stored:?}");
    }

    /// Groupe créé par le démon, à la racine ou sous `parent`.
    fn make_group(h: &mut Harness, name: &str, parent: &str) -> String {
        let conn = h.conn.clone();
        let update = v1::GroupUpdate {
            name: Some(name.into()),
            parent_group_id: Some(parent.into()),
            ..Default::default()
        };
        h.block(async move { conn.group_update(update).await })
            .unwrap()
            .id
    }

    /// Toasts ouverts.
    fn toasts(h: &mut Harness) -> usize {
        h.cx.update(|window, cx| window.notifications(cx).len())
    }

    /// Depuis la palette, focus dans la barre sur un en-tête de groupe : « Renommer le groupe… »
    /// vise ce groupe. Nom vidé : « Nom requis », rien d'envoyé ; « Neuf » : renommé.
    #[gpui::test]
    fn rename_group_from_palette(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, _, _)) = with_repo(cx, dir.path()) else {
            return;
        };
        let id = make_group(&mut h, "A", "");
        let key = format!("group:{id}");
        wait(&mut h, "en-tête de A peint", |h| painted(h, &key));
        select(&mut h, &shell, &key);
        h.cx.dispatch_action(OpenPalette);
        frame(h.cx);
        h.cx.simulate_input("renommer le groupe");
        frame(h.cx);
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "dialogue « Renommer le groupe »", |h| {
            h.cx.debug_bounds("group-name-submit").is_some()
        });
        h.cx.simulate_keystrokes("end backspace enter");
        wait(&mut h, "« Nom requis »", |h| {
            h.cx.debug_bounds("group-name-error").is_some()
        });
        assert_eq!(
            group_named(&mut h, &shell, "A").map(|g| g.id),
            Some(id.clone())
        );
        h.cx.simulate_input("Neuf");
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "groupe renommé", |h| {
            group_named(h, &shell, "Neuf").is_some_and(|g| g.id == id)
        });
    }

    /// « Nouveau groupe depuis le projet… » : un groupe « repo » où était le projet (sous G), le
    /// projet dedans. « Sortir du groupe » le remonte sous G, puis à la racine ; une fois à la
    /// racine, un toast et rien d'envoyé.
    #[gpui::test]
    fn group_from_project_then_leave(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, id, _)) = with_repo(cx, dir.path()) else {
            return;
        };
        let g = make_group(&mut h, "G", "");
        let conn = h.conn.clone();
        let into_g = v1::ProjectUpdate {
            project_id: id.clone(),
            group_id: Some(g.clone()),
            ..Default::default()
        };
        h.block(async move { conn.project_update(into_g).await })
            .unwrap();
        let key = format!("project:{id}");
        // L'instantané relu, pas l'en-tête (déjà peint à la racine).
        wait(&mut h, "projet sous G", |h| {
            project(h, &shell, &id).is_some_and(|p| p.group_id == g)
        });
        select(&mut h, &shell, &key);
        h.cx.dispatch_action(NewGroupFromProject);
        wait(&mut h, "groupe « repo » sous G, projet dedans", |h| {
            let made = group_named(h, &shell, "repo");
            made.as_ref().is_some_and(|m| m.parent_group_id == g)
                && project(h, &shell, &id).map(|p| p.group_id) == made.map(|m| m.id)
        });
        h.cx.dispatch_action(RemoveFromGroup);
        wait(&mut h, "projet remonté sous G", |h| {
            project(h, &shell, &id).is_some_and(|p| p.group_id == g)
        });
        select(&mut h, &shell, &key);
        h.cx.dispatch_action(RemoveFromGroup);
        wait(&mut h, "projet à la racine", |h| {
            project(h, &shell, &id).is_some_and(|p| p.group_id.is_empty())
        });
        select(&mut h, &shell, &key);
        let before = toasts(&mut h);
        h.cx.dispatch_action(RemoveFromGroup);
        wait(&mut h, "toast « dans aucun groupe »", |h| {
            toasts(h) == before + 1
        });
    }

    /// Projet à la racine, aucun groupe : « Déplacer vers le groupe… » le dit par un toast, sans
    /// sélecteur vide. Depuis la palette, avec un groupe : le sélecteur s'ouvre, Échap rend le focus
    /// à la liste.
    #[gpui::test]
    fn move_without_groups_explains(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, id, _)) = with_repo(cx, dir.path()) else {
            return;
        };
        let key = format!("project:{id}");
        select(&mut h, &shell, &key);
        let before = toasts(&mut h);
        h.cx.dispatch_action(MoveToGroup);
        wait(&mut h, "toast « aucun groupe »", |h| {
            toasts(h) == before + 1
        });
        assert!(h.cx.debug_bounds("sidebar-picker").is_none());

        // Groupe seul à la racine : sa seule destination, « Racine », est là où il est.
        let g = make_group(&mut h, "G", "");
        let group_key = format!("group:{g}");
        wait(&mut h, "G peint", |h| painted(h, &group_key));
        select(&mut h, &shell, &group_key);
        // Même identifiant que le toast précédent : un nouveau le remplace.
        let shown = |h: &mut Harness| {
            h.cx.update(|window, cx| {
                let notes = window.notifications(cx);
                notes.iter().map(|n| n.entity_id()).collect::<Vec<_>>()
            })
        };
        let old = shown(&mut h);
        h.cx.dispatch_action(MoveToGroup);
        wait(&mut h, "toast pour G", |h| {
            shown(h).iter().any(|n| !old.contains(n))
        });
        assert!(h.cx.debug_bounds("sidebar-picker").is_none());

        select(&mut h, &shell, &key);
        h.cx.dispatch_action(OpenPalette);
        frame(h.cx);
        h.cx.simulate_input("deplacer vers le groupe");
        frame(h.cx);
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "sélecteur", |h| {
            h.cx.debug_bounds("sidebar-picker").is_some()
        });
        h.cx.simulate_keystrokes("escape");
        wait(&mut h, "sélecteur fermé, liste focalisée", |h| {
            h.cx.debug_bounds("sidebar-picker").is_none() && list_focused(h, &shell)
        });
    }

    /// « Changer le statut de l'espace… » sur la carte sélectionnée : « En revue » choisi dans le
    /// sélecteur, relu du démon.
    #[gpui::test]
    fn status_picker_sets_status(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, _, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        h.cx.dispatch_action(SetWorkspaceStatus);
        wait(&mut h, "sélecteur", |h| {
            h.cx.debug_bounds("sidebar-picker").is_some()
        });
        h.cx.simulate_input("revue");
        frame(h.cx);
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "statut posé", |h| {
            ws(h, &shell, &root).is_some_and(|w| w.status == "in-review")
        });
        let conn = h.conn.clone();
        let snap = h.block(async move { conn.project_list().await }).unwrap();
        let stored = snap.workspaces.iter().find(|w| w.id == root).unwrap();
        assert_eq!(stored.status, "in-review");
        assert!(list_focused(&mut h, &shell), "focus rendu à la liste");
    }

    /// Deux worktrees liés du même dépôt : « Définir le parent… » sur `enfant`, `parent` choisi
    /// dans le sélecteur ; relu du démon, le lien porte l'instance du parent. « Retirer du
    /// parent » : vide.
    #[gpui::test]
    fn set_and_remove_parent(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        for name in ["parent", "enfant"] {
            let path = dir.path().join(name).display().to_string();
            sh_git(&repo, &["worktree", "add", "-q", "-b", name, &path]);
        }
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let conn = h.conn.clone();
        let path = repo.display().to_string();
        // Worktrees externes montrés : leurs cartes dans la barre, sélectionnables.
        let created = h
            .block(async move {
                let created = conn.project_add(&path, false).await?;
                let show = v1::ProjectUpdate {
                    project_id: created.id.clone(),
                    external_visibility: Some("show".into()),
                    ..Default::default()
                };
                conn.project_update(show).await?;
                Ok::<_, nyris_runtime::client::ClientError>(created)
            })
            .unwrap();
        let named = |h: &mut Harness, name: &str| {
            shell.read_with(h.cx, |s, cx| {
                let snap = s.projects.read(cx).snapshot()?;
                snap.workspaces
                    .iter()
                    .find(|w| w.project_id == created.id && w.path.ends_with(name))
                    .cloned()
            })
        };
        let shown = |w: Option<v1::Workspace>| {
            w.is_some_and(|w| w.visibility() == v1::WorkspaceVisibility::Visible)
        };
        wait(&mut h, "deux worktrees montrés", |h| {
            shown(named(h, "parent")) && shown(named(h, "enfant"))
        });
        let (parent, child) = (
            named(&mut h, "parent").unwrap(),
            named(&mut h, "enfant").unwrap(),
        );
        assert!(!parent.instance_id.is_empty());
        select(&mut h, &shell, &format!("ws:{}", child.id));
        h.cx.dispatch_action(SetWorkspaceParent);
        wait(&mut h, "sélecteur", |h| {
            h.cx.debug_bounds("sidebar-picker").is_some()
        });
        h.cx.simulate_input("parent");
        frame(h.cx);
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "parent posé", |h| {
            ws(h, &shell, &child.id).is_some_and(|w| w.parent_id == parent.id)
        });
        let stored = |h: &mut Harness| {
            let conn = h.conn.clone();
            let snap = h.block(async move { conn.project_list().await }).unwrap();
            snap.workspaces
                .into_iter()
                .find(|w| w.id == child.id)
                .unwrap()
        };
        let linked = stored(&mut h);
        assert_eq!(linked.parent_instance_id, parent.instance_id);
        wait(&mut h, "liste focalisée", |h| list_focused(h, &shell));
        h.cx.dispatch_action(RemoveWorkspaceParent);
        wait(&mut h, "parent retiré", |h| {
            ws(h, &shell, &child.id).is_some_and(|w| w.parent_id.is_empty())
        });
        let freed = stored(&mut h);
        assert_eq!(
            (freed.parent_id, freed.parent_instance_id),
            (String::new(), String::new())
        );
    }

    /// Dépôt et worktree `dehors` ajouté par git hors de Nyris : déclaré, le projet le masque
    /// (`hide`) ; rend la ligne du projet et l'espace masqué.
    fn with_external<'a>(
        cx: &'a mut TestAppContext,
        dir: &Path,
    ) -> Option<(Harness<'a>, Entity<Shell>, String, v1::Workspace)> {
        let repo = git_repo(dir);
        let outside = dir.join("dehors").display().to_string();
        sh_git(&repo, &["worktree", "add", "-q", "-b", "dehors", &outside]);
        let (daemon, conn) = init(cx)?;
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let conn = h.conn.clone();
        let path = repo.display().to_string();
        let created = h
            .block(async move { conn.project_add(&path, false).await })
            .unwrap();
        let hidden = |h: &mut Harness| {
            shell.read_with(h.cx, |s, cx| {
                let snap = s.projects.read(cx).snapshot()?;
                snap.workspaces
                    .iter()
                    .find(|w| {
                        w.project_id == created.id
                            && w.visibility() == v1::WorkspaceVisibility::HiddenExternal
                    })
                    .cloned()
            })
        };
        wait(&mut h, "worktree externe masqué", |h| hidden(h).is_some());
        let ws = hidden(&mut h).unwrap();
        Some((h, shell, external::key(&created.id), ws))
    }

    fn a11y_has(h: &mut Harness, text: &str) -> bool {
        h.cx.update(|window, _| window.debug_a11y_tree_json())
            .is_some_and(|t| t.contains(text))
    }

    fn click_selector(h: &mut Harness, selector: String) {
        let b = h.cx.debug_bounds(selector.leak()).unwrap();
        h.cx.simulate_click(b.center(), Modifiers::none());
    }

    /// « 1 worktree masqué » peint ; ouverte d'un clic, « Afficher » sur le worktree : sa carte
    /// arrive, la ligne part, son chemin est dans `shown_external_paths`.
    #[gpui::test]
    fn show_external_worktree(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, line, ws)) = with_external(cx, dir.path()) else {
            return;
        };
        h.cx.simulate_accessibility_activation();
        let row = format!("ext:{}", ws.id);
        wait(&mut h, "« 1 worktree masqué » peint", |h| {
            painted(h, &line) && a11y_has(h, "1 worktree masqué")
        });
        assert!(!painted(&mut h, &row), "fermée par défaut");
        click_selector(&mut h, format!("sidebar-row-{line}"));
        wait(&mut h, "worktree sous la ligne", |h| painted(h, &row));
        click_selector(&mut h, format!("sidebar-showext-{}", ws.id));
        wait(&mut h, "carte montrée, ligne partie", |h| {
            painted(h, &format!("ws:{}", ws.id)) && !painted(h, &line) && !painted(h, &row)
        });
        let p = project(&mut h, &shell, &ws.project_id).unwrap();
        assert_eq!(p.external_visibility, "hide");
        assert_eq!(
            p.checkouts[0].shown_external_paths,
            std::slice::from_ref(&ws.path)
        );
    }

    /// « Garder masqué » : chemin dans `keptHidden`, ligne partie, worktree toujours masqué et
    /// toujours proposé par « Afficher les worktrees masqués… ».
    #[gpui::test]
    fn keep_hidden_removes_line(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, line, ws)) = with_external(cx, dir.path()) else {
            return;
        };
        h.cx.simulate_accessibility_activation();
        let row = format!("ext:{}", ws.id);
        wait(&mut h, "ligne peinte", |h| painted(h, &line));
        click_selector(&mut h, format!("sidebar-row-{line}"));
        wait(&mut h, "worktree sous la ligne", |h| painted(h, &row));
        click_selector(&mut h, format!("sidebar-keephidden-{}", ws.id));
        let kept = |h: &mut Harness| {
            shell.read_with(h.cx, |s, cx| s.projects.read(cx).state().kept_hidden)
        };
        wait(&mut h, "ligne partie", |h| {
            kept(h).contains(&ws.path) && !painted(h, &line)
        });
        // Relu du démon : la clé est écrite dans `ui.sidebar`.
        let conn = h.conn.clone();
        let stored = move |h: &mut Harness| {
            let conn = conn.clone();
            let json = h.block(async move {
                conn.layout_get_in(nyris_runtime::layout::SIDEBAR)
                    .await
                    .unwrap()
                    .tree_json
            });
            serde_json::from_str::<serde_json::Value>(&json).ok()?["keptHidden"]
                .as_array()
                .cloned()
        };
        wait(&mut h, "keptHidden écrit au démon", |h| {
            stored(h).is_some_and(|k| k == [serde_json::json!(ws.path)])
        });
        assert!(
            !painted(&mut h, &format!("ws:{}", ws.id)),
            "toujours masqué"
        );
        let root = shell.read_with(h.cx, |s, cx| {
            let snap = s.projects.read(cx).snapshot()?;
            root_workspace(snap, &ws.project_id).map(|w| w.id.clone())
        });
        select(&mut h, &shell, &format!("ws:{}", root.unwrap()));
        h.cx.dispatch_action(ShowHiddenWorktrees);
        wait(&mut h, "sélecteur", |h| {
            h.cx.debug_bounds("sidebar-picker").is_some()
        });
        wait(&mut h, "worktree au sélecteur", |h| {
            a11y_has(h, "repo › dehors")
        });
    }

    /// A sous B alors que B est sous A : refusé `invalid_parent`, dit en français.
    #[gpui::test]
    fn nesting_into_descendant_is_refused(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, _shell) = open_shell(cx, daemon, conn);
        let conn = h.conn.clone();
        let refused = h.block(async move {
            let named = |name: &str, parent: &str| v1::GroupUpdate {
                name: Some(name.into()),
                parent_group_id: Some(parent.into()),
                ..Default::default()
            };
            let a = conn.group_update(named("A", "")).await.unwrap();
            conn.group_update(named("B", &a.id)).await.unwrap();
            let list = conn.project_list().await.unwrap();
            let b = list
                .groups
                .iter()
                .find(|g| g.name == "B")
                .unwrap()
                .id
                .clone();
            conn.group_update(v1::GroupUpdate {
                group_id: a.id,
                parent_group_id: Some(b),
                ..Default::default()
            })
            .await
            .unwrap_err()
        });
        let nyris_runtime::client::ClientError::Daemon(e) = &refused else {
            panic!("{refused:?}");
        };
        assert_eq!(e.code, "invalid_parent");
        assert_eq!(
            crate::sidebar::error_text(&refused),
            "Parent impossible (boucle, ou espace d'un autre projet)"
        );
    }

    /// Bord de la barre glissé à 320 px : `width` 320 dans le document du démon.
    #[gpui::test]
    fn width_saved_in_doc(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let projects = shell.read_with(h.cx, |s, _| s.projects.clone());
        wait(&mut h, "barre prête", |h| {
            projects.read_with(h.cx, |m, _| m.status() == ProjectsStatus::Ready)
        });
        let bar = h.cx.debug_bounds("sidebar-panel").unwrap();
        assert_eq!(bar.size.width, px(280.));
        let at = |x: gpui::Pixels| gpui::point(x, bar.center().y);
        let edge = bar.right();
        // Appui sur la poignée, glissé à 320 px du bord gauche, relâché.
        h.cx.simulate_event(gpui::MouseDownEvent {
            position: at(edge - px(2.)),
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        });
        h.cx.simulate_event(gpui::MouseMoveEvent {
            position: at(bar.left() + px(320.)),
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        });
        h.cx.simulate_event(gpui::MouseUpEvent {
            position: at(bar.left() + px(320.)),
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        });
        let conn = h.conn.clone();
        let stored = move |h: &mut Harness| {
            let conn = conn.clone();
            let json = h.block(async move {
                conn.layout_get_in(nyris_runtime::layout::SIDEBAR)
                    .await
                    .unwrap()
                    .tree_json
            });
            // Vide avant la première écriture.
            serde_json::from_str::<serde_json::Value>(&json).ok()?["width"].as_f64()
        };
        wait(&mut h, "largeur écrite", |h| stored(h) == Some(320.));
        assert_eq!(
            h.cx.debug_bounds("sidebar-panel").unwrap().size.width,
            px(320.)
        );
    }
}
