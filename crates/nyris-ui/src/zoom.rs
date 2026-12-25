//! Zoom de l'interface (⌘= / ⌘- / ⌘0 hors d'un terminal) : de 70 % à 200 % par pas de 10 %.
//!
//! Le zoom passe par la taille de police du thème, seule valeur que la `Root` de gpui-kit recopie
//! dans `rem_size` à chaque image (`window.set_rem_size` serait écrasé). Les hauteurs fixes en
//! pixels passent par [`scaled`].

use gpui_kit::component::Theme;
use gpui_kit::{App, Global, Pixels, px};

pub const MIN: f32 = 0.7;
pub const MAX: f32 = 2.0;
pub const STEP: f32 = 0.1;

/// `factor` appliqué à `base` (taille de police du thème sans zoom) donne `applied`, la taille posée.
struct UiZoom {
    factor: f32,
    base: Pixels,
    applied: Pixels,
}

impl Global for UiZoom {}

/// Zoom suivant : `None` → 100 % ; sinon `delta` pas de 10 %, arrondi au dixième, borné.
pub fn step(current: f32, delta: Option<i32>) -> f32 {
    match delta {
        None => 1.0,
        Some(delta) => (((current + delta as f32 * STEP) * 10.).round() / 10.).clamp(MIN, MAX),
    }
}

/// Pose le zoom de l'interface (toutes les fenêtres) : la police du thème devient `base × factor`.
pub fn set_ui_zoom(factor: f32, cx: &mut App) {
    let base = cx
        .try_global::<UiZoom>()
        .map_or_else(|| Theme::global(cx).font_size, |zoom| zoom.base);
    apply(factor.clamp(MIN, MAX), base, cx);
}

/// Zoom de l'interface ; 1,0 tant qu'aucun n'est posé.
pub fn ui_zoom(cx: &App) -> f32 {
    cx.try_global::<UiZoom>().map_or(1.0, |zoom| zoom.factor)
}

/// Hauteur fixe `px` au zoom de l'interface.
pub fn scaled(px_: f32, cx: &App) -> Pixels {
    px(px_ * ui_zoom(cx))
}

fn apply(factor: f32, base: Pixels, cx: &mut App) {
    let applied = base * factor;
    cx.set_global(UiZoom {
        factor,
        base,
        applied,
    });
    Theme::update(cx, |theme| theme.font_size = applied);
}

/// Thème réappliqué (changement de mode, rechargement d'un fichier qui fixe `font_size`) : sa
/// police devient la nouvelle base, le zoom s'y réapplique. Au passage suivant `font_size ==
/// applied` : rien, pas de boucle.
pub(crate) fn follow_theme(cx: &mut App) {
    let Some(zoom) = cx.try_global::<UiZoom>() else {
        return;
    };
    let font = Theme::global(cx).font_size;
    if font != zoom.applied {
        apply(zoom.factor, font, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ThemeChoice, set_theme_choice};
    use gpui::{AppContext as _, EmptyView, TestAppContext};
    use gpui_kit::component::Root;

    fn init(cx: &mut TestAppContext) -> Pixels {
        let dir = tempfile::tempdir().unwrap();
        cx.executor().allow_parking();
        cx.update(|cx| crate::init(cx, ThemeChoice::Light, dir.path()));
        cx.run_until_parked();
        cx.update(|cx| Theme::global(cx).font_size)
    }

    #[test]
    fn step_bounds_and_rounding() {
        assert_eq!(step(1.0, Some(1)), 1.1);
        let three = (0..3).fold(1.0, |z, _| step(z, Some(1)));
        assert_eq!(three, 1.3);
        assert_eq!(step(2.0, Some(1)), 2.0);
        assert_eq!(step(0.7, Some(-1)), 0.7);
        assert_eq!(step(1.95, Some(1)), 2.0);
        assert_eq!(step(1.4, None), 1.0);
    }

    #[gpui::test]
    fn zoom_survives_theme_change(cx: &mut TestAppContext) {
        let base = init(cx);
        let font = |cx: &mut TestAppContext| cx.update(|cx| Theme::global(cx).font_size);
        cx.update(|cx| set_ui_zoom(1.5, cx));
        assert_eq!(font(cx), base * 1.5);
        cx.update(|cx| set_theme_choice(ThemeChoice::Dark, None, cx));
        cx.run_until_parked();
        assert_eq!(font(cx), base * 1.5);
        cx.update(|cx| set_theme_choice(ThemeChoice::Light, None, cx));
        cx.run_until_parked();
        assert_eq!(font(cx), base * 1.5);
        assert_eq!(cx.update(|cx| ui_zoom(cx)), 1.5);
        // Un thème qui fixe sa police (fichier utilisateur) la réécrit : elle devient la base.
        cx.update(|cx| Theme::update(cx, |theme| theme.font_size = px(20.)));
        cx.run_until_parked();
        assert_eq!(font(cx), px(30.));
        cx.update(|cx| set_ui_zoom(1.0, cx));
        assert_eq!(font(cx), px(20.));
    }

    #[gpui::test]
    fn rem_follows_zoom(cx: &mut TestAppContext) {
        let base = init(cx);
        let window = cx.add_window(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        cx.update(|cx| set_ui_zoom(1.1, cx));
        // Une image : la `Root` recopie la police du thème dans `rem_size`.
        let rem = gpui::AnyWindowHandle::from(window)
            .update(cx, |_, window, cx| {
                window.draw(cx).clear(cx);
                window.rem_size()
            })
            .unwrap();
        assert_eq!(rem, base * 1.1);
    }
}
