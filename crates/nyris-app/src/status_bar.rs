//! Barre d'état à éléments (spec J4 §5.9) : « État du démon » puis « Branche » (J5) à gauche,
//! « Ressources » à droite.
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
    Branch,
    /// Hébergeur du projet de l'espace de la fenêtre (J5d) : montré seulement s'il y a un souci.
    Forge,
    Disk,
    /// Machine tenue éveillée pendant que des agents travaillent (J6c).
    Awake,
}

impl Item {
    /// Ordre du menu ; la place dans la barre vient de `render` (J5d et J5e ajoutent `Forge` puis
    /// `Disk` derrière).
    pub(crate) const ALL: [Item; 6] = [
        Item::Daemon,
        Item::Resources,
        Item::Branch,
        Item::Forge,
        Item::Disk,
        Item::Awake,
    ];

    /// Identifiant écrit dans `status_bar.hidden`.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Item::Daemon => "daemon",
            Item::Resources => "resources",
            Item::Branch => "branch",
            Item::Forge => "forge",
            Item::Disk => "disk",
            Item::Awake => "awake",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Item::Daemon => "État du démon",
            Item::Resources => "Ressources",
            Item::Branch => "Branche",
            Item::Forge => "Hébergeur",
            Item::Disk => "Espace disque",
            Item::Awake => "Machine éveillée",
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

/// « Branche » de l'espace d'un `Workspace` : (libellé, libellé AccessKit) ; `status`, le statut lu
/// par un panneau ouvert, donne l'étape d'une opération. `None` sans `Workspace.git`.
pub(crate) fn branch_text(
    ws: &nyris_protocol::v1::Workspace,
    status: Option<&nyris_protocol::v1::GitStatus>,
) -> Option<(String, String)> {
    use crate::terminal::hyperlink::display;
    let git = ws.git.as_ref()?;
    if !git.operation.is_empty() {
        let name = match git.operation.as_str() {
            "merge" => "Fusion",
            "rebase" => "Rebase",
            "cherry_pick" => "Cherry-pick",
            "revert" => "Revert",
            "am" => "Patchs",
            _ => "Opération",
        };
        // L'étape vient du statut d'un panneau ouvert sur l'espace ; le résumé n'en a pas.
        let step = status
            .and_then(|s| s.operation.as_ref())
            .filter(|o| o.kind == git.operation && o.total > 0);
        return Some(match step {
            Some(o) => (
                format!("{name} {}/{}", o.step, o.total),
                format!("{name} en cours, étape {} sur {}", o.step, o.total),
            ),
            None => (name.to_owned(), format!("{name} en cours")),
        });
    }
    let name = if ws.branch.is_empty() {
        crate::source_control::header::short(&ws.head)
    } else {
        display(&ws.branch)
    };
    let (mut label, mut aria) = (name.clone(), format!("Branche {name}"));
    if git.ahead > 0 {
        label.push_str(&format!(" ↑{}", git.ahead));
        aria.push_str(&format!(", {} en avance", git.ahead));
    }
    if git.behind > 0 {
        label.push_str(&format!(" ↓{}", git.behind));
        aria.push_str(&format!(", {} en retard", git.behind));
    }
    Some((label, aria))
}

/// « Branche » de l'espace de la fenêtre de `shell` (une barre par fenêtre).
pub(crate) fn branch(shell: &Shell, cx: &App) -> Option<(String, String)> {
    let space = shell.current_space(cx);
    let link = Link::global(cx)?;
    let projects = link.read(cx).projects.read(cx);
    let ws = projects
        .snapshot()?
        .workspaces
        .iter()
        .find(|w| w.id == space)?;
    let model = crate::source_control::model_of(&space, cx);
    branch_text(ws, model.as_ref().and_then(|m| m.read(cx).status.as_ref()))
}

/// Gravité de l'élément « Hébergeur » : avertissement (jaune `warning`, jamais l'ambre de l'accent)
/// ou grave (rouge).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    Warn,
    Bad,
}

