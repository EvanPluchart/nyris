//! Interface de Nyris : thèmes Atelier, polices, icônes, jetons et suivi de l'apparence de l'OS.

mod appearance;
mod assets;
pub mod contrast;
mod fonts;
mod tokens;

use std::path::Path;

use gpui_kit::App;
use gpui_kit::component::{Theme, ThemeRegistry};

pub use appearance::{ThemeChoice, follow_system_appearance, mode_for, set_theme_choice};
pub use assets::{MARK_PATH, NyrisAssets};
pub use tokens::{NyrisTokens, tokens};

/// Thèmes « Atelier Sombre » et « Atelier Clair », au format `ThemeSet` de gpui-kit.
pub const ATELIER_THEMES: &str = include_str!("../themes/atelier.json");
/// Nom du thème sombre dans [`ATELIER_THEMES`] (mode `dark`).
pub const DARK_THEME: &str = "Atelier Sombre";
/// Nom du thème clair dans [`ATELIER_THEMES`] (mode `light`).
pub const LIGHT_THEME: &str = "Atelier Clair";

/// Initialise l'interface : polices, gpui-kit, thèmes Atelier, thèmes utilisateur de
/// `themes_dir`, mode selon `choice` et jetons Nyris. À appeler avant toute fenêtre.
pub fn init(cx: &mut App, choice: ThemeChoice, themes_dir: &Path) {
    fonts::register(cx);
    gpui_kit::init(cx);

    ensure_atelier_registered(cx);
    // Chaque rechargement de `themes_dir` vide le registre de ce qui n'est pas un fichier :
    // y remettre Atelier, que l'observateur de gpui-kit re-sélectionne alors par son nom.
    cx.observe_global::<ThemeRegistry>(ensure_atelier_registered)
        .detach();
    let registry = ThemeRegistry::global(cx).themes();
    let (dark, light) = (registry[DARK_THEME].clone(), registry[LIGHT_THEME].clone());
    let theme = Theme::global_mut(cx);
    theme.dark_theme = dark;
    theme.light_theme = light;

    if let Err(err) = ThemeRegistry::watch_dir(themes_dir.to_path_buf(), cx, |_| {}) {
        tracing::error!(
            "thèmes utilisateur ignorés ({}) : {err:#}",
            themes_dir.display()
        );
    }

    set_theme_choice(choice, None, cx);

    cx.set_global(NyrisTokens::from_theme(Theme::global(cx)));
    cx.observe_global::<Theme>(|cx| cx.set_global(NyrisTokens::from_theme(Theme::global(cx))))
        .detach();
}

fn ensure_atelier_registered(cx: &mut App) {
    let themes = ThemeRegistry::global(cx).themes();
    // `load_themes_from_str` saute les noms déjà présents : la garde évite seulement la boucle.
    if themes.contains_key(DARK_THEME) && themes.contains_key(LIGHT_THEME) {
        return;
    }
    ThemeRegistry::global_mut(cx)
        .load_themes_from_str(ATELIER_THEMES)
        .expect("atelier.json est valide (testé dans contrast.rs)");
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use gpui_kit::Rgba;
    use gpui_kit::component::ActiveTheme as _;

    fn rgb_u8(color: gpui_kit::Hsla) -> [u8; 4] {
        let Rgba { r, g, b, a } = color.to_rgb();
        [r, g, b, a].map(|c| (c * 255.).round() as u8)
    }

    /// Couleur `key` du thème `name` dans `atelier.json`, en octets RGBA.
    fn atelier_color(name: &str, key: &str) -> [u8; 4] {
        let set: serde_json::Value = serde_json::from_str(ATELIER_THEMES).unwrap();
        let theme = set["themes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap();
        let hex = theme["colors"][key].as_str().unwrap();
        let (rgb, alpha) = contrast::parse_hex_alpha(hex).unwrap();
        [rgb[0], rgb[1], rgb[2], alpha]
    }

    /// `init`, puis exécute la tâche de `watch_dir` (premier chargement de `themes_dir`).
    fn init_and_settle(cx: &mut TestAppContext, choice: ThemeChoice, themes_dir: &Path) {
        // Le watcher FSEvents réveille la tâche de `watch_dir` depuis son propre thread, ce que
        // l'ordonnanceur déterministe refuse par défaut : l'autoriser, comme pour toute E/S réelle.
        cx.executor().allow_parking();
        cx.update(|cx| init(cx, choice, themes_dir));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn init_applies_atelier(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        init_and_settle(cx, ThemeChoice::Dark, dir.path());
        cx.update(|cx| {
            let theme = cx.theme();
            assert!(theme.mode.is_dark());
            assert_eq!(theme.theme_name().as_ref(), DARK_THEME);
            assert_eq!(rgb_u8(theme.background), [0x0e, 0x0f, 0x11, 0xff]);
            let themes = ThemeRegistry::global(cx).themes();
            assert!(themes.contains_key(DARK_THEME) && themes.contains_key(LIGHT_THEME));
            set_theme_choice(ThemeChoice::Light, None, cx);
        });
        cx.update(|cx| {
            let theme = cx.theme();
            assert!(!theme.mode.is_dark());
            assert_eq!(theme.theme_name().as_ref(), LIGHT_THEME);
            assert_eq!(
                rgb_u8(theme.background),
                atelier_color(LIGHT_THEME, "background")
            );
        });
    }

    #[gpui::test]
    fn invalid_user_theme_is_ignored(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("broken.json"), "{ \"nope\"").unwrap();
        init_and_settle(cx, ThemeChoice::Dark, dir.path());
        cx.update(|cx| {
            assert_eq!(ThemeRegistry::global(cx).failed_files().len(), 1);
            let theme = cx.theme();
            assert!(theme.mode.is_dark());
            assert_eq!(theme.theme_name().as_ref(), DARK_THEME);
            assert_eq!(
                rgb_u8(theme.background),
                atelier_color(DARK_THEME, "background")
            );
        });
    }

    #[gpui::test]
    fn tokens_follow_theme(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        init_and_settle(cx, ThemeChoice::Dark, dir.path());
        let dark = cx.update(|cx| tokens(cx).agent_working);
        assert_eq!(
            rgb_u8(dark),
            atelier_color(DARK_THEME, "primary.background")
        );
        cx.update(|cx| set_theme_choice(ThemeChoice::Light, None, cx));
        cx.update(|cx| {
            let light = tokens(cx).agent_working;
            assert_ne!(light, dark);
            assert_eq!(light, cx.theme().primary);
            assert_eq!(
                rgb_u8(light),
                atelier_color(LIGHT_THEME, "primary.background")
            );
        });
    }
}
