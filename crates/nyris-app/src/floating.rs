//! Terminal flottant : un panneau par-dessus la fenêtre principale, montré et caché d'une touche
//! (⌘⌥A, Ctrl+Alt+A ailleurs), avec ses propres panneaux, rangés dans la disposition `floating` du
//! démon. Caché, il ne garde aucune vue : ses terminaux tournent dans le démon.
//!
//! Valeurs reprises d'Orca (licence MIT) : `floating-terminal/geometry/floating-terminal-panel-bounds.ts`
//! (taille par défaut, minimum, écart au bas, marge agrandie) et le raccourci
//! (`definitions-core-1.ts`, `floatingTerminal.toggle`).

use gpui::{
    App, Bounds, Context, CursorStyle, DragMoveEvent, Empty, Entity, FocusHandle, MouseButton,
    MouseDownEvent, NavigationDirection, Pixels, Point, Render, Role, Size, Window, div, point,
    prelude::*, px, size,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, TITLE_BAR_HEIGHT, WindowExt as _, h_flex, v_flex,
};

use crate::commands::{HistoryBack, HistoryForward, ToggleFloatingTerminal};
use crate::shell::{STATUS_BAR_HEIGHT, pane_actions};
use crate::space_doc::{Scope, SpaceDoc};
use crate::tab_area::TabArea;

const DEFAULT_SIZE: (f32, f32) = (920., 560.);
const MIN_SIZE: (f32, f32) = (420., 280.);
/// Écart entre le bas du panneau (position par défaut) et le bas de la fenêtre.
const BOTTOM_GAP: f32 = 36.;
/// Agrandi : marge autour du panneau.
const MAXIMIZED_MARGIN: f32 = 12.;
const HEADER_HEIGHT: f32 = 28.;
/// Coin de redimensionnement, en bas à droite.
const GRIP: f32 = 12.;
/// Bordure des régions F6 (`shell::region`), au-dessus et au-dessous de la barre d'état.
pub(crate) const REGION_BORDERS: f32 = 4.;

pub struct Floating {
    pub(crate) workspace: Entity<TabArea>,
    /// Racine du panneau : focalisée dès qu'il paraît, avant que ses panneaux n'existent.
    focus_handle: FocusHandle,
    pub(crate) visible: bool,
    maximized: bool,
    /// Déplacé ou redimensionné : ses bornes ; `None` : centré par défaut. Jamais enregistrées : un
    /// nouveau lancement repart du défaut.
    placed: Option<Bounds<Pixels>>,
    /// Geste en cours : position de la souris et bornes du panneau au clic.
    grab: Option<(Point<Pixels>, Bounds<Pixels>)>,
}

/// Geste porté par le glissement de gpui ; rien n'est peint sous la souris.
#[derive(Clone, Copy)]
enum Grab {
    Move,
    Resize,
}

impl Render for Grab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl Floating {
    /// Caché : son espace de travail (sur `doc`, la disposition `floating` de la liaison) ne relit
    /// rien tant qu'il n'est pas montré. Montré par une autre fenêtre (`Link::floating_in`) : le
    /// document partagé n'est pas stationné, seules ses vues ici sont lâchées.
    pub fn new(doc: Entity<SpaceDoc>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let elsewhere = crate::daemon_link::Link::global(cx)
            .is_some_and(|link| link.read(cx).floating_in.is_some());
        let workspace = cx.new(|cx| {
            let mut ws = TabArea::for_doc(doc, Scope::Full, window, cx);
            if elsewhere {
                ws.drop_views(cx);
            } else {
                ws.park(cx);
            }
            ws
        });
        Self {
            workspace,
            focus_handle: cx.focus_handle(),
            visible: false,
            maximized: false,
            placed: None,
            grab: None,
        }
    }

