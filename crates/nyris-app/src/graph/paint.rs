//! Dessin d'une ligne du graphe : formes pures à 100 % (`row_shapes`), peintes dans un `canvas` au zoom
//! de l'interface (`paint_shapes`).

use gpui::{App, Bounds, ContentMask, Hsla, PathBuilder, Window, fill, point, px, size};
use nyris_protocol::graph::SegKind;
use nyris_protocol::v1::{self, GraphRefKind as K};

use super::cache::Row;

/// Hauteur d'une ligne, largeur d'un couloir, épaisseur des traits, rayon des coudes et des nœuds, à
/// 100 % : peints à travers `nyris_ui::zoom::scaled`.
pub(crate) const ROW_H: f32 = 26.;
pub(crate) const LANE_W: f32 = 14.;
const STROKE: f32 = 2.;
const CURVE_R: f32 = 5.;
const NODE_R: f32 = 4.;
/// Ordonnée du nœud.
const NODE_Y: f32 = ROW_H / 2.;
/// Couloirs montrés au plus ; au-delà, la colonne défile.
pub(crate) const MAX_LANES: u32 = 24;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shape {
    Quad {
        x: f32,
        y0: f32,
        y1: f32,
        color: u8,
    },
    Curve {
        from: (f32, f32),
        to: (f32, f32),
        color: u8,
    },
    Disk {
        lane: u16,
        color: u8,
    },
    Ring {
        lane: u16,
        color: u8,
    },
}

/// Abscisse du milieu du couloir `lane`.
fn x(lane: u16) -> f32 {
    LANE_W * f32::from(lane) + LANE_W / 2.
}

/// Trait du couloir `a` en `y0` au couloir `b` en `y1` : droit sur un même couloir, sinon une courbe.
fn link(a: u16, b: u16, y0: f32, y1: f32, color: u8) -> Shape {
    if a == b {
        Shape::Quad {
            x: x(a),
            y0,
            y1,
            color,
        }
    } else {
        Shape::Curve {
            from: (x(a), y0),
            to: (x(b), y1),
            color,
        }
    }
}

/// Formes de la ligne `r`, traits puis nœud : un disque, un anneau pour une fusion (2 parents ou plus).
pub(crate) fn row_shapes(r: &Row) -> Vec<Shape> {
    let mut out: Vec<Shape> = (r.segments.iter())
        .map(|s| match s.kind {
            SegKind::Through => link(s.from, s.to, 0., ROW_H, s.color),
            SegKind::IntoNode => link(s.from, s.to, 0., NODE_Y, s.color),
            SegKind::FromNode => link(s.from, s.to, NODE_Y, ROW_H, s.color),
        })
        .collect();
    let (lane, color) = (r.lane, r.color);
    out.push(match r.parents.len() >= 2 {
        true => Shape::Ring { lane, color },
        false => Shape::Disk { lane, color },
    });
    out
}

/// La ligne `r` porte la référence `WORKSPACE` de l'espace `space` : son nœud porte un anneau au premier plan.
pub(crate) fn is_here(r: &Row, table: &[v1::GraphRef], space: &str) -> bool {
    !space.is_empty()
        && r.refs.iter().any(|&i| {
            table
                .get(i as usize)
                .is_some_and(|t| t.kind() == K::Workspace && t.workspace_id == space)
        })
}

/// Peint `shapes` dans `bounds` (colonne du graphe), décalées de `offset` px à 100 % vers la gauche,
/// au zoom `z` ; couleur `lanes[c]`, nœud en `head` si `here`, fond `bg` d'un anneau.
pub(crate) struct Painter {
    pub shapes: Vec<Shape>,
    pub offset: f32,
    pub z: f32,
    pub lanes: [Hsla; 8],
    pub head: Option<Hsla>,
    pub bg: Hsla,
}

