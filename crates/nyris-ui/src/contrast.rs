//! Contraste WCAG 2.x entre deux couleurs sRGB, pour vérifier les thèmes.

/// Lit `#rgb`, `#rrggbb` ou `#rrggbbaa`. L'alpha n'est accepté que s'il vaut `ff` : un contraste
/// n'a pas de sens sur une couleur translucide (pour un fond translucide, voir [`blend`]).
pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    parse_hex_alpha(s).and_then(|(rgb, alpha)| (alpha == 0xff).then_some(rgb))
}

/// Comme [`parse_hex`], mais rend aussi l'alpha (`ff` si la forme n'en a pas).
pub fn parse_hex_alpha(s: &str) -> Option<([u8; 3], u8)> {
    let hex = s.strip_prefix('#')?;
    // Vérifié avant `from_str_radix`, qui accepte un `+` en tête, et avant de découper la chaîne.
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let pair = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    let digit = |i: usize| u8::from_str_radix(&hex[i..=i], 16).ok().map(|d| d * 17);
    match hex.len() {
        3 => Some(([digit(0)?, digit(1)?, digit(2)?], 0xff)),
        6 => Some(([pair(0)?, pair(2)?, pair(4)?], 0xff)),
        8 => Some(([pair(0)?, pair(2)?, pair(4)?], pair(6)?)),
        _ => None,
    }
}

/// Compose une couleur translucide `(rgb, alpha)` sur un fond opaque, canal par canal en sRGB
/// (comme le fait gpui à l'affichage).
pub fn blend((fg, alpha): ([u8; 3], u8), bg: [u8; 3]) -> [u8; 3] {
    let mix = |f: u8, b: u8| {
        let (f, b, a) = (u32::from(f), u32::from(b), u32::from(alpha));
        ((f * a + b * (255 - a) + 127) / 255) as u8
    };
    [mix(fg[0], bg[0]), mix(fg[1], bg[1]), mix(fg[2], bg[2])]
}

