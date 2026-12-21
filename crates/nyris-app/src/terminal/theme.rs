//! Couleurs du terminal : palettes, résolution des couleurs empaquetées d'une cellule, contraste minimal.
//!
//! Palettes reprises d'Orca (commit aa011193) : « One Dark » de
//! `src/shared/terminal-themes/popular-dark-core.ts` et « Builtin Tango Light » de
//! `src/shared/terminal-themes/defaults.ts`. Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`).

use std::collections::HashMap;

use gpui_kit::component::ThemeMode;
use nyris_protocol::term::{Color, flags, unpack_color};
use nyris_ui::contrast;

use crate::settings::CursorStyle;

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TermPalette {
    /// Noir, rouge, vert, jaune, bleu, magenta, cyan, blanc, puis leurs versions vives.
    pub ansi: [Rgb; 16],
    pub fg: Rgb,
    pub bg: Rgb,
    pub cursor: Rgb,
    /// Texte sous le curseur bloc (`cursorAccent` d'Orca).
    pub cursor_text: Rgb,
    pub selection_bg: Rgb,
    pub selection_fg: Rgb,
}

pub const ONE_DARK: TermPalette = TermPalette {
    ansi: [
        [0x28, 0x2c, 0x34],
        [0xe0, 0x6c, 0x75],
        [0x98, 0xc3, 0x79],
        [0xe5, 0xc0, 0x7b],
        [0x61, 0xaf, 0xef],
        [0xc6, 0x78, 0xdd],
        [0x56, 0xb6, 0xc2],
        [0xab, 0xb2, 0xbf],
        [0x5c, 0x63, 0x70],
        [0xe0, 0x6c, 0x75],
        [0x98, 0xc3, 0x79],
        [0xe5, 0xc0, 0x7b],
        [0x61, 0xaf, 0xef],
        [0xc6, 0x78, 0xdd],
        [0x56, 0xb6, 0xc2],
        [0xff, 0xff, 0xff],
    ],
    fg: [0xab, 0xb2, 0xbf],
    bg: [0x28, 0x2c, 0x34],
    cursor: [0x52, 0x8b, 0xff],
    cursor_text: [0x28, 0x2c, 0x34],
    selection_bg: [0x3e, 0x44, 0x51],
    selection_fg: [0xab, 0xb2, 0xbf],
};

pub const TANGO_LIGHT: TermPalette = TermPalette {
    ansi: [
        [0x2e, 0x34, 0x36],
        [0xcc, 0x00, 0x00],
        [0x4e, 0x9a, 0x06],
        [0x8e, 0x77, 0x00],
        [0x34, 0x65, 0xa4],
        [0x75, 0x50, 0x7b],
        [0x05, 0x72, 0x7e],
        [0x6a, 0x6a, 0x6a],
        [0x55, 0x57, 0x53],
        [0xef, 0x29, 0x29],
        [0x1b, 0x7a, 0x1b],
        [0x6d, 0x5a, 0x00],
        [0x20, 0x4a, 0x87],
        [0xad, 0x7f, 0xa8],
        [0x03, 0x4b, 0x50],
        [0x3d, 0x3d, 0x3d],
    ],
    fg: [0x2e, 0x34, 0x34],
    bg: [0xff, 0xff, 0xff],
    cursor: [0x2e, 0x34, 0x34],
    cursor_text: [0xff, 0xff, 0xff],
    selection_bg: [0xac, 0xce, 0xf7],
    selection_fg: [0x2e, 0x34, 0x34],
};

