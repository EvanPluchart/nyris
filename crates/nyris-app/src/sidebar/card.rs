//! Cartes et en-têtes de la barre : hauteurs, retrait, couleurs de projet, marque et pastille.
//!
//! Valeurs reprises d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. ») : les 8 couleurs de
//! `src/shared/repository/appearance/repo-badge-color.ts:1-10` (remappées en tons sourds Atelier),
//! hauteurs de `default-workspace-card.json`, forme de `icon_json` de `repo-icon.ts`.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use nyris_protocol::v1;
use serde_json::Value;

// Hauteurs à 100 % : peintes au zoom de l'interface (`nyris_ui::zoom::scaled`, `view.rs`).
pub const HEADER_HEIGHT: f32 = 26.;
pub const CARD_HEIGHT: f32 = 44.;
pub const COMPACT_HEIGHT: f32 = 28.;
/// Ligne « Dans une autre fenêtre » ajoutée à la carte d'un espace montré ailleurs (J4c).
pub const ELSEWHERE_HEIGHT: f32 = 14.;

/// Retrait à gauche d'une ligne de profondeur `depth`, en px.
pub fn indent(depth: usize) -> f32 {
    10. + 10. * depth as f32
}

/// Couleur d'Orca, ton sourd sur graphite, ton plus sombre sur le thème clair (lettres claires) :
/// chacun ≥ 3:1 sur le fond de barre de son thème, ses lettres ≥ 4,5:1 dessus.
pub(crate) const BADGES: [(&str, &str, &str); 8] = [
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
    /// Icône du jeu Nyris (`icon::ICONS`), sur la couleur du projet.
    Icon(IconName),
    /// Image PNG ou WebP gardée en `data:`.
    Image(Arc<gpui::Image>),
}

/// Emoji ou lettres choisis dans l'icône du projet ; sinon rien (`icon::marks` complète).
pub fn mark(p: &v1::Project) -> Option<Mark> {
    let icon: Value = serde_json::from_str(&p.icon_json).unwrap_or_default();
    let field = |k| icon[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    match (icon["type"].as_str(), field("emoji"), field("text")) {
        (Some("emoji"), Some(e), _) => Some(Mark::Emoji(e.into())),
        (Some("letters"), _, Some(t)) => Some(Mark::Letters(t.chars().take(2).collect())),
        _ => None,
    }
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

/// Setup de l'espace d'abord, puis un terminal vivant au moins.
pub fn dot(ws: &v1::Workspace) -> Dot {
    match ws.setup_state.as_str() {
        "running" => Dot::SetupRunning,
        "failed" => Dot::SetupFailed,
        _ if ws.live_terminals > 0 => Dot::Live,
        _ => Dot::Asleep,
    }
}

/// Points d'agent de la carte (J6c) : rangs présents dans l'ordre d'urgence, avec leur nombre.
pub fn agent_dots(c: &crate::attention::model::Counts) -> Vec<(u8, u32)> {
    (0u8..).zip(c.0).filter(|(_, n)| *n > 0).collect()
}

/// Glyphe d'un point d'agent : `◉`, `◉2` à partir de deux ; un tour en échec (rang 1) a `⚠` en plus,
/// la couleur atténuée ne disant pas seule l'échec.
pub fn agent_dot_text(rank: u8, n: u32) -> String {
    let glyph = if rank == 1 { "⚠◉" } else { "◉" };
    if n >= 2 {
        format!("{glyph}{n}")
    } else {
        glyph.to_owned()
    }
}

/// Couleur du rang `rank` (jetons de J6a) : besoin de vous, en échec, travaille, fini, au repos.
pub fn agent_dot_color(rank: u8, tokens: &nyris_ui::NyrisTokens) -> gpui::Hsla {
    match rank {
        0 => tokens.agent_waiting,
        2 => tokens.agent_working,
        3 => tokens.agent_done,
        _ => tokens.agent_idle,
    }
}

/// Pastille de PR d'une carte (spec J5 §5.14) : `#412` ou `!45`, l'icône de l'état et le point des
/// vérifications ; grisée hors ligne (`stale`). Titre de l'hébergeur échappé et coupé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewBadge {
    /// `#412` ou `!45`.
    pub text: String,
    /// `◌ ○ ✓ ✕` (brouillon, ouverte, fusionnée, fermée).
    pub state: &'static str,
    /// `● ✓ ✕` (en cours, réussies, en échec) ; aucune : `None`.
    pub checks: Option<&'static str>,
    pub stale: bool,
    /// « Ajoute la détection des hôtes — ouverte, vérifications en échec ».
    pub tip: String,
    /// « PR 412, ouverte, vérifications en échec ».
    pub aria: String,
}

/// Crochets git d'un espace créé depuis la PR d'un fork (`review_hooks_off`, J5d T11 tour 1), coupés pour
/// tout git de Nyris ; autre espace : aucun texte. Jamais en ambre : un état, pas une alerte.
pub fn hooks_text(ws: &v1::Workspace) -> Option<&'static str> {
    ws.review_hooks_off
        .then_some("Hooks git coupés (PR d'un fork)")
}

