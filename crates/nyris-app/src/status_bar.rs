//! Barre d'état à éléments (spec J4 §5.9) : « État du démon » à gauche, « Ressources » à droite.
//! Clic droit, Maj-F10 ou la touche menu : un menu à cocher choisit les éléments montrés, ou masque
//! la barre (Orca `StatusBarVisibilityMenu.tsx`). Préférences dans `settings.json` (`status_bar`).

use std::time::Duration;

use gpui::{
    Anchor, AnyElement, App, Context, Entity, FocusHandle, Global, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, Point, Role, SharedString, Window, actions, anchored, deferred, div,
    prelude::*, px,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, ThemeStyled as _, h_flex, v_flex,
};
use serde_json::{Map, Value};

use crate::daemon_link::Link;
use crate::daemon_state::{DaemonState, status_label};
use crate::menus::{AppSettings, save_settings, set_menus, show_toast};
use crate::regions::Region;
use crate::settings::Settings;
use crate::shell::{STATUS_BAR_HEIGHT, Shell, region};
use crate::tab_area::{TabArea, zoomed_leaf};

actions!(status_bar, [OpenMenu]);

/// Relevé des ressources (`GetStatus`) tant que « Ressources » est montré : une requête, puis cette
/// attente ; jamais deux en vol.
pub(crate) const STATUS_POLL: Duration = Duration::from_secs(5);

/// Un élément de la barre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Daemon,
    Resources,
}

impl Item {
    pub(crate) const ALL: [Item; 2] = [Item::Daemon, Item::Resources];

    /// Identifiant écrit dans `status_bar.hidden`.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Item::Daemon => "daemon",
            Item::Resources => "resources",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Item::Daemon => "État du démon",
            Item::Resources => "Ressources",
        }
    }
}

/// Préférences de la barre : montrée ou non, éléments masqués (identifiants inconnus gardés tels
/// quels, pour une version qui les connaîtrait).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Prefs {
    pub(crate) visible: bool,
    pub(crate) hidden: Vec<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            visible: true,
            hidden: Vec::new(),
        }
    }
}

/// Préférences de l'app, posées au lancement (`install`) ; la liaison au démon les observe.
pub(crate) struct StatusPrefs(pub(crate) Prefs);

impl Global for StatusPrefs {}

impl Prefs {
    /// `status_bar.visible` (booléen, vrai par défaut) et `status_bar.hidden` (liste de chaînes) ;
    /// une valeur d'un autre type garde le défaut, avec un avertissement.
    pub(crate) fn read(settings: &Settings) -> (Prefs, Vec<String>) {
        let mut prefs = Prefs::default();
        let mut warnings = Vec::new();
        let table = match settings.root_value("status_bar") {
            None => return (prefs, warnings),
            Some(Value::Object(table)) => table,
            Some(_) => {
                warnings.push("status_bar : objet attendu, réglages par défaut".into());
                return (prefs, warnings);
            }
        };
        let invalid = |key: &str, value: &Value| {
            format!("status_bar.{key} : valeur invalide ({value}), défaut gardé")
        };
        match table.get("visible") {
            None => {}
            Some(Value::Bool(visible)) => prefs.visible = *visible,
            Some(value) => warnings.push(invalid("visible", value)),
        }
        match table.get("hidden") {
            None => {}
            Some(Value::Array(ids)) if ids.iter().all(Value::is_string) => {
                prefs.hidden = ids
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
            }
            Some(value) => warnings.push(invalid("hidden", value)),
        }
        (prefs, warnings)
    }

    /// Écrit `visible` et `hidden` dans `status_bar` ; ses autres sous-clés restent.
    pub(crate) fn write(&self, settings: &mut Settings) {
        let mut table = match settings.root_value("status_bar") {
            Some(Value::Object(table)) => table.clone(),
            _ => Map::new(),
        };
        table.insert("visible".into(), Value::Bool(self.visible));
        table.insert("hidden".into(), self.hidden.clone().into());
        settings.set_root_value("status_bar", Value::Object(table));
    }