/// Palette du terminal selon le mode de l'app : One Dark en sombre, Tango en clair.
pub fn palette_for(mode: ThemeMode) -> &'static TermPalette {
    match mode {
        ThemeMode::Dark => &ONE_DARK,
        ThemeMode::Light => &TANGO_LIGHT,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorOpts {
    pub bold_is_bright: bool,
    /// Rapport WCAG minimal du texte sur son fond ; `<= 1` : aucune correction.
    pub min_contrast: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnderlineKind {
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellStyle {
    pub fg: Rgb,
    pub bg: Rgb,
    pub bold: bool,
    pub italic: bool,
    pub underline: Option<UnderlineKind>,
    /// Couleur du soulignement (SGR 58) ; `None` : celle du texte.
    pub underline_color: Option<Rgb>,
    pub strike: bool,
}

/// Couleur nommée du premier plan par défaut, du fond, et premier plan atténué (numéros alacritty).
const FG: u16 = 256;
const BG: u16 = 257;
const CURSOR: u16 = 258;
const DIM_BLACK: u16 = 259;
const DIM_WHITE: u16 = 266;
const BRIGHT_FG: u16 = 267;
const DIM_FG: u16 = 268;

/// Style d'une cellule : couleurs empaquetées (`fg`, `bg`, soulignement SGR 58) et bits de
/// `nyris_protocol::term::flags` résolus contre la palette et les surcharges OSC 4/10/11/12 du
/// programme (clés = numéros alacritty, qui priment).
pub fn resolve(
    fg: u32,
    bg: u32,
    underline: Option<u32>,
    flags: u32,
    p: &TermPalette,
    overrides: &HashMap<u16, Rgb>,
    opts: ColorOpts,
) -> CellStyle {
    let has = |bit: u32| flags & bit != 0;
    let mut fg_color = color(fg).unwrap_or(Color::Named(FG));
    // Gras en couleurs vives : ANSI 0–7 → 8–15 (nommées comme indexées, comme alacritty).
    if opts.bold_is_bright && has(flags::BOLD) && !has(flags::DIM) {
        fg_color = match fg_color {
            Color::Named(n) if n < 8 => Color::Named(n + 8),
            Color::Indexed(i) if i < 8 => Color::Indexed(i + 8),
            other => other,
        };
    }
    let mut fg_rgb = rgb(fg_color, p, overrides, p.fg);
    // Gras + atténué avec le gras en vif : une couleur de palette garde sa teinte normale (ni vive
    // ni atténuée), comme alacritty ; le premier plan par défaut (sans version vive) et le RVB
    // restent atténués.
    let bold_cancels_dim = opts.bold_is_bright
        && has(flags::BOLD)
        && !matches!(fg_color, Color::Rgb(_) | Color::Named(FG));
    if has(flags::DIM) && !bold_cancels_dim {
        fg_rgb = dim(fg_rgb);
    }
    let mut bg_rgb = rgb(color(bg).unwrap_or(Color::Named(BG)), p, overrides, p.bg);
    if has(flags::INVERSE) {
        std::mem::swap(&mut fg_rgb, &mut bg_rgb);
    }
    let hidden = has(flags::HIDDEN);
    if hidden {
        // Jamais de correction de contraste ici : elle rendrait le texte caché lisible.
        fg_rgb = bg_rgb;
    } else {
        fg_rgb = ensure_contrast(fg_rgb, bg_rgb, opts.min_contrast);
    }
    // Du plus précis au plus général : un style de soulignement l'emporte sur le simple.
    let underline_kind = [
        (flags::UNDERCURL, UnderlineKind::Curly),
        (flags::DOUBLE_UNDERLINE, UnderlineKind::Double),
        (flags::DOTTED_UNDERLINE, UnderlineKind::Dotted),
        (flags::DASHED_UNDERLINE, UnderlineKind::Dashed),
        (flags::UNDERLINE, UnderlineKind::Single),
    ]
    .into_iter()
    .find_map(|(bit, kind)| has(bit).then_some(kind));
    CellStyle {
        fg: fg_rgb,
        bg: bg_rgb,
        bold: has(flags::BOLD),
        italic: has(flags::ITALIC),
        underline: underline_kind,
        underline_color: underline
            .filter(|_| !hidden)
            .and_then(color)
            .map(|c| rgb(c, p, overrides, p.fg)),
        strike: has(flags::STRIKEOUT),
    }
}

/// Couleur empaquetée d'une cellule ; `None` si son type est inconnu (octet de poids fort > 2) ou si
/// c'est une nommée hors palette (au-delà de 268, ou sur plus de 16 bits) : `unpack_color` en tirerait
/// une couleur d'index voisin (`0x0300_0001` → rouge). L'appelant prend alors la couleur par défaut
/// du plan (nommée 256 ou 257, surcharges OSC 10/11 comprises ; « celle du texte » pour le
/// soulignement), jamais un accès hors bornes (report 14).
fn color(packed: u32) -> Option<Color> {
    match (packed >> 24, unpack_color(packed)) {
        (1 | 2, c) => Some(c),
        (0, Color::Named(n)) if packed <= u32::from(DIM_FG) => Some(Color::Named(n)),
        _ => None,
    }
}

/// Couleur dépaquetée → RVB. `default` sert aux couleurs nommées hors palette.
fn rgb(color: Color, p: &TermPalette, overrides: &HashMap<u16, Rgb>, default: Rgb) -> Rgb {
    let index = match color {
        Color::Rgb(rgb) => return rgb,
        Color::Indexed(i) => u16::from(i),
        Color::Named(n) => n,
    };
    if let Some(&rgb) = overrides.get(&index) {
        return rgb;
    }
    match index {
        0..=15 => p.ansi[usize::from(index)],
        16..=231 => {
            let i = index - 16;
            let level = |v: u16| if v == 0 { 0 } else { (55 + v * 40) as u8 };
            [level(i / 36), level(i / 6 % 6), level(i % 6)]
        }
        232..=255 => [(8 + (index - 232) * 10) as u8; 3],
        FG => p.fg,
        BG => p.bg,
        CURSOR => p.cursor,
        DIM_BLACK..=DIM_WHITE => dim(rgb(Color::Named(index - DIM_BLACK), p, overrides, default)),
        // La palette n'a pas de premier plan vif distinct : alacritty retombe aussi sur le premier plan.
        BRIGHT_FG => rgb(Color::Named(FG), p, overrides, default),
        DIM_FG => dim(rgb(Color::Named(FG), p, overrides, default)),
        _ => default,
    }
}

/// Deux tiers de l'intensité, canal par canal (comme les couleurs atténuées d'alacritty).
fn dim(rgb: Rgb) -> Rgb {
    rgb.map(|c| ((u16::from(c) * 2 + 1) / 3) as u8)
}

/// Contraste minimal automatique : 3 sur un fond sombre (luminance relative < 0,5), 4,5 sur un fond
/// clair (comme Orca).
pub fn min_contrast_auto(bg: Rgb) -> f32 {
    if contrast::luminance(bg) < 0.5 {
        3.0
    } else {
        4.5
    }
}

/// Éclaircit ou assombrit `fg` (mélange vers le blanc ou le noir) juste assez pour atteindre le rapport
/// `min` sur `bg`. Sens tenté d'abord : celui qui éloigne `fg` de `bg` ; s'il ne suffit pas, l'autre ;
/// si aucun ne suffit, l'extrême le plus contrasté. `min <= 1` (ou déjà atteint) : `fg` inchangé.
pub fn ensure_contrast(fg: Rgb, bg: Rgb, min: f32) -> Rgb {
    if min <= 1.0 || contrast::ratio(fg, bg) >= min {
        return fg;
    }
    const WHITE: Rgb = [0xff; 3];
    const BLACK: Rgb = [0; 3];
    let lighter_first = contrast::luminance(fg) >= contrast::luminance(bg);
    let order = if lighter_first {
        [WHITE, BLACK]
    } else {
        [BLACK, WHITE]
    };
    for target in order {
        if contrast::ratio(target, bg) < min {
            continue;
        }
        // Plus petite part de `target` qui atteint le rapport (recherche dichotomique sur 0–255).
        let (mut lo, mut hi) = (0u8, 255u8);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if contrast::ratio(contrast::blend((target, mid), fg), bg) >= min {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        return contrast::blend((target, lo), fg);
    }
    if contrast::ratio(WHITE, bg) >= contrast::ratio(BLACK, bg) {
        WHITE
    } else {
        BLACK
    }
}

/// Curseur affiché : la forme et le clignotement posés par le programme (DECSCUSR, `set` : bit
/// `cursor_style_set` du démon) l'emportent, sinon ceux des réglages. Formes du démon : 0 bloc,
/// 1 souligné, 2 barre, 3 bloc creux, 4 caché (les deux derniers ne viennent pas de DECSCUSR : bloc).
pub fn effective_cursor(
    style: CursorStyle,
    blink: bool,
    shape: u32,
    blinking: bool,
    set: bool,
) -> (CursorStyle, bool) {
    if !set {
        return (style, blink);
    }
    let style = match shape {
        1 => CursorStyle::Underline,
        2 => CursorStyle::Bar,
        _ => CursorStyle::Block,
    };
    (style, blinking)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMED_FG: u32 = 256;
    const NAMED_BG: u32 = 257;

    fn opts() -> ColorOpts {
        ColorOpts {
            bold_is_bright: true,
            min_contrast: 1.0,
        }
    }

    fn style(fg: u32, bg: u32, flags: u32) -> CellStyle {
        resolve(fg, bg, None, flags, &ONE_DARK, &HashMap::new(), opts())
    }

    fn indexed(i: u8) -> u32 {
        0x0100_0000 | u32::from(i)
    }

    fn hex(s: &str) -> Rgb {
        contrast::parse_hex(s).unwrap()
    }

    #[test]
    fn palettes_match_orca() {
        assert_eq!(ONE_DARK.bg, hex("#282c34"));
        assert_eq!(ONE_DARK.ansi[1], hex("#e06c75"));
        assert_eq!(ONE_DARK.ansi[15], hex("#ffffff"));
        assert_eq!(TANGO_LIGHT.bg, hex("#ffffff"));
        assert_eq!(TANGO_LIGHT.fg, hex("#2e3434"));
        assert_eq!(TANGO_LIGHT.ansi[3], hex("#8e7700"));
        assert_eq!(palette_for(ThemeMode::Dark), &ONE_DARK);
        assert_eq!(palette_for(ThemeMode::Light), &TANGO_LIGHT);
    }

    #[test]
    fn indexed_cube_and_grays() {
        let fg = |i| style(indexed(i), NAMED_BG, 0).fg;
        assert_eq!(fg(16), hex("#000000"));
        assert_eq!(fg(196), hex("#ff0000"));
        assert_eq!(fg(231), hex("#ffffff"));
        assert_eq!(fg(232), hex("#080808"));
        assert_eq!(fg(255), hex("#eeeeee"));
        // 0–15 indexées = ANSI de la palette ; RVB direct gardé.
        assert_eq!(fg(1), ONE_DARK.ansi[1]);
        assert_eq!(style(0x0212_3456, NAMED_BG, 0).fg, [0x12, 0x34, 0x56]);
        // Nommée inconnue (non bornée par `unpack_color`) : premier plan / fond par défaut.
        let odd = style(0xffff, 0xffff, 0);
        assert_eq!((odd.fg, odd.bg), (ONE_DARK.fg, ONE_DARK.bg));
    }

    /// Type de couleur inconnu (octet de poids fort > 2) ou nommée hors palette : la nommée par défaut
    /// du plan (256 premier plan, 257 fond), avec ses surcharges OSC 10/11 et le gras/atténué du
    /// défaut ; soulignement : « celle du texte ». Jamais une couleur d'index voisin (report 14).
    #[test]
    fn unknown_color_kind_falls_back() {
        const UNKNOWN: u32 = 0x0300_0001;
        let unknown = style(UNKNOWN, UNKNOWN, flags::BOLD);
        assert_eq!((unknown.fg, unknown.bg), (ONE_DARK.fg, ONE_DARK.bg));
        for odd in [0xffff, 269, 0x0001_0001] {
            let s = style(odd, odd, 0);
            assert_eq!((s.fg, s.bg), (ONE_DARK.fg, ONE_DARK.bg), "{odd:#x}");
        }
        // Texte rouge sur fond inconnu : rouge sur le fond par défaut.
        let red = style(1, UNKNOWN, 0);
        assert_eq!((red.fg, red.bg), (ONE_DARK.ansi[1], ONE_DARK.bg));
        // Surcharges OSC 10/11 : appliquées comme au défaut.
        let osc = HashMap::from([(256, [1, 2, 3]), (257, [4, 5, 6])]);
        let s = resolve(UNKNOWN, UNKNOWN, None, 0, &ONE_DARK, &osc, opts());
        assert_eq!((s.fg, s.bg), ([1, 2, 3], [4, 5, 6]));
        // Gras + atténué : comme le premier plan par défaut.
        let bold_dim = flags::BOLD | flags::DIM;
        assert_eq!(
            style(UNKNOWN, NAMED_BG, bold_dim).fg,
            style(NAMED_FG, NAMED_BG, bold_dim).fg
        );
        // Soulignement inconnu : celui du texte.
        let underline = resolve(
            1,
            NAMED_BG,
            Some(0xff00_0002),
            flags::UNDERLINE,
            &ONE_DARK,
            &HashMap::new(),
            opts(),
        );
        assert_eq!(underline.underline_color, None);
    }

    #[test]
    fn bold_bright_inverse_hidden() {
        let bold = style(1, NAMED_BG, flags::BOLD);
        assert_eq!(bold.fg, ONE_DARK.ansi[9]);
        assert!(bold.bold);
        assert_eq!(
            style(indexed(7), NAMED_BG, flags::BOLD).fg,
            ONE_DARK.ansi[15]
        );
        let not_bright = resolve(
            7,
            NAMED_BG,
            None,
            flags::BOLD,
            &ONE_DARK,
            &HashMap::new(),
            ColorOpts {
                bold_is_bright: false,
                ..opts()
            },
        );
        assert_eq!(not_bright.fg, ONE_DARK.ansi[7]);
        // 8–15 et le premier plan par défaut ne changent pas.
        assert_eq!(style(NAMED_FG, NAMED_BG, flags::BOLD).fg, ONE_DARK.fg);

        let inverse = style(NAMED_FG, NAMED_BG, flags::INVERSE);
        assert_eq!((inverse.fg, inverse.bg), (ONE_DARK.bg, ONE_DARK.fg));

        // Caché : texte de la couleur du fond, même avec un contraste minimal exigé.
        let hidden = resolve(
            2,
            4,
            Some(1),
            flags::HIDDEN | flags::UNDERLINE,
            &ONE_DARK,
            &HashMap::new(),
            ColorOpts {
                min_contrast: 4.5,
                ..opts()
            },
        );
        assert_eq!(hidden.fg, ONE_DARK.ansi[4]);
        assert_eq!(hidden.bg, ONE_DARK.ansi[4]);
        assert_eq!(hidden.underline_color, None);

        let decorated = resolve(
            NAMED_FG,
            NAMED_BG,
            Some(0x0200_ff00),
            flags::ITALIC | flags::STRIKEOUT | flags::UNDERLINE | flags::UNDERCURL,
            &ONE_DARK,
            &HashMap::new(),
            opts(),
        );
        assert!(decorated.italic && decorated.strike);
        assert_eq!(decorated.underline, Some(UnderlineKind::Curly));
        assert_eq!(decorated.underline_color, Some([0, 0xff, 0]));
        assert_eq!(
            style(NAMED_FG, NAMED_BG, flags::UNDERLINE).underline,
            Some(UnderlineKind::Single)
        );
        assert_eq!(style(NAMED_FG, NAMED_BG, 0).underline, None);
    }

    #[test]
    fn dim_named_and_rgb() {
        // 260 = rouge atténué, 268 = premier plan atténué, 267 = premier plan vif.
        assert_eq!(style(260, NAMED_BG, 0).fg, [0x95, 0x48, 0x4e]);
        assert_eq!(style(268, NAMED_BG, 0).fg, [0x72, 0x77, 0x7f]);
        assert_eq!(style(267, NAMED_BG, 0).fg, ONE_DARK.fg);
        assert_eq!(style(0x0296_9696, NAMED_BG, flags::DIM).fg, [0x64; 3]);
        // DIM seul sur une nommée : les deux tiers de la couleur.
        assert_eq!(style(1, NAMED_BG, flags::DIM).fg, [0x95, 0x48, 0x4e]);
        // Gras + atténué, gras en vif : la couleur normale (ni vive ni atténuée), comme alacritty ;
        // le premier plan par défaut et le RVB restent atténués.
        let bold_dim = flags::DIM | flags::BOLD;
        assert_eq!(style(1, NAMED_BG, bold_dim).fg, ONE_DARK.ansi[1]);
        assert_eq!(style(indexed(1), NAMED_BG, bold_dim).fg, ONE_DARK.ansi[1]);
        assert_eq!(style(NAMED_FG, NAMED_BG, bold_dim).fg, [0x72, 0x77, 0x7f]);
        assert_eq!(style(0x0296_9696, NAMED_BG, bold_dim).fg, [0x64; 3]);
        // Gras en vif coupé : gras + atténué atténue.
        let plain = resolve(
            1,
            NAMED_BG,
            None,
            bold_dim,
            &ONE_DARK,
            &HashMap::new(),
            ColorOpts {
                bold_is_bright: false,
                ..opts()
            },
        );
        assert_eq!(plain.fg, [0x95, 0x48, 0x4e]);
    }

    #[test]
    fn overrides_win() {
        let overrides = HashMap::from([(1, [1, 2, 3]), (200, [4, 5, 6]), (257, [7, 8, 9])]);
        let s = |fg| resolve(fg, NAMED_BG, None, 0, &ONE_DARK, &overrides, opts());
        assert_eq!(s(1).fg, [1, 2, 3]);
        assert_eq!(s(indexed(1)).fg, [1, 2, 3]);
        assert_eq!(s(indexed(200)).fg, [4, 5, 6]);
        assert_eq!(s(NAMED_FG).bg, [7, 8, 9]);
    }

    #[test]
    fn ensure_contrast_reaches_minimum() {
        let (fg, bg) = (hex("#3a3f4b"), hex("#282c34"));
        let fixed = ensure_contrast(fg, bg, 3.0);
        assert!(contrast::ratio(fixed, bg) >= 3.0, "{fixed:?}");
        // Juste assez : à peine au-dessus du seuil, pas du blanc.
        assert!(contrast::ratio(fixed, bg) < 3.2, "{fixed:?}");
        assert_eq!(ensure_contrast(fg, bg, 1.0), fg);
        // Fond clair : texte assombri.
        let white = hex("#ffffff");
        let dark = ensure_contrast(hex("#dddddd"), white, 4.5);
        assert!(contrast::ratio(dark, white) >= 4.5);
        assert!(contrast::luminance(dark) < contrast::luminance(hex("#dddddd")));
        // Inatteignable (21 sur un gris moyen) : l'extrême le plus contrasté.
        assert_eq!(
            ensure_contrast(hex("#777777"), hex("#777777"), 21.0),
            [0; 3]
        );
        // Résolu avec un minimum : corrigé.
        let s = resolve(
            0x023a_3f4b,
            NAMED_BG,
            None,
            0,
            &ONE_DARK,
            &HashMap::new(),
            ColorOpts {
                min_contrast: 3.0,
                ..opts()
            },
        );
        assert_eq!(s.fg, fixed);
    }

    #[test]
    fn min_contrast_auto_by_luminance() {
        assert_eq!(min_contrast_auto(ONE_DARK.bg), 3.0);
        assert_eq!(min_contrast_auto(TANGO_LIGHT.bg), 4.5);
        assert_eq!(min_contrast_auto(hex("#ff0000")), 3.0);
        assert_eq!(min_contrast_auto(hex("#ffff00")), 4.5);
    }

    #[test]
    fn program_cursor_overrides_settings() {
        use CursorStyle::*;
        // Rien posé par le programme : les réglages.
        assert_eq!(
            effective_cursor(Block, true, 0, false, false),
            (Block, true)
        );
        assert_eq!(effective_cursor(Bar, false, 0, false, false), (Bar, false));
        // Posé par le programme : bloc fixe (Neovim, mode normal) gardé fixe, barre fixe, souligné
        // clignotant.
        assert_eq!(
            effective_cursor(Block, true, 0, false, true),
            (Block, false)
        );
        assert_eq!(effective_cursor(Block, true, 2, false, true), (Bar, false));
        assert_eq!(
            effective_cursor(Block, false, 1, true, true),
            (Underline, true)
        );
    }
}
