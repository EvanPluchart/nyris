//! Jetons propres à Nyris, hors des couleurs de gpui-kit, dérivés du thème courant.

use gpui_kit::component::Theme;
use gpui_kit::{App, Global, Hsla, Rgba};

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

/// Couleurs des statuts d'agents et du démon, des couloirs du graphe, du diff et des conflits.
///
/// Le diff du kit se peint depuis `theme.success` / `theme.danger` (fond de ligne à 0,12, mots
/// changés à 0,3 par-dessus) et `theme.muted` (barre de bloc à 0,35), sans réglage par vue : les
/// jetons `diff_*` **sont** ces couleurs composées sur le fond, pour qu'un test en vérifie les
/// contrastes. Les jetons `conflict_*` teintent les lignes de marqueur de la vue de conflit (à
/// [`MARKER_ALPHA`]).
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
    /// Fond d'une ligne ajoutée / supprimée.
    pub diff_added_bg: Hsla,
    pub diff_removed_bg: Hsla,
    /// Fond d'un mot changé, sur sa ligne.
    pub diff_added_word: Hsla,
    pub diff_removed_word: Hsla,
    /// Numéros de ligne de la gouttière.
    pub diff_gutter: Hsla,
    /// Texte de la barre d'un bloc (`@@ … @@`), et son fond.
    pub diff_hunk_header: Hsla,
    pub diff_hunk_header_bg: Hsla,
    /// Marqueurs de conflit : `<<<<<<<` (actuel), `>>>>>>>` (entrant), `|||||||` et `=======` (base).
    pub conflict_current: Hsla,
    pub conflict_incoming: Hsla,
    pub conflict_base: Hsla,
}

impl Global for NyrisTokens {}

/// Opacités du diff du kit (`gpui-component` 1.0, `diff/mod.rs`).
const LINE_ALPHA: f32 = 0.12;
const WORD_ALPHA: f32 = 0.3;
const HUNK_ALPHA: f32 = 0.35;
/// Opacité d'une teinte `conflict_*` sous une ligne de marqueur.
pub const MARKER_ALPHA: f32 = 0.18;

/// `fg` à l'opacité `alpha` composé sur `bg` (opaque), canal par canal en sRGB.
fn over(fg: Hsla, alpha: f32, bg: Hsla) -> Hsla {
    let (f, b) = (fg.to_rgb(), bg.to_rgb());
    let mix = |f: f32, b: f32| f * alpha + b * (1. - alpha);
    Hsla::from(Rgba {
        r: mix(f.r, b.r),
        g: mix(f.g, b.g),
        b: mix(f.b, b.b),
        a: 1.,
    })
}

