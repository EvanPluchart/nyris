//! Barre de droite d'une fenêtre complète (spec J5 §5.6) : une bande d'icônes au bord droit, un
//! panneau ouvert à sa largeur, l'état dans l'enregistrement `ui.windows` de la fenêtre. Aucune dans
//! une fenêtre d'onglets.
//!
//! D'après Orca (MIT, commit `aa011193`), valeurs et règles seulement :
//! `right-sidebar/layout/right-sidebar-width.ts` (minimum 220 px, 320 px laissés à la zone entre
//! les deux barres, bande de 40 px comptée avec la barre de gauche).
//!
//! Clic droit sur la bande, Maj-F10 ou la touche menu : les panneaux s'y réordonnent et s'y masquent,
//! comme les éléments de la barre d'état (J4). Préférence dans `settings.json` (`right_bar`).

use gpui::{App, Context, Entity, FocusHandle, KeyDownEvent, Role, Window, div, prelude::*};
use gpui_kit::assets::IconName;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem, ShowContextMenu};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, v_flex};
use nyris_ui::zoom::scaled;
use serde_json::{Map, Value};

use crate::daemon_link::Link;
use crate::menus::{AppSettings, save_settings, show_toast};
use crate::ports_panel::PortsPanel;
use crate::review::panel::ReviewPanel;
use crate::settings::Settings;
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

/// Panneaux de la barre, dans l'ordre par défaut de la bande (spec : Modifications, Revue, Ports).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Panel {
    Changes,
    Review,
    Ports,
}

impl Panel {
    pub(crate) const ALL: [Panel; 3] = [Panel::Changes, Panel::Review, Panel::Ports];

    /// Clé dans `ui.windows` et dans `right_bar`.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Panel::Changes => "changes",
            Panel::Review => "review",
            Panel::Ports => "ports",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Panel::Changes => "Modifications",
            Panel::Review => "Revue",
            Panel::Ports => "Ports",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Panel::Changes => IconName::GitBranch,
            Panel::Review => IconName::Check,
            Panel::Ports => IconName::Server,
        }
    }

    /// Offert par ce démon : « Revue » demande `forge.v1`, Ports `workspace.upkeep.v1` ; sans elle, ni
    /// icône ni panneau.
    pub(crate) fn available(self, cx: &App) -> bool {
        match self {
            Panel::Changes => true,
            Panel::Review => crate::review::supported(cx),
            Panel::Ports => Link::global(cx)
                .and_then(|l| l.read(cx).connection())
                .is_some_and(|c| c.supports(nyris_protocol::CAP_UPKEEP)),
        }
    }
}

/// Ordre et panneaux masqués de la bande (`right_bar.order`, `right_bar.hidden`) ; identifiants
/// inconnus gardés tels quels.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BandPrefs {
    pub(crate) order: Vec<String>,
    pub(crate) hidden: Vec<String>,
}

impl BandPrefs {
    /// Lu dans les réglages ; une valeur d'un autre type garde le défaut.
    pub(crate) fn read(settings: &Settings) -> BandPrefs {
        let Some(Value::Object(table)) = settings.root_value("right_bar") else {
            return BandPrefs::default();
        };
        let list = |key: &str| match table.get(key) {
            Some(Value::Array(ids)) => ids
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        };
        BandPrefs {
            order: list("order"),
            hidden: list("hidden"),
        }
    }

    pub(crate) fn write(&self, settings: &mut Settings) {
        let mut table = match settings.root_value("right_bar") {
            Some(Value::Object(table)) => table.clone(),
            _ => Map::new(),
        };
        table.insert("order".into(), self.order.clone().into());
        table.insert("hidden".into(), self.hidden.clone().into());
        settings.set_root_value("right_bar", Value::Object(table));
    }

