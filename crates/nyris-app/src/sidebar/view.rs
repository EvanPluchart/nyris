//! Vue de la barre de projets : en-tête « PROJETS », lignes du plan (en-têtes, « Hors projet »,
//! cartes v2 ou compactes, projets masqués), états vides, puis la section « Agents » repliée.

use std::path::{MAIN_SEPARATOR, Path};

use gpui::{
    Action as _, AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight,
    Hsla, ScrollHandle, SharedString, Stateful, Subscription, Window, div, prelude::*, px,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_ui::contrast::parse_hex;

use super::card::{self, CARD_HEIGHT, COMPACT_HEIGHT, Dot, HEADER_HEIGHT, Mark};
use super::empty::empty_state;
use super::model::{ProjectsModel, ProjectsStatus};
use super::nav::{
    self, CollapseOrParent, Confirm, ExpandOrChild, Move, SelectFirst, SelectLast, SelectNext,
    SelectPageDown, SelectPageUp, SelectPrev, Side, ToggleCollapse,
};
use super::plan::{HeaderKind, Plan, PlanInput, Row, label, plan};
use super::state::{CardStyle, SidebarState, status_color};
use crate::commands::AddProject;
use crate::keymap::shortcut_text;

pub enum SidebarEvent {
    /// Espace à afficher (`""` : hors projet).
    Activate(String),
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
    agents_open: bool,
    _observe: Subscription,
}

impl EventEmitter<SidebarEvent> for SidebarView {}

/// Ce que chaque ligne lit pour se peindre.
struct Paint<'a> {
    snap: &'a v1::ProjectSnapshot,
    state: &'a SidebarState,
    /// Clé de la ligne de l'espace affiché.
    active: String,
    /// Clé de la ligne sélectionnée, liste focalisée seulement.
    ring: Option<&'a str>,
    light: bool,
    /// Démon injoignable : lignes estompées.
    offline: bool,
}

impl SidebarView {
    pub fn new(model: Entity<ProjectsModel>, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe(&model, |v, _, cx| {
            let new = v.plan(cx);
            let key = v
                .selected
                .as_deref()
                .and_then(|k| nav::reselect(&v.last, &new, k));
            if key != v.selected {
                v.select(key, &new, cx);
            }
            v.last = new;
            cx.notify();
        });
        let mut view = Self {
            model,
            focus_handle: cx.focus_handle(),
            selected: None,
            last: Plan::default(),
            scroll: ScrollHandle::new(),
            agents_open: false,
            _observe: observe,
        };
        view.last = view.plan(cx);
        view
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

    /// Lignes de l'instantané (vide s'il n'y en a pas encore), de l'état, de l'espace affiché.
    pub fn plan(&self, cx: &App) -> Plan {
        let m = self.model.read(cx);
        let none = v1::ProjectSnapshot::default();
        plan(&PlanInput {
            snapshot: m.snapshot().unwrap_or(&none),
            state: &m.state(),
            active: m.active(),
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
    /// déplie. Un projet masqué : rien avant la tâche 9.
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
        let side = if right {
            nav::right(&plan, key)
        } else {
            nav::left(&plan, key)
        };
        match side {
            Side::Collapse(k) | Side::Expand(k) => self.toggle(&k, cx),
            Side::Select(k) => self.select(Some(k), &plan, cx),
            Side::Nothing => {}
        }
    }

    /// Espace : replie ou déplie l'en-tête sélectionné ; rien sur une autre ligne.
    fn toggle_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.mine(window, cx) {
            return;
        }
        let plan = self.plan(cx);
        let Some(key) = self.selected.clone() else {
            return;
        };
        if nav::index(&plan, &key).is_some_and(|i| nav::folded(&plan.rows[i]).is_some()) {
            self.toggle(&key, cx);
        }
    }

    /// Replie ou déplie l'en-tête `key` ; part des replis lus (ceux d'Orca compris).
    fn toggle(&mut self, key: &str, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            let mut collapsed = m.state().collapsed;
            if !collapsed.remove(key) {
                collapsed.insert(key.to_owned());
            }
            m.update_doc(cx, |d| d.set("collapsed", Some(collapsed)));
        });
    }

