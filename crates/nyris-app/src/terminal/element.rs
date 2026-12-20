//! Élément du terminal : mesure la grille, met en forme les lignes du modèle (cache par ligne) et
//! peint fonds, texte, soulignés, barrés et curseur. Une grille d'une autre taille que la vue (client
//! non pilote, spec §5.7.4) est peinte telle quelle dans un masque de contenu : rognée, ou avec marge.

use std::collections::HashMap;
use std::ops::Range;

use gpui::{
    App, Bounds, ContentMask, Element, ElementId, Entity, Font, FontStyle, FontWeight,
    GlobalElementId, Hsla, InspectorElementId, LayoutId, Pixels, ShapedLine, SharedString,
    StrikethroughStyle, Style, TextAlign, TextRun, UnderlineStyle, Window, fill, outline, point,
    px, relative, size,
};
use nyris_protocol::term::{cells, modes};
use nyris_protocol::v1;

use super::metrics::grid_size;
use super::theme::{CellStyle, ColorOpts, Rgb, UnderlineKind, effective_cursor, resolve};
use super::view::TerminalView;
use crate::settings::CursorStyle;

/// Numéro alacritty du fond par défaut (surcharge OSC 11).
const BG: u16 = 257;
/// Numéro alacritty de la couleur du curseur (surcharge OSC 12).
const CURSOR: u16 = 258;
const CURSOR_THICKNESS: Pixels = px(2.0);

/// Ligne prête à mettre en forme : texte (une entrée par cellule, espacement → espace), styles et
/// plages de fond hors fond par défaut, en colonnes.
#[derive(Clone, Default)]
pub struct LineInput {
    pub text: SharedString,
    pub runs: Vec<TextRun>,
    pub bgs: Bgs,
}

/// Plages de colonnes et leur fond.
pub type Bgs = Vec<(Range<u16>, Hsla)>;

pub fn hsla(c: Rgb) -> Hsla {
    gpui::rgb(u32::from_be_bytes([0, c[0], c[1], c[2]])).into()
}

/// Ce qui sert à résoudre les couleurs d'une ligne.
struct Look<'a> {
    view: &'a TerminalView,
    bg: Rgb,
    opts: ColorOpts,
}

impl Look<'_> {
    fn style(&self, cell: &nyris_protocol::term::Cell) -> CellStyle {
        let v = self.view;
        resolve(
            cell.fg,
            cell.bg,
            cell.underline,
            cell.flags,
            v.palette,
            &v.model.colors,
            self.opts,
        )
    }

    fn font(&self, style: &CellStyle) -> Font {
        let mut font = self.view.font.clone();
        if style.bold {
            font.weight = FontWeight::BOLD;
        }
        if style.italic {
            font.style = FontStyle::Italic;
        }
        font
    }

    fn line(&self, row: &v1::Row) -> LineInput {
        let mut text = String::new();
        let mut runs: Vec<TextRun> = Vec::new();
        let mut bgs = Bgs::new();
        let mut last: Option<CellStyle> = None;
        for (col, cell) in cells(row).iter().enumerate() {
            let col = col as u16;
            let style = self.style(cell);
            // Une entrée par cellule : `force_width` aligne alors chaque glyphe sur sa colonne.
            let s = if cell.width == 0 { " " } else { cell.text };
            text.push_str(s);
            match runs.last_mut() {
                Some(run) if last == Some(style) => run.len += s.len(),
                _ => runs.push(self.run(s.len(), &style)),
            }
            last = Some(style);
            if style.bg != self.bg {
                let bg = hsla(style.bg);
                match bgs.last_mut() {
                    Some((range, color)) if range.end == col && *color == bg => range.end += 1,
                    _ => bgs.push((col..col + 1, bg)),
                }
            }
        }
        LineInput {
            text: text.into(),
            runs,
            bgs,
        }
    }

    fn run(&self, len: usize, style: &CellStyle) -> TextRun {
        let color = hsla(style.fg);
        TextRun {
            len,
            font: self.font(style),
            color,
            background_color: None,
            // ponytail: double, pointillé et tireté peints en simple (gpui n'a que droit et ondulé).
            underline: style.underline.map(|kind| UnderlineStyle {
                thickness: px(1.0),
                color: Some(style.underline_color.map_or(color, hsla)),
                wavy: kind == UnderlineKind::Curly,
            }),
            strikethrough: style.strike.then_some(StrikethroughStyle {
                thickness: px(1.0),
                color: Some(color),
            }),
        }
    }
}

pub struct TerminalElement {
    view: Entity<TerminalView>,
}

impl TerminalElement {
    pub fn new(view: Entity<TerminalView>) -> Self {
        Self { view }
    }
}

pub struct Cursor {
    bounds: Bounds<Pixels>,
    style: CursorStyle,
    hollow: bool,
    color: Hsla,
    /// Caractère sous un curseur bloc plein, recoloré.
    text: Option<ShapedLine>,
}

pub struct Prepaint {
    bg: Hsla,
    /// Origine de la première cellule, taille d'une cellule.
    origin: gpui::Point<Pixels>,
    cell: gpui::Size<Pixels>,
    lines: Vec<(ShapedLine, Bgs)>,
    cursor: Option<Cursor>,
}