    /// Montré : focus à sa racine tout de suite (la frappe ne va plus au shell qu'il couvre, ni
    /// ailleurs), puis panneaux relus et rattachés, focus au panneau actif ; disposition vide, un
    /// terminal neuf, qui prend le focus.
    pub fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.visible = true;
        window.focus(&self.focus_handle, cx);
        self.workspace.update(cx, |ws, cx| ws.unpark(cx)).detach();
        cx.notify();
    }

    /// Caché : vues lâchées, terminaux laissés au démon.
    pub fn hide(&mut self, cx: &mut Context<Self>) {
        self.visible = false;
        self.grab = None;
        self.workspace.update(cx, |ws, cx| ws.park(cx));
        cx.notify();
    }

    /// Pris par une autre fenêtre : caché ici, vues lâchées, document laissé montré (il l'est là-bas).
    pub(crate) fn release(&mut self, cx: &mut Context<Self>) {
        self.visible = false;
        self.grab = None;
        self.workspace.update(cx, |ws, cx| ws.drop_views(cx));
        cx.notify();
    }

    /// Focus au panneau actif, sinon à la racine du flottant.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let ws = self.workspace.clone();
        if !ws.update(cx, |ws, cx| ws.focus_active(window, cx)) {
            window.focus(&self.focus_handle, cx);
        }
    }

    /// Le focus est dans le panneau : sa racine, un terminal ou un de leurs champs.
    pub fn contains_focus(&self, window: &Window, cx: &App) -> bool {
        self.focus_handle.contains_focused(window, cx)
    }

    fn grabbed(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let bounds = panel_bounds(
            window.viewport_size(),
            status_bar(cx),
            self.placed,
            self.maximized,
        );
        self.grab = Some((event.position, bounds));
    }

    fn dragged(
        &mut self,
        event: &DragMoveEvent<Grab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((from, start)) = self.grab else {
            return;
        };
        let viewport = window.viewport_size();
        let bottom = content_area(viewport, status_bar(cx)).bottom();
        let delta = event.event.position - from;
        let bounds = match event.drag(cx) {
            Grab::Move => Bounds::new(start.origin + delta, start.size),
            // Le coin haut-gauche reste : la taille s'arrête au bord de la fenêtre.
            Grab::Resize => Bounds::new(
                start.origin,
                size(
                    (start.size.width + delta.x).min(viewport.width - start.origin.x),
                    (start.size.height + delta.y).min(bottom - start.origin.y),
                ),
            ),
        };
        self.placed = Some(panel_bounds(viewport, status_bar(cx), Some(bounds), false));
        self.maximized = false;
        cx.notify();
    }
}

/// Hauteur réservée en bas à la barre d'état : la barre au zoom de l'interface et les bordures de sa
/// région ; rien quand elle est masquée.
fn status_bar(cx: &App) -> f32 {
    if !crate::status_bar::prefs(cx).visible {
        return 0.;
    }
    f32::from(nyris_ui::zoom::scaled(STATUS_BAR_HEIGHT, cx)) + REGION_BORDERS
}

/// Zone de contenu d'une fenêtre de taille `window` : sous la barre de titre (boutons de la fenêtre,
/// zone de glissement, hauteur fixe), au-dessus des `status_bar` px réservés à la barre d'état.
fn content_area(window: Size<Pixels>, status_bar: f32) -> Bounds<Pixels> {
    let top = f32::from(TITLE_BAR_HEIGHT);
    let bottom = f32::from(window.height) - status_bar;
    Bounds::new(
        point(px(0.), px(top)),
        size(window.width, px((bottom - top).max(0.))),
    )
}

