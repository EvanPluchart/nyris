//! Souris du terminal : rapports au programme (xterm : X10/normal, SGR 1006, UTF-8 1005), molette en
//! lignes et cellule sous le pointeur.

use gpui::{Modifiers, Pixels, Point};
use nyris_protocol::term::modes;

use super::metrics::CellMetrics;
use super::selection::Side;

/// Défilement pendant un glissé hors de la grille : lignes par pas au plus.
const AUTOSCROLL_MAX: i32 = 10;

/// Rapport demandé par le programme : clics (1000), glissés (1002), tout mouvement (1003).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseMode {
    Off,
    Click,
    Drag,
    Motion,
}

/// Les trois modes s'excluent chez alacritty : vim (`mouse=a`, 1002) ne pose que `MOUSE_DRAG`.
pub fn mouse_mode(m: u32) -> MouseMode {
    if m & modes::MOUSE_MOTION != 0 {
        MouseMode::Motion
    } else if m & modes::MOUSE_DRAG != 0 {
        MouseMode::Drag
    } else if m & modes::MOUSE_REPORT_CLICK != 0 {
        MouseMode::Click
    } else {
        MouseMode::Off
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Move,
}

/// Rapport xterm de `b` (`None` : aucun bouton, mouvement seul) en `cell` (colonne, ligne, depuis 0).
/// `None` si la position ne s'encode pas (au-delà de 223 sans `UTF8_MOUSE`, 2015 avec).
pub fn encode_mouse(
    b: Option<ReportButton>,
    a: MouseAction,
    cell: (u16, u16),
    mods: Modifiers,
    modes: u32,
) -> Option<Vec<u8>> {
    let sgr = modes & modes::SGR_MOUSE != 0;
    let mut code: u8 = match b {
        // Relâché hors SGR : bouton 3, lequel n'est pas dit.
        _ if a == MouseAction::Release && !sgr => 3,
        Some(ReportButton::Left) => 0,
        Some(ReportButton::Middle) => 1,
        Some(ReportButton::Right) => 2,
        Some(ReportButton::WheelUp) => 64,
        Some(ReportButton::WheelDown) => 65,
        None => 3,
    };
    if a == MouseAction::Move {
        code += 32;
    }
    code += 4 * u8::from(mods.shift) + 8 * u8::from(mods.alt) + 16 * u8::from(mods.control);
    let (col, line) = (u32::from(cell.0) + 1, u32::from(cell.1) + 1);
    if sgr {
        let end = if a == MouseAction::Release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{code};{col};{line}{end}").into_bytes());
    }
    let mut out = vec![0x1b, b'[', b'M', 32 + code];
    let utf8 = modes & modes::UTF8_MOUSE != 0;
    for v in [col + 32, line + 32] {
        if utf8 && v <= 2047 {
            let mut buf = [0; 4];
            out.extend_from_slice(char::from_u32(v)?.encode_utf8(&mut buf).as_bytes());
        } else if !utf8 && v <= 255 {
            out.push(v as u8);
        } else {
            return None;
        }
    }
    Some(out)
}

/// Molette en lignes : les fractions sont gardées pour l'événement suivant (pavé tactile).
#[derive(Debug, Default)]
pub struct ScrollAccumulator {
    rest: f32,
}

impl ScrollAccumulator {
    /// Lignes entières de `delta_px` (positif : vers le haut, l'historique) à la sensibilité donnée.
    pub fn lines(&mut self, delta_px: f32, cell_h: f32, sensitivity: f32) -> i32 {
        if cell_h <= 0.0 || !delta_px.is_finite() {
            return 0;
        }
        // Sens inversé : le reste de l'autre sens ne retarde pas le premier cran.
        if delta_px != 0.0 && self.rest != 0.0 && (delta_px > 0.0) != (self.rest > 0.0) {
            self.rest = 0.0;
        }
        self.rest += delta_px / cell_h * sensitivity;
        let n = self.rest.trunc();
        self.rest -= n;
        n as i32
    }
}

/// Cellule (colonne, ligne) sous `pos`, bornée à la grille ; `origin` : coin de l'élément.
pub fn cell_at(
    pos: Point<Pixels>,
    origin: Point<Pixels>,
    padding: (f32, f32),
    m: &CellMetrics,
    cols: u16,
    lines: u16,
) -> (u16, u16) {
    let x = (f32::from(pos.x - origin.x) - padding.0) / f32::from(m.width);
    let y = (f32::from(pos.y - origin.y) - padding.1) / f32::from(m.height);
    // `as` sature : négatif → 0, NaN → 0.
    let clamp = |v: f32, n: u16| (v.floor() as u16).min(n.saturating_sub(1));
    (clamp(x, cols), clamp(y, lines))
}

/// Moitié de la cellule sous `pos` (`Left` jusqu'au milieu exclu) : à gauche de la grille `Left`, à
/// droite `Right`.
pub fn side_at(
    pos: Point<Pixels>,
    origin: Point<Pixels>,
    padding: (f32, f32),
    m: &CellMetrics,
    cols: u16,
) -> Side {
    let x = (f32::from(pos.x - origin.x) - padding.0) / f32::from(m.width);
    if x >= f32::from(cols) || (x >= 0.0 && x.fract() >= 0.5) {
        Side::Right
    } else {
        Side::Left
    }
}

/// Glissé au-dessus (positif, vers l'historique) ou au-dessous (négatif) de la grille : lignes à
/// défiler par pas, 1 + distance en lignes / 2, au plus 10 ; 0 dans la grille.
pub fn autoscroll_lines(
    pos: Point<Pixels>,
    origin: Point<Pixels>,
    padding: (f32, f32),
    m: &CellMetrics,
    lines: u16,
) -> i32 {
    let h = f32::from(m.height);
    let top = f32::from(origin.y) + padding.1;
    let bottom = top + h * f32::from(lines);
    let y = f32::from(pos.y);
    let (distance, sign) = if y < top {
        (top - y, 1)
    } else if y >= bottom {
        (y - bottom, -1)
    } else {
        return 0;
    };
    // `as` sature (NaN → 0).
    sign * (1 + (distance / h) as i32 / 2).min(AUTOSCROLL_MAX)
}

#[cfg(test)]
mod tests {
    use gpui::{point, px};

    use super::*;

    fn ctrl() -> Modifiers {
        Modifiers {
            control: true,
            ..Default::default()
        }
    }

    #[test]
    fn sgr_mouse_encoding() {
        let none = Modifiers::default();
        let sgr = modes::SGR_MOUSE | modes::MOUSE_REPORT_CLICK;
        let left = Some(ReportButton::Left);
        let enc = |b, a, cell, mods| encode_mouse(b, a, cell, mods, sgr).unwrap();
        assert_eq!(enc(left, MouseAction::Press, (0, 0), none), b"\x1b[<0;1;1M");
        assert_eq!(
            enc(left, MouseAction::Release, (0, 0), none),
            b"\x1b[<0;1;1m"
        );
        let wheel = Some(ReportButton::WheelUp);
        assert_eq!(
            enc(wheel, MouseAction::Press, (0, 0), ctrl()),
            b"\x1b[<80;1;1M"
        );
        // Glissé du bouton droit, mouvement sans bouton ; pas de limite de position.
        let right = Some(ReportButton::Right);
        assert_eq!(
            enc(right, MouseAction::Move, (4, 9), none),
            b"\x1b[<34;5;10M"
        );
        assert_eq!(
            enc(None, MouseAction::Move, (299, 0), none),
            b"\x1b[<35;300;1M"
        );
    }

    #[test]
    fn x10_mouse_encoding_and_limit() {
        let none = Modifiers::default();
        let left = Some(ReportButton::Left);
        let shift_alt = Modifiers {
            shift: true,
            alt: true,
            ..Default::default()
        };
        let x10 = modes::MOUSE_REPORT_CLICK;
        assert_eq!(
            encode_mouse(left, MouseAction::Press, (0, 0), none, x10).unwrap(),
            b"\x1b[M\x20\x21\x21"
        );
        // Relâché : bouton 3 ; Maj 4 + Alt 8.
        assert_eq!(
            encode_mouse(left, MouseAction::Release, (2, 1), shift_alt, x10).unwrap(),
            [0x1b, b'[', b'M', 32 + 3 + 12, 32 + 3, 32 + 2]
        );
        let wheel = Some(ReportButton::WheelDown);
        assert_eq!(
            encode_mouse(wheel, MouseAction::Press, (0, 0), none, x10).unwrap()[3],
            32 + 65
        );
        // Colonne 223 (222 depuis 0) : dernier octet possible ; au-delà, rien.
        assert_eq!(
            encode_mouse(left, MouseAction::Press, (222, 0), none, x10).unwrap()[4],
            255
        );
        assert_eq!(
            encode_mouse(left, MouseAction::Press, (223, 0), none, x10),
            None
        );
        assert_eq!(
            encode_mouse(left, MouseAction::Press, (300, 0), none, x10),
            None
        );
        assert_eq!(
            encode_mouse(left, MouseAction::Press, (0, 300), none, x10),
            None
        );
        // UTF-8 (1005) : la colonne 300 s'encode en deux octets.
        let utf8 = x10 | modes::UTF8_MOUSE;
        let mut expected = b"\x1b[M\x20".to_vec();
        expected.extend("\u{14d}".as_bytes()); // 300 + 1 + 32 = 333
        expected.push(0x21);
        assert_eq!(
            encode_mouse(left, MouseAction::Press, (300, 0), none, utf8).unwrap(),
            expected
        );
    }

    #[test]
    fn mouse_mode_from_modes() {
        assert_eq!(mouse_mode(0), MouseMode::Off);
        assert_eq!(mouse_mode(modes::MOUSE_REPORT_CLICK), MouseMode::Click);
        assert_eq!(mouse_mode(modes::MOUSE_DRAG), MouseMode::Drag);
        assert_eq!(
            mouse_mode(modes::MOUSE_MOTION | modes::SGR_MOUSE),
            MouseMode::Motion
        );
    }

    #[test]
    fn scroll_accumulator_fractions() {
        let mut acc = ScrollAccumulator::default();
        let got: Vec<i32> = (0..3).map(|_| acc.lines(0.4 * 17.0, 17.0, 1.0)).collect();
        assert_eq!(got, [0, 0, 1]);
        // Sensibilité, vers le bas.
        let mut acc = ScrollAccumulator::default();
        assert_eq!(acc.lines(-17.0, 17.0, 5.0), -5);
        assert_eq!(acc.lines(1.0, 0.0, 1.0), 0);
        // Sens inversé : reste oublié (sinon 0,9 - 1 = -0,1 → 0).
        let mut acc = ScrollAccumulator::default();
        assert_eq!(acc.lines(0.9 * 17.0, 17.0, 1.0), 0);
        assert_eq!(acc.lines(-17.0, 17.0, 1.0), -1);
    }

    #[test]
    fn side_and_autoscroll_steps() {
        let m = CellMetrics::FALLBACK; // 8 × 17
        let o = point(px(0.), px(0.));
        let side = |x: f32| side_at(point(px(x), px(10.)), o, (8., 6.), &m, 10);
        assert_eq!(side(8. + 3.9), Side::Left);
        assert_eq!(side(8. + 4.), Side::Right);
        assert_eq!((side(0.), side(500.)), (Side::Left, Side::Right));
        let lines = |y: f32| autoscroll_lines(point(px(10.), px(y)), o, (8., 6.), &m, 3);
        // Grille de 6 à 57 px : rien dedans ; juste au-dessus 1, puis +1 toutes les 2 lignes, 10 au
        // plus ; au-dessous, vers le bas.
        assert_eq!((lines(6.), lines(56.)), (0, 0));
        assert_eq!((lines(5.), lines(6. - 17. * 2.)), (1, 2));
        assert_eq!(lines(-5000.), 10);
        assert_eq!((lines(57.), lines(57. + 17. * 4.)), (-1, -3));
    }

    #[test]
    fn cell_at_clamps() {
        let m = CellMetrics::FALLBACK; // 8 × 17
        let origin = point(px(100.), px(50.));
        let at = |x: f32, y: f32| cell_at(point(px(x), px(y)), origin, (8., 6.), &m, 10, 5);
        assert_eq!(at(108., 56.), (0, 0));
        assert_eq!(at(108. + 8. * 3. + 7., 56. + 17. * 2. + 1.), (3, 2));
        // Marge, hors de l'élément, au-delà de la grille : bornés.
        assert_eq!(at(0., 0.), (0, 0));
        assert_eq!(at(5000., 5000.), (9, 4));
        assert_eq!(cell_at(origin, origin, (0., 0.), &m, 0, 0), (0, 0));
    }
}