    pub(crate) fn shows(&self, item: Item) -> bool {
        !self.hidden.iter().any(|h| h == item.id())
    }

    /// `item` masqué s'il est montré, montré sinon.
    fn toggled(&self, item: Item) -> Prefs {
        let mut prefs = self.clone();
        if self.shows(item) {
            prefs.hidden.push(item.id().to_owned());
        } else {
            prefs.hidden.retain(|h| h != item.id());
        }
        prefs
    }
}

/// Préférences en cours ; défauts sans `install` (tests).
pub(crate) fn prefs(cx: &App) -> Prefs {
    cx.try_global::<StatusPrefs>()
        .map(|p| p.0.clone())
        .unwrap_or_default()
}

/// Lancement : préférences lues dans les réglages de l'app (leurs avertissements passent par
/// `settings::show_warnings`).
pub(crate) fn install(cx: &mut App) {
    let prefs = Prefs::read(&cx.global::<AppSettings>().settings).0;
    cx.set_global(StatusPrefs(prefs));
}

/// Nouvelles préférences : posées, enregistrées dans `settings.json` (rien d'écrit si le fichier
/// était invalide au lancement), menus reposés, fenêtres redessinées. Échec d'écriture : un toast.
pub(crate) fn set_prefs(prefs: Prefs, cx: &mut App) {
    cx.set_global(StatusPrefs(prefs.clone()));
    let state = cx.global_mut::<AppSettings>();
    prefs.write(&mut state.settings);
    let failed = state
        .path
        .clone()
        .and_then(|path| save_settings(&path, |s| prefs.write(s)).err());
    set_menus(cx);
    cx.refresh_windows();
    if let Some(message) = failed {
        tracing::error!("{message}");
        show_toast(
            Notification::error(message).title("Barre d'état non enregistrée"),
            cx,
        );
    }
}

/// Ce que montre « Ressources ».
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Resources {
    /// Terminaux vivants chez le démon.
    pub(crate) live: u32,
    /// Panneaux peints : onglet actif de l'espace affiché, flottant montré.
    pub(crate) shown: u32,
    /// Vues gardées hors de l'écran (onglets cachés encore chauds).
    pub(crate) warm: u32,
    /// Mémoire résidente du démon ; 0 : inconnue.
    pub(crate) resident: u64,
    /// `terminal.max_terminals` ; `None` : déduit de la machine par le démon.
    pub(crate) cap: Option<u64>,
}

/// « 14 terminaux · 3 affichés · démon 310 Mo » ; mémoire inconnue : sans « démon ».
pub(crate) fn resources_label(r: &Resources) -> String {
    // 0 et 1 au singulier.
    let count = |n: u32, one: &str, many: &str| format!("{n} {}", if n > 1 { many } else { one });
    let mut parts = vec![
        count(r.live, "terminal", "terminaux"),
        count(r.shown, "affiché", "affichés"),
    ];
    if r.resident > 0 {
        // Mo = octets / 1 048 576 arrondis, comme `nyris status`.
        parts.push(format!("démon {} Mo", (r.resident + (1 << 19)) >> 20));
    }
    parts.join(" · ")
}

/// « Chauds : 2 · Stationnés : 9 · Plafond : 256 » (ou « Plafond : automatique »).
pub(crate) fn resources_detail(r: &Resources) -> String {
    let parked = r.live.saturating_sub(r.shown.saturating_add(r.warm));
    let cap = r
        .cap
        .map_or_else(|| "automatique".to_owned(), |c| c.to_string());
    format!(
        "Chauds : {} · Stationnés : {parked} · Plafond : {cap}",
        r.warm
    )
}