/// Bornes du panneau dans une fenêtre de taille `window`, toujours dans sa zone de contenu :
/// agrandi, la zone moins sa marge ; sinon `placed`, ou 920 × 560 centré à 36 px du bas de la zone.
/// Jamais sous 420 × 280, jamais hors de la zone (qui l'emporte si elle est plus petite que le
/// minimum).
pub(crate) fn panel_bounds(
    window: Size<Pixels>,
    status_bar: f32,
    placed: Option<Bounds<Pixels>>,
    maximized: bool,
) -> Bounds<Pixels> {
    let area = content_area(window, status_bar);
    let (top, ww, wh) = (
        f32::from(area.origin.y),
        f32::from(area.size.width),
        f32::from(area.size.height),
    );
    // Calculé dans la zone (origine 0, 0), décalé de `top` à la fin.
    let (x, y, w, h) = if maximized {
        let m = MAXIMIZED_MARGIN;
        (m, m, ww - 2. * m, wh - 2. * m)
    } else {
        match placed {
            Some(b) => (
                f32::from(b.origin.x),
                f32::from(b.origin.y) - top,
                f32::from(b.size.width),
                f32::from(b.size.height),
            ),
            None => {
                let (w, h) = DEFAULT_SIZE;
                ((ww - w) / 2., wh - h - BOTTOM_GAP, w, h)
            }
        }
    };
    let w = w.max(MIN_SIZE.0).min(ww).max(0.);
    let h = h.max(MIN_SIZE.1).min(wh).max(0.);
    let x = x.min(ww - w).max(0.);
    let y = y.min(wh - h).max(0.);
    Bounds::new(point(px(x), px(y + top)), size(px(w), px(h)))
}

