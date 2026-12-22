//! Cartes et en-têtes de la barre : hauteurs, retrait, couleurs de projet, marque et pastille.
//!
//! Valeurs reprises d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. ») : les 8 couleurs de
//! `src/shared/repository/appearance/repo-badge-color.ts:1-10` (remappées en tons sourds Atelier),
//! hauteurs de `default-workspace-card.json`, forme de `icon_json` de `repo-icon.ts`.

use nyris_protocol::v1;
use serde_json::Value;

pub const HEADER_HEIGHT: f32 = 26.;
pub const CARD_HEIGHT: f32 = 44.;
pub const COMPACT_HEIGHT: f32 = 28.;

/// Retrait à gauche d'une ligne de profondeur `depth`, en px.
pub fn indent(depth: usize) -> f32 {
    10. + 10. * depth as f32
}

/// Couleur d'Orca, ton sourd sur graphite, ton plus sombre sur le thème clair (lettres claires) :
/// chacun ≥ 3:1 sur le fond de barre de son thème, ses lettres ≥ 4,5:1 dessus.
const BADGES: [(&str, &str, &str); 8] = [
    ("#737373", "#9a9ea6", "#70757f"),
    ("#ef4444", "#d9827c", "#c84b43"),
    ("#f97316", "#d99a6c", "#ab622c"),
    ("#eab308", "#cdb86e", "#88742f"),
    ("#22c55e", "#8dbf95", "#498152"),
    ("#14b8a6", "#7fbcb4", "#427e77"),
    ("#8b5cf6", "#a898d8", "#7c64c4"),
    ("#ec4899", "#d48fb3", "#bb4f87"),
];

fn badge(hex: &str) -> &'static (&'static str, &'static str, &'static str) {
    BADGES
        .iter()
        .find(|b| b.0.eq_ignore_ascii_case(hex.trim()))
        .unwrap_or(&BADGES[0])
}

/// Ton de la marque sur le thème sombre ; couleur inconnue : neutre.
pub fn badge_color(hex: &str) -> &'static str {
    badge(hex).1
}

/// Ton de la marque sur le thème clair.
pub fn badge_color_light(hex: &str) -> &'static str {
    badge(hex).2
}

/// Lettres posées sur la marque.
pub fn badge_letters(light: bool) -> &'static str {
    if light { "#fffdf8" } else { "#0e0f11" }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    Emoji(String),
    Letters(String),
}

/// Emoji ou lettres de l'icône ; sinon (sans icône, image, `https:` : aucun accès réseau en J3) les
/// deux premiers caractères alphanumériques du nom, le premier en capitale.
pub fn mark(p: &v1::Project) -> Mark {
    let icon: Value = serde_json::from_str(&p.icon_json).unwrap_or_default();
    let field = |k| icon[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    match (icon["type"].as_str(), field("emoji"), field("text")) {
        (Some("emoji"), Some(e), _) => return Mark::Emoji(e.into()),
        (Some("letters"), _, Some(t)) => return Mark::Letters(t.chars().take(2).collect()),
        _ => {}
    }
    let mut chars = p.name.chars().filter(|c| c.is_alphanumeric());
    let letters = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars.next()).collect(),
        None => "?".into(),
    };
    Mark::Letters(letters)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dot {
    Live,
    Asleep,
    SetupRunning,
    SetupFailed,
}

impl Dot {
    pub fn glyph(self) -> &'static str {
        match self {
            Dot::Live => "●",
            Dot::Asleep => "○",
            Dot::SetupRunning => "◐",
            Dot::SetupFailed => "✕",
        }
    }
}

/// Setup de l'extraction d'abord, puis un terminal vivant au moins.
pub fn dot(ws: &v1::Workspace, checkout: Option<&v1::Checkout>) -> Dot {
    match checkout.map(|c| c.setup_state.as_str()) {
        Some("running") => Dot::SetupRunning,
        Some("failed") => Dot::SetupFailed,
        _ if ws.live_terminals > 0 => Dot::Live,
        _ => Dot::Asleep,
    }
}

#[cfg(test)]
mod tests {
    use nyris_ui::contrast::{parse_hex, ratio};

    use super::*;

    fn contrast(a: &str, b: &str) -> f32 {
        ratio(parse_hex(a).unwrap(), parse_hex(b).unwrap())
    }

    /// Lettres ≥ 4,5:1 sur la marque, marque ≥ 3:1 sur le fond de barre, thèmes sombre (`#121316`)
    /// et clair (`#efede8`).
    #[test]
    fn badge_colors_readable() {
        for (orca, ..) in BADGES {
            let upper = orca.to_uppercase();
            for (fill, light, bg) in [
                (badge_color(&upper), false, "#121316"),
                (badge_color_light(orca), true, "#efede8"),
            ] {
                let letters = contrast(badge_letters(light), fill);
                assert!(letters >= 4.5, "lettres sur {fill} : {letters:.2}");
                let edge = contrast(fill, bg);
                assert!(edge >= 3.0, "{fill} sur {bg} : {edge:.2}");
            }
        }
        assert_eq!(badge_color("#ef4444"), "#d9827c");
        assert_eq!(badge_color("#123456"), "#9a9ea6");
    }

    #[test]
    fn mark_kinds() {
        let project = |name: &str, icon: &str| v1::Project {
            name: name.into(),
            icon_json: icon.into(),
            ..Default::default()
        };
        assert_eq!(
            mark(&project("nyris", r#"{"type":"emoji","emoji":"🦊"}"#)),
            Mark::Emoji("🦊".into())
        );
        assert_eq!(
            mark(&project("nyris", r#"{"type":"letters","text":"NY"}"#)),
            Mark::Letters("NY".into())
        );
        assert_eq!(mark(&project("nyris", "")), Mark::Letters("Ny".into()));
        assert_eq!(
            mark(&project(
                "-api",
                r#"{"type":"image","src":"https://x/y.png","source":"github"}"#
            )),
            Mark::Letters("Ap".into())
        );
    }

    #[test]
    fn dot_states() {
        let ws = |live| v1::Workspace {
            live_terminals: live,
            ..Default::default()
        };
        let setup = |state: &str| v1::Checkout {
            setup_state: state.into(),
            ..Default::default()
        };
        assert_eq!(dot(&ws(2), Some(&setup("running"))), Dot::SetupRunning);
        assert_eq!(dot(&ws(2), Some(&setup("failed"))), Dot::SetupFailed);
        assert_eq!(dot(&ws(2), Some(&setup("succeeded"))), Dot::Live);
        assert_eq!(dot(&ws(0), None), Dot::Asleep);
    }
}