/// Ressources de la fenêtre de `shell` ; `None` hors connexion, ou d'un démon sans `layout.tabs.v1`
/// (qui ne compte pas ses terminaux).
pub(crate) fn resources(shell: &Shell, cx: &App) -> Option<Resources> {
    let DaemonState::Connected(status) = shell.daemon_state(cx) else {
        return None;
    };
    if !shell
        .connection(cx)
        .is_some_and(|c| c.supports(nyris_protocol::CAP_LAYOUT_TABS))
    {
        return None;
    }
    // Un panneau agrandi est seul peint : 1 s'il est un terminal, 0 pour une vue.
    let panes = |area: &Entity<TabArea>| {
        let area = area.read(cx);
        area.doc.read(cx).shown(&area.scope).map_or(0, |tab| {
            let panes = tab.tree.panes();
            match zoomed_leaf(tab) {
                Some(zoomed) => usize::from(panes.contains(&zoomed)),
                None => panes.len(),
            }
        })
    };
    let mut shown = shell.workspace.as_ref().map_or(0, panes);
    // Vues de cette fenêtre et des autres (la sienne, en cours de rendu, est lue par `shell`) ;
    // `shown` reste celui de la fenêtre.
    let others = Link::global(cx)
        .map(|l| l.read(cx).shells())
        .unwrap_or_default();
    let others = others
        .iter()
        .filter(|(id, ..)| *id != shell.window_id)
        .map(|(.., other)| other.read(cx));
    let views: usize = std::iter::once(shell)
        .chain(others)
        .map(|s| {
            let floating = s.floating.read(cx);
            // Le flottant n'est pas l'une des `areas` ; caché, il n'a aucune vue.
            let floating = if floating.visible {
                floating.workspace.read(cx).views.len()
            } else {
                0
            };
            s.areas
                .values()
                .map(|a| a.read(cx).views.len())
                .sum::<usize>()
                + floating
        })
        .sum();
    let floating = shell.floating.read(cx);
    if floating.visible {
        shown += panes(&floating.workspace);
    }
    // Même lecture que le démon : nombre tronqué, borné à 1–4096.
    let cap = cx
        .global::<AppSettings>()
        .settings
        .root_value("terminal")
        .and_then(|t| t.get("max_terminals"))
        .and_then(Value::as_f64)
        .map(|n| (n as i64).clamp(1, 4096) as u64);
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    Some(Resources {
        live: status.terminals_live,
        shown: count(shown),
        warm: count(views.saturating_sub(shown)),
        resident: status.resident_bytes,
        cap,
    })
}

/// Une entrée du menu.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Toggle(Item),
    Hide,
}

/// Un élément à cocher par élément de la barre, puis « Masquer la barre d'état ».
fn entries() -> impl Iterator<Item = Entry> {
    Item::ALL
        .into_iter()
        .map(Entry::Toggle)
        .chain([Entry::Hide])
}

impl Entry {
    fn label(self) -> &'static str {
        match self {
            Entry::Toggle(item) => item.label(),
            Entry::Hide => "Masquer la barre d'état",
        }
    }

    /// Sélecteur des tests : `status-menu-resources`, `status-menu-hide`.
    fn selector(self) -> String {
        match self {
            Entry::Toggle(item) => format!("status-menu-{}", item.id()),
            Entry::Hide => "status-menu-hide".into(),
        }
    }
}

/// « Ressources » ne se bascule pas tant qu'il ne peut pas être montré (hors ligne, démon sans
/// `layout.tabs.v1`) : coché, l'entrée mentirait ; décochée d'un clic, l'élément resterait masqué à
/// son retour.
fn available(entry: Entry, shell: &Shell, cx: &App) -> bool {
    entry != Entry::Toggle(Item::Resources) || resources(shell, cx).is_some()
}

/// Menu ouvert : un focus par entrée, le focus d'avant (rendu à la fermeture), et le point du clic
/// droit (`None` : clavier, ancré au coin de la barre).
pub(crate) struct Menu {
    focus: Vec<FocusHandle>,
    back: Option<FocusHandle>,
    at: Option<Point<Pixels>>,
}