impl Painter {
    pub(crate) fn paint(self, bounds: Bounds<gpui::Pixels>, window: &mut Window, _: &mut App) {
        let z = self.z;
        let at = |(x, y): (f32, f32)| {
            point(
                bounds.origin.x + px((x - self.offset) * z),
                bounds.origin.y + px(y * z),
            )
        };
        let tone = |c: u8| self.lanes[usize::from(c) % 8];
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for shape in &self.shapes {
                match *shape {
                    Shape::Quad { x, y0, y1, color } => {
                        let origin = at((x - STROKE / 2., y0));
                        let r = Bounds::new(origin, size(px(STROKE * z), px((y1 - y0) * z)));
                        window.paint_quad(fill(r, tone(color)));
                    }
                    Shape::Curve { from, to, color } => {
                        let (x0, y0, x1, y1) = (from.0, from.1, to.0, to.1);
                        let (ym, dir) = ((y0 + y1) / 2., (x1 - x0).signum());
                        let mut p = PathBuilder::stroke(px(STROKE * z));
                        p.move_to(at((x0, y0)));
                        p.line_to(at((x0, ym - CURVE_R)));
                        p.curve_to(at((x0 + dir * CURVE_R, ym)), at((x0, ym)));
                        p.line_to(at((x1 - dir * CURVE_R, ym)));
                        p.curve_to(at((x1, ym + CURVE_R)), at((x1, ym)));
                        p.line_to(at((x1, y1)));
                        if let Ok(path) = p.build() {
                            window.paint_path(path, tone(color));
                        }
                    }
                    Shape::Disk { lane, color } | Shape::Ring { lane, color } => {
                        let ring = matches!(shape, Shape::Ring { .. });
                        let color = self.head.unwrap_or_else(|| tone(color));
                        let origin = at((x(lane) - NODE_R, NODE_Y - NODE_R));
                        let side = px(2. * NODE_R * z);
                        let node = fill(Bounds::new(origin, size(side, side)), color)
                            .corner_radii(px(NODE_R * z));
                        window.paint_quad(match ring {
                            true => node
                                .background(self.bg)
                                .border_widths(px(STROKE * z))
                                .border_color(color),
                            false => node,
                        });
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use nyris_protocol::graph::Segment;

    use super::*;

    fn seg(kind: SegKind, from: u16, to: u16) -> Segment {
        Segment {
            kind,
            from,
            to,
            color: 2,
        }
    }

    fn row(segments: Vec<Segment>, parents: usize) -> Row {
        Row {
            segments,
            parents: vec![0; parents],
            color: 1,
            ..Default::default()
        }
    }

    #[test]
    fn shapes_for_rows() {
        let quad = |y0, y1| Shape::Quad {
            x: 7.,
            y0,
            y1,
            color: 2,
        };
        let shapes = row_shapes(&row(vec![seg(SegKind::Through, 0, 0)], 1));
        assert_eq!(shapes[0], quad(0., 26.));
        assert_eq!(shapes[1], Shape::Disk { lane: 0, color: 1 });
        let shapes = row_shapes(&row(vec![seg(SegKind::Through, 1, 0)], 1));
        assert_eq!(
            shapes[0],
            Shape::Curve {
                from: (21., 0.),
                to: (7., 26.),
                color: 2
            }
        );
        let shapes = row_shapes(&row(
            vec![seg(SegKind::IntoNode, 0, 0), seg(SegKind::FromNode, 0, 0)],
            1,
        ));
        assert_eq!(shapes[..2], [quad(0., 13.), quad(13., 26.)]);
        let shapes = row_shapes(&row(vec![seg(SegKind::IntoNode, 2, 0)], 2));
        assert_eq!(
            shapes[0],
            Shape::Curve {
                from: (35., 0.),
                to: (7., 13.),
                color: 2
            }
        );
        assert_eq!(shapes[1], Shape::Ring { lane: 0, color: 1 });
    }

    #[test]
    fn here_node_is_amber() {
        let table = [
            v1::GraphRef {
                kind: K::Local.into(),
                workspace_id: "lab".into(),
                ..Default::default()
            },
            v1::GraphRef {
                kind: K::Workspace.into(),
                workspace_id: "lab".into(),
                ..Default::default()
            },
        ];
        let at = |refs: Vec<u32>| Row {
            refs,
            ..Default::default()
        };
        assert!(is_here(&at(vec![1]), &table, "lab"));
        assert!(!is_here(&at(vec![1]), &table, "api"));
        assert!(
            !is_here(&at(vec![0]), &table, "lab"),
            "branche, pas l'espace"
        );
        assert!(!is_here(&at(vec![9]), &table, "lab"));
        assert!(!is_here(&at(vec![1]), &table, ""));
    }
}
