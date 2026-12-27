//! Interface de Nyris : thèmes Atelier, polices, icônes, jetons et suivi de l'apparence de l'OS.

mod appearance;
mod assets;
pub mod contrast;
mod fonts;
pub mod split_handle;
mod tokens;
pub mod zoom;

use std::path::Path;

use gpui_kit::component::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Global, SharedString};

pub use appearance::{ThemeChoice, follow_system_appearance, mode_for, set_theme_choice};
pub use assets::{MARK_PATH, NyrisAssets};
pub use tokens::{MARKER_ALPHA, NyrisTokens, TAB_TONES, hex_color, tokens};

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
    // Textes du kit en français (libellés d'accessibilité du diff : « ajoutée », « supprimée »).
    gpui_kit::component::set_locale("fr");

    let registry = ThemeRegistry::global(cx);
    cx.set_global(BuiltinDefaults {
        light: registry.default_light_theme().name.clone(),
        dark: registry.default_dark_theme().name.clone(),
    });
    ensure_atelier_registered(cx);
    select_themes(cx);
    // Chaque rechargement de `themes_dir` vide le registre de ce qui n'est pas un fichier :
    // y remettre Atelier (que l'observateur de gpui-kit re-sélectionne par son nom), puis
    // suivre un éventuel thème utilisateur `is_default` apparu entre-temps.
    cx.observe_global::<ThemeRegistry>(|cx| {
        ensure_atelier_registered(cx);
        if select_themes(cx) {
            let mode = Theme::global(cx).mode;
            Theme::change(mode, None, cx);
        }
    })
    .detach();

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
    // Un thème réappliqué réécrit sa police : le zoom de l'interface s'y réapplique.
    cx.observe_global::<Theme>(zoom::follow_theme).detach();
}

/// Noms des thèmes par défaut de gpui-kit, notés avant le chargement de `themes_dir`.
struct BuiltinDefaults {
    light: SharedString,
    dark: SharedString,
}

impl Global for BuiltinDefaults {}

/// Pour chaque mode : le thème utilisateur marqué `is_default` s'il y en a un, sinon Atelier.
/// Rend `true` si la sélection a changé.
///
/// Limite de gpui-kit : son registre ne retire jamais un défaut ; un fichier `is_default` supprimé
/// reste donc actif jusqu'au redémarrage.
fn select_themes(cx: &mut App) -> bool {
    let registry = ThemeRegistry::global(cx);
    let builtin = cx.global::<BuiltinDefaults>();
    let pick = |mode: ThemeMode, builtin: &SharedString, atelier: &str| {
        let default = &registry.default_themes()[&mode];
        let is_user =
            default.name != *builtin && default.name != DARK_THEME && default.name != LIGHT_THEME;
        if is_user {
            default.clone()
        } else {
            registry.themes()[atelier].clone()
        }
    };
    let dark = pick(ThemeMode::Dark, &builtin.dark, DARK_THEME);
    let light = pick(ThemeMode::Light, &builtin.light, LIGHT_THEME);
    let theme = Theme::global(cx);
    if theme.dark_theme.name == dark.name && theme.light_theme.name == light.name {
        return false;
    }
    let theme = Theme::global_mut(cx);
    theme.dark_theme = dark;
    theme.light_theme = light;
    true
}

fn ensure_atelier_registered(cx: &mut App) {
    let themes = ThemeRegistry::global(cx).themes();
    // `load_themes_from_str` saute les noms déjà présents : la garde évite seulement la boucle.
    if themes.contains_key(DARK_THEME) && themes.contains_key(LIGHT_THEME) {
        return;
    }
    ThemeRegistry::global_mut(cx)
        .load_themes_from_str(&with_syntax_palettes(ATELIER_THEMES))
        .expect("atelier.json est valide (testé dans contrast.rs)");
}

