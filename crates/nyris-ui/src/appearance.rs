//! Choix clair / sombre / système et suivi de l'apparence de l'OS.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Global, Window, WindowAppearance};
use serde::{Deserialize, Serialize};

/// Réglage de thème de l'utilisateur.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

/// Choix courant, lu à chaque changement d'apparence de l'OS.
struct CurrentChoice(ThemeChoice);

impl Global for CurrentChoice {}

/// Mode à appliquer pour un choix et une apparence de l'OS (`Vibrant*` = leur base).
pub fn mode_for(choice: ThemeChoice, appearance: WindowAppearance) -> ThemeMode {
    match choice {
        ThemeChoice::System => appearance.into(),
        ThemeChoice::Light => ThemeMode::Light,
        ThemeChoice::Dark => ThemeMode::Dark,
    }
}

/// Applique le mode du choix courant. L'apparence de la fenêtre est préférée à celle de l'app
/// (plus fiable sous Linux, voir `Theme::sync_system_appearance`).
fn apply(window: Option<&mut Window>, cx: &mut App) {
    let appearance = window
        .as_ref()
        .map(|window| window.appearance())
        .unwrap_or_else(|| cx.window_appearance());
    let mode = mode_for(cx.global::<CurrentChoice>().0, appearance);
    Theme::change(mode, window, cx);
}

/// Mémorise le choix et applique le mode qui en découle.
pub fn set_theme_choice(choice: ThemeChoice, window: Option<&mut Window>, cx: &mut App) {
    cx.set_global(CurrentChoice(choice));
    apply(window, cx);
}

/// Abonne `window` aux changements d'apparence de l'OS ; ne bascule que si le choix est `System`.
pub fn follow_system_appearance(window: &mut Window, cx: &mut App) {
    let on_change = |window: &mut Window, cx: &mut App| {
        if cx.global::<CurrentChoice>().0 == ThemeChoice::System {
            apply(Some(window), cx);
        }
    };
    on_change(window, cx);
    window.observe_window_appearance(on_change).detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_for_table() {
        use ThemeChoice::*;
        assert_eq!(mode_for(System, WindowAppearance::Dark), ThemeMode::Dark);
        assert_eq!(
            mode_for(System, WindowAppearance::VibrantLight),
            ThemeMode::Light
        );
        assert_eq!(mode_for(Light, WindowAppearance::Dark), ThemeMode::Light);
        assert_eq!(mode_for(Dark, WindowAppearance::Light), ThemeMode::Dark);
    }

    #[test]
    fn theme_choice_serde() {
        for (text, choice) in [
            ("\"system\"", ThemeChoice::System),
            ("\"light\"", ThemeChoice::Light),
            ("\"dark\"", ThemeChoice::Dark),
        ] {
            assert_eq!(serde_json::from_str::<ThemeChoice>(text).unwrap(), choice);
            assert_eq!(serde_json::to_string(&choice).unwrap(), text);
        }
        assert!(serde_json::from_str::<ThemeChoice>("\"blue\"").is_err());
    }
}
