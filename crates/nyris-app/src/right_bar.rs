//! Barre de droite d'une fenêtre complète (spec J5 §5.6) : une bande d'icônes au bord droit, un
//! panneau ouvert à sa largeur, l'état dans l'enregistrement `ui.windows` de la fenêtre. Aucune dans
//! une fenêtre d'onglets.
//!
//! D'après Orca (MIT, commit `aa011193`), valeurs et règles seulement :
//! `right-sidebar/layout/right-sidebar-width.ts` (minimum 220 px, 320 px laissés à la zone entre
//! les deux barres, bande de 40 px comptée avec la barre de gauche).

use gpui::{AnyView, App, Context, Entity, FocusHandle, Role, Window, div, prelude::*};
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, v_flex};
use nyris_ui::zoom::scaled;

use crate::daemon_link::Link;
use crate::ports_panel::PortsPanel;
use crate::source_control::ScPanel;
use crate::windows::doc::RightState;

/// Bande d'icônes, à 100 %.
pub(crate) const BAND: f32 = 40.;
/// Largeur du panneau à 100 % : par défaut, au minimum.
pub(crate) const DEFAULT_WIDTH: f32 = 320.;
pub(crate) const MIN_WIDTH: f32 = 220.;
/// Laissés à la zone entre les deux barres.
const MIN_REST: f32 = 320.;

/// Largeur `w` du panneau, bornée : au moins `MIN_WIDTH`, au plus la fenêtre (`window`) moins
/// `MIN_REST` et moins `left` (ce que la fenêtre a d'autre à côté). Toutes valeurs à 100 %.
pub(crate) fn clamp_width(w: f32, window: f32, left: f32) -> f32 {
    MIN_WIDTH.max(w.min(window - MIN_REST - left))
}

/// Panneaux de la barre, dans l'ordre de la bande (spec : Modifications, Revue, Ports). Revue vient
/// avec J5d.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Panel {
    Changes,
    Ports,
}

impl Panel {
    pub(crate) const ALL: [Panel; 2] = [Panel::Changes, Panel::Ports];

    /// Clé dans `ui.windows`.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Panel::Changes => "changes",
            Panel::Ports => "ports",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Panel::Changes => "Modifications",
            Panel::Ports => "Ports",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Panel::Changes => IconName::GitBranch,
            Panel::Ports => IconName::Server,
        }
    }

    /// Le démon le sert : Ports demande `workspace.upkeep.v1` ; sans lui, ni icône ni panneau.
    pub(crate) fn available(self, cx: &App) -> bool {
        match self {
            Panel::Changes => true,
            Panel::Ports => Link::global(cx)
                .and_then(|l| l.read(cx).connection())
                .is_some_and(|c| c.supports(nyris_protocol::CAP_UPKEEP)),
        }
    }
}

/// État de la barre de droite d'une fenêtre complète.
pub(crate) struct RightBar {
    pub open: bool,
    pub panel: Panel,
    /// Largeur du panneau à 100 % ; peinte au zoom (`scaled`).
    pub width: f32,
    /// Région « Barre de droite » de la coquille (F6), où va le focus du panneau montré.
    pub focus: FocusHandle,
    /// Enregistrement de la fenêtre dans `ui.windows`.
    pub(crate) window_id: String,
    /// Panneau « Modifications » de la fenêtre.
    pub(crate) changes: Entity<ScPanel>,
    /// Panneau « Ports » de la fenêtre.
    pub(crate) ports: Entity<PortsPanel>,
}

impl RightBar {
    pub(crate) fn new(
        window_id: String,
        focus: FocusHandle,
        state: Option<&RightState>,
        changes: Entity<ScPanel>,
        ports: Entity<PortsPanel>,
    ) -> Self {
        let mut bar = RightBar {
            open: false,
            panel: Panel::Changes,
            width: DEFAULT_WIDTH,
            focus,
            window_id,
            changes,
            ports,
        };
        bar.restore(state);
        bar
    }

    /// État lu dans `ui.windows` ; `None` : fermée, Modifications, 320 px. Panneau inconnu :
    /// Modifications.
    pub(crate) fn restore(&mut self, state: Option<&RightState>) {
        let Some(state) = state else {
            return;
        };
        self.open = state.open;
        self.panel = Panel::ALL
            .into_iter()
            .find(|p| p.id() == state.panel)
            .unwrap_or(Panel::Changes);
        self.width = state.width;
    }

    /// Le panneau montré : l'enregistré, ou Modifications si le démon ne sert pas celui-là (l'état
    /// enregistré n'est pas réécrit pour autant).
    pub(crate) fn current(&self, cx: &App) -> Panel {
        if self.panel.available(cx) {
            self.panel
        } else {
            Panel::Changes
        }
    }

    /// Ports vient d'être montré : relu.
    fn opened(&self, cx: &mut Context<Self>) {
        if self.open && self.current(cx) == Panel::Ports {
            self.ports.update(cx, |p, cx| p.stale(cx));
        }
    }