/// « GitHub : hors ligne », « GitHub : 8 % du budget »… et sa gravité ; `None` (masqué) quand tout
/// va bien (état `ok` ou pas encore connu, budget `ok`). `percent` : budget restant lu par le dernier
/// `ForgeStatus` (le dialogue « Hébergeurs », sur un clic) ; sans lui, le palier de `ForgeRef.budget`.
/// Seuils d'Orca (`github-rate-limit-display.tsx`) : `low` sous 25 %, `critical` sous 10 %.
pub(crate) fn forge_text(
    f: &nyris_protocol::v1::ForgeRef,
    percent: Option<u32>,
) -> Option<(String, Level)> {
    let name = crate::review::provider_name(&f.provider)?;
    let cli = if f.provider == "gitlab" { "glab" } else { "gh" };
    let (what, level) = match f.state.as_str() {
        "offline" => ("hors ligne".to_owned(), Level::Bad),
        "rate_limited" => ("quota épuisé".to_owned(), Level::Bad),
        "error" => ("erreur".to_owned(), Level::Bad),
        "unauthenticated" => ("non connecté".to_owned(), Level::Warn),
        "cli_missing" => (format!("{cli} introuvable"), Level::Warn),
        "git_trust_required" => ("dépôt à approuver".to_owned(), Level::Warn),
        "ok" | "" => {
            let level = match f.budget.as_str() {
                "low" => Level::Warn,
                "critical" => Level::Bad,
                _ => return None,
            };
            let what = match (percent, level) {
                (Some(p), _) => format!("{p} % du budget"),
                (None, Level::Warn) => "budget bas".to_owned(),
                (None, Level::Bad) => "budget presque épuisé".to_owned(),
            };
            (what, level)
        }
        _ => return None,
    };
    Some((format!("{name} : {what}"), level))
}

/// « Hébergeur » de la fenêtre de `shell` : le projet de son espace, son texte et sa gravité ; `None`
/// sans hébergeur, démon sans `forge.v1`, ou tout va bien.
pub(crate) fn forge(shell: &Shell, cx: &App) -> Option<(String, String, Level)> {
    if !crate::review::supported(cx) {
        return None;
    }
    let (project, f) = crate::review::forge_of(&shell.current_space(cx), cx)?;
    let percent = crate::review::hosts::budget_percent(&f.host, cx);
    let (text, level) = forge_text(&f, percent)?;
    Some((project, text, level))
}

/// « Espaces : 12,4 Go », somme des tailles mesurées des espaces ; rien de mesuré : `None`.
pub(crate) fn disk(cx: &App) -> Option<String> {
    let link = crate::daemon_link::Link::global(cx)?;
    let projects = link.read(cx).projects.read(cx);
    crate::space::disk_text(projects.snapshot()?)
}

/// Libellé lu et infobulle de « Éveillé ».
pub(crate) const AWAKE_LABEL: &str = "Machine gardée éveillée tant que des agents travaillent";