/// `atelier.json` sans bloc `highlight` : sans lui, `apply_config` garde la palette installée avant
/// (« Default Light » de `gpui_kit::init`), peinte alors sur le graphite. Chaque thème reçoit la
/// palette du kit de son mode, que `apply_config` installe à chaque changement de mode.
fn with_syntax_palettes(themes: &str) -> String {
    use gpui_kit::component::highlighter::HighlightTheme;
    let mut set: serde_json::Value =
        serde_json::from_str(themes).expect("atelier.json est du JSON");
    for theme in set["themes"].as_array_mut().into_iter().flatten() {
        let palette = match theme["mode"].as_str() {
            Some("dark") => HighlightTheme::default_dark(),
            _ => HighlightTheme::default_light(),
        };
        let mut style = serde_json::to_value(&palette.style).expect("palette du kit");
        let surfaces = diff_surfaces(&theme["colors"]);
        for token in style["syntax"]
            .as_object_mut()
            .into_iter()
            .flat_map(|m| m.values_mut())
        {
            let Some(color) = token.get_mut("color") else {
                continue;
            };
            let Some((mut rgb, _)) = color.as_str().and_then(contrast::parse_hex_alpha) else {
                continue;
            };
            // 4,6 : marge sur la composition en flottants de gpui (`tokens::over`).
            for bg in &surfaces {
                rgb = contrast::ensure_contrast(rgb, *bg, 4.6);
            }
            *color = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]).into();
        }
        // La syntaxe seule : fond d'éditeur, ligne active et diagnostics restent ceux d'Atelier.
        theme["highlight"] = serde_json::json!({ "syntax": style["syntax"] });
    }
    set.to_string()
}