    /// Conteneur commun : hauteur fixe, retrait, fond de l'espace affiché, anneau de sélection
    /// (bordure transparente au repos : rien ne bouge).
    fn base(&self, key: String, height: f32, depth: usize, p: &Paint, cx: &App) -> Stateful<Div> {
        let theme = cx.theme();
        let ring = p.ring == Some(key.as_str());
        let active = p.active == key;
        div()
            .id(SharedString::from(key.clone()))
            .debug_selector(move || format!("sidebar-row-{key}"))
            .flex_shrink_0()
            .h(px(height))
            .w_full()
            .pl(px(card::indent(depth)))
            .pr_2()
            .flex()
            .items_center()
            .gap_1p5()
            .text_sm()
            .border_1()
            .border_color(if ring { theme.ring } else { theme.transparent })
            .when(active, |row| row.bg(theme.sidebar_accent))
            .when(p.offline, |row| row.opacity(0.5))
    }

    fn row(&self, row: &Row, p: &Paint, cx: &Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let el = match row {
            Row::OutOfProject => {
                let live = self.model.read(cx).main_terminals() > 0;
                let dot = if live { Dot::Live } else { Dot::Asleep };
                self.base(row.key(), COMPACT_HEIGHT, 0, p, cx)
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
                        .map(|pr| mark_el(pr, p.light)),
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
                let target = key.clone();
                self.base(key.clone(), HEADER_HEIGHT, *depth, p, cx)
                    .cursor_pointer()
                    .child(chevron(*collapsed, theme))
                    .children(icon)
                    .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                    .child(div().text_xs().text_color(muted).child(count.to_string()))
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle(&target, cx)))
            }
            Row::Workspace { id, depth } => {
                let ws = p.snap.workspaces.iter().find(|w| w.id == *id)?;
                return Some(self.card(ws, *depth, p, cx));
            }
            Row::HiddenProjects { count, collapsed } => self
                .base(row.key(), HEADER_HEIGHT, 0, p, cx)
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
                self.base(row.key(), HEADER_HEIGHT, 1, p, cx)
                    .text_color(muted)
                    .child(mark_el(project, p.light))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(project.name.clone()),
                    )
            }
        };
        Some(el.into_any_element())
    }

    /// Carte v2 (deux lignes) ou compacte (une ligne, détails en infobulle).
    fn card(&self, ws: &v1::Workspace, depth: usize, p: &Paint, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let checkout = p
            .snap
            .projects
            .iter()
            .find(|pr| pr.id == ws.project_id)
            .and_then(|pr| pr.checkouts.iter().find(|c| c.id == ws.checkout_id));
        let dot = card::dot(ws, checkout);
        let compact = p.state.card_style == CardStyle::Compact;
        let title_tip: SharedString = [label(ws), ws.path.clone(), ws.comment.trim().to_owned()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
            .into();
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
        let line1 = h_flex()
            .w_full()
            .min_w_0()
            .gap_1p5()
            .child(dot_el(dot, theme))
            .child(title)
            .when(ws.kind == "main", |l| {
                l.child(div().text_xs().text_color(muted).child("★"))
            })
            .when(ws.unread, |l| {
                l.child(div().text_xs().text_color(theme.primary).child("●"))
            });
        let line2 = (!compact).then(|| {
            let key = format!("card-line2-ws:{}", ws.id);
            div()
                .debug_selector(move || key)
                .w_full()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(muted)
                .child(line2(ws, p.snap, p.state))
        });
        let compact_tip: Option<SharedString> = compact
            .then(|| compact_tip(ws, p.state))
            .filter(|t| !t.is_empty())
            .map(Into::into);
        let id = ws.id.clone();
        let height = if compact { COMPACT_HEIGHT } else { CARD_HEIGHT };
        self.base(format!("ws:{}", ws.id), height, depth, p, cx)
            .cursor_pointer()
            .when(ws.gone_at.is_some(), |c| c.opacity(0.5))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(line1)
                    .children(line2),
            )
            .when_some(compact_tip, |c, tip| {
                c.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(SidebarEvent::Activate(id.clone()))))
            .into_any_element()
    }

    /// Section « Agents » de J1, repliée jusqu'en J6.
    fn agents(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let open = self.agents_open;
        v_flex()
            .flex_shrink_0()
            .border_t_1()
            .border_color(theme.sidebar_border)
            .child(
                section("AGENTS", theme)
                    .id("sidebar-agents")
                    .cursor_pointer()
                    .gap_1p5()
                    .child(chevron(!open, theme))
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.agents_open = !v.agents_open;
                        cx.notify();
                    })),
            )
            .when(open, |col| {
                col.child(
                    v_flex()
                        .px_3()
                        .pb_2()
                        .gap_0p5()
                        .child(div().text_sm().child("Aucun agent en cours"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("Les agents arrivent avec les terminaux."),
                        ),
                )
            })
    }
}