impl Render for Floating {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bounds = panel_bounds(
            window.viewport_size(),
            status_bar(cx),
            self.placed,
            self.maximized,
        );
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        // Focus chez lui : bordure ambre, comme l'anneau des régions.
        let edge = if self.contains_focus(window, cx) {
            theme.ring
        } else {
            border
        };
        let (maximize, maximize_label) = if self.maximized {
            ("Rétablir", "Rétablir la taille du terminal flottant")
        } else {
            ("Agrandir", "Agrandir le terminal flottant")
        };
        let header = h_flex()
            .id("floating-header")
            .debug_selector(|| "floating-header".into())
            .flex_shrink_0()
            .h(nyris_ui::zoom::scaled(HEADER_HEIGHT, cx))
            .pl_2()
            .pr_1()
            .gap_1()
            .border_b_1()
            .border_color(border)
            .text_xs()
            .text_color(muted)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::grabbed))
            .on_drag(Grab::Move, |grab, _, _, cx| cx.new(|_| *grab))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child("Terminal flottant"),
            )
            .child(
                Button::new("floating-maximize")
                    .label(maximize)
                    .accessibility_label(maximize_label)
                    .ghost()
                    .xsmall()
                    .on_click(cx.listener(|f, _, _, cx| {
                        f.maximized = !f.maximized;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("floating-hide")
                    .label("Masquer")
                    .accessibility_label("Masquer le terminal flottant")
                    .ghost()
                    .xsmall()
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(ToggleFloatingTerminal), cx)
                    }),
            );
        let grip = div()
            .id("floating-grip")
            .occlude()
            .absolute()
            .right_0()
            .bottom_0()
            .size(px(GRIP))
            .cursor(CursorStyle::ResizeUpLeftDownRight)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::grabbed))
            .on_drag(Grab::Resize, |grab, _, _, cx| cx.new(|_| *grab))
            .child(
                div()
                    .absolute()
                    .right(px(3.))
                    .bottom(px(3.))
                    .size(px(6.))
                    .border_r_1()
                    .border_b_1()
                    .border_color(muted),
            );
        // Actions des panneaux sur la racine du flottant : avec le focus chez lui, elles visent ses
        // panneaux ; les autres (palette, police, ⌘⌥A) remontent à la coquille.
        pane_actions(v_flex().id("floating-terminal"), &self.workspace)
            .role(Role::Region)
            .aria_label("Terminal flottant")
            .debug_selector(|| "floating-terminal".into())
            .track_focus(&self.focus_handle)
            // Rien ne passe aux panneaux de dessous (clic, survol qui donnerait le focus).
            .occlude()
            // Il cache la racine de la coquille à la souris : ses boutons précédent et suivant
            // remontent à l'historique par action, en capture (ses panneaux ne les voient pas).
            .capture_any_mouse_down(|e, window, cx| {
                let MouseButton::Navigate(dir) = e.button else {
                    return;
                };
                if window.has_active_dialog(cx) {
                    return;
                }
                if dir == NavigationDirection::Back {
                    window.dispatch_action(Box::new(HistoryBack), cx);
                } else {
                    window.dispatch_action(Box::new(HistoryForward), cx);
                }
                cx.stop_propagation();
            })
            .absolute()
            .left(bounds.origin.x)
            .top(bounds.origin.y)
            .w(bounds.size.width)
            .h(bounds.size.height)
            .overflow_hidden()
            .rounded_md()
            .border_1()
            .border_color(edge)
            .bg(cx.theme().background)
            .shadow_lg()
            .on_drag_move(cx.listener(Self::dragged))
            .child(header)
            .child(div().flex_1().min_h_0().child(self.workspace.clone()))
            .child(grip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn floating_bounds_clamped_to_min_and_window() {
        // Réservé à la barre d'état montrée : la barre et les bordures de sa région.
        const BAR: f32 = STATUS_BAR_HEIGHT + REGION_BORDERS;
        // Zone de contenu : sous la barre de titre (34 px), au-dessus de la barre d'état (28 px).
        let window = size(px(1200.), px(800.));
        // Défaut : 920 × 560, centré, bas à 36 px du haut de la barre d'état.
        assert_eq!(
            panel_bounds(window, BAR, None, false),
            rect(140., 176., 920., 560.)
        );
        // Trop petit : le minimum ; trop haut : sous la barre de titre.
        assert_eq!(
            panel_bounds(window, BAR, Some(rect(10., 10., 100., 50.)), false),
            rect(10., 34., 420., 280.)
        );
        // Sorti à droite et en bas, ou à gauche et en haut : ramené dans la zone de contenu.
        assert_eq!(
            panel_bounds(window, BAR, Some(rect(1000., 700., 500., 300.)), false),
            rect(700., 472., 500., 300.)
        );
        assert_eq!(
            panel_bounds(window, BAR, Some(rect(-50., -20., 500., 300.)), false),
            rect(0., 34., 500., 300.)
        );
        // Plus grand que la zone : la zone, barres de titre et d'état découvertes.
        assert_eq!(
            panel_bounds(window, BAR, Some(rect(0., 0., 3000., 2000.)), false),
            rect(0., 34., 1200., 738.)
        );
        // Agrandi : 12 px de marge dans la zone, quelle que soit la position choisie.
        assert_eq!(
            panel_bounds(window, BAR, Some(rect(10., 10., 500., 300.)), true),
            rect(12., 46., 1176., 714.)
        );
        // Petite fenêtre : le défaut s'y loge, collé sous la barre de titre.
        assert_eq!(
            panel_bounds(size(px(700.), px(500.)), BAR, None, false),
            rect(0., 34., 700., 438.)
        );
        // Zone plus petite que le minimum : elle l'emporte.
        assert_eq!(
            panel_bounds(size(px(300.), px(200.)), BAR, None, false),
            rect(0., 34., 300., 138.)
        );
    }

    /// Barre d'état masquée : rien de réservé en bas ; agrandi, la marge du bas vaut celle du haut.
    #[gpui::test]
    fn hidden_status_bar_reserves_nothing(cx: &mut gpui::TestAppContext) {
        use crate::status_bar::{Prefs, StatusPrefs};
        let window = size(px(1200.), px(800.));
        let maximized = |visible, cx: &mut gpui::TestAppContext| {
            let reserved = cx.update(|cx| {
                cx.set_global(StatusPrefs(Prefs {
                    visible,
                    ..Prefs::default()
                }));
                status_bar(cx)
            });
            panel_bounds(window, reserved, None, true)
        };
        assert_eq!(maximized(true, cx), rect(12., 46., 1176., 714.));
        assert_eq!(maximized(false, cx), rect(12., 46., 1176., 742.));
    }
}