/// Fonds sur lesquels le diff du kit pose le texte coloré : le fond, les lignes ajoutées et
/// supprimées (`success` / `danger` à 0,12), leurs mots changés (0,3 par-dessus). Couleurs illisibles
/// ignorées (`atelier.json` est vérifié dans `contrast.rs`).
fn diff_surfaces(colors: &serde_json::Value) -> Vec<[u8; 3]> {
    let rgb = |key: &str| colors[key].as_str().and_then(contrast::parse_hex);
    let Some(bg) = rgb("background") else {
        return Vec::new();
    };
    let alpha = |a: f32| (a * 255.).round() as u8;
    let mut out = vec![bg];
    for key in ["success.background", "danger.background"] {
        if let Some(c) = rgb(key) {
            let line = contrast::blend((c, alpha(0.12)), bg);
            out.extend([line, contrast::blend((c, alpha(0.3)), line)]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use gpui_kit::Rgba;
    use gpui_kit::component::ActiveTheme as _;

    pub(crate) fn rgb_u8(color: gpui_kit::Hsla) -> [u8; 4] {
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
    pub(crate) fn init_and_settle(cx: &mut TestAppContext, choice: ThemeChoice, themes_dir: &Path) {
        // Le watcher FSEvents réveille la tâche de `watch_dir` depuis son propre thread, ce que
        // l'ordonnanceur déterministe refuse par défaut : l'autoriser, comme pour toute E/S réelle.
        cx.executor().allow_parking();
        cx.update(|cx| init(cx, choice, themes_dir));
        cx.run_until_parked();
    }

    /// Couleurs de la palette syntaxique du thème courant (chaque `color` du style), en octets RGBA.
    pub(crate) fn syntax_colors(cx: &App) -> Vec<(String, [u8; 4])> {
        let style = serde_json::to_value(&cx.theme().highlight_theme.style.syntax).unwrap();
        let serde_json::Value::Object(tokens) = style else {
            panic!("palette : {style}");
        };
        tokens
            .into_iter()
            .filter_map(|(name, v)| {
                let color: gpui_kit::Hsla = serde_json::from_value(v.get("color")?.clone()).ok()?;
                Some((name, rgb_u8(color)))
            })
            .collect()
    }

    /// Seule la palette syntaxique du kit entre dans les thèmes Atelier : ni fond d'éditeur, ni
    /// ligne active, ni diagnostics.
    #[test]
    fn atelier_gets_syntax_only() {
        let set: serde_json::Value =
            serde_json::from_str(&with_syntax_palettes(ATELIER_THEMES)).unwrap();
        for theme in set["themes"].as_array().unwrap() {
            let keys: Vec<&String> = theme["highlight"].as_object().unwrap().keys().collect();
            assert_eq!(keys, ["syntax"], "{}", theme["name"]);
        }
    }

    /// Atelier Sombre (spec §5.20) : chaque couleur de la coloration syntaxique tient 4,5:1 sur le
    /// fond `#0e0f11`, y compris après un aller-retour par le mode clair.
    #[gpui::test]
    fn dark_syntax_palette_contrast(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        init_and_settle(cx, ThemeChoice::Dark, dir.path());
        cx.update(|cx| {
            set_theme_choice(ThemeChoice::Light, None, cx);
            set_theme_choice(ThemeChoice::Dark, None, cx);
        });
        cx.update(|cx| {
            let colors = syntax_colors(cx);
            assert!(colors.len() > 20, "{colors:?}");
            let bg = [0x0e, 0x0f, 0x11];
            let low: Vec<_> = colors
                .iter()
                .filter(|(_, [r, g, b, _])| crate::contrast::ratio([*r, *g, *b], bg) < 4.5)
                .collect();
            assert!(low.is_empty(), "sous 4,5:1 sur #0e0f11 : {low:?}");
        });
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
            let lanes: Vec<_> = TAB_TONES[..8].iter().map(|t| hex_color(t.2)).collect();
            assert_eq!(tokens(cx).graph_lanes.to_vec(), lanes, "tons sombres");
            // Atelier : l'ambre est au focus, au non-lu, à la mise en place, à la ligne de dépôt ;
            // le nœud de l'espace prend le premier plan.
            assert_eq!(tokens(cx).graph_head, theme.foreground);
            assert_ne!(tokens(cx).graph_head, theme.ring);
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
            let lanes: Vec<_> = TAB_TONES[..8].iter().map(|t| hex_color(t.3)).collect();
            assert_eq!(tokens(cx).graph_lanes.to_vec(), lanes, "tons clairs");
        });
    }

    #[gpui::test]
    fn user_default_theme_replaces_atelier(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("mine.json"),
            r##"{ "name": "Mine", "themes": [{ "name": "Mine Dark", "mode": "dark",
                "is_default": true, "colors": { "background": "#112233" } }] }"##,
        )
        .unwrap();
        init_and_settle(cx, ThemeChoice::Dark, dir.path());
        cx.update(|cx| {
            let theme = cx.theme();
            assert!(theme.mode.is_dark());
            assert_eq!(theme.theme_name().as_ref(), "Mine Dark");
            assert_eq!(rgb_u8(theme.background), [0x11, 0x22, 0x33, 0xff]);
            // L'autre mode n'a pas de thème utilisateur : il reste Atelier.
            assert_eq!(theme.light_theme.name.as_ref(), LIGHT_THEME);
            set_theme_choice(ThemeChoice::Light, None, cx);
        });
        cx.update(|cx| {
            let theme = cx.theme();
            assert_eq!(theme.theme_name().as_ref(), LIGHT_THEME);
            assert_eq!(
                rgb_u8(theme.background),
                atelier_color(LIGHT_THEME, "background")
            );
            let lanes: Vec<_> = TAB_TONES[..8].iter().map(|t| hex_color(t.3)).collect();
            assert_eq!(tokens(cx).graph_lanes.to_vec(), lanes, "tons clairs");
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

    /// Liens (Markdown de l'hébergeur) : couleur du texte, soulignés par le rendu ; jamais l'ambre,
    /// réservé au focus, au non lu, au setup en cours et à la ligne de dépôt.
    #[test]
    fn links_are_neutral() {
        for theme in [DARK_THEME, LIGHT_THEME] {
            let fg = atelier_color(theme, "foreground");
            for key in ["link", "link.hover", "link.active"] {
                assert_eq!(atelier_color(theme, key), fg, "{theme} {key}");
            }
        }
    }

    #[gpui::test]
    fn tokens_follow_theme(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        init_and_settle(cx, ThemeChoice::Dark, dir.path());
        let dark = cx.update(|cx| tokens(cx).agent_working);
        assert_eq!(rgb_u8(dark), atelier_color(DARK_THEME, "foreground"));
        cx.update(|cx| set_theme_choice(ThemeChoice::Light, None, cx));
        cx.update(|cx| {
            let light = tokens(cx).agent_working;
            assert_ne!(light, dark);
            assert_eq!(light, cx.theme().foreground);
            assert_eq!(rgb_u8(light), atelier_color(LIGHT_THEME, "foreground"));
        });
        // « travaille » jamais en ambre (réservé au focus et au non-lu), lisible (3:1) sur les deux fonds.
        for theme in [DARK_THEME, LIGHT_THEME] {
            let rgb = |key| {
                let [r, g, b, _] = atelier_color(theme, key);
                [r, g, b]
            };
            assert_ne!(rgb("foreground"), rgb("ring"), "{theme}");
            assert!(
                contrast::ratio(rgb("foreground"), rgb("background")) >= 3.,
                "{theme}"
            );
        }
    }
}