impl NyrisTokens {
    pub(crate) fn from_theme(theme: &Theme) -> Self {
        let bg = theme.background;
        let (added, removed) = (
            over(theme.success, LINE_ALPHA, bg),
            over(theme.danger, LINE_ALPHA, bg),
        );
        Self {
            // Premier plan neutre : l'ambre (`ring`) reste au focus, au non-lu, au setup et à la ligne de dépôt.
            agent_working: theme.foreground,
            agent_waiting: theme.danger,
            agent_done: theme.success,
            agent_idle: theme.muted_foreground,
            relaunched_bg: theme.ring.opacity(0.15),
            relaunched_fg: theme.ring,
            daemon_ok: theme.success,
            daemon_down: theme.danger,
            graph_lanes: std::array::from_fn(|i| {
                let (.., dark, light) = TAB_TONES[i];
                hex_color(if theme.mode.is_dark() { dark } else { light })
            }),
            graph_head: theme.foreground,
            diff_added_bg: added,
            diff_removed_bg: removed,
            diff_added_word: over(theme.success, WORD_ALPHA, added),
            diff_removed_word: over(theme.danger, WORD_ALPHA, removed),
            diff_gutter: theme.muted_foreground,
            diff_hunk_header: theme.muted_foreground,
            diff_hunk_header_bg: over(theme.muted, HUNK_ALPHA, bg),
            // Teintes des conflits du kit (`conflict_tint`).
            conflict_current: theme.success,
            conflict_incoming: theme.info,
            conflict_base: theme.muted_foreground,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contrast::ratio;
    use crate::tests::{init_and_settle, rgb_u8, syntax_colors};
    use crate::{ThemeChoice, set_theme_choice};
    use gpui::TestAppContext;
    use gpui_kit::component::ActiveTheme as _;

    fn rgb(c: Hsla) -> [u8; 3] {
        let [r, g, b, _] = rgb_u8(c);
        [r, g, b]
    }

    /// Clair et sombre : le texte du thème et chaque couleur syntaxique tiennent 4,5:1 sur les fonds
    /// du diff (ligne ajoutée, supprimée, mot changé) ; numéros de gouttière, signes, texte de la
    /// barre de bloc et marqueurs de conflit 3:1 sur le fond (éléments graphiques) ; texte de la
    /// barre de bloc et des lignes de marqueur 4,5:1 sur leur fond.
    #[gpui::test]
    fn diff_conflict_contrast(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        init_and_settle(cx, ThemeChoice::Dark, dir.path());
        let mut low = Vec::new();
        for choice in [ThemeChoice::Dark, ThemeChoice::Light] {
            cx.update(|cx| set_theme_choice(choice, None, cx));
            cx.update(|cx| {
                let (t, theme) = (tokens(cx).clone(), cx.theme());
                let name = theme.theme_name().to_string();
                let mut check = |what: &str, fg: [u8; 3], bg: [u8; 3], min: f32| {
                    let r = ratio(fg, bg);
                    if r < min {
                        low.push(format!("{name} : {what} = {r:.2} (minimum {min})"));
                    }
                };
                let surfaces = [
                    ("diff.added.bg", t.diff_added_bg),
                    ("diff.removed.bg", t.diff_removed_bg),
                    ("diff.added.word", t.diff_added_word),
                    ("diff.removed.word", t.diff_removed_word),
                ];
                let mut texts = vec![("foreground".to_owned(), rgb(theme.foreground))];
                texts.extend(
                    syntax_colors(cx)
                        .into_iter()
                        .map(|(k, [r, g, b, _])| (format!("syntaxe {k}"), [r, g, b])),
                );
                for (surface, bg) in surfaces {
                    for (text, fg) in &texts {
                        check(&format!("{text} sur {surface}"), *fg, rgb(bg), 4.5);
                    }
                }
                let bg = rgb(theme.background);
                for (what, c) in [
                    ("diff.gutter", t.diff_gutter),
                    ("diff.hunk.header", t.diff_hunk_header),
                    ("conflict.current", t.conflict_current),
                    ("conflict.incoming", t.conflict_incoming),
                    ("conflict.base", t.conflict_base),
                ] {
                    check(&format!("{what} sur le fond"), rgb(c), bg, 3.0);
                }
                for (sign, fg, line) in [
                    ("success", theme.success, t.diff_added_bg),
                    ("danger", theme.danger, t.diff_removed_bg),
                ] {
                    check(
                        &format!("signe {sign} sur sa ligne"),
                        rgb(fg),
                        rgb(line),
                        3.0,
                    );
                }
                check(
                    "diff.hunk.header sur sa barre",
                    rgb(t.diff_hunk_header),
                    rgb(t.diff_hunk_header_bg),
                    4.5,
                );
                for (what, c) in [
                    ("conflict.current", t.conflict_current),
                    ("conflict.incoming", t.conflict_incoming),
                    ("conflict.base", t.conflict_base),
                ] {
                    let line = rgb(over(c, MARKER_ALPHA, theme.background));
                    check(
                        &format!("foreground sur {what}"),
                        rgb(theme.foreground),
                        line,
                        4.5,
                    );
                }
            });
        }
        assert!(
            low.is_empty(),
            "contrastes insuffisants :\n{}",
            low.join("\n")
        );
    }
}
