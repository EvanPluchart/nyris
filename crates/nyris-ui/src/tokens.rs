//! Jetons propres à Nyris, hors des couleurs de gpui-kit, dérivés du thème courant.

use gpui_kit::component::Theme;
use gpui_kit::{App, Global, Hsla};

/// Couleurs des statuts d'agents et du démon.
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