impl Element for TerminalElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.flex_grow = 1.;
        style.min_size.height = px(0.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepaint {
        self.view
            .update(cx, |view, cx| view.prepare(bounds, window, cx))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        p: &mut Prepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.paint_quad(fill(bounds, p.bg));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for (i, (line, bgs)) in p.lines.iter().enumerate() {
                let y = p.origin.y + p.cell.height * i as f32;
                for (range, color) in bgs {
                    let x = p.origin.x + p.cell.width * f32::from(range.start);
                    let w = p.cell.width * f32::from(range.end - range.start);
                    window.paint_quad(fill(
                        Bounds::new(point(x, y), size(w, p.cell.height)),
                        *color,
                    ));
                }
                line.paint(
                    point(p.origin.x, y),
                    p.cell.height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            }
            if let Some(c) = &p.cursor {
                paint_cursor(c, p.cell.height, window, cx);
            }
        });
    }
}

fn paint_cursor(c: &Cursor, line_height: Pixels, window: &mut Window, cx: &mut App) {
    let b = c.bounds;
    if c.hollow {
        window.paint_quad(outline(b, c.color, gpui::BorderStyle::Solid));
        return;
    }
    let rect = match c.style {
        CursorStyle::Block => b,
        CursorStyle::Bar => Bounds::new(b.origin, size(CURSOR_THICKNESS, b.size.height)),
        CursorStyle::Underline => Bounds::new(
            point(b.origin.x, b.origin.y + b.size.height - CURSOR_THICKNESS),
            size(b.size.width, CURSOR_THICKNESS),
        ),
    };
    window.paint_quad(fill(rect, c.color));
    if let Some(text) = &c.text {
        text.paint(b.origin, line_height, TextAlign::Left, None, window, cx)
            .ok();
    }
}

impl TerminalView {
    /// Mesure la grille (taille envoyée par la vue si elle change), puis met en forme les lignes
    /// visibles et le curseur.
    fn prepare(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> Prepaint {
        let m = self.metrics;
        let pad = self.settings.padding;
        let fit = grid_size(bounds.size, pad, &m);
        self.measured(fit, cx);
        let bg = self
            .model
            .colors
            .get(&BG)
            .copied()
            .unwrap_or(self.palette.bg);
        let min_contrast = self
            .settings
            .minimum_contrast
            .unwrap_or_else(|| super::theme::min_contrast_auto(bg));
        let opts = ColorOpts {
            bold_is_bright: self.settings.bold_is_bright,
            min_contrast,
        };
        // Lignes qui tiennent dans la vue : celles de la grille au plus.
        let visible = fit.map_or(0, |(_, rows)| rows.min(self.model.lines)) as usize;
        let font_size = px(self.settings.font_size);
        let mut old = std::mem::take(&mut self.line_cache);
        let mut cache = HashMap::with_capacity(visible);
        let look = Look {
            view: self,
            bg,
            opts,
        };
        let viewport = self.model.viewport();
        let empty = v1::Row::default();
        let mut lines = Vec::with_capacity(visible);
        for (v, row) in viewport.iter().take(visible).enumerate() {
            let rev = self.model.row_rev(v);
            let input: &LineInput = cache.entry(rev).or_insert_with(|| {
                old.remove(&rev)
                    .unwrap_or_else(|| look.line(row.unwrap_or(&empty)))
            });
            let shaped = window.text_system().shape_line(
                input.text.clone(),
                font_size,
                &input.runs,
                Some(m.width),
            );
            lines.push((shaped, input.bgs.clone()));
        }

        let origin = bounds.origin + point(px(pad.0), px(pad.1));
        let cursor = self.cursor(visible, &look, font_size, origin, window);
        self.line_cache = cache;
        #[cfg(test)]
        {
            self.painted_lines = lines.iter().map(|(l, _)| l.text.clone()).collect();
            self.painted_fg = (0..visible)
                .map(|v| {
                    let input = &self.line_cache[&self.model.row_rev(v)];
                    input.runs.first().map(|r| r.color)
                })
                .collect();
        }
        Prepaint {
            bg: hsla(bg),
            origin,
            cell: size(m.width, m.height),
            lines,
            cursor,
        }
    }

    fn cursor(
        &self,
        visible: usize,
        look: &Look,
        font_size: Pixels,
        origin: gpui::Point<Pixels>,
        window: &mut Window,
    ) -> Option<Cursor> {
        let model = &self.model;
        let row = model.cursor.line as usize + model.display_offset;
        if model.modes & modes::SHOW_CURSOR == 0 || row >= visible {
            return None;
        }
        let (style, blink) = effective_cursor(
            self.settings.cursor_style,
            self.settings.cursor_blink,
            model.cursor_shape,
            model.cursor_blinking,
            model.cursor_style_set,
        );
        if self.focused && blink && !self.blink_on {
            return None;
        }
        let col = model.cursor.col as usize;
        let empty = v1::Row::default();
        let cells = cells(model.row_at(model.cursor.line.into()).unwrap_or(&empty));
        let cell = cells.get(col);
        let wide = cell.is_some_and(|c| c.width == 2);
        let m = self.metrics;
        let origin = origin + point(m.width * col as f32, m.height * row as f32);
        let width = if wide { m.width * 2.0 } else { m.width };
        let color = model
            .colors
            .get(&CURSOR)
            .copied()
            .unwrap_or(self.palette.cursor);
        let hollow = !self.focused;
        let text = (style == CursorStyle::Block && !hollow)
            .then_some(cell)
            .flatten()
            .filter(|c| c.width > 0 && !c.text.trim().is_empty())
            .map(|c| {
                let mut s = look.style(c);
                s.fg = self.palette.cursor_text;
                let run = look.run(c.text.len(), &s);
                window.text_system().shape_line(
                    SharedString::from(c.text.to_owned()),
                    font_size,
                    &[run],
                    Some(m.width),
                )
            });
        Some(Cursor {
            bounds: Bounds::new(origin, size(width, m.height)),
            style,
            hollow,
            color: hsla(color),
            text,
        })
    }
}