/// La barre : région F6 « Barre d'état » (contexte `StatusBar`), haute de `scaled(24)` ; « État du
/// démon » à gauche, « Ressources » à droite, chacun s'il est montré ; le menu s'il est ouvert. La
/// coquille ne l'appelle pas quand la barre est masquée.
pub(crate) fn render(
    shell: &Shell,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> impl IntoElement {
    let prefs = prefs(cx);
    let mut bar = StatusBar::new()
        .h(nyris_ui::zoom::scaled(STATUS_BAR_HEIGHT, cx))
        .py_0();
    if prefs.shows(Item::Daemon) {
        bar = daemon_item(shell, bar, cx);
    }
    if prefs.shows(Item::Resources)
        && let Some(r) = resources(shell, cx)
    {
        let (label, detail) = (resources_label(&r), resources_detail(&r));
        let tip = SharedString::from(detail.clone());
        bar = bar.right(
            div()
                .id("status-resources")
                .debug_selector(|| "status-resources".into())
                .role(Role::Status)
                .aria_label(format!("Ressources : {label}, {detail}"))
                .whitespace_nowrap()
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .child(label),
        );
    }
    region(shell.region(Region::StatusBar), "Barre d'état", window, cx)
        .debug_selector(|| "status-bar".into())
        .key_context("StatusBar")
        .on_action(cx.listener(|s, _: &OpenMenu, w, cx| s.open_status_menu(None, w, cx)))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|s, e: &MouseDownEvent, window, cx| {
                // Sans `prevent_default`, la région reprendrait le focus sur le même clic.
                window.prevent_default();
                cx.stop_propagation();
                s.open_status_menu(Some(e.position), window, cx);
            }),
        )
        .child(bar)
        .children(menu_el(shell, cx))
}

/// Point coloré, texte de J1 et « Réessayer » à gauche de `bar`.
fn daemon_item(shell: &Shell, bar: StatusBar, cx: &mut Context<Shell>) -> StatusBar {
    let tokens = nyris_ui::tokens(cx);
    let daemon = shell.daemon_state(cx).clone();
    let dot = match daemon {
        DaemonState::Connected(_) => tokens.daemon_ok,
        DaemonState::Stopped | DaemonState::Failed(_) | DaemonState::Retrying { .. } => {
            tokens.daemon_down
        }
        DaemonState::Connecting => cx.theme().muted_foreground,
    };
    let retry = matches!(
        daemon,
        DaemonState::Stopped | DaemonState::Failed(_) | DaemonState::Retrying { .. }
    );
    bar.left(
        h_flex()
            .gap_1p5()
            .min_w_0()
            .child(div().flex_shrink_0().size(px(7.)).rounded_full().bg(dot))
            .child(
                // Un long message d'échec se coupe au lieu de pousser « Réessayer » hors champ.
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(status_label(env!("CARGO_PKG_VERSION"), &daemon)),
            ),
    )
    .when(retry, |bar| {
        bar.left(
            Button::new("retry-daemon")
                .label("Réessayer")
                .accessibility_label("Réessayer la connexion au démon")
                .ghost()
                .xsmall()
                .flex_shrink_0()
                .on_click(cx.listener(|shell, _, window, cx| shell.retry(window, cx))),
        )
    })
}