impl Render for SidebarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.model.read(cx);
        let status = m.status();
        let snap = m.snapshot().cloned();
        let state = m.state();
        let active = match m.active() {
            "" => "out".to_owned(),
            id => format!("ws:{id}"),
        };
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
                    ring,
                    light,
                    offline: status == ProjectsStatus::Offline,
                };
                plan.rows
                    .iter()
                    .map(|row| {
                        self.row(row, &p, cx)
                            .unwrap_or_else(|| div().into_any_element())
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        let add_keys = shortcut_text(&AddProject, &self.focus_handle, window, cx);
        let empty = empty_state(
            status,
            plan.empty,
            snap.is_some(),
            &self.model,
            add_keys.clone(),
            cx,
        );
        let keyboard_focus =
            focused && window.is_window_active() && window.last_input_was_keyboard();
        let theme = cx.theme();
        v_flex()
            .w(px(state.width))
            .h_full()
            .flex_shrink_0()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .child(
                section("PROJETS", theme).justify_between().child(
                    div().debug_selector(|| "sidebar-add".into()).child(
                        Button::new("sidebar-add")
                            .label("⊕")
                            .ghost()
                            .xsmall()
                            .tooltip(match add_keys {
                                Some(keys) => format!("Ajouter un projet ({keys})"),
                                None => "Ajouter un projet".into(),
                            })
                            .on_click(|_, window, cx| {
                                window.dispatch_action(AddProject.boxed_clone(), cx)
                            }),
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
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .children(rows)
                            .children(empty),
                    ),
            )
            .child(self.agents(cx))
    }
}

/// Titre de section (« PROJETS », « AGENTS »).
fn section(title: &'static str, theme: &Theme) -> Div {
    div()
        .flex_shrink_0()
        .h(px(HEADER_HEIGHT))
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

fn dot_el(dot: Dot, theme: &Theme) -> impl IntoElement {
    let color = match dot {
        Dot::Live => theme.success,
        Dot::Asleep => theme.muted_foreground,
        Dot::SetupRunning => theme.primary,
        Dot::SetupFailed => theme.danger,
    };
    div()
        .flex_shrink_0()
        .text_xs()
        .text_color(color)
        .child(dot.glyph())
}

/// Marque du projet : son emoji, ou ses lettres sur sa couleur.
fn mark_el(project: &v1::Project, light: bool) -> AnyElement {
    match card::mark(project) {
        Mark::Emoji(emoji) => div()
            .w(px(16.))
            .flex_shrink_0()
            .text_sm()
            .child(emoji)
            .into_any_element(),
        Mark::Letters(letters) => {
            let fill = if light {
                card::badge_color_light(&project.badge_color)
            } else {
                card::badge_color(&project.badge_color)
            };
            div()
                .size(px(16.))
                .flex_shrink_0()
                .rounded_sm()
                .bg(hex(fill))
                .text_color(hex(card::badge_letters(light)))
                .text_size(px(9.))
                .font_weight(FontWeight::BOLD)
                .flex()
                .items_center()
                .justify_center()
                .child(letters)
                .into_any_element()
        }
    }
}

/// Couleur d'une constante `#rrggbb` du code.
fn hex(s: &str) -> Hsla {
    parse_hex(s).map_or(gpui::black(), |[r, g, b]| {
        gpui::rgb(u32::from_be_bytes([0, r, g, b])).into()
    })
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

/// Ligne 2 d'une carte v2 : lieu, note, statut, enfants (chacun masquable).
fn line2(ws: &v1::Workspace, snap: &v1::ProjectSnapshot, state: &SidebarState) -> String {
    if ws.gone_at.is_some() {
        return "Dossier introuvable".into();
    }
    let show = &state.card;
    let children = snap
        .workspaces
        .iter()
        // Lien valide seulement si l'instance du parent correspond (Orca : lignée résolue).
        .filter(|c| c.parent_id == ws.id && c.parent_instance_id == ws.instance_id)
        .count();
    [
        show.branch.then(|| place(ws)),
        (show.note && !ws.comment.trim().is_empty()).then(|| "✎".into()),
        show.status.then(|| status_label(ws, state)).flatten(),
        (show.children && children > 0).then(|| format!("{children} ↳")),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" · ")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::sidebar::empty::empty_text;
    use crate::sidebar::plan::{Empty, fixture};
    use crate::sidebar::state::{CardStyle, Filters, SidebarDoc};

    struct S<'a> {
        view: Entity<SidebarView>,
        model: Entity<ProjectsModel>,
        cx: &'a mut VisualTestContext,
        /// `Activate` reçus.
        activated: Rc<RefCell<Vec<String>>>,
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

        fn collapsed(&mut self) -> std::collections::BTreeSet<String> {
            self.model.read_with(self.cx, |m, _| m.state().collapsed)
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
        let seen = activated.clone();
        cx.update(|_, cx| {
            cx.subscribe(&view, move |_, e: &SidebarEvent, _| {
                let SidebarEvent::Activate(id) = e;
                seen.borrow_mut().push(id.clone());
            })
            .detach()
        });
        let mut s = S {
            view,
            model,
            cx,
            activated,
        };
        s.model.update(s.cx, |m, cx| m.set_snapshot(fixture(), cx));
        s.frame();
        s
    }

    /// Chaque ligne du golden de référence est peinte, dans son ordre, de haut en bas.
    #[gpui::test]
    fn rows_follow_plan(cx: &mut TestAppContext) {
        let mut s = setup(cx);
        let plan = s.view.read_with(s.cx, |v, cx| v.plan(cx));
        assert_eq!(plan.dump(), include_str!("goldens/group-by-project.txt"));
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
        assert_eq!(line2(ws("gone"), &snap, &state), "Dossier introuvable");
        assert_eq!(line2(ws("w2"), &snap, &state), "w2 · En revue");
        assert_eq!(line2(ws("w10"), &snap, &state), "HEAD détachée");
        assert_eq!(compact_tip(ws("gone"), &state), "Dossier introuvable\ngone");
        assert_eq!(compact_tip(ws("w2"), &state), "w2\nEn revue");
    }

    /// `N ↳` : enfants dont le lien vise l'instance courante du parent ; un lien périmé (parent
    /// recréé, autre `instance_id`) ne compte pas.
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
                _ => {}
            }
        }
        let api = snap.workspaces.iter().find(|w| w.id == "api").unwrap();
        assert_eq!(line2(api, &snap, &state), "api · 1 ↳");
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
        for selector in ["sidebar-empty-add", "sidebar-empty-orca", "sidebar-add"] {
            let b = s.cx.debug_bounds(selector).expect(selector);
            // Le bouton est à gauche de sa ligne (le raccourci suit).
            s.cx.simulate_click(
                gpui::point(b.origin.x + px(12.), b.center().y),
                Modifiers::none(),
            );
            s.frame();
        }
        assert_eq!(*sent.borrow(), ["add", "orca", "add"]);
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
}
