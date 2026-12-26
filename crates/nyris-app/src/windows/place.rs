//! Placement d'une fenêtre restaurée : écran retrouvé par son UUID, taille ramenée entre le minimum et
//! la zone visible, fenêtre recentrée si elle n'est presque plus visible. Pur, écrans injectés.
//!
//! Règles reprises d'Orca (MIT) : `window-bounds-validation.ts` (moitié du minimum visible),
//! `secondary-window-initial-bounds.ts` (tailles), `window-list-restore-plan.ts` (plein écran),
//! `window-drop.ts:12-38` et `window-drop-target.ts:11-29` (arrachement d'un onglet, marge,
//! recouvrement).
//!
//! Les bornes sont dans l'espace que rendent `Window::bounds()` et `visible_bounds()` sur la
//! plateforme (relatif à l'écran sous macOS, global ailleurs) : aucune conversion.

use gpui::{App, Bounds, DisplayId, Pixels, Point, Size, WindowBounds, point, px, size};

use super::doc::{WinKind, WinRecord, WinState};

/// Premier lancement, ou rien à restaurer (J1).
pub(crate) const DEFAULT_SIZE: Size<Pixels> = size(px(1200.), px(760.));
/// Fenêtre d'onglets neuve (Orca ; tâche 4).
pub(crate) const TAB_WINDOW_SIZE: Size<Pixels> = size(px(1120.), px(740.));
/// Taille minimale d'une fenêtre complète.
pub(crate) const MIN_FULL: Size<Pixels> = size(px(640.), px(400.));
/// Taille minimale d'une fenêtre d'onglets (Orca).
pub(crate) const MIN_TABS: Size<Pixels> = size(px(400.), px(300.));

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DisplayInfo {
    pub id: DisplayId,
    pub uuid: Option<String>,
    /// Zone sans barre des menus ni Dock / barre des tâches.
    pub visible: Bounds<Pixels>,
    pub primary: bool,
}