/// Le menu ouvert : au point du clic droit, ou au-dessus du coin gauche de la barre (clavier).
fn menu_el(shell: &Shell, cx: &mut Context<Shell>) -> Option<AnyElement> {
    let menu = shell.status_menu.as_ref()?;
    let prefs = prefs(cx);
    let mut body = v_flex()
        .id("status-menu")
        .role(Role::Menu)
        .aria_label("Éléments de la barre d'état")
        .debug_selector(|| "status-menu".into())
        .key_context("StatusMenu")
        .occlude()
        .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| s.status_menu_key(e, w, cx)))
        .on_mouse_down_out(cx.listener(|s, _, w, cx| s.close_status_menu(w, cx)))
        .popover_style(cx)
        .p_1()
        .gap_0p5()
        .min_w(nyris_ui::zoom::scaled(200., cx));
    for (i, (entry, focus)) in entries().zip(&menu.focus).enumerate() {
        if entry == Entry::Hide {
            body = body.child(div().my_0p5().h(px(1.)).bg(cx.theme().border));
        }
        let selector = entry.selector();
        let available = available(entry, shell, cx);
        let checked = match entry {
            Entry::Toggle(item) => Some(available && prefs.shows(item)),
            Entry::Hide => None,
        };
        let label = if available {
            SharedString::from(entry.label())
        } else {
            format!("{} (indisponible)", entry.label()).into()
        };
        body = body.child(
            Button::new(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .accessibility_label(label.clone())
                .disabled(!available)
                .when_some(checked, |b, checked| b.toggled(checked))
                .ghost()
                .xsmall()
                .w_full()
                .justify_start()
                .track_focus(focus)
                .child(
                    h_flex()
                        .gap_1p5()
                        .child(div().w(px(10.)).child(match checked {
                            Some(true) => "✓",
                            _ => "",
                        }))
                        .child(label),
                )
                .on_click(cx.listener(move |s, _, w, cx| s.run_status_entry(i, w, cx))),
        );
    }
    let place = anchored()
        .snap_to_window_with_margin(px(8.))
        .anchor(Anchor::BottomLeft);
    let place = match menu.at {
        Some(at) => place.position(at),
        None => place,
    };
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .child(deferred(place.child(body)))
            .into_any_element(),
    )
}

impl Shell {
    /// Menu de la barre, focus sur sa première entrée ; `at` : point du clic droit.
    pub(crate) fn open_status_menu(
        &mut self,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus: Vec<FocusHandle> = entries().map(|_| cx.focus_handle()).collect();
        // Rouvert pendant qu'il l'est : le focus d'avant reste celui d'avant le premier.
        let back = match self.status_menu.take() {
            Some(open) => open.back,
            None => window.focused(cx),
        };
        window.focus(&focus[0], cx);
        self.status_menu = Some(Menu { focus, back, at });
        cx.notify();
    }