/// Infobulle de `hooks_text`.
pub const HOOKS_TIP: &str = "Nyris ne lance aucun hook git dans cet espace : le code d'un fork peut tout \
     faire. Si vous en avez besoin, lancez git vous-même dans le terminal.";

/// Titre d'une PR dans l'infobulle, au plus.
const BADGE_TITLE_MAX: usize = 80;

/// Pastille de `ws.review` ; sans PR (ou numéro nul) : aucune.
pub fn review_badge(ws: &v1::Workspace) -> Option<ReviewBadge> {
    use crate::review::{
        checks_glyph, checks_word, kind, number, one_line, state_glyph, state_word,
    };
    let r = ws.review.as_ref().filter(|r| r.number > 0)?;
    let mut said = vec![state_word(&r.state)];
    said.extend(checks_word(&r.checks));
    if r.stale {
        said.push("hors ligne");
    }
    let said = said.join(", ");
    Some(ReviewBadge {
        text: number(r),
        state: state_glyph(&r.state),
        checks: checks_glyph(&r.checks),
        stale: r.stale,
        tip: format!("{} — {said}", one_line(&r.title, BADGE_TITLE_MAX)),
        aria: format!("{} {}, {said}", kind(&r.provider), r.number),
    })
}

/// Compteur de ports de la carte (`Workspace.ports`) : rien sans port, « 1 port », « 3 ports ».
pub(crate) fn ports_label(n: usize) -> Option<String> {
    match n {
        0 => None,
        1 => Some("1 port".into()),
        n => Some(format!("{n} ports")),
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
            Some(Mark::Emoji("🦊".into()))
        );
        assert_eq!(
            mark(&project("nyris", r#"{"type":"letters","text":"NYX"}"#)),
            Some(Mark::Letters("NY".into()))
        );
        // Sans icône, ou une autre : `icon::marks` choisit.
        assert_eq!(mark(&project("nyris", "")), None);
        assert_eq!(
            mark(&project(
                "-api",
                r#"{"type":"image","src":"https://x/y.png","source":"github"}"#
            )),
            None
        );
    }

    /// Thèmes sombre et clair : chaque rang prend le jeton `agent_*` du thème ; l'échec a son glyphe,
    /// et chaque point son infobulle en mots (`rank_label`) : la couleur ne dit rien seule.
    #[gpui::test]
    fn agent_colors_follow_theme(cx: &mut gpui::TestAppContext) {
        use nyris_ui::ThemeChoice;
        let dir = tempfile::tempdir().unwrap();
        cx.executor().allow_parking();
        cx.update(|cx| nyris_ui::init(cx, ThemeChoice::Dark, &dir.path().join("themes")));
        cx.run_until_parked();
        for choice in [ThemeChoice::Dark, ThemeChoice::Light] {
            cx.update(|cx| nyris_ui::set_theme_choice(choice, None, cx));
            cx.run_until_parked();
            let t = cx.update(|cx| nyris_ui::tokens(cx).clone());
            let want = [
                t.agent_waiting,
                t.agent_idle,
                t.agent_working,
                t.agent_done,
                t.agent_idle,
            ];
            for (rank, color) in (0u8..).zip(want) {
                assert_eq!(agent_dot_color(rank, &t), color, "{choice:?} rang {rank}");
                assert!(!crate::attention::model::rank_label(rank, 1).is_empty());
            }
        }
        assert_ne!(
            agent_dot_text(1, 1),
            agent_dot_text(4, 1),
            "échec : glyphe à lui"
        );
    }

    /// `working` ×2, `blocked` ×1 → `[(0, 1), (2, 2)]`, rendus `◉` puis `◉2`.
    #[test]
    fn agent_dots_order_and_counts() {
        use crate::attention::model::{counts, tests::st};
        use v1::AgentStatus as S;
        let states = [
            st(S::Working, false),
            st(S::Blocked, false),
            st(S::Working, false),
        ];
        let dots = agent_dots(&counts(states.iter()));
        assert_eq!(dots, [(0, 1), (2, 2)]);
        let text: Vec<String> = dots.iter().map(|(r, n)| agent_dot_text(*r, *n)).collect();
        assert_eq!(text, ["◉", "◉2"]);
        assert_eq!(agent_dot_text(1, 1), "⚠◉");
    }

    fn reviewed(provider: &str, state: &str, checks: &str, stale: bool) -> v1::Workspace {
        v1::Workspace {
            review: Some(v1::ReviewSummary {
                provider: provider.into(),
                number: 412,
                title: "Ajoute la détection des hôtes".into(),
                state: state.into(),
                checks: checks.into(),
                stale,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// `#412` / `!45`, une icône par état, le point des vérifications, l'infobulle et le libellé
    /// AccessKit ; hors ligne : grisée et dit ; titre de l'hébergeur échappé et coupé.
    #[test]
    fn hooks_text_by_state() {
        let ws = |off: bool| v1::Workspace {
            review_hooks_off: off,
            ..Default::default()
        };
        assert_eq!(
            hooks_text(&ws(true)),
            Some("Hooks git coupés (PR d'un fork)")
        );
        assert_eq!(hooks_text(&ws(false)), None);
    }

    #[test]
    fn badge_states_and_a11y() {
        let b = review_badge(&reviewed("github", "open", "failure", false)).unwrap();
        assert_eq!(b.text, "#412");
        assert_eq!((b.state, b.checks, b.stale), ("○", Some("✕"), false));
        assert_eq!(
            b.tip,
            "Ajoute la détection des hôtes — ouverte, vérifications en échec"
        );
        assert_eq!(b.aria, "PR 412, ouverte, vérifications en échec");
        for (state, glyph) in [
            ("draft", "◌"),
            ("open", "○"),
            ("merged", "✓"),
            ("closed", "✕"),
        ] {
            let b = review_badge(&reviewed("github", state, "none", false)).unwrap();
            assert_eq!((b.state, b.checks), (glyph, None), "{state}");
        }
        for (checks, dot) in [("pending", "●"), ("success", "✓"), ("failure", "✕")] {
            let b = review_badge(&reviewed("github", "open", checks, false)).unwrap();
            assert_eq!(b.checks, Some(dot), "{checks}");
        }
        let mut mr = reviewed("gitlab", "merged", "success", true);
        mr.review.as_mut().unwrap().number = 45;
        let b = review_badge(&mr).unwrap();
        assert_eq!(b.text, "!45");
        assert!(b.stale);
        assert_eq!(
            b.aria,
            "MR 45, fusionnée, vérifications réussies, hors ligne"
        );
        // État inconnu : jamais deviné.
        let b = review_badge(&reviewed("github", "", "none", false)).unwrap();
        assert!(b.aria.ends_with("état inconnu"), "{}", b.aria);
        // Titre hostile : bidi échappé, coupé.
        let mut hostile = reviewed("github", "open", "none", false);
        hostile.review.as_mut().unwrap().title = format!("a\u{202e}{}", "x".repeat(200));
        let tip = review_badge(&hostile).unwrap().tip;
        assert!(
            tip.starts_with("a\\u{202e}x") && tip.contains("… — "),
            "{tip}"
        );
        assert_eq!(review_badge(&v1::Workspace::default()), None);
    }

    #[test]
    fn dot_states() {
        let ws = |setup: &str, live| v1::Workspace {
            setup_state: setup.into(),
            live_terminals: live,
            ..Default::default()
        };
        assert_eq!(dot(&ws("running", 0)), Dot::SetupRunning);
        assert_eq!(dot(&ws("failed", 2)), Dot::SetupFailed);
        assert_eq!(dot(&ws("succeeded", 2)), Dot::Live);
        assert_eq!(dot(&ws("", 1)), Dot::Live);
        assert_eq!(dot(&ws("", 0)), Dot::Asleep);
    }

    #[test]
    fn ports_label_forms() {
        assert_eq!(ports_label(0), None);
        assert_eq!(ports_label(1).as_deref(), Some("1 port"));
        assert_eq!(ports_label(3).as_deref(), Some("3 ports"));
    }
}