/// Écrans branchés.
pub(crate) fn displays(cx: &App) -> Vec<DisplayInfo> {
    let primary = cx.primary_display().map(|d| d.id());
    cx.displays()
        .into_iter()
        .map(|d| DisplayInfo {
            id: d.id(),
            uuid: d.uuid().ok().map(|u| u.to_string()),
            visible: d.visible_bounds(),
            primary: Some(d.id()) == primary,
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WinPlacement {
    pub display: Option<DisplayId>,
    pub bounds: Bounds<Pixels>,
    pub state: WinState,
}

/// `rec` placé sur `displays`, au moins `min`. `positions` faux (Wayland) : le compositeur choisit
/// l'emplacement, seules la taille et l'état comptent.
pub(crate) fn place(
    rec: &WinRecord,
    displays: &[DisplayInfo],
    min: Size<Pixels>,
    positions: bool,
) -> WinPlacement {
    let primary = displays.iter().find(|d| d.primary).or(displays.first());
    let named = rec
        .display
        .as_deref()
        .and_then(|uuid| displays.iter().find(|d| d.uuid.as_deref() == Some(uuid)));
    // Écran enregistré disparu : l'écran principal, fenêtre recentrée.
    let lost = rec.display.is_some() && named.is_none();
    let Some(screen) = named.or(primary) else {
        return WinPlacement {
            display: None,
            bounds: rec.bounds,
            state: rec.state,
        };
    };
    let fit = |s: Size<Pixels>, area: &Bounds<Pixels>| {
        size(
            s.width.max(min.width).min(area.size.width),
            s.height.max(min.height).min(area.size.height),
        )
    };
    let mut bounds = Bounds::new(rec.bounds.origin, fit(rec.bounds.size, &screen.visible));
    let overlap = bounds.intersect(&screen.visible).size;
    let visible = overlap.width >= min.width / 2. && overlap.height >= min.height / 2.;
    let kept = positions && !lost && visible;
    let screen = if kept {
        screen
    } else {
        primary.unwrap_or(screen)
    };
    if !kept {
        let area = screen.visible;
        let s = fit(rec.bounds.size, &area);
        bounds = Bounds::new(
            point(
                area.origin.x + (area.size.width - s.width) / 2.,
                area.origin.y + (area.size.height - s.height) / 2.,
            ),
            s,
        );
    }
    // Plein écran : seulement sur son écran, à ses bornes (Orca). Sous Wayland, l'état est gardé.
    let state = match rec.state {
        WinState::Fullscreen if !(kept || (!positions && !lost)) => WinState::Windowed,
        state => state,
    };
    WinPlacement {
        display: Some(screen.id),
        bounds,
        state,
    }
}

pub(crate) fn window_bounds(p: &WinPlacement) -> WindowBounds {
    match p.state {
        WinState::Windowed => WindowBounds::Windowed(p.bounds),
        WinState::Maximized => WindowBounds::Maximized(p.bounds),
        WinState::Fullscreen => WindowBounds::Fullscreen(p.bounds),
    }
}

/// La plateforme place les fenêtres où on le demande (pas sous Wayland).
pub(crate) fn positions_supported(cx: &App) -> bool {
    cx.compositor_name() != "Wayland"
}

/// Marge autour de la fenêtre source où un onglet lâché ne s'arrache pas (Orca).
pub(crate) const TEAR_MARGIN: Pixels = px(36.);

/// Une fenêtre ouverte du registre, pour `tear_target` : son écran (UUID), ses bornes, sa sorte et
/// son espace.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WinGeom {
    pub id: String,
    pub display: Option<String>,
    pub bounds: Bounds<Pixels>,
    pub kind: WinKind,
    pub space: Option<String>,
}

/// Ce que fait un onglet lâché hors de sa fenêtre.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TearTarget {
    /// Dans la fenêtre source : le glisser de J4b s'en charge.
    Local,
    /// Rien : dans la marge, ou sur des fenêtres qui se recouvrent.
    Cancel,
    /// La fenêtre (du même espace) sous le point ; la complète vaut retour à la principale.
    Window(String),
    /// Une fenêtre d'onglets neuve, à ce point (`None` : placée par le compositeur, Wayland).
    NewWindow(Option<Point<Pixels>>),
}

/// Onglet de `space` lâché à `point` (espace de `Window::bounds()`) hors de `source`. Seules les
/// fenêtres de `others` sur l'écran de la source comptent : plusieurs sous le point, rien (pas de
/// pile des fenêtres sur les trois OS) ; une du même espace, elle ; une d'un autre espace, une
/// fenêtre neuve (un onglet ne change jamais d'espace). Aucune : rien dans la marge, une fenêtre
/// neuve au-delà. `positions` faux (Wayland, bornes inconnues) : une fenêtre neuve sans position.
pub(crate) fn tear_target(
    point: Point<Pixels>,
    source: &WinGeom,
    others: &[WinGeom],
    space: &str,
    positions: bool,
) -> TearTarget {
    if source.bounds.contains(&point) {
        return TearTarget::Local;
    }
    let beyond = !source.bounds.dilate(TEAR_MARGIN).contains(&point);
    if !positions {
        return if beyond {
            TearTarget::NewWindow(None)
        } else {
            TearTarget::Cancel
        };
    }
    let hits: Vec<&WinGeom> = others
        .iter()
        .filter(|w| w.display == source.display && w.bounds.contains(&point))
        .collect();
    match hits.as_slice() {
        [] if beyond => TearTarget::NewWindow(Some(point)),
        [] => TearTarget::Cancel,
        [w] if w.space.as_deref() == Some(space) => TearTarget::Window(w.id.clone()),
        [_] => TearTarget::NewWindow(Some(point)),
        _ => TearTarget::Cancel,
    }
}

/// Bornes d'une fenêtre d'onglets lâchée à `at` : son coin à (x − 560, y − 18) (Orca), ramenée
/// dans `area` (la zone visible de l'écran de la source, décision 3).
pub(crate) fn tab_window_at(at: Point<Pixels>, area: Bounds<Pixels>) -> Bounds<Pixels> {
    let s = TAB_WINDOW_SIZE;
    let clamp = |v: Pixels, lo: Pixels, len: Pixels, room: Pixels| v.min(lo + room - len).max(lo);
    Bounds::new(
        point(
            clamp(at.x - px(560.), area.origin.x, s.width, area.size.width),
            clamp(at.y - px(18.), area.origin.y, s.height, area.size.height),
        ),
        s,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    /// Principal (0,0,1920,1080), zone visible (0,25,1920,1055) ; secondaire `B` (0,0,2560,1440).
    fn screens() -> Vec<DisplayInfo> {
        vec![
            DisplayInfo {
                id: DisplayId::new(1),
                uuid: Some("A".into()),
                visible: b(0., 25., 1920., 1055.),
                primary: true,
            },
            DisplayInfo {
                id: DisplayId::new(2),
                uuid: Some("B".into()),
                visible: b(0., 0., 2560., 1440.),
                primary: false,
            },
        ]
    }

    fn rec(display: Option<&str>, bounds: Bounds<Pixels>, state: WinState) -> WinRecord {
        let mut rec = WinRecord::new("w-1".into(), WinKind::Full, bounds);
        rec.display = display.map(str::to_owned);
        rec.state = state;
        rec
    }

    fn placed(display: Option<&str>, bounds: Bounds<Pixels>) -> WinPlacement {
        place(
            &rec(display, bounds, WinState::Windowed),
            &screens(),
            MIN_FULL,
            true,
        )
    }

    #[test]
    fn place_on_known_display() {
        let p = placed(Some("B"), b(100., 100., 1200., 760.));
        assert_eq!(p.display, Some(DisplayId::new(2)));
        assert_eq!(p.bounds, b(100., 100., 1200., 760.));
    }

    #[test]
    fn unknown_display_falls_back_to_primary_centered() {
        let p = placed(Some("X"), b(100., 100., 1200., 760.));
        assert_eq!(p.display, Some(DisplayId::new(1)));
        // Centrée dans la zone visible : y = 25 + (1055 - 760) / 2.
        assert_eq!(p.bounds, b(360., 172.5, 1200., 760.));
    }

    /// Recouvrement de la zone visible : au moins la moitié du minimum (320 × 200) en largeur et en
    /// hauteur.
    #[test]
    fn half_min_visible_rule() {
        let moved = placed(None, b(1920. - 319., 100., 1200., 760.));
        assert_eq!(
            moved.bounds,
            b(360., 172.5, 1200., 760.),
            "319 px : recentrée"
        );
        let kept = placed(None, b(1920. - 320., 100., 1200., 760.));
        assert_eq!(kept.bounds, b(1600., 100., 1200., 760.), "320 px : gardée");
        let high = placed(None, b(100., 25. - 760. + 199., 1200., 760.));
        assert_eq!(high.bounds.origin.x, px(360.), "199 px de haut : recentrée");
    }

    #[test]
    fn oversized_clamped_to_visible() {
        let p = placed(None, b(0., 25., 3000., 2000.));
        assert_eq!(p.bounds, b(0., 25., 1920., 1055.));
    }

    #[test]
    fn undersized_raised_to_min() {
        let p = placed(None, b(100., 100., 300., 200.));
        assert_eq!(p.bounds, b(100., 100., 640., 400.));
    }

    #[test]
    fn fullscreen_dropped_when_display_missing() {
        let bounds = b(100., 100., 1200., 760.);
        let lost = place(
            &rec(Some("X"), bounds, WinState::Fullscreen),
            &screens(),
            MIN_FULL,
            true,
        );
        assert_eq!(lost.state, WinState::Windowed);
        let there = place(
            &rec(Some("B"), bounds, WinState::Fullscreen),
            &screens(),
            MIN_FULL,
            true,
        );
        assert_eq!(there.state, WinState::Fullscreen);
        let off = b(5000., 5000., 1200., 760.);
        let moved = place(
            &rec(Some("B"), off, WinState::Fullscreen),
            &screens(),
            MIN_FULL,
            true,
        );
        assert_eq!(moved.state, WinState::Windowed, "bornes hors écran");
    }

    #[test]
    fn wayland_keeps_size_and_state_only() {
        let r = rec(None, b(900., 40., 800., 600.), WinState::Maximized);
        let p = place(&r, &screens(), MIN_FULL, false);
        assert_eq!(p.bounds, b(560., 252.5, 800., 600.));
        assert_eq!(p.state, WinState::Maximized);
    }

    #[test]
    fn window_bounds_follow_state() {
        let p = placed(None, b(100., 100., 1200., 760.));
        assert_eq!(window_bounds(&p), WindowBounds::Windowed(p.bounds));
    }

    fn geom(
        id: &str,
        display: &str,
        bounds: Bounds<Pixels>,
        kind: WinKind,
        space: &str,
    ) -> WinGeom {
        WinGeom {
            id: id.into(),
            display: Some(display.into()),
            bounds,
            kind,
            space: Some(space.into()),
        }
    }

    /// Source (0,0,1200,760) sur l'écran 1, onglet de `lab`.
    #[test]
    fn tear_target_rules() {
        let source = geom("src", "1", b(0., 0., 1200., 760.), WinKind::Tabs, "lab");
        let at = |x: f32, y: f32| point(px(x), px(y));
        let target = |p, others: &[WinGeom]| tear_target(p, &source, others, "lab", true);
        assert_eq!(target(at(600., 300.), &[]), TearTarget::Local);
        assert_eq!(target(at(1230., 300.), &[]), TearTarget::Cancel, "marge");
        assert_eq!(
            target(at(1240., 300.), &[]),
            TearTarget::NewWindow(Some(at(1240., 300.)))
        );
        let tabs = geom("w-t", "1", b(1300., 0., 600., 500.), WinKind::Tabs, "lab");
        let full = geom("w-f", "1", b(1300., 0., 600., 500.), WinKind::Full, "lab");
        let other = geom("w-o", "1", b(1300., 0., 600., 500.), WinKind::Full, "api");
        let p = at(1500., 300.);
        assert_eq!(
            target(p, std::slice::from_ref(&tabs)),
            TearTarget::Window("w-t".into())
        );
        assert_eq!(target(p, &[full]), TearTarget::Window("w-f".into()));
        assert_eq!(
            target(p, std::slice::from_ref(&other)),
            TearTarget::NewWindow(Some(p))
        );
        assert_eq!(
            target(p, &[tabs.clone(), other]),
            TearTarget::Cancel,
            "recouvrement"
        );
        let elsewhere = geom("w-2", "2", b(1300., 0., 600., 500.), WinKind::Tabs, "lab");
        assert_eq!(
            target(p, &[elsewhere]),
            TearTarget::NewWindow(Some(p)),
            "autre écran : ignorée"
        );
        let wayland = tear_target(at(1240., 300.), &source, &[tabs], "lab", false);
        assert_eq!(wayland, TearTarget::NewWindow(None));
    }

    /// Lâchée à (1300,300) sur un écran de 1920 px : (740,282), rien à recadrer ; à (1500,300),
    /// ramenée à (800,282).
    #[test]
    fn tab_window_at_clamps_to_visible() {
        let area = b(0., 0., 1920., 1080.);
        assert_eq!(
            tab_window_at(point(px(1300.), px(300.)), area),
            b(740., 282., 1120., 740.)
        );
        assert_eq!(
            tab_window_at(point(px(1500.), px(300.)), area),
            b(800., 282., 1120., 740.)
        );
        assert_eq!(
            tab_window_at(point(px(100.), px(5.)), area).origin,
            point(px(0.), px(0.))
        );
    }

    /// Garde, sans code neuf : l'arrachement sous Wayland (`NewWindow(None)`) compte sur `place`
    /// pour centrer une fenêtre d'onglets à sa taille de 1120×740.
    #[test]
    fn place_centres_tab_window_on_wayland_guard() {
        let mut r = WinRecord::new("w-t".into(), WinKind::Tabs, b(28., 28., 1120., 740.));
        r.display = None;
        let p = place(&r, &screens(), MIN_TABS, false);
        assert_eq!(p.bounds, b(400., 182.5, 1120., 740.));
    }
}