    /// L'état écrit dans l'enregistrement de la fenêtre (une écriture d'`ui.windows`, différée).
    fn save(&self, cx: &mut Context<Self>) {
        let id = self.window_id.clone();
        let state = RightState {
            open: self.open,
            panel: self.panel.id().into(),
            width: self.width,
        };
        if let Some(link) = Link::global(cx) {
            link.update(cx, |l, cx| {
                l.update_record(&id, cx, |r| r.right = Some(state))
            });
        }
        cx.notify();
    }

    /// Ouverte ou fermée.
    pub(crate) fn toggle(&mut self, cx: &mut Context<Self>) {
        self.open = !self.open;
        self.save(cx);
        self.opened(cx);
    }

    /// Ouverte sur `panel`, qui prend le focus.
    pub(crate) fn show(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        self.panel = panel;
        self.save(cx);
        self.opened(cx);
        window.focus(&self.focus, cx);
    }

    /// Ouverte sur `panel`, le focus laissé où il est ; écrite si elle change.
    pub(crate) fn reveal(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if !self.open || self.panel != panel {
            self.open = true;
            self.panel = panel;
            self.save(cx);
            self.opened(cx);
        }
    }

    /// Largeur relâchée, à 100 % et bornée ; écrite si elle change.
    pub(crate) fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if width != self.width {
            self.width = width;
            self.save(cx);
        }
    }
}

/// La bande : une `TabList` verticale, un `Tab` par panneau (icône, libellé AccessKit). Clic : le
/// panneau s'ouvre ; sur le panneau ouvert, la barre se ferme.
pub(crate) fn band(bar: &Entity<RightBar>, cx: &App) -> impl IntoElement {
    let (open, shown) = {
        let b = bar.read(cx);
        (b.open, b.current(cx))
    };
    let theme = cx.theme();
    let (ring, transparent) = (theme.ring, theme.transparent);
    v_flex()
        .id("right-bar-band")
        .debug_selector(|| "right-bar-band".into())
        .role(Role::TabList)
        .aria_label("Panneaux de la barre de droite")
        .flex_none()
        .h_full()
        .w(scaled(BAND, cx))
        .items_center()
        .gap(scaled(4., cx))
        .py(scaled(6., cx))
        .border_l_1()
        .border_color(theme.border)
        .children(
            Panel::ALL
                .into_iter()
                .filter(|p| p.available(cx))
                .map(|panel| {
                    let selected = open && shown == panel;
                    let bar = bar.clone();
                    div()
                        .id(panel.id())
                        .debug_selector(move || format!("right-bar-tab-{}", panel.id()))
                        .role(Role::Tab)
                        .aria_label(panel.label())
                        .aria_selected(selected)
                        .size(scaled(28., cx))
                        // Au clavier : arrêt de tabulation, Entrée ou Espace (clic natif) ; anneau de focus.
                        .tab_index(0)
                        .border_1()
                        .border_color(transparent)
                        .focus_visible(move |tab| tab.border_color(ring))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .text_color(if selected {
                            theme.foreground
                        } else {
                            theme.muted_foreground
                        })
                        .when(selected, |tab| tab.bg(theme.secondary))
                        .hover(|tab| tab.bg(theme.secondary_hover))
                        .child(Icon::new(panel.icon()).small())
                        .on_click(move |_, window, cx| {
                            bar.update(cx, |b, cx| {
                                if b.open && b.current(cx) == panel {
                                    b.toggle(cx)
                                } else {
                                    b.show(panel, window, cx)
                                }
                            })
                        })
                }),
        )
}

/// La zone du panneau montré : un `TabPanel` nommé, son en-tête puis son contenu.
pub(crate) fn panel(bar: &Entity<RightBar>, cx: &App) -> impl IntoElement {
    let (panel, view) = {
        let b = bar.read(cx);
        let panel = b.current(cx);
        let view = match panel {
            Panel::Changes => AnyView::from(b.changes.clone()),
            Panel::Ports => AnyView::from(b.ports.clone()),
        };
        (panel, view)
    };
    v_flex()
        .id("right-bar-panel")
        .size_full()
        .role(Role::TabPanel)
        .aria_label(panel.label())
        .child(
            div()
                .flex_none()
                .h(scaled(32., cx))
                .px(scaled(12., cx))
                .flex()
                .items_center()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(panel.label()),
        )
        .child(div().flex_1().min_h_0().child(view))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_bounds() {
        assert_eq!(clamp_width(500., 1000., 260.), 420.);
        assert_eq!(clamp_width(100., 1400., 0.), 220.);
        assert_eq!(clamp_width(300., 1400., 0.), 300.);
        // Fenêtre trop étroite pour le minimum : le minimum quand même.
        assert_eq!(clamp_width(300., 600., 280.), 220.);
    }
}
