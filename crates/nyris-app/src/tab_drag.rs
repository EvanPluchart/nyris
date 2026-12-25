//! Glisser un onglet (ou un panneau) sur un panneau pour le scinder : charges du glisser, seuil de
//! départ, zone de dépôt.
//!
//! Seuils 35 % / 65 % de gpui-base (`dock/drag.rs:269`, `split_placement_at`, Apache-2.0), réécrits
//! ici : gpui-base ne les exporte pas. Départ à 12 px d'Orca (MIT, commit `aa011193`,
//! `useTabDragSplit.ts:33`). Valeurs seulement, code écrit pour Nyris.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Point, Render, SharedString, Size, Styled as _, Task, WeakEntity, Window, div, px,
};
use gpui_kit::base::Placement;
use gpui_kit::base::dock::DropPlaceholderBounds;
use gpui_kit::component::ActiveTheme as _;
use nyris_runtime::tabs::Side;

use crate::space_doc::{Scope, SpaceDoc};
use crate::tab_area::TabArea;

/// Distance avant qu'un glisser compte : en deçà, un relâché vaut un clic (gpui démarre à 2 px).
pub(crate) const DRAG_START: Pixels = px(12.);
/// Survol d'un onglet pendant un glisser avant qu'il soit montré.
pub(crate) const HOVER_ACTIVATE: Duration = Duration::from_millis(600);

/// Onglet glissé (barre) : la charge du glisser d'onglet, réordonner comme scinder. Sans origine :
/// gpui la figerait au rendu, avant l'appui ; `TabArea::press_origin` la donne.
#[derive(Clone)]
pub(crate) struct DraggedTab {
    pub tab: String,
}

/// Panneau glissé (son en-tête, ou la ligne de titre d'une vue). Sans origine, comme
/// `DraggedTab` : l'en-tête l'écrit dans `DragState::pressed` de sa zone à l'appui.
#[derive(Clone)]
pub(crate) struct DraggedPane {
    pub leaf: String,
}

/// Rang (onglet) et point du dernier appui d'une zone (`DragState::pressed`).
pub(crate) type Pressed = Rc<Cell<(usize, Point<Pixels>)>>;

/// Appui sur un en-tête de panneau à `at` : l'origine de son glisser. Aucun rang d'onglet.
pub(crate) fn press_pane(pressed: &Pressed, at: Point<Pixels>) {
    pressed.set((usize::MAX, at));
}

/// Ce qu'un glisser dépose sur une feuille : un onglet (fondu) ou un panneau (déplacé).
pub(crate) trait Dropped: Clone + 'static {
    /// Rien à déposer sur la feuille `leaf` de la portée `scope` de `doc`.
    fn skip(&self, leaf: &str, doc: &SpaceDoc, scope: &Scope) -> bool;
    /// Déposé au côté `hint` de l'onglet montré `into` : une écriture, ou un refus (toast).
    fn drop_in(
        &self,
        into: &str,
        hint: &DropHint,
        doc: &mut SpaceDoc,
        cx: &mut Context<SpaceDoc>,
    ) -> bool;
}

impl Dropped for DraggedTab {
    /// L'onglet montré lui-même, ou un onglet d'un autre document (le flottant sous la barre
    /// principale).
    fn skip(&self, _: &str, doc: &SpaceDoc, scope: &Scope) -> bool {
        doc.shown(scope).is_some_and(|t| t.id == self.tab)
            || doc.doc.as_ref().is_none_or(|d| d.tab(&self.tab).is_none())
    }

    fn drop_in(
        &self,
        into: &str,
        hint: &DropHint,
        doc: &mut SpaceDoc,
        cx: &mut Context<SpaceDoc>,
    ) -> bool {
        doc.merge_tab(&self.tab, into, &hint.leaf, hint.side, cx)
    }
}

impl DraggedPane {
    /// Le panneau est de `doc` : un panneau du flottant, glissé sur la barre principale, n'y vise
    /// rien (ni trait, ni survol, ni dépôt).
    pub(crate) fn in_doc(&self, doc: &SpaceDoc) -> bool {
        doc.doc
            .as_ref()
            .is_some_and(|d| d.tab_of(&self.leaf).is_some())
    }
}