    /// Tous les panneaux, dans l'ordre choisi (ceux que l'ordre ne cite pas ensuite).
    pub(crate) fn ordered(&self) -> Vec<Panel> {
        let mut out: Vec<Panel> = self
            .order
            .iter()
            .filter_map(|id| Panel::ALL.into_iter().find(|p| p.id() == id))
            .collect();
        out.dedup();
        for p in Panel::ALL {
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }

    fn hides(&self, p: Panel) -> bool {
        self.hidden.iter().any(|h| h == p.id())
    }

    /// `p` monté (`up`) ou descendu d'un rang parmi `shown`.
    pub(crate) fn moved(&self, p: Panel, up: bool, shown: &[Panel]) -> BandPrefs {
        let mut order = self.ordered();
        let Some(at) = shown.iter().position(|s| *s == p) else {
            return self.clone();
        };
        let other = match up {
            true if at > 0 => shown[at - 1],
            false if at + 1 < shown.len() => shown[at + 1],
            _ => return self.clone(),
        };
        let (a, b) = (
            order.iter().position(|x| *x == p).unwrap_or(0),
            order.iter().position(|x| *x == other).unwrap_or(0),
        );
        order.swap(a, b);
        BandPrefs {
            order: order.iter().map(|p| p.id().to_owned()).collect(),
            hidden: self.hidden.clone(),
        }
    }

    /// `p` masqué s'il est montré, montré sinon.
    pub(crate) fn toggled(&self, p: Panel) -> BandPrefs {
        let mut prefs = self.clone();
        if self.hides(p) {
            prefs.hidden.retain(|h| h != p.id());
        } else {
            prefs.hidden.push(p.id().to_owned());
        }
        prefs
    }
}

fn band_prefs(cx: &App) -> BandPrefs {
    cx.try_global::<AppSettings>()
        .map(|s| BandPrefs::read(&s.settings))
        .unwrap_or_default()
}

/// Nouvelles préférences de la bande : posées, enregistrées (rien d'écrit si le fichier était
/// invalide au lancement), fenêtres redessinées ; échec d'écriture : un toast.
fn set_band_prefs(prefs: BandPrefs, cx: &mut App) {
    if cx.try_global::<AppSettings>().is_none() {
        return;
    }
    let state = cx.global_mut::<AppSettings>();
    prefs.write(&mut state.settings);
    let failed = state
        .path
        .clone()
        .and_then(|path| save_settings(&path, |s| prefs.write(s)).err());
    cx.refresh_windows();
    if let Some(message) = failed {
        tracing::error!("{message}");
        show_toast(
            Notification::error(message).title("Barre de droite non enregistrée"),
            cx,
        );
    }
}

/// Panneaux de la bande : dans l'ordre choisi, sans les masqués ni ceux que le démon n'offre pas ;
/// jamais aucun (« Modifications » reste alors).
pub(crate) fn shown_panels(cx: &App) -> Vec<Panel> {
    let prefs = band_prefs(cx);
    let out: Vec<Panel> = prefs
        .ordered()
        .into_iter()
        .filter(|p| p.available(cx) && !prefs.hides(*p))
        .collect();
    if out.is_empty() {
        vec![Panel::Changes]
    } else {
        out
    }
}

/// `panel` remis dans la bande s'il en était masqué (« Ouvrir Revue » sur une bande qui le cachait).
pub(crate) fn unhide(panel: Panel, cx: &mut App) {
    let prefs = band_prefs(cx);
    if prefs.hides(panel) {
        set_band_prefs(prefs.toggled(panel), cx);
    }
}

/// Le panneau montré pour `panel` : lui s'il est dans la bande, sinon le premier de la bande.
pub(crate) fn effective(panel: Panel, cx: &App) -> Panel {
    let shown = shown_panels(cx);
    if shown.contains(&panel) {
        panel
    } else {
        shown[0]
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
    /// Panneau « Revue » de la fenêtre.
    pub(crate) review: Entity<ReviewPanel>,
    /// Panneau « Ports » de la fenêtre.
    pub(crate) ports: Entity<PortsPanel>,
}

impl RightBar {
    pub(crate) fn new(
        window_id: String,
        focus: FocusHandle,
        state: Option<&RightState>,
        changes: Entity<ScPanel>,
        review: Entity<ReviewPanel>,
        ports: Entity<PortsPanel>,
    ) -> Self {
        let mut bar = RightBar {
            open: false,
            panel: Panel::Changes,
            width: DEFAULT_WIDTH,
            focus,
            window_id,
            changes,
            review,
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

    /// Le panneau montré (`effective`) : l'enregistré s'il est dans la bande, sinon le premier ; l'état
    /// enregistré n'est pas réécrit pour autant.
    pub(crate) fn current(&self, cx: &App) -> Panel {
        effective(self.panel, cx)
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

    /// Ouverte sur `panel`, le focus dedans ; un geste : `panel` remis dans la bande s'il en était masqué
    /// (sinon un autre panneau s'ouvrirait sans rien dire).
    pub(crate) fn show(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        unhide(panel, cx);
        self.open = true;
        self.panel = panel;
        self.save(cx);
        self.opened(cx);
        window.focus(&self.focus, cx);
    }

    /// Ouverte sur `panel`, le focus laissé où il est ; écrite si elle change. Remis dans la bande comme
    /// pour `show`.
    pub(crate) fn reveal(&mut self, panel: Panel, cx: &mut Context<Self>) {
        unhide(panel, cx);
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
/// panneau s'ouvre ; sur le panneau ouvert, la barre se ferme. Clic droit, Maj-F10 ou la touche
/// menu : le menu de la bande.
pub(crate) fn band(bar: &Entity<RightBar>, cx: &App) -> impl IntoElement {
    let (open, shown) = {
        let b = bar.read(cx);
        (b.open, b.current(cx))
    };
    let panels = shown_panels(cx);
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
        .on_key_down(|e: &KeyDownEvent, window, cx| {
            let k = &e.keystroke;
            if (k.key == "f10" && k.modifiers.shift) || k.key == "menu" {
                cx.stop_propagation();
                window.dispatch_action(Box::new(ShowContextMenu), cx);
            }
        })
        .context_menu(|menu, _, cx| {
            let prefs = band_prefs(cx);
            let shown = shown_panels(cx);
            let mut menu = menu;
            for p in prefs.ordered().into_iter().filter(|p| p.available(cx)) {
                let on = shown.contains(&p);
                // Le dernier panneau montré ne se masque pas : la bande n'est jamais vide.
                let last = on && shown.len() == 1;
                menu = menu.item(
                    PopupMenuItem::new(p.label())
                        .checked(on)
                        .disabled(last)
                        .on_click(move |_, _, cx| set_band_prefs(band_prefs(cx).toggled(p), cx)),
                );
            }
            menu = menu.separator();
            for (i, p) in shown.iter().copied().enumerate() {
                let (s1, s2) = (shown.clone(), shown.clone());
                if i > 0 {
                    menu = menu.item(
                        PopupMenuItem::new(format!("Monter « {} »", p.label())).on_click(
                            move |_, _, cx| set_band_prefs(band_prefs(cx).moved(p, true, &s1), cx),
                        ),
                    );
                }
                if i + 1 < shown.len() {
                    menu = menu.item(
                        PopupMenuItem::new(format!("Descendre « {} »", p.label())).on_click(
                            move |_, _, cx| set_band_prefs(band_prefs(cx).moved(p, false, &s2), cx),
                        ),
                    );
                }
            }
            menu
        })
        .children(panels.into_iter().map(|panel| {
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
        }))
}

/// La zone du panneau montré : un `TabPanel` nommé, son en-tête puis son contenu.
pub(crate) fn panel(bar: &Entity<RightBar>, cx: &App) -> impl IntoElement {
    let (panel, changes, review, ports) = {
        let b = bar.read(cx);
        (
            b.current(cx),
            b.changes.clone(),
            b.review.clone(),
            b.ports.clone(),
        )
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
        .child(div().flex_1().min_h_0().child(match panel {
            Panel::Changes => changes.into_any_element(),
            Panel::Review => review.into_any_element(),
            Panel::Ports => ports.into_any_element(),
        }))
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

    /// Ordre lu (inconnus ignorés, manquants ensuite) ; monter et descendre parmi les montrés ;
    /// masquer puis remontrer ; écrit sous `right_bar`, ses autres sous-clés gardées.
    #[test]
    fn band_order_and_hidden() {
        let mut s = Settings::default();
        s.set_root_value(
            "right_bar",
            serde_json::json!({"order": ["x", "review"], "hidden": [], "autre": 1}),
        );
        let prefs = BandPrefs::read(&s);
        assert_eq!(
            prefs.ordered(),
            [Panel::Review, Panel::Changes, Panel::Ports]
        );
        let all = [Panel::Review, Panel::Changes];
        let down = prefs.moved(Panel::Review, false, &all);
        assert_eq!(
            down.ordered(),
            [Panel::Changes, Panel::Review, Panel::Ports]
        );
        let now = down.ordered();
        assert_eq!(down.moved(Panel::Changes, true, &now), down, "déjà en tête");
        let hidden = prefs.toggled(Panel::Review);
        assert_eq!(hidden.hidden, ["review"]);
        assert_eq!(hidden.toggled(Panel::Review).hidden, Vec::<String>::new());
        down.write(&mut s);
        let table = s.root_value("right_bar").unwrap();
        assert_eq!(
            table["order"],
            serde_json::json!(["changes", "review", "ports"])
        );
        assert_eq!(table["autre"], 1);
    }
}
