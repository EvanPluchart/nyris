//! Vue de la barre de projets : en-tête « PROJETS », lignes du plan (en-têtes, « Hors projet »,
//! cartes v2 ou compactes, projets masqués), états vides, puis la section « Agents » repliée.

use std::path::{MAIN_SEPARATOR, Path};

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, Hsla,
    SharedString, Stateful, Subscription, Window, div, prelude::*, px,
};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Theme, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_ui::contrast::parse_hex;

use super::card::{self, CARD_HEIGHT, COMPACT_HEIGHT, Dot, HEADER_HEIGHT, Mark};
use super::empty::empty_state;
use super::model::{ProjectsModel, ProjectsStatus};
use super::plan::{HeaderKind, Plan, PlanInput, Row, label, plan};
use super::state::{CardStyle, SidebarState, status_color};

pub enum SidebarEvent {
    /// Espace à afficher (`""` : hors projet).
    Activate(String),
}

pub struct SidebarView {
    model: Entity<ProjectsModel>,
    focus_handle: FocusHandle,
    /// Ligne choisie au clavier (`Row::key`), tâche 4.
    pub(crate) selected: Option<String>,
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
}

impl SidebarView {
    pub fn new(model: Entity<ProjectsModel>, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe(&model, |_, _, cx| cx.notify());
        Self {
            model,
            focus_handle: cx.focus_handle(),
            selected: None,
            agents_open: false,
            _observe: observe,
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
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
        let rows: Vec<AnyElement> = match &snap {
            Some(snap) if status != ProjectsStatus::Unsupported => {
                let p = Paint {
                    snap,
                    state: &state,
                    active,
                    ring,
                    light,
                };
                plan.rows
                    .iter()
                    .filter_map(|row| self.row(row, &p, cx))
                    .collect()
            }
            _ => Vec::new(),
        };
        let empty = empty_state(status, plan.empty, snap.is_some(), &self.model, cx);
        let theme = cx.theme();
        v_flex()
            .w(px(state.width))
            .h_full()
            .flex_shrink_0()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .child(section("PROJETS", theme))
            .child(
                div()
                    .id("sidebar-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .when(status == ProjectsStatus::Offline, |l| l.opacity(0.5))
                            .children(rows),
                    )
                    .children(empty),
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
    }

    /// Barre seule dans une fenêtre, sans démon ; instantané de la tâche 2.
    fn setup(cx: &mut TestAppContext) -> S<'_> {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| nyris_ui::init(cx, ThemeChoice::System, &dir.path().join("themes")));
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
}
