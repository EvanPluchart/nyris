//! Poignée de séparateur au clavier : une bande focusable posée sur la frontière de deux panneaux
//! d'un groupe `resizable` de gpui-kit, qui pilote son `ResizableState`. La souris reste à la
//! poignée du kit, qui la recouvre ; celle-ci n'a aucun écouteur souris.
//!
//! Pas, bornes et rôle d'Orca (MIT, commit `aa011193`, `PaneSplitResizeHandle.tsx:24-25,377-430`) :
//! flèches 2 %, avec Maj 10 %, Début / Fin aux bornes, `role="separator"`. Valeurs seulement, code
//! écrit pour Nyris.

use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::resizable::ResizableState;
use gpui_kit::{
    App, Axis, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent,
    Orientation, Pixels, RenderOnce, Role, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};

/// Taille minimale d'un panneau d'une scission, en pixels (spec J4 §5.7, Orca
/// `pane-divider-drag.ts:17`).
pub const MIN_PANE: f32 = 50.;
/// Épaisseur de la bande focusable, à cheval sur la frontière.
pub const BAND: f32 = 8.;
/// Épaisseur de l'anneau de focus.
pub const RING: f32 = 2.;
/// Pas d'une flèche, et avec Maj, en part de la paire.
const STEP: f32 = 0.02;
const SHIFT_STEP: f32 = 0.10;

/// Déplacement demandé par une touche.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Part de la paire ajoutée au premier panneau (négative : retirée).
    By(f32),
    /// Premier panneau à sa taille minimale.
    Min,
    /// Second panneau à sa taille minimale.
    Max,
}

/// Pas de la touche `key` sur une scission d'axe `axis` : ←/→ côte à côte, ↑/↓ l'un sur l'autre,
/// 2 % (10 % avec Maj) ; Début / Fin aux bornes ; toute autre touche : `None`.
pub fn key_step(key: &str, shift: bool, axis: Axis) -> Option<Step> {
    let by = if shift { SHIFT_STEP } else { STEP };
    match (key, axis) {
        ("left", Axis::Horizontal) | ("up", Axis::Vertical) => Some(Step::By(-by)),
        ("right", Axis::Horizontal) | ("down", Axis::Vertical) => Some(Step::By(by)),
        ("home", _) => Some(Step::Min),
        ("end", _) => Some(Step::Max),
        _ => None,
    }
}

/// Nouvelle taille du premier panneau de la paire (`first`, `second`) après `step` : le total ne
/// change pas, chaque côté garde `min` au moins. Paire trop petite pour deux minimums : inchangée.
pub fn apply_step(first: f32, second: f32, step: Step, min: f32) -> f32 {
    let total = first + second;
    if total < 2. * min {
        return first;
    }
    let wanted = match step {
        Step::By(part) => first + part * total,
        Step::Min => min,
        Step::Max => total - min,
    };
    wanted.clamp(min, total - min)
}

type OnResize = Rc<dyn Fn(&[Pixels], &mut Window, &mut App)>;
type Refuse = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

/// Bande focusable de `BAND` px, à cheval sur le bord de fin du panneau `ix` d'un groupe
/// `resizable`. À poser dans ce panneau, après son contenu : la poignée du kit, peinte ensuite dans
/// le panneau suivant, la recouvre et l'occulte, la souris ne l'atteint jamais (ni clic qui
/// prendrait le focus au terminal, ni glisser).
#[derive(IntoElement)]
pub struct SplitHandle {
    id: ElementId,
    state: Entity<ResizableState>,
    ix: usize,
    axis: Axis,
    focus: FocusHandle,
    on_resize: Option<OnResize>,
    refuse: Option<Refuse>,
}

impl SplitHandle {
    /// Poignée de la frontière qui suit le panneau `ix` ; `focus` est un arrêt de tabulation.
    pub fn new(
        id: impl Into<ElementId>,
        state: Entity<ResizableState>,
        ix: usize,
        axis: Axis,
        focus: FocusHandle,
    ) -> Self {
        Self {
            id: id.into(),
            state,
            ix,
            axis,
            focus,
            on_resize: None,
            refuse: None,
        }
    }

    /// Après chaque pas : les tailles du groupe (`resize_panel` n'appelle pas le `on_resize` du
    /// groupe, que seul le relâché de la souris déclenche).
    pub fn on_resize(mut self, f: impl Fn(&[Pixels], &mut Window, &mut App) + 'static) -> Self {
        self.on_resize = Some(Rc::new(f));
        self
    }

