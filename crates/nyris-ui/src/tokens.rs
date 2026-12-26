//! Jetons propres à Nyris, hors des couleurs de gpui-kit, dérivés du thème courant.

use gpui_kit::component::Theme;
use gpui_kit::{App, Global, Hsla};

/// Tons d'onglet (J4a) : nom écrit, nom montré, ton sur la barre sombre, ton sur la barre claire
/// (3:1 au moins contre son fond, `tab_colors_contrast`). Les 8 premiers sont aussi les couloirs du
/// graphe (`graph_lanes`).
pub const TAB_TONES: [(&str, &str, &str, &str); 9] = [
    ("blue", "Bleu", "#5b9cf5", "#2563eb"),
    ("purple", "Violet", "#a78bfa", "#7c3aed"),
    ("pink", "Rose", "#f472b6", "#be185d"),
    ("red", "Rouge", "#f87171", "#dc2626"),
    ("orange", "Orange", "#fb923c", "#c2410c"),
    ("yellow", "Jaune", "#facc15", "#a16207"),
    ("green", "Vert", "#4ade80", "#15803d"),
    ("teal", "Sarcelle", "#2dd4bf", "#0f766e"),
    ("gray", "Gris", "#9ca3af", "#6b7280"),
];

/// Ton `hex` (`#rrggbb`) en couleur ; illisible : transparent.
pub fn hex_color(hex: &str) -> Hsla {
    crate::contrast::parse_hex(hex)
        .map(|[r, g, b]| gpui_kit::rgb(u32::from_be_bytes([0, r, g, b])).into())
        .unwrap_or_default()
}

/// Couleurs des statuts d'agents et du démon, des couloirs du graphe.
#[derive(Clone)]
pub struct NyrisTokens {
    pub agent_working: Hsla,
    pub agent_waiting: Hsla,
    pub agent_done: Hsla,
    pub agent_idle: Hsla,
    pub relaunched_bg: Hsla,
    pub relaunched_fg: Hsla,
    pub daemon_ok: Hsla,
    pub daemon_down: Hsla,
    /// Couloirs du graphe : les 8 premiers `TAB_TONES` (gris retiré), ton du mode du thème.
    pub graph_lanes: [Hsla; 8],
    /// Anneau du nœud de l'espace de la vue : le premier plan (l'ambre reste au focus, au non-lu,
    /// à la mise en place et à la ligne de dépôt).
    pub graph_head: Hsla,
}

impl Global for NyrisTokens {}

impl NyrisTokens {
    pub(crate) fn from_theme(theme: &Theme) -> Self {
        Self {
            agent_working: theme.primary,
            agent_waiting: theme.danger,
            agent_done: theme.success,
            agent_idle: theme.muted_foreground,
            relaunched_bg: theme.primary.opacity(0.15),
            relaunched_fg: theme.primary,
            daemon_ok: theme.success,
            daemon_down: theme.danger,
            graph_lanes: std::array::from_fn(|i| {
                let (.., dark, light) = TAB_TONES[i];
                hex_color(if theme.mode.is_dark() { dark } else { light })
            }),
            graph_head: theme.foreground,
        }
    }
}

/// Jetons du thème courant (posés par [`crate::init`]).
///
/// Recalculés quand les effets sont vidés, à la fin de l'`update` : une lecture dans le même
/// `update` qu'un [`crate::set_theme_choice`] voit encore les jetons précédents.
pub fn tokens(cx: &App) -> &NyrisTokens {
    cx.global::<NyrisTokens>()
}
