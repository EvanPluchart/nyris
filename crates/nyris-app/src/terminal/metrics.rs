//! Taille d'une cellule et de la grille, choix de la police du terminal.

use gpui::{Pixels, Size, px};

/// Taille d'une cellule. Copiable et publique : les tests de la vue l'injectent (le système de texte
/// des tests mesure une police factice).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellMetrics {
    pub width: Pixels,
    pub height: Pixels,
    /// Distance du haut de la cellule à la ligne de base.
    pub baseline: Pixels,
}

impl CellMetrics {
    /// Cellule du démon tant que l'app n'a rien mesuré (8 × 17 px), ligne de base à 13 px.
    pub const FALLBACK: CellMetrics = CellMetrics {
        width: px(8.0),
        height: px(17.0),
        baseline: px(13.0),
    };
}

/// Cellule mesurée : `advance` (largeur d'un glyphe), `ascent` et `descent` en pixels logiques pour
/// la taille de police, `line_height` en multiple de `ascent + descent`, `scale` = facteur d'échelle
/// de l'écran. `descent` est pris en valeur absolue : gpui le rend négatif (sous la ligne de base).
/// Largeur, hauteur et ligne de base sont arrondies au pixel de l'écran. `None` si une mesure n'est
/// pas strictement positive (ou NaN), ou si l'arrondi donne une cellule vide.
pub fn cell_metrics(
    advance: f32,
    ascent: f32,
    descent: f32,
    line_height: f32,
    scale: f32,
) -> Option<CellMetrics> {
    let descent = descent.abs();
    let positive = |v: f32| v > 0.0;
    if ![advance, ascent, descent, line_height, scale]
        .into_iter()
        .all(positive)
    {
        return None;
    }
    let device = |v: f32| (v * scale).round() / scale;
    let natural = ascent + descent;
    let (width, height) = (device(advance), device(natural * line_height));
    if !(positive(width) && positive(height)) {
        return None;
    }
    // Interligne réparti moitié au-dessus, moitié au-dessous du texte.
    let baseline = device(ascent + (height - natural) / 2.0);
    Some(CellMetrics {
        width: px(width),
        height: px(height),
        baseline: px(baseline),
    })
}

/// Colonnes et lignes qui tiennent dans `area` moins la marge intérieure `padding` (horizontale,
/// verticale) de chaque côté. `None` sous 2 colonnes ou 1 ligne : jamais de grille vide.
pub fn grid_size(area: Size<Pixels>, padding: (f32, f32), m: &CellMetrics) -> Option<(u16, u16)> {
    let fit = |len: Pixels, pad: f32, cell: Pixels| {
        let n = ((f32::from(len) - 2.0 * pad) / f32::from(cell)).floor();
        // `as` sature (et NaN → 0).
        n as u16
    };
    let cols = fit(area.width, padding.0, m.width);
    let rows = fit(area.height, padding.1, m.height);
    (cols >= 2 && rows >= 1).then_some((cols, rows))
}

/// Police du terminal : celle des réglages si elle est installée (casse ignorée), sinon SF Mono si
/// présente, sinon JetBrains Mono (embarquée).
pub fn pick_family(available: &[String], wanted: Option<&str>) -> String {
    let find = |name: &str| available.iter().find(|a| a.eq_ignore_ascii_case(name));
    wanted
        .and_then(find)
        .or_else(|| find("SF Mono"))
        .cloned()
        .unwrap_or_else(|| "JetBrains Mono".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn cell_metrics_round_to_device_pixels() {
        let m = cell_metrics(8.43, 13.0, -4.0, 1.0, 2.0).unwrap();
        assert_eq!(m.width, px(8.5));
        assert_eq!(m.height, px(17.0));
        assert_eq!(m.baseline, px(13.0));
        // Interligne 1,2 : 20,4 → 20,5 au pixel d'un écran ×2, texte centré.
        let tall = cell_metrics(8.43, 13.0, 4.0, 1.2, 2.0).unwrap();
        assert_eq!(tall.height, px(20.5));
        assert_eq!(tall.baseline, px(15.0));
        // Écran ×1 : pixel entier.
        assert_eq!(
            cell_metrics(8.43, 13.0, 4.0, 1.0, 1.0).unwrap().width,
            px(8.0)
        );
    }

    #[test]
    fn cell_metrics_none_when_empty() {
        assert_eq!(cell_metrics(0.0, 0.0, 0.0, 1.0, 2.0), None);
        assert_eq!(cell_metrics(8.0, 13.0, 4.0, 1.0, 0.0), None);
        assert_eq!(cell_metrics(f32::NAN, 13.0, 4.0, 1.0, 2.0), None);
        // Avance minuscule arrondie à zéro pixel.
        assert_eq!(cell_metrics(0.1, 13.0, 4.0, 1.0, 1.0), None);
    }

    #[test]
    fn grid_size_never_zero() {
        let m = CellMetrics::FALLBACK;
        assert_eq!(
            grid_size(size(px(816.0), px(352.0)), (8.0, 6.0), &m),
            Some((100, 20))
        );
        assert_eq!(grid_size(size(px(0.0), px(0.0)), (8.0, 6.0), &m), None);
        // Une colonne seulement, ou moins d'une ligne : rien.
        assert_eq!(grid_size(size(px(31.0), px(352.0)), (8.0, 6.0), &m), None);
        assert_eq!(grid_size(size(px(816.0), px(28.0)), (8.0, 6.0), &m), None);
        assert_eq!(
            grid_size(size(px(32.0), px(29.0)), (8.0, 6.0), &m),
            Some((2, 1))
        );
        // Énorme : saturé, jamais replié.
        let huge = size(px(1e9), px(1e9));
        assert_eq!(grid_size(huge, (0.0, 0.0), &m), Some((u16::MAX, u16::MAX)));
    }

    #[test]
    fn pick_family_fallbacks() {
        let fonts = |names: &[&str]| names.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let with_sf = fonts(&["Menlo", "SF Mono", "JetBrains Mono"]);
        assert_eq!(pick_family(&with_sf, Some("Menlo")), "Menlo");
        assert_eq!(pick_family(&with_sf, Some("menlo")), "Menlo");
        assert_eq!(pick_family(&with_sf, Some("Fira Code")), "SF Mono");
        assert_eq!(pick_family(&with_sf, None), "SF Mono");
        assert_eq!(pick_family(&fonts(&["Menlo"]), None), "JetBrains Mono");
        assert_eq!(pick_family(&[], Some("Fira Code")), "JetBrains Mono");
    }
}