impl Dropped for DraggedPane {
    /// Sa propre feuille, ou un panneau d'un autre document.
    fn skip(&self, leaf: &str, doc: &SpaceDoc, _: &Scope) -> bool {
        leaf == self.leaf || !self.in_doc(doc)
    }

    fn drop_in(
        &self,
        into: &str,
        hint: &DropHint,
        doc: &mut SpaceDoc,
        cx: &mut Context<SpaceDoc>,
    ) -> bool {
        doc.move_leaf(&self.leaf, into, &hint.leaf, hint.side, cx)
    }
}

/// Aperçu de dépôt : la feuille visée, et le côté où l'onglet glissé se placera.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DropHint {
    pub leaf: String,
    pub side: Side,
}

/// État de glisser d'une `TabArea`, hors de l'aperçu de dépôt.
#[derive(Default)]
pub(crate) struct DragState {
    /// Onglet pressé (bouton gauche), jusqu'au relâché.
    pub(crate) press: Option<String>,
    /// Rang et point du dernier appui sur un onglet, partagés avec ce que le rendu a construit
    /// (aperçu, trait de dépôt) : gpui fige la charge du glisser au rendu, et un glisser peut partir
    /// avant l'image qui suit l'appui. Toute mesure de `DRAG_START` part de ce point.
    pub(crate) pressed: Pressed,
    /// Bornes de la feuille visée par `TabArea::drop` : taille de l'aperçu, dépôt sur elle.
    pub(crate) target: Bounds<Pixels>,
    /// Onglet survolé pendant un glisser, et sa minuterie (`HOVER_ACTIVATE`) ; la lâcher l'annule.
    pub(crate) hover: Option<(String, Task<()>)>,
}

/// Le glisser parti d'`origin` a franchi `DRAG_START` à `position`.
pub(crate) fn started(origin: Point<Pixels>, position: Point<Pixels>) -> bool {
    (position - origin).magnitude() >= f64::from(f32::from(DRAG_START))
}

/// Côté de `bounds` où `position` dépose : gauche sous 35 % de la largeur, droite au-delà de 65 %,
/// puis haut et bas de même ; `None` au centre.
pub(crate) fn drop_zone(bounds: Bounds<Pixels>, position: Point<Pixels>) -> Option<Side> {
    let (w, h) = (bounds.size.width, bounds.size.height);
    if position.x < bounds.left() + w * 0.35 {
        Some(Side::Left)
    } else if position.x > bounds.left() + w * 0.65 {
        Some(Side::Right)
    } else if position.y < bounds.top() + h * 0.35 {
        Some(Side::Top)
    } else if position.y > bounds.top() + h * 0.65 {
        Some(Side::Bottom)
    } else {
        None
    }
}

/// `Placement` de gpui-base pour `DropPlaceholderBounds::for_placement`.
pub(crate) fn placement(side: Side) -> Placement {
    match side {
        Side::Left => Placement::Left,
        Side::Right => Placement::Right,
        Side::Top => Placement::Top,
        Side::Bottom => Placement::Bottom,
    }
}

/// La feuille `leaf` (`el`) en cible de dépôt d'onglet et de panneau ; `hint` : son aperçu (côté,
/// taille de la feuille), un demi-rectangle par-dessus elle.
pub(crate) fn drop_target(
    el: Div,
    leaf: &str,
    hint: Option<(Side, Size<Pixels>)>,
    owner: &WeakEntity<TabArea>,
    cx: &App,
) -> Div {
    let preview = hint.map(|(side, size)| {
        let at = DropPlaceholderBounds::for_placement(
            Bounds::new(Point::default(), size),
            Some(placement(side)),
        );
        let selector = format!("drop-hint-{leaf}");
        div()
            .debug_selector(move || selector)
            .absolute()
            .left(at.origin().x)
            .top(at.origin().y)
            .w(at.size().width)
            .h(at.size().height)
            // Lavis neutre et contour atténué : l'ambre reste au focus et au non-lu (§5.9).
            .bg(cx.theme().drop_target)
            .border(nyris_ui::zoom::scaled(2., cx))
            .border_color(cx.theme().muted_foreground)
    });
    let el = accepts::<DraggedTab>(el.relative(), leaf, owner);
    accepts::<DraggedPane>(el, leaf, owner).children(preview)
}