/// `caffeinate` tient la machine éveillée (J6c, `AwakeChanged`).
pub(crate) fn awake(cx: &App) -> bool {
    crate::agent_badge::AgentStates::global(cx).is_some_and(|m| m.read(cx).attention().held)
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
/// « Branche » de même, sans `Workspace.git` (espace dossier, git inconnu).
fn available(entry: Entry, shell: &Shell, cx: &App) -> bool {
    match entry {
        Entry::Toggle(Item::Resources) => resources(shell, cx).is_some(),
        Entry::Toggle(Item::Branch) => branch(shell, cx).is_some(),
        Entry::Toggle(Item::Forge) => {
            crate::review::supported(cx)
                && crate::review::forge_of(&shell.current_space(cx), cx).is_some()
        }
        Entry::Toggle(Item::Disk) => disk(cx).is_some(),
        Entry::Toggle(Item::Awake) => awake(cx),
        _ => true,
    }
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
    if prefs.shows(Item::Branch)
        && let Some((label, aria)) = branch(shell, cx)
    {
        bar = bar.left(
            Button::new("status-branch")
                .label(label)
                .accessibility_label(aria)
                .ghost()
                .xsmall()
                .flex_shrink_0()
                .debug_selector(|| "status-branch".into())
                .on_click(cx.listener(|shell, _, window, cx| {
                    if let Some(bar) = shell.right_bar.clone() {
                        bar.update(cx, |b, cx| {
                            b.show(crate::right_bar::Panel::Changes, window, cx)
                        });
                    }
                })),
        );
    }
    if prefs.shows(Item::Forge)
        && let Some((project, text, level)) = forge(shell, cx)
    {
        let space = shell.current_space(cx);
        let theme = cx.theme();
        let color = match level {
            Level::Warn => theme.warning,
            Level::Bad => theme.danger,
        };
        bar = bar.left(
            Button::new("status-forge")
                .child(
                    h_flex()
                        .gap_1()
                        .child(div().text_color(color).child("●"))
                        .child(text.clone()),
                )
                .accessibility_label(format!("{text} : voir les hébergeurs"))
                .ghost()
                .xsmall()
                .flex_shrink_0()
                .debug_selector(|| "status-forge".into())
                .on_click(move |_, window, cx| {
                    crate::review::hosts::open(&project, &space, window, cx)
                }),
        );
    }
    if prefs.shows(Item::Forge) && crate::review::old_daemon(cx) {
        bar = bar.left(
            div()
                .id("status-forge-old")
                .debug_selector(|| "status-forge-old".into())
                .whitespace_nowrap()
                .text_color(cx.theme().muted_foreground)
                .child(crate::review::OLD_DAEMON),
        );
    }
    if prefs.shows(Item::Disk)
        && let Some(label) = disk(cx)
    {
        bar = bar.right(
            Button::new("status-disk")
                .label(label.clone())
                .accessibility_label(format!("{label}, ouvrir Espace disque"))
                .ghost()
                .xsmall()
                .flex_shrink_0()
                .debug_selector(|| "status-disk".into())
                .on_click(
                    cx.listener(|shell, _, window, cx| crate::space::open_space(shell, window, cx)),
                ),
        );
    }
    if prefs.shows(Item::Awake) && awake(cx) {
        bar = bar.right(
            div()
                .id("status-awake")
                .debug_selector(|| "status-awake".into())
                .role(Role::Status)
                .aria_label(AWAKE_LABEL)
                .whitespace_nowrap()
                .tooltip(|window, cx| Tooltip::new(AWAKE_LABEL).build(window, cx))
                .child("Éveillé"),
        );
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

    use gpui::{Modifiers, TestAppContext};
    use nyris_protocol::v1;

    use crate::daemon_link::tests::{Fake, until};
    use crate::source_control::tests::{git_fake, set_snapshot};
    use crate::windows::tests::{Win, first, frame, launched, new_win, show};

    /// `lab` sur `main` (↑2 ↓1, amont `origin/main`), `api` sur `develop` (↓3).
    fn branches(fake: &Fake) {
        set_snapshot(fake, |snap| {
            for w in &mut snap.workspaces {
                let (branch, ahead, behind) = match w.id.as_str() {
                    "lab" => ("main", 2, 1),
                    "api" => ("develop", 0, 3),
                    _ => continue,
                };
                w.branch = branch.into();
                w.git = Some(v1::GitSummary {
                    upstream: format!("origin/{branch}"),
                    ahead,
                    behind,
                    ..Default::default()
                });
            }
        });
    }

    fn label(cx: &mut TestAppContext, win: &Win) -> Option<String> {
        win.2.read_with(cx, |s, cx| branch(s, cx).map(|(l, _)| l))
    }

    /// `main ↑2 ↓1`, dit « Branche main, 2 en avance, 1 en retard » ; une opération en cours : sa
    /// pastille ; un clic ouvre « Modifications » de la fenêtre.
    #[gpui::test]
    fn branch_item_label_and_click(cx: &mut TestAppContext) {
        let ws = v1::Workspace {
            branch: "main".into(),
            git: Some(v1::GitSummary {
                ahead: 2,
                behind: 1,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            branch_text(&ws, None),
            Some((
                "main ↑2 ↓1".to_owned(),
                "Branche main, 2 en avance, 1 en retard".to_owned()
            ))
        );
        let rebase = v1::Workspace {
            git: Some(v1::GitSummary {
                operation: "rebase".into(),
                ..Default::default()
            }),
            ..ws.clone()
        };
        let status = v1::GitStatus {
            operation: Some(v1::GitOperationState {
                kind: "rebase".into(),
                step: 3,
                total: 7,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            branch_text(&rebase, Some(&status))
                .map(|(l, _)| l)
                .as_deref(),
            Some("Rebase 3/7")
        );
        assert_eq!(
            branch_text(&rebase, None).map(|(l, _)| l).as_deref(),
            Some("Rebase")
        );
        let detached = v1::Workspace {
            branch: String::new(),
            detached: true,
            head: "a1b2c3d4e5".into(),
            ..ws.clone()
        };
        assert_eq!(
            branch_text(&detached, None).map(|(l, _)| l).as_deref(),
            Some("a1b2c3d ↑2 ↓1")
        );
        assert_eq!(branch_text(&v1::Workspace::default(), None), None);

        let fake = git_fake(cx);
        branches(&fake);
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        let mut vcx = frame(cx, win.1);
        assert_eq!(label(cx, &win).as_deref(), Some("main ↑2 ↓1"));
        let b = vcx.debug_bounds("status-branch").expect("élément peint");
        vcx.simulate_click(b.center(), Modifiers::none());
        vcx.run_until_parked();
        let open = win.2.read_with(cx, |s, cx| {
            s.right_bar.as_ref().map(|b| {
                let b = b.read(cx);
                (b.open, b.panel)
            })
        });
        assert_eq!(open, Some((true, crate::right_bar::Panel::Changes)));
    }

    /// « Espaces : 2 Go », somme des tailles connues ; aucune mesurée : masqué ; un clic ouvre la vue.
    #[gpui::test]
    fn disk_item_sums_and_hides(cx: &mut TestAppContext) {
        let fake = Fake::with(
            cx,
            &crate::space::tests::CAPS,
            &[],
            vec![crate::daemon_link::tests::in_space("l1", "lab")],
        );
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        assert_eq!(cx.update(|cx| disk(cx)), None);
        assert!(frame(cx, win.1).debug_bounds("status-disk").is_none());
        let projects = link.read_with(cx, |l, _| l.projects.clone());
        projects.update(cx, |m, cx| {
            let mut snap = m.snapshot().cloned().unwrap();
            for w in &mut snap.workspaces {
                if w.id == "lab" || w.id == "w2" {
                    w.disk_bytes = Some(1 << 30);
                }
            }
            m.set_snapshot(snap, cx)
        });
        assert_eq!(cx.update(|cx| disk(cx)).unwrap(), "Espaces : ≥ 2 Go");
        let mut vcx = frame(cx, win.1);
        let b = vcx.debug_bounds("status-disk").unwrap();
        vcx.simulate_click(b.center(), Modifiers::none());
        until(cx, "vue ouverte", |cx| {
            frame(cx, win.1);
            win.2.read_with(cx, |s, cx| {
                let doc = s.workspace.as_ref().unwrap().read(cx).doc.read(cx);
                doc.doc.as_ref().is_some_and(|d| {
                    d.tabs.iter().any(|t| {
                        t.tree
                            .leaf_ids()
                            .iter()
                            .any(|l| t.tree.view_kind(l) == Some("space"))
                    })
                })
            })
        });
    }

    /// « Éveillé » seulement quand le démon tient la machine éveillée (`AwakeChanged`) ; masqué par
    /// `status_bar.hidden: ["awake"]`.
    #[gpui::test]
    fn awake_item_only_when_held(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        assert!(frame(cx, win.1).debug_bounds("status-awake").is_none());
        let agents = link.read_with(cx, |l, _| l.agents.clone());
        let held = v1::Event {
            kind: Some(v1::event::Kind::AwakeChanged(v1::AwakeChanged {
                held: true,
            })),
        };
        agents.update(cx, |m, cx| m.on_event(&held, cx));
        assert!(frame(cx, win.1).debug_bounds("status-awake").is_some());
        assert_eq!(Item::Awake.label(), "Machine éveillée");
        cx.update(|cx| {
            set_prefs(
                Prefs {
                    visible: true,
                    hidden: vec!["awake".into()],
                },
                cx,
            )
        });
        assert!(frame(cx, win.1).debug_bounds("status-awake").is_none());
    }

    /// Menu de la barre : « Branche » décoché, l'élément disparaît.
    #[gpui::test]
    fn branch_item_hideable(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        branches(&fake);
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        let mut vcx = frame(cx, win.1);
        assert!(vcx.debug_bounds("status-branch").is_some());
        let at = vcx.debug_bounds("status-bar").unwrap().center();
        vcx.simulate_mouse_down(at, gpui::MouseButton::Right, Modifiers::none());
        vcx.simulate_mouse_up(at, gpui::MouseButton::Right, Modifiers::none());
        let mut vcx = frame(cx, win.1);
        let item = vcx
            .debug_bounds("status-menu-branch")
            .expect("entrée « Branche »")
            .center();
        vcx.simulate_click(item, Modifiers::none());
        let mut vcx = frame(cx, win.1);
        assert!(!cx.update(|cx| prefs(cx)).shows(Item::Branch));
        assert!(vcx.debug_bounds("status-branch").is_none());
    }

    /// Espace sans `Workspace.git` (dossier, git inconnu) : entrée indisponible, rien de peint.
    #[gpui::test]
    fn branch_item_unavailable_without_git(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        branches(&fake);
        set_snapshot(&fake, |snap| {
            let api = snap.workspaces.iter_mut().find(|w| w.id == "api").unwrap();
            api.git = None;
        });
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        let entry = Entry::Toggle(Item::Branch);
        show(cx, &win, "lab");
        assert!(win.2.read_with(cx, |s, cx| available(entry, s, cx)));
        show(cx, &win, "api");
        let mut vcx = frame(cx, win.1);
        assert!(!win.2.read_with(cx, |s, cx| available(entry, s, cx)));
        assert!(vcx.debug_bounds("status-branch").is_none());
    }

    fn forge_ref(provider: &str, state: &str, budget: &str) -> v1::ForgeRef {
        v1::ForgeRef {
            provider: provider.into(),
            host: "github.com".into(),
            state: state.into(),
            budget: budget.into(),
            ..Default::default()
        }
    }

    /// Hors ligne et paliers du budget : texte et gravité ; le pourcentage lu par `ForgeStatus`
    /// passe avant le palier.
    #[test]
    fn forge_item_levels() {
        let text = |p: &str, s: &str, b: &str, pc| forge_text(&forge_ref(p, s, b), pc);
        let bad = |t: &str| Some((t.to_owned(), Level::Bad));
        let warn = |t: &str| Some((t.to_owned(), Level::Warn));
        assert_eq!(
            text("github", "offline", "ok", None),
            bad("GitHub : hors ligne")
        );
        assert_eq!(
            text("gitlab", "offline", "ok", None),
            bad("GitLab : hors ligne")
        );
        assert_eq!(
            text("github", "ok", "low", None),
            warn("GitHub : budget bas")
        );
        assert_eq!(
            text("github", "ok", "low", Some(18)),
            warn("GitHub : 18 % du budget")
        );
        assert_eq!(
            text("github", "ok", "critical", Some(8)),
            bad("GitHub : 8 % du budget")
        );
        assert_eq!(
            text("github", "ok", "critical", None),
            bad("GitHub : budget presque épuisé")
        );
        assert_eq!(
            text("github", "rate_limited", "ok", None),
            bad("GitHub : quota épuisé")
        );
        assert_eq!(
            text("gitlab", "cli_missing", "ok", None),
            warn("GitLab : glab introuvable")
        );
        assert_eq!(
            text("github", "unauthenticated", "ok", None),
            warn("GitHub : non connecté")
        );
        assert_eq!(
            text("github", "git_trust_required", "ok", None),
            warn("GitHub : dépôt à approuver")
        );
        assert_eq!(text("bitbucket", "offline", "ok", None), None);
    }

    /// État `ok` (ou pas encore connu) et budget `ok` : rien de peint.
    #[gpui::test]
    fn forge_item_hidden_when_ok(cx: &mut TestAppContext) {
        assert_eq!(forge_text(&forge_ref("github", "ok", "ok"), Some(90)), None);
        assert_eq!(forge_text(&forge_ref("github", "", ""), None), None);
        let fake = crate::review::tests::forge_fake(cx, "ok", "offline");
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        let mut vcx = frame(cx, win.1);
        assert!(vcx.debug_bounds("status-forge").is_none(), "tout va bien");
        show(cx, &win, "api");
        let mut vcx = frame(cx, win.1);
        assert!(
            vcx.debug_bounds("status-forge").is_some(),
            "GitLab hors ligne"
        );
    }

    fn forge_label(cx: &mut TestAppContext, win: &Win) -> Option<String> {
        win.2.read_with(cx, |s, cx| forge(s, cx).map(|(_, t, _)| t))
    }

    /// Deux fenêtres, deux projets : chacune le libellé de l'hébergeur de son espace.
    #[gpui::test]
    fn forge_item_per_window(cx: &mut TestAppContext) {
        let fake = crate::review::tests::forge_fake(cx, "ok/low", "offline");
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let b = new_win(cx, &link);
        show(cx, &b, "api");
        until(cx, "libellés", |cx| forge_label(cx, &b).is_some());
        assert_eq!(forge_label(cx, &a).as_deref(), Some("GitHub : budget bas"));
        assert_eq!(forge_label(cx, &b).as_deref(), Some("GitLab : hors ligne"));
    }

    /// Deux fenêtres sur deux espaces : chacune sa branche.
    #[gpui::test]
    fn branch_item_per_window(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        branches(&fake);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let b = new_win(cx, &link);
        show(cx, &b, "api");
        until(cx, "branches", |cx| label(cx, &b).is_some());
        assert_eq!(label(cx, &a).as_deref(), Some("main ↑2 ↓1"));
        assert_eq!(label(cx, &b).as_deref(), Some("develop ↓3"));
    }
}