    /// Ferme le menu ; le focus revient où il était s'il était dans le menu (Échap, entrée choisie),
    /// à la région sinon.
    fn close_status_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.status_menu.take()
            && menu.focus.iter().any(|f| f.is_focused(window))
        {
            let back = menu
                .back
                .unwrap_or_else(|| self.region(Region::StatusBar).clone());
            window.focus(&back, cx);
        }
        cx.notify();
    }

    /// Entrée `i` : un élément montré ou masqué, ou la barre masquée (le focus va alors à la zone
    /// principale : la région quitte l'écran).
    fn run_status_entry(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = entries().nth(i).filter(|e| available(*e, self, cx)) else {
            return;
        };
        self.close_status_menu(window, cx);
        let current = prefs(cx);
        match entry {
            Entry::Toggle(item) => set_prefs(current.toggled(item), cx),
            Entry::Hide => {
                set_prefs(
                    Prefs {
                        visible: false,
                        ..current
                    },
                    cx,
                );
                self.focus_main(window, cx);
            }
        }
    }

    /// Clavier du menu : ↑/↓ et Tab d'une entrée à l'autre (en boucle), Début/Fin aux bouts, Entrée
    /// ou Espace lance l'entrée focalisée (le bouton, qui se cliquerait au relâchement, quitte
    /// l'écran avec le menu), Échap ferme.
    fn status_menu_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &self.status_menu else {
            return;
        };
        let len = menu.focus.len();
        let at = menu.focus.iter().position(|f| f.is_focused(window));
        let shift = e.keystroke.modifiers.shift;
        let to = match (e.keystroke.key.as_str(), at) {
            ("escape", _) => {
                cx.stop_propagation();
                return self.close_status_menu(window, cx);
            }
            ("enter" | "space", Some(i)) => {
                cx.stop_propagation();
                return self.run_status_entry(i, window, cx);
            }
            ("down", _) | ("tab", _) if !shift => at.map_or(0, |i| (i + 1) % len),
            ("up", _) | ("tab", _) => at.map_or(len - 1, |i| (i + len - 1) % len),
            ("home", _) => 0,
            ("end", _) => len - 1,
            _ => return,
        };
        cx.stop_propagation();
        window.focus(&menu.focus[to], cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(json: &str) -> Settings {
        let Ok(Value::Object(root)) = serde_json::from_str(json) else {
            panic!("objet attendu : {json}");
        };
        let mut s = Settings::default();
        for (key, value) in root {
            s.set_root_value(&key, value);
        }
        s
    }

    /// Identifiant inconnu gardé tel quel ; `write` garde les autres sous-clés ; un type inattendu
    /// garde le défaut, avec un avertissement.
    #[test]
    fn prefs_read_write() {
        let mut s = settings(r#"{"status_bar":{"hidden":["resources","x"],"autre":1}}"#);
        let (prefs, warnings) = Prefs::read(&s);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(prefs.hidden, ["resources", "x"]);
        assert!(prefs.visible);
        assert!(!prefs.shows(Item::Resources));
        assert!(prefs.shows(Item::Daemon));
        let prefs = Prefs {
            visible: false,
            ..prefs
        };
        prefs.write(&mut s);
        let table = s.root_value("status_bar").unwrap();
        assert_eq!(table["autre"], 1);
        assert_eq!(table["visible"], false);
        assert_eq!(table["hidden"], serde_json::json!(["resources", "x"]));
        assert_eq!(Prefs::read(&s).0, prefs);

        assert_eq!(Prefs::read(&settings("{}")), (Prefs::default(), Vec::new()));
        for bad in [
            r#"{"status_bar":1}"#,
            r#"{"status_bar":{"visible":"non"}}"#,
            r#"{"status_bar":{"hidden":"resources"}}"#,
            r#"{"status_bar":{"hidden":["resources",2]}}"#,
        ] {
            let (prefs, warnings) = Prefs::read(&settings(bad));
            assert_eq!(prefs, Prefs::default(), "{bad}");
            assert_eq!(warnings.len(), 1, "{bad}");
            assert!(warnings[0].starts_with("status_bar"), "{warnings:?}");
        }
    }

    #[test]
    fn resources_label_forms() {
        let r = Resources {
            live: 14,
            shown: 3,
            warm: 2,
            resident: 310 << 20,
            cap: Some(256),
        };
        assert_eq!(
            resources_label(&r),
            "14 terminaux · 3 affichés · démon 310 Mo"
        );
        assert_eq!(
            resources_detail(&r),
            "Chauds : 2 · Stationnés : 9 · Plafond : 256"
        );
        let one = Resources {
            live: 1,
            shown: 1,
            warm: 0,
            resident: (5 << 20) + (1 << 19),
            cap: None,
        };
        // Mo arrondis : 5,5 Mo → 6.
        assert_eq!(resources_label(&one), "1 terminal · 1 affiché · démon 6 Mo");
        assert_eq!(
            resources_label(&Resources { resident: 0, ..one }),
            "1 terminal · 1 affiché"
        );
        assert_eq!(
            resources_detail(&one),
            "Chauds : 0 · Stationnés : 0 · Plafond : automatique"
        );
        // Comptes de la fenêtre au-delà de ceux du démon (relevé en retard) : saturé à 0.
        let behind = Resources {
            live: 2,
            shown: 2,
            warm: 3,
            ..r
        };
        assert!(resources_detail(&behind).contains("Stationnés : 0"));
    }
}