/// `el`, feuille `leaf`, reçoit les glisser `D` : aperçu au survol, dépôt.
fn accepts<D: Dropped>(el: Div, leaf: &str, owner: &WeakEntity<TabArea>) -> Div {
    let (over, on) = (owner.clone(), owner.clone());
    let (a, b) = (leaf.to_owned(), leaf.to_owned());
    el.on_drag_move::<D>(move |e, _, cx| {
        let dragged = e.drag(cx).clone();
        over.update(cx, |area, cx| {
            area.drag_over_leaf(&a, e.bounds, e.event.position, &dragged, cx)
        })
        .ok();
    })
    .on_drop::<D>(move |dragged, window, cx| {
        on.update(cx, |area, cx| area.drop_on_leaf(&b, dragged, window, cx))
            .ok();
    })
}

impl TabArea {
    /// Onglet `tab`, de rang `ix`, pressé (bouton gauche) à `at` : l'origine de son glisser, s'il y
    /// en a un.
    pub(crate) fn press_tab(
        &mut self,
        tab: String,
        ix: usize,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.drag.press = Some(tab);
        self.drag.pressed.set((ix, at));
        // Rendu à nouveau : la charge du glisser porte aussi cette origine.
        cx.notify();
    }

    /// Point du dernier appui sur un onglet de cette zone.
    pub(crate) fn press_origin(&self) -> Point<Pixels> {
        self.drag.pressed.get().1
    }

    /// Onglet ou panneau `dragged` glissé à `position` : aperçu au bord de la feuille `leaf`
    /// (bornes `bounds`) s'il est dedans ; rien avant `DRAG_START`, au centre, ni là où
    /// `Dropped::skip` le dit. Hors d'elle, son aperçu s'efface.
    pub(crate) fn drag_over_leaf<D: Dropped>(
        &mut self,
        leaf: &str,
        bounds: Bounds<Pixels>,
        position: Point<Pixels>,
        dragged: &D,
        cx: &mut Context<Self>,
    ) {
        let skip = dragged.skip(leaf, self.doc.read(cx), &self.scope);
        let side = (!skip && bounds.contains(&position) && started(self.press_origin(), position))
            .then(|| drop_zone(bounds, position))
            .flatten();
        match side {
            Some(side) => {
                let hint = DropHint {
                    leaf: leaf.to_owned(),
                    side,
                };
                if self.drop.as_ref() != Some(&hint) || self.drag.target != bounds {
                    self.drop = Some(hint);
                    self.drag.target = bounds;
                    cx.notify();
                }
            }
            None if self.drop.as_ref().is_some_and(|h| h.leaf == leaf) => {
                self.drop = None;
                cx.notify();
            }
            None => {}
        }
    }

    /// Onglet ou panneau `dragged` lâché sur la feuille `leaf` : avec un aperçu sur elle, l'onglet
    /// est fondu (ou le panneau déplacé) à son côté dans l'onglet montré, **une** écriture, et le
    /// panneau actif prend le focus. Refusé (lecture seule, plus de 64 feuilles) : le toast, rien
    /// d'autre (`SpaceDoc::merge_tab`, `SpaceDoc::move_leaf`).
    pub(crate) fn drop_on_leaf<D: Dropped>(
        &mut self,
        leaf: &str,
        dragged: &D,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hint = self.drop.take().filter(|h| h.leaf == leaf);
        // Champ à champ : `pressed` reste partagé avec le dernier rendu.
        self.drag.press = None;
        self.drag.hover = None;
        cx.notify();
        let Some(hint) = hint else {
            return;
        };
        if !started(self.press_origin(), window.mouse_position()) {
            return;
        }
        let Some(into) = self.shown_id(cx) else {
            return;
        };
        let merged = self
            .doc
            .update(cx, |doc, cx| dragged.drop_in(&into, &hint, doc, cx));
        if merged {
            self.sync(window, cx);
            self.focus_active(window, cx);
        }
    }