/// Rapport de contraste WCAG 2.x entre deux couleurs : de 1.0 (identiques) à 21.0 (noir sur blanc).
pub fn ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Luminance relative d'une couleur sRGB (WCAG 2.x).
pub fn luminance([r, g, b]: [u8; 3]) -> f32 {
    let linear = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// Éclaircit ou assombrit `fg` (mélange vers le blanc ou le noir) juste assez pour atteindre le rapport
/// `min` sur `bg`. Sens tenté d'abord : celui qui éloigne `fg` de `bg` ; s'il ne suffit pas, l'autre ;
/// si aucun ne suffit, l'extrême le plus contrasté. `min <= 1` (ou déjà atteint) : `fg` inchangé.
pub fn ensure_contrast(fg: [u8; 3], bg: [u8; 3], min: f32) -> [u8; 3] {
    if min <= 1.0 || ratio(fg, bg) >= min {
        return fg;
    }
    const WHITE: [u8; 3] = [0xff; 3];
    const BLACK: [u8; 3] = [0; 3];
    let lighter_first = luminance(fg) >= luminance(bg);
    let order = if lighter_first {
        [WHITE, BLACK]
    } else {
        [BLACK, WHITE]
    };
    for target in order {
        if ratio(target, bg) < min {
            continue;
        }
        // Plus petite part de `target` qui atteint le rapport (recherche dichotomique sur 0–255).
        let (mut lo, mut hi) = (0u8, 255u8);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if ratio(blend((target, mid), fg), bg) >= min {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        return blend((target, lo), fg);
    }
    if ratio(WHITE, bg) >= ratio(BLACK, bg) {
        WHITE
    } else {
        BLACK
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ATELIER_THEMES, DARK_THEME, LIGHT_THEME};
    use gpui_kit::component::theme::{ThemeConfigColors, ThemeSet, try_parse_color};
    use serde_json::Value;
    use std::collections::BTreeSet;

    /// (clé du texte, clé du fond, ratio minimal). Une clé absente fait échouer le test. Le texte
    /// doit être opaque ; un fond translucide est composé sur `background`.
    const PAIRS: &[(&str, &str, f32)] = &[
        ("foreground", "background", 4.5),
        ("foreground", "sidebar.background", 4.5),
        ("foreground", "title_bar.background", 4.5),
        ("foreground", "list.hover.background", 4.5),
        ("muted.foreground", "background", 4.5),
        ("muted.foreground", "sidebar.background", 4.5),
        // Surfaces où les composants posent du texte atténué : popover (descriptions de menu et de
        // palette), `muted` (badge de raccourci), survol et ligne sélectionnée (fond translucide).
        ("muted.foreground", "popover.background", 4.5),
        ("muted.foreground", "muted.background", 4.5),
        ("muted.foreground", "accent.background", 4.5),
        ("muted.foreground", "list.hover.background", 4.5),
        ("muted.foreground", "list.active.background", 4.5),
        ("sidebar.foreground", "sidebar.background", 4.5),
        (
            "sidebar.accent.foreground",
            "sidebar.accent.background",
            4.5,
        ),
        // Bouton principal pressé (J5e, report : 4,24:1 en sombre).
        ("primary.foreground", "primary.active.background", 4.5),
        ("tab.foreground", "tab_bar.background", 4.5),
        ("tab.active.foreground", "tab.active.background", 4.5),
        // Onglet survolé (J4b).
        ("tab.foreground", "list.hover.background", 4.5),
        // Pastille non lue (ambre, `ring`), sur la barre et sur l'onglet actif : élément graphique.
        ("ring", "tab_bar.background", 3.0),
        ("ring", "tab.active.background", 3.0),
        // L'ambre sert de texte (liens, statut « travaille ») : il doit passer sur le fond et le panneau.
        ("ring", "background", 4.5),
        ("ring", "sidebar.background", 4.5),
        ("ring", "list.active.background", 4.5),
        // `primary`, neutre : case cochée, interrupteur, bouton principal (élément graphique).
        ("primary.background", "background", 3.0),
        ("primary.background", "popover.background", 3.0),
        // Pouce de l'interrupteur activé, posé sur `primary`.
        ("switch.thumb.background", "primary.background", 3.0),
        ("primary.foreground", "primary.background", 4.5),
        ("danger.background", "sidebar.background", 4.5),
        ("danger.background", "list.active.background", 4.5),
        ("danger.foreground", "danger.background", 4.5),
        ("success.background", "sidebar.background", 4.5),
        ("success.foreground", "success.background", 4.5),
        ("warning.background", "sidebar.background", 4.5),
        ("warning.foreground", "warning.background", 4.5),
        // Anneau de focus : élément graphique, 3.0 suffit.
        ("ring", "background", 3.0),
        // Focus dans la barre d'onglets, sur un séparateur, dans le bandeau du panneau agrandi.
        ("ring", "tab_bar.background", 3.0),
        ("ring", "title_bar.background", 3.0),
        ("popover.foreground", "popover.background", 4.5),
    ];

    fn themes() -> Vec<Value> {
        let set: Value = serde_json::from_str(ATELIER_THEMES).expect("atelier.json est du JSON");
        set["themes"]
            .as_array()
            .expect("`themes` est un tableau")
            .clone()
    }

    fn theme(name: &str) -> Value {
        themes()
            .into_iter()
            .find(|t| t["name"] == name)
            .unwrap_or_else(|| panic!("thème « {name} » absent d'atelier.json"))
    }

    #[test]
    fn ratio_known_values() {
        assert!((ratio([0, 0, 0], [255, 255, 255]) - 21.0).abs() < 0.01);
        let x = [0x0e, 0x0f, 0x11];
        assert_eq!(ratio(x, x), 1.0);
        let y = [0xe0, 0xa4, 0x58];
        assert_eq!(ratio(x, y), ratio(y, x));
        // Valeur de référence intermédiaire : #767676 sur blanc, le gris le plus clair qui passe AA.
        assert!((ratio([0x76; 3], [255; 3]) - 4.54).abs() < 0.01);
    }

    #[test]
    fn blend_composites_over_background() {
        let (white, black) = ([255; 3], [0; 3]);
        assert_eq!(blend((white, 0xff), black), white);
        assert_eq!(blend((white, 0x00), black), black);
        assert_eq!(blend((white, 0x80), black), [128; 3]);
        // Exemple chiffré : ambre à 15 % sur le fond sombre.
        assert_eq!(
            blend(([0xe0, 0xa4, 0x58], 0x26), [0x0e, 0x0f, 0x11]),
            [0x2d, 0x25, 0x1c]
        );
        assert_eq!(
            parse_hex_alpha("#e0a45826"),
            Some(([0xe0, 0xa4, 0x58], 0x26))
        );
        assert_eq!(parse_hex_alpha("#e0a458"), Some(([0xe0, 0xa4, 0x58], 0xff)));
        assert_eq!(parse_hex_alpha("#e0a4582"), None);
    }

    #[test]
    fn parse_hex_forms() {
        assert_eq!(parse_hex("#fff"), Some([255, 255, 255]));
        assert_eq!(parse_hex("#0e0f11"), Some([0x0e, 0x0f, 0x11]));
        assert_eq!(parse_hex("#0e0f11ff"), Some([0x0e, 0x0f, 0x11]));
        for bad in [
            "#0e0f1180",
            "0e0f11",
            "#zzz",
            "#+f+f+f",
            "#é0f11",
            "#",
            "#0e0f1",
        ] {
            assert_eq!(parse_hex(bad), None, "{bad}");
        }
    }

    #[test]
    fn atelier_meets_wcag_aa() {
        let mut failures = Vec::new();
        for name in [DARK_THEME, LIGHT_THEME] {
            let colors = &theme(name)["colors"];
            let Some(base) = colors["background"].as_str().and_then(parse_hex) else {
                failures.push(format!("{name} : `background` absent ou translucide"));
                continue;
            };
            let text = |key: &str| {
                colors[key]
                    .as_str()
                    .and_then(|c| parse_hex(c).map(|rgb| (c.to_owned(), rgb)))
            };
            let surface = |key: &str| {
                colors[key].as_str().and_then(|c| {
                    parse_hex_alpha(c).map(|color| (c.to_owned(), blend(color, base)))
                })
            };
            for &(fg_key, bg_key, min) in PAIRS {
                let (Some((fg, fg_rgb)), Some((bg, bg_rgb))) = (text(fg_key), surface(bg_key))
                else {
                    failures.push(format!(
                        "{name} : clé absente ou couleur illisible ({fg_key} sur {bg_key})"
                    ));
                    continue;
                };
                let r = ratio(fg_rgb, bg_rgb);
                if r < min {
                    failures.push(format!(
                        "{name} : {fg_key} {fg} sur {bg_key} {bg} (= {bg_rgb:02x?}) = {r:.2} (minimum {min})"
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "contrastes insuffisants :\n{}",
            failures.join("\n")
        );
    }

    /// L'ambre est réservé au focus et au non-lu (spec J4 §5.9) : l'aperçu de dépôt, sans son
    /// alpha, n'est ni `ring` ni `primary.background`, dans les deux thèmes.
    #[test]
    fn drop_target_is_not_amber() {
        for name in [DARK_THEME, LIGHT_THEME] {
            let colors = &theme(name)["colors"];
            let rgb_of = |key: &str| {
                let c = colors[key].as_str().and_then(parse_hex_alpha);
                c.unwrap_or_else(|| panic!("{name} : {key} absent ou illisible"))
                    .0
            };
            let drop = rgb_of("drop_target.background");
            for amber in ["ring", "primary.background"] {
                assert_ne!(
                    drop,
                    rgb_of(amber),
                    "{name} : drop_target.background = {amber}"
                );
            }
        }
    }

    /// Une case cochée et un interrupteur activé se peignent en `primary` (gpui-component) : neutre, jamais
    /// l'ambre (`ring`), réservé au focus, au non-lu, au setup en cours et au trait de dépôt.
    #[test]
    fn checked_state_is_not_amber() {
        for name in [DARK_THEME, LIGHT_THEME] {
            let colors = &theme(name)["colors"];
            let rgb_of = |key: &str| colors[key].as_str().and_then(parse_hex_alpha).unwrap().0;
            for key in [
                "primary.background",
                "primary.hover.background",
                "primary.active.background",
            ] {
                assert_ne!(rgb_of(key), rgb_of("ring"), "{name} : {key} ambre");
            }
        }
    }

    #[test]
    fn atelier_parses_as_theme_set() {
        let set: ThemeSet = serde_json::from_str(ATELIER_THEMES).expect("ThemeSet valide");
        let names: Vec<_> = set.themes.iter().map(|t| t.name.to_string()).collect();
        assert!(names.contains(&DARK_THEME.to_owned()), "{names:?}");
        assert!(names.contains(&LIGHT_THEME.to_owned()), "{names:?}");
        for t in &set.themes {
            assert!(t.is_default, "{} doit être is_default", t.name);
            assert_eq!(t.mode.is_dark(), t.name == DARK_THEME, "{}", t.name);
            // Densité IDE (spec §5.2) : jamais la taille de 16 px ni les rayons de shadcn.
            assert_eq!(t.font_family.as_deref(), Some("Geist"), "{}", t.name);
            assert_eq!(t.font_size, Some(13.0), "{}", t.name);
            assert_eq!(
                t.mono_font_family.as_deref(),
                Some("JetBrains Mono"),
                "{}",
                t.name
            );
            assert_eq!(t.mono_font_size, Some(12.0), "{}", t.name);
            assert_eq!((t.radius, t.radius_lg), (Some(4), Some(6)), "{}", t.name);
            assert_eq!(t.shadow, Some(true), "{}", t.name);
        }
    }

    /// gpui-kit ignore en silence une clé inconnue ou une couleur illisible et retombe sur sa
    /// palette shadcn : on refuse les deux, et on exige les mêmes clés en clair et en sombre.
    #[test]
    fn atelier_keys_are_known_and_parse() {
        let known: BTreeSet<String> = serde_json::to_value(ThemeConfigColors::default())
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        let mut key_sets = Vec::new();
        for name in [DARK_THEME, LIGHT_THEME] {
            let colors = theme(name)["colors"].as_object().expect("`colors`").clone();
            for (key, value) in &colors {
                assert!(known.contains(key), "{name} : clé inconnue « {key} »");
                let text = value.as_str().unwrap_or_default();
                assert!(try_parse_color(text).is_ok(), "{name} : {key} = {value}");
            }
            key_sets.push(colors.keys().cloned().collect::<BTreeSet<_>>());
        }
        assert_eq!(key_sets[0], key_sets[1], "mêmes clés en sombre et en clair");
    }
}