    /// Avant chaque pas : vrai refuse le pas (rien ne bouge), à `f` de le dire.
    pub fn refuse(mut self, f: impl Fn(&mut Window, &mut App) -> bool + 'static) -> Self {
        self.refuse = Some(Rc::new(f));
        self
    }
}

/// Part entière (en %) de `part` dans `total` ; 0 sans total.
fn percent(part: f32, total: f32) -> f64 {
    if total <= 0. {
        return 0.;
    }
    f64::from((part / total * 100.).round())
}

impl RenderOnce for SplitHandle {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            state,
            ix,
            axis,
            focus,
            on_resize,
            refuse,
        } = self;
        let pair = move |state: &ResizableState| -> Option<(f32, f32)> {
            let sizes = state.sizes();
            Some((f32::from(*sizes.get(ix)?), f32::from(*sizes.get(ix + 1)?)))
        };
        let (first, second) = pair(state.read(cx)).unwrap_or_default();
        let total = first + second;
        let ring = cx.theme().ring;
        // `BAND` et `RING` valent à 100 % : peints au zoom de l'interface.
        let (band_px, ring_px) = (crate::zoom::scaled(BAND, cx), crate::zoom::scaled(RING, cx));
        let band = div()
            .id(id)
            .track_focus(&focus)
            .tab_index(0)
            .absolute()
            .focus(move |s| s.border(ring_px).border_color(ring));
        let band = match axis {
            Axis::Horizontal => band.top_0().bottom_0().right(-band_px / 2.).w(band_px),
            Axis::Vertical => band.left_0().right_0().bottom(-band_px / 2.).h(band_px),
        };
        let value = percent(first, total);
        band.role(Role::Splitter)
            // Côte à côte : la frontière est verticale.
            .aria_orientation(match axis {
                Axis::Horizontal => Orientation::Vertical,
                Axis::Vertical => Orientation::Horizontal,
            })
            .aria_label("Redimensionner la scission")
            .aria_numeric_value(value)
            .aria_min_numeric_value(percent(MIN_PANE, total))
            .aria_max_numeric_value(percent(total - MIN_PANE, total))
            .aria_numeric_value_step(f64::from(STEP * 100.))
            .aria_value(format!("{value} %"))
            .on_key_down(move |e: &KeyDownEvent, window, cx| {
                let m = e.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.function {
                    return;
                }
                let Some(step) = key_step(&e.keystroke.key, m.shift, axis) else {
                    return;
                };
                cx.stop_propagation();
                if refuse.as_ref().is_some_and(|f| f(window, cx)) {
                    return;
                }
                let Some((first, second)) = pair(state.read(cx)) else {
                    return;
                };
                let size = px(apply_step(first, second, step, MIN_PANE));
                state.update(cx, |s, cx| s.resize_panel(ix, size, window, cx));
                if let Some(f) = &on_resize {
                    let sizes = state.read(cx).sizes().clone();
                    f(&sizes, window, cx);
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_steps() {
        let (h, v) = (Axis::Horizontal, Axis::Vertical);
        assert_eq!(key_step("right", false, h), Some(Step::By(0.02)));
        assert_eq!(key_step("right", true, h), Some(Step::By(0.10)));
        assert_eq!(key_step("left", false, h), Some(Step::By(-0.02)));
        assert_eq!(key_step("up", false, h), None);
        assert_eq!(key_step("down", false, v), Some(Step::By(0.02)));
        assert_eq!(key_step("up", true, v), Some(Step::By(-0.10)));
        assert_eq!(key_step("right", false, v), None);
        assert_eq!(key_step("home", false, h), Some(Step::Min));
        assert_eq!(key_step("end", true, v), Some(Step::Max));
        assert_eq!(key_step("a", false, h), None);
    }

    #[test]
    fn apply_step_clamps() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(near(apply_step(500., 500., Step::By(0.02), 50.), 520.));
        assert!(near(apply_step(500., 500., Step::By(-0.10), 50.), 400.));
        assert!(near(apply_step(500., 500., Step::Min, 50.), 50.));
        assert!(near(apply_step(500., 500., Step::Max, 50.), 950.));
        assert!(near(apply_step(60., 940., Step::By(-0.10), 50.), 50.));
        assert!(near(apply_step(940., 60., Step::By(0.10), 50.), 950.));
        // Trop petite pour deux minimums : rien ne bouge.
        assert!(near(apply_step(40., 40., Step::Max, 50.), 40.));
    }
}