    /// Panneau `dragged` lâché sur la barre, avant l'onglet de rang `at` (au-delà du dernier : en
    /// fin) : il devient un onglet, actif, une écriture.
    pub(crate) fn drop_pane_on_bar(
        &mut self,
        dragged: &DraggedPane,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drag.hover = None;
        if dragged.in_doc(self.doc.read(cx))
            && started(self.press_origin(), window.mouse_position())
        {
            self.pane_to_tab(&dragged.leaf, Some(at), window, cx);
        }
    }

    /// Survol de l'onglet `tab` de la barre pendant un glisser (`over`) : il est montré après
    /// `HOVER_ACTIVATE` (activation retenue, comme un clic) ; en sortir annule.
    pub(crate) fn hover_tab(
        &mut self,
        tab: &str,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.drag.hover.as_ref().map(|(t, _)| t.as_str());
        if over && current != Some(tab) {
            let id = tab.to_owned();
            let timer = cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(HOVER_ACTIVATE).await;
                this.update_in(cx, |area, window, cx| {
                    // Elle-même en cours : la détacher ne l'arrête pas.
                    if let Some((_, task)) = area.drag.hover.take() {
                        task.detach();
                    }
                    if cx.has_active_drag() {
                        area.activate(id, window, cx);
                    }
                })
                .ok();
            });
            self.drag.hover = Some((tab.to_owned(), timer));
        } else if !over && current == Some(tab) {
            self.drag.hover = None;
        }
    }

    /// Bouton gauche relâché à `position`, dans la zone ou hors d'elle (capture : avant tout
    /// dépôt, `active_drag` encore là). Glisser d'onglet sous `DRAG_START` : un clic sur l'onglet
    /// pressé, rien de déposé. Au-delà, hors de la fenêtre : l'arrachement (`windows::tear_off`,
    /// différé), sauf le dernier onglet de la complète. Sinon la minuterie de survol s'arrête, et
    /// l'aperçu s'efface hors de sa feuille : seul le dépôt sur elle l'emploie.
    pub(crate) fn released(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let press = self.drag.press.take();
        self.drag.hover = None;
        if let Some(tab) = press
            && cx.has_active_drag()
        {
            if !started(self.press_origin(), position) {
                cx.stop_active_drag(window);
                self.drop = None;
                self.activate(tab, window, cx);
                return;
            }
            let bounds = window.bounds();
            let at = bounds.origin + position;
            if !bounds.contains(&at) && !self.full_last(cx) {
                let space = self.space(cx);
                let from = window.window_handle();
                let display = window.display(cx).map(|d| d.id());
                cx.defer(move |cx| {
                    crate::windows::tear_off(&space, &tab, from, bounds, at, display, cx)
                });
            }
        }
        if self.drop.is_some() && !self.drag.target.contains(&position) {
            self.drop = None;
            cx.notify();
        }
    }
}

/// Aperçu d'un onglet glissé, sous la souris : vide jusqu'à `DRAG_START`.
pub(crate) struct Preview {
    pub(crate) title: SharedString,
    /// `DragState::pressed` de sa zone.
    pub(crate) pressed: Pressed,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !started(self.pressed.get().1, window.mouse_position()) {
            return div();
        }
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

#[cfg(test)]
mod tests {
    use gpui::{point, size};

    use super::*;

    #[test]
    fn drop_zone_thresholds() {
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(100.), px(100.)));
        let at = |x: f32, y: f32| drop_zone(bounds, point(px(x), px(y)));
        assert_eq!(at(34., 50.), Some(Side::Left));
        assert_eq!(at(66., 50.), Some(Side::Right));
        assert_eq!(at(50., 34.), Some(Side::Top));
        assert_eq!(at(50., 66.), Some(Side::Bottom));
        assert_eq!(at(50., 50.), None);
        // Bornes ailleurs qu'à l'origine.
        let moved = Bounds::new(point(px(200.), px(100.)), size(px(100.), px(100.)));
        assert_eq!(
            drop_zone(moved, point(px(234.), px(150.))),
            Some(Side::Left)
        );
    }

    #[test]
    fn start_after_12px() {
        let o = point(px(10.), px(10.));
        assert!(!started(o, point(px(21.9), px(10.))));
        assert!(started(o, point(px(22.), px(10.))));
        assert!(started(o, point(px(10.), px(-2.))));
    }
}
