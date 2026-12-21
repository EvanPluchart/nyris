//! Élément du terminal : mesure la grille, met en forme les lignes du modèle (cache par ligne) et
//! peint fonds, texte, soulignés, barrés et curseur. Une grille d'une autre taille que la vue (client
//! non pilote, spec §5.7.4) est peinte telle quelle dans un masque de contenu : rognée, ou avec marge.

use std::collections::HashMap;
use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, ContentMask, CursorStyle as Pointer, DispatchPhase, Element,
    ElementId, ElementInputHandler, Entity, Font, FontStyle, FontWeight, GlobalElementId, Hitbox,
    HitboxBehavior, Hsla, InputHandler, InspectorElementId, LayoutId, MouseDownEvent,
    MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Role, ScrollEvent, ShapedLine,
    SharedString, StrikethroughStyle, Style, TextAlign, TextInputConfiguration, TextRun,
    UTF16Selection, UnderlineStyle, Window, fill, outline, point, px, relative, size,
    underline_y_offset,
};
use nyris_protocol::term::{cells, modes};
use nyris_protocol::v1;

use super::metrics::grid_size;
use super::search::{ACTIVE_BG, ACTIVE_BORDER, MATCH_BG};
use super::theme::{CellStyle, ColorOpts, Rgb, UnderlineKind, effective_cursor, resolve};
use super::view::TerminalView;
use crate::settings::CursorStyle;

/// Numéro alacritty du fond par défaut (surcharge OSC 11).
const BG: u16 = 257;
/// Numéro alacritty de la couleur du curseur (surcharge OSC 12).
const CURSOR: u16 = 258;
const CURSOR_THICKNESS: Pixels = px(2.0);
/// Soulignés peints par l'élément : épaisseur, écart entre les deux traits du double, pas des
/// points et des tirets.
const UNDERLINE_THICKNESS: Pixels = px(1.0);
const DOUBLE_GAP: Pixels = px(2.0);
const DOT: (Pixels, Pixels) = (px(1.0), px(1.0));
const DASH: (Pixels, Pixels) = (px(3.0), px(2.0));

/// Ligne prête à mettre en forme : texte (une entrée par cellule, espacement → espace), styles et
/// plages de fond hors fond par défaut, en colonnes.
#[derive(Clone, Default)]
pub struct LineInput {
    pub text: SharedString,
    pub runs: Vec<TextRun>,
    pub bgs: Bgs,
    /// Soulignés double, pointillé et tireté (gpui ne peint que le simple et l'ondulé), en colonnes.
    pub underlines: Underlines,
    /// Octet de début de chaque cellule dans `text`.
    pub offsets: Vec<usize>,
}

impl LineInput {
    /// Octets des colonnes `cols` (au-delà du texte : sa fin).
    fn bytes(&self, cols: &Range<u16>) -> Range<usize> {
        let at = |c: u16| {
            self.offsets
                .get(usize::from(c))
                .copied()
                .unwrap_or(self.text.len())
        };
        at(cols.start)..at(cols.end)
    }
}

/// `runs` avec les octets `sel` recolorés en `color` (texte sélectionné).
fn recolor(runs: &[TextRun], sel: Range<usize>, color: Hsla) -> Vec<TextRun> {
    let mut out = Vec::with_capacity(runs.len() + 2);
    let mut pos = 0;
    for run in runs {
        let (start, end) = (pos, pos + run.len);
        pos = end;
        let cuts = [
            start,
            sel.start.clamp(start, end),
            sel.end.clamp(start, end),
            end,
        ];
        for w in cuts.windows(2).filter(|w| w[1] > w[0]) {
            let mut part = run.clone();
            part.len = w[1] - w[0];
            if w[0] >= sel.start && w[1] <= sel.end {
                part.color = color;
            }
            out.push(part);
        }
    }
    out
}

/// Plages de colonnes et leur fond.
pub type Bgs = Vec<(Range<u16>, Hsla)>;
/// Plages de colonnes soulignées par l'élément, genre et couleur.
pub type Underlines = Vec<(Range<u16>, UnderlineKind, Hsla)>;

/// Italique de `base` : à sa graisse si la face existe (`has_face`), sinon en 400, qui existe
/// toujours ; jamais l'italique d'une graisse absente, que le système synthétiserait (report 17).
pub fn italic_font(base: &Font, has_face: impl Fn(&Font) -> bool) -> Font {
    let mut font = base.clone();
    font.style = FontStyle::Italic;
    if font.weight != FontWeight::NORMAL && !has_face(&font) {
        font.weight = FontWeight::NORMAL;
    }
    font
}

/// Italique et gras italique de `base`. Une face absente se résout vers la même que l'italique 400
/// (choix de la plus proche) : c'est ainsi qu'on la reconnaît.
pub fn italic_fonts(base: &Font, cx: &App) -> [Font; 2] {
    let ts = cx.text_system();
    let has_face = |f: &Font| {
        let regular = Font {
            weight: FontWeight::NORMAL,
            ..f.clone()
        };
        ts.resolve_font(f) != ts.resolve_font(&regular)
    };
    let bold = Font {
        weight: FontWeight::BOLD,
        ..base.clone()
    };
    [italic_font(base, has_face), italic_font(&bold, has_face)]
}

/// Traits d'un souligné double, pointillé ou tireté de `width` à partir de `origin` (où gpui peint
/// le simple), peints par `paint_quad`, sans dépasser la plage.
fn underline_strokes(
    kind: UnderlineKind,
    origin: Point<Pixels>,
    width: Pixels,
) -> Vec<Bounds<Pixels>> {
    let stroke =
        |x: Pixels, y: Pixels, w: Pixels| Bounds::new(point(x, y), size(w, UNDERLINE_THICKNESS));
    let (on, off) = match kind {
        // De part et d'autre de la ligne du simple : le second trait reste dans la cellule.
        UnderlineKind::Double => {
            let top = origin.y - DOUBLE_GAP / 2.;
            return vec![
                stroke(origin.x, top, width),
                stroke(origin.x, top + DOUBLE_GAP, width),
            ];
        }
        UnderlineKind::Dotted => DOT,
        UnderlineKind::Dashed => DASH,
        UnderlineKind::Single | UnderlineKind::Curly => {
            return vec![stroke(origin.x, origin.y, width)];
        }
    };
    let end = origin.x + width;
    let mut x = origin.x;
    let mut out = Vec::new();
    while x < end {
        out.push(stroke(x, origin.y, on.min(end - x)));
        x += on + off;
    }
    out
}

pub fn hsla(c: Rgb) -> Hsla {
    gpui::rgb(u32::from_be_bytes([0, c[0], c[1], c[2]])).into()
}

/// Ce qui sert à résoudre les couleurs d'une ligne.
struct Look<'a> {
    view: &'a TerminalView,
    bg: Rgb,
    opts: ColorOpts,
}

/// Peint par l'élément plutôt que par gpui (qui n'a que le simple et l'ondulé).
fn painted_here(kind: UnderlineKind) -> bool {
    !matches!(kind, UnderlineKind::Single | UnderlineKind::Curly)
}

impl Look<'_> {
    fn style(&self, cell: &nyris_protocol::term::Cell) -> CellStyle {
        let v = self.view;
        resolve(
            cell.fg,
            cell.bg,
            cell.underline,
            cell.flags,
            &v.palette,
            &v.model.colors,
            self.opts,
        )
    }

    fn font(&self, style: &CellStyle) -> Font {
        let v = self.view;
        match (style.bold, style.italic) {
            (false, false) => v.font.clone(),
            (true, false) => Font {
                weight: FontWeight::BOLD,
                ..v.font.clone()
            },
            (bold, true) => v.italic_fonts[usize::from(bold)].clone(),
        }
    }

    fn line(&self, row: &v1::Row) -> LineInput {
        let mut text = String::new();
        let mut offsets = Vec::new();
        let mut runs: Vec<TextRun> = Vec::new();
        let mut bgs = Bgs::new();
        let mut underlines = Underlines::new();
        let mut last: Option<CellStyle> = None;
        for (col, cell) in cells(row).iter().enumerate() {
            let col = col as u16;
            let style = self.style(cell);
            // Une entrée par cellule : `force_width` aligne alors chaque glyphe sur sa colonne.
            let s = if cell.width == 0 { " " } else { cell.text };
            offsets.push(text.len());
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
            if let Some(kind) = style.underline.filter(|&k| painted_here(k)) {
                let color = hsla(style.underline_color.unwrap_or(style.fg));
                match underlines.last_mut() {
                    Some((range, k, c)) if range.end == col && *k == kind && *c == color => {
                        range.end += 1
                    }
                    _ => underlines.push((col..col + 1, kind, color)),
                }
            }
        }
        LineInput {
            text: text.into(),
            runs,
            bgs,
            underlines,
            offsets,
        }
    }

    fn run(&self, len: usize, style: &CellStyle) -> TextRun {
        let color = hsla(style.fg);
        TextRun {
            len,
            font: self.font(style),
            color,
            background_color: None,
            // Double, pointillé et tireté : peints par l'élément (`LineInput::underlines`).
            underline: style
                .underline
                .filter(|&k| !painted_here(k))
                .map(|kind| UnderlineStyle {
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
    /// Libellé, valeur (lignes visibles) et description (ligne du curseur) pour le lecteur
    /// d'écran ; calculés seulement quand l'accessibilité est active.
    a11y: Option<[String; 3]>,
}

impl TerminalElement {
    pub fn new(view: Entity<TerminalView>) -> Self {
        Self { view, a11y: None }
    }
}

/// Texte d'une rangée pour le lecteur d'écran, gardé par révision.
#[derive(Default)]
pub struct A11yRow {
    /// Caractères des cellules (espacements sautés).
    text: String,
    cells: usize,
    wrapped: bool,
}

fn a11y_row(row: &v1::Row) -> A11yRow {
    let cells = cells(row);
    A11yRow {
        text: cells
            .iter()
            .filter(|c| c.width > 0)
            .map(|c| c.text)
            .collect(),
        cells: cells.len(),
        wrapped: row.wrapped,
    }
}

impl TerminalView {
    /// Textes lus par le lecteur d'écran : libellé, valeur (lignes logiques visibles, comme
    /// `ScreenModel::visible_text`), description. Seules les rangées de révision nouvelle sont
    /// relues (report 26).
    pub(super) fn a11y_texts(&mut self) -> [String; 3] {
        let model = &self.model;
        let cols = usize::from(model.cols);
        let mut old = std::mem::take(&mut self.a11y_rows);
        let mut lines = Vec::new();
        let mut line = String::new();
        for (v, row) in model.viewport().into_iter().enumerate() {
            let rev = model.row_rev(v);
            let r = self.a11y_rows.entry(rev).or_insert_with(|| {
                old.remove(&rev).unwrap_or_else(|| {
                    #[cfg(test)]
                    {
                        self.a11y_rows_built += 1;
                    }
                    a11y_row(row.unwrap_or(&v1::Row::default()))
                })
            });
            // Comme `logical_lines` : rangée repliée recollée à la suivante, cellules vides de fin
            // rendues en espaces.
            line.push_str(&r.text);
            if r.wrapped {
                line.extend(std::iter::repeat_n(' ', cols.saturating_sub(r.cells)));
            } else {
                lines.push(line.trim_end().to_owned());
                line.clear();
            }
        }
        if !line.is_empty() {
            lines.push(line.trim_end().to_owned());
        }
        let mut label = match &model.title {
            Some(title) => format!("Terminal — {title}"),
            None => "Terminal".into(),
        };
        // Ligne du curseur : relue seulement si ses rangées (ou la largeur) changent.
        let key = (model.cols, model.cursor_line_revs());
        let cursor_line = match &self.a11y_cursor_line {
            Some((k, text)) if *k == key => text.clone(),
            _ => {
                #[cfg(test)]
                {
                    self.a11y_rows_built += 1;
                }
                let text = model.cursor_line_text();
                self.a11y_cursor_line = Some((key, text.clone()));
                text
            }
        };
        let mut description = format!("Ligne du curseur : {cursor_line}");
        // Mode marque : annoncé, avec la ligne que la marque occupe.
        if let Some(at) = self.marking {
            label = format!("Sélection au clavier — {label}");
            let text = model.row_at(at.line).map(a11y_row).unwrap_or_default().text;
            description = format!("Ligne de la marque : {}", text.trim_end());
        }
        [label, lines.join("\n"), description]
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
    /// Pré-édition de l'IME, au curseur.
    preedit: Option<(Point<Pixels>, ShapedLine)>,
    /// Origine de la première cellule, taille d'une cellule.
    origin: gpui::Point<Pixels>,
    cell: gpui::Size<Pixels>,
    lines: Vec<(ShapedLine, Bgs, Underlines)>,
    /// Colonnes sélectionnées de chaque ligne peinte.
    selection: Vec<Option<Range<u16>>>,
    selection_bg: Hsla,
    /// Correspondances de la recherche de chaque ligne peinte, et si c'est l'active.
    found: Vec<Vec<(Range<u16>, bool)>>,
    cursor: Option<Cursor>,
    /// Marque du mode marque, par-dessus le curseur.
    mark: Option<Cursor>,
    hitbox: Hitbox,
}

impl Element for TerminalElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepaint;

    fn id(&self) -> Option<ElementId> {
        Some("terminal".into())
    }

    fn a11y_role(&self) -> Option<Role> {
        Some(Role::Terminal)
    }

    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        if let Some([label, value, description]) = &self.a11y {
            node.set_label(label.as_str());
            node.set_value(value.as_str());
            node.set_description(description.as_str());
        }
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
        // Avant `prepaint` : `write_a11y_info` est appelé entre les deux, sans fenêtre.
        self.a11y = window
            .is_a11y_active()
            .then(|| self.view.update(cx, |v, _| v.a11y_texts()));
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
        let focus = self.view.read(cx).focus_handle().clone();
        let handler = TerminalInputHandler {
            inner: ElementInputHandler::new(bounds, self.view.clone()),
        };
        window.handle_input(&focus, handler, cx);
        self.mouse_listeners(bounds.origin, &p.hitbox, window, cx);
        window.paint_quad(fill(bounds, p.bg));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for (i, (line, bgs, underlines)) in p.lines.iter().enumerate() {
                let y = p.origin.y + p.cell.height * i as f32;
                let area = |range: &Range<u16>| {
                    let x = p.origin.x + p.cell.width * f32::from(range.start);
                    let w = p.cell.width * f32::from(range.end - range.start);
                    Bounds::new(point(x, y), size(w, p.cell.height))
                };
                for (range, color) in bgs {
                    window.paint_quad(fill(area(range), *color));
                }
                // Correspondances de la recherche sous la sélection ; l'active, bordée.
                for (range, active) in &p.found[i] {
                    let bounds = area(range);
                    if *active {
                        window.paint_quad(fill(bounds, hsla(ACTIVE_BG)));
                        window.paint_quad(outline(
                            bounds,
                            hsla(ACTIVE_BORDER),
                            gpui::BorderStyle::Solid,
                        ));
                    } else {
                        window.paint_quad(fill(bounds, hsla(MATCH_BG)));
                    }
                }
                if let Some(range) = &p.selection[i] {
                    window.paint_quad(fill(area(range), p.selection_bg));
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
                // À la hauteur où gpui peint le simple.
                let under = y + underline_y_offset(p.cell.height, line.ascent, line.descent);
                for (range, kind, color) in underlines {
                    let x = p.origin.x + p.cell.width * f32::from(range.start);
                    let w = p.cell.width * f32::from(range.end - range.start);
                    for stroke in underline_strokes(*kind, point(x, under), w) {
                        window.paint_quad(fill(stroke, *color));
                    }
                }
            }
            for c in p.cursor.iter().chain(&p.mark) {
                paint_cursor(c, p.cell.height, window, cx);
            }
            if let Some((origin, line)) = &p.preedit {
                let back = Bounds::new(*origin, size(line.width, p.cell.height));
                window.paint_quad(fill(back, p.bg));
                line.paint(*origin, p.cell.height, TextAlign::Left, None, window, cx)
                    .ok();
            }
        });
    }
}

impl TerminalElement {
    /// Pointeur (main sur un lien, ⌘ ou Ctrl tenu ; I-beam sur la grille, flèche quand le programme
    /// reçoit la souris) et écouteurs :
    /// appui et molette sur l'élément ; mouvement et relâché partout (un glissé sort de la vue).
    fn mouse_listeners(
        &self,
        origin: Point<Pixels>,
        hitbox: &Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mods = window.modifiers();
        let view = self.view.read(cx);
        let reported = view.mouse_reported(mods);
        let pointer = if view.hover.is_some() && mods.secondary(cx) {
            Pointer::PointingHand
        } else if reported {
            Pointer::Arrow
        } else {
            Pointer::IBeam
        };
        window.set_cursor_style(pointer, hitbox);
        #[cfg(test)]
        self.view
            .update(cx, |v, _| v.painted_pointer = Some(pointer));
        let (view, hb) = (self.view.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && hb.is_hovered(window) {
                view.update(cx, |v, cx| v.mouse_down(e, origin, window, cx));
            }
        });
        let (view, hb) = (self.view.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                let hovered = hb.is_hovered(window);
                view.update(cx, |v, cx| v.mouse_move(e, origin, hovered, cx));
            }
        });
        let view = self.view.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                view.update(cx, |v, cx| v.mouse_up(e, origin, window, cx));
            }
        });
        let view = self.view.clone();
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
            if phase == DispatchPhase::Bubble {
                view.update(cx, |v, cx| v.mouse_exited(cx));
            }
        });
        let (view, hb) = (self.view.clone(), hitbox.clone());
        window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && hb.should_handle_scroll(window) {
                view.update(cx, |v, cx| v.scroll_wheel(e, origin, cx));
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
        let span = self.selection.as_ref().and_then(|s| s.span(&self.model));
        let selection: Vec<Option<Range<u16>>> = (0..visible)
            .map(|v| {
                let line = v as i64 - self.model.display_offset as i64;
                span.and_then(|s| s.columns(line, self.model.cols))
            })
            .collect();
        let selection_fg = hsla(self.palette.selection_fg);
        let found = self.search_columns(visible);
        let viewport = self.model.viewport();
        let empty = v1::Row::default();
        let mut lines = Vec::with_capacity(visible);
        for (v, row) in viewport.iter().take(visible).enumerate() {
            let rev = self.model.row_rev(v);
            let input: &LineInput = cache.entry(rev).or_insert_with(|| {
                old.remove(&rev)
                    .unwrap_or_else(|| look.line(row.unwrap_or(&empty)))
            });
            // Texte sélectionné recoloré (lisible sur `selection_bg`), hors du cache.
            let selected = selection[v]
                .as_ref()
                .map(|cols| recolor(&input.runs, input.bytes(cols), selection_fg));
            let shaped = window.text_system().shape_line(
                input.text.clone(),
                font_size,
                selected.as_deref().unwrap_or(&input.runs),
                Some(m.width),
            );
            lines.push((shaped, input.bgs.clone(), input.underlines.clone()));
        }
        // Lien survolé, ⌘ ou Ctrl tenu : souligné à chaque image, hors du cache des lignes.
        if let Some(hit) = self
            .hover
            .as_ref()
            .filter(|_| window.modifiers().secondary(cx))
        {
            let color = hsla(self.palette.fg);
            for (line, cols) in &hit.cells {
                let v = line + self.model.display_offset as i64;
                if let Some((.., underlines)) =
                    usize::try_from(v).ok().and_then(|v| lines.get_mut(v))
                {
                    underlines.push((cols.clone(), UnderlineKind::Single, color));
                }
            }
        }

        let origin = bounds.origin + point(px(pad.0), px(pad.1));
        let cursor = self.cursor(visible, &look, font_size, origin, window);
        let mark = self.mark_cursor(visible, origin);
        let preedit = self.marked.as_ref().map(|text| {
            let run = TextRun {
                len: text.len(),
                font: self.font.clone(),
                color: hsla(self.palette.fg),
                background_color: None,
                underline: Some(UnderlineStyle {
                    thickness: px(1.0),
                    color: None,
                    wavy: false,
                }),
                strikethrough: None,
            };
            let line =
                window
                    .text_system()
                    .shape_line(text.clone().into(), font_size, &[run], None);
            (self.cursor_cell(bounds).origin, line)
        });
        self.line_cache = cache;
        #[cfg(test)]
        {
            self.painted_selection = selection
                .iter()
                .enumerate()
                .filter_map(|(v, r)| Some((v, r.clone()?)))
                .collect();
            self.painted_mark = self.marking.zip(mark.as_ref()).map(|(at, c)| {
                let row = at.line + self.model.display_offset as i64;
                (row as usize, at.col, c.color)
            });
            self.painted_matches = found
                .iter()
                .enumerate()
                .flat_map(|(v, cols)| cols.iter().map(move |(r, active)| (v, r.clone(), *active)))
                .collect();
            self.painted_lines = lines.iter().map(|(l, ..)| l.text.clone()).collect();
            self.painted_underlines = lines
                .iter()
                .flat_map(|(.., u)| u.iter().map(|(r, k, _)| (*k, r.start, r.end)))
                .collect();
            self.painted_fg = (0..visible)
                .map(|v| {
                    let input = &self.line_cache[&self.model.row_rev(v)];
                    input.runs.first().map(|r| r.color)
                })
                .collect();
        }
        Prepaint {
            bg: hsla(bg),
            preedit,
            origin,
            cell: size(m.width, m.height),
            lines,
            selection,
            selection_bg: hsla(self.palette.selection_bg),
            found,
            cursor,
            mark,
            hitbox: window.insert_hitbox(bounds, HitboxBehavior::Normal),
        }
    }

    /// Cellule du curseur, en coordonnées de la fenêtre (`bounds` : celles de l'élément), ramenée
    /// dans l'élément quand la vue remontée dans l'historique le cache.
    pub(super) fn cursor_cell(&self, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        let m = self.metrics;
        let (pad_x, pad_y) = self.settings.padding;
        let row = self.model.cursor.line as usize + self.model.display_offset;
        let col = self.model.cursor.col as usize;
        let origin = bounds.origin
            + point(
                px(pad_x) + m.width * col as f32,
                px(pad_y) + m.height * row as f32,
            );
        let max = point(bounds.right() - m.width, bounds.bottom() - m.height);
        let origin = point(
            origin.x.min(max.x).max(bounds.left()),
            origin.y.min(max.y).max(bounds.top()),
        );
        Bounds::new(origin, size(m.width, m.height))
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
        // Mode marque : la marque, creuse, part du curseur du shell et s'y confondrait.
        if model.modes & modes::SHOW_CURSOR == 0 || row >= visible || self.marking.is_some() {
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
        let color = self.cursor_color();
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
            color,
            text,
        })
    }

    /// Couleur du curseur : celle du programme (OSC 12) ou de la palette.
    fn cursor_color(&self) -> Hsla {
        hsla(
            self.model
                .colors
                .get(&CURSOR)
                .copied()
                .unwrap_or(self.palette.cursor),
        )
    }

    /// Marque du mode marque : bloc creux de la couleur du curseur sur sa cellule, si elle est
    /// dans la vue.
    fn mark_cursor(&self, visible: usize, origin: gpui::Point<Pixels>) -> Option<Cursor> {
        let at = self.marking?;
        let row = usize::try_from(at.line + self.model.display_offset as i64)
            .ok()
            .filter(|&row| row < visible)?;
        let empty = v1::Row::default();
        let cells = cells(self.model.row_at(at.line).unwrap_or(&empty));
        let wide = cells.get(usize::from(at.col)).is_some_and(|c| c.width == 2);
        let m = self.metrics;
        let origin = origin + point(m.width * f32::from(at.col), m.height * row as f32);
        let width = if wide { m.width * 2.0 } else { m.width };
        Some(Cursor {
            bounds: Bounds::new(origin, size(width, m.height)),
            style: CursorStyle::Block,
            hollow: true,
            color: self.cursor_color(),
            text: None,
        })
    }
}

/// Gestionnaire de texte du terminal : celui de gpui, sauf l'appui long de macOS, coupé pour qu'une
/// touche maintenue se répète (vim) au lieu d'ouvrir le menu d'accents.
pub struct TerminalInputHandler {
    pub inner: ElementInputHandler<TerminalView>,
}

impl InputHandler for TerminalInputHandler {
    fn selected_text_range(
        &mut self,
        ignore_disabled_input: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<UTF16Selection> {
        self.inner
            .selected_text_range(ignore_disabled_input, window, cx)
    }

    fn marked_text_range(&mut self, window: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.inner.marked_text_range(window, cx)
    }

    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<String> {
        self.inner
            .text_for_range(range_utf16, adjusted_range, window, cx)
    }

    fn replace_text_in_range(
        &mut self,
        replacement_range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner
            .replace_text_in_range(replacement_range, text, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner.replace_and_mark_text_in_range(
            range_utf16,
            new_text,
            new_selected_range,
            window,
            cx,
        );
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut App) {
        self.inner.unmark_text(window, cx);
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut App) {
        self.inner.paste(item, window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        self.inner.bounds_for_range(range_utf16, window, cx)
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        self.inner
            .selection_bounds_for_range(range_utf16, window, cx)
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<usize> {
        self.inner.character_index_for_point(point, window, cx)
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner.set_selected_text_range(range_utf16, window, cx);
    }

    fn element_bounds(&mut self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        self.inner.element_bounds(window, cx)
    }

    fn text_length_utf16(&mut self, window: &mut Window, cx: &mut App) -> Option<usize> {
        self.inner.text_length_utf16(window, cx)
    }

    fn apple_press_and_hold_enabled(&mut self) -> bool {
        false
    }

    fn accepts_text_input(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.inner.accepts_text_input(window, cx)
    }

    fn text_input_editable_range(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Range<usize>> {
        self.inner.text_input_editable_range(window, cx)
    }

    fn prefers_ime_for_printable_keys(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.inner.prefers_ime_for_printable_keys(window, cx)
    }

    fn text_input_configuration(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> TextInputConfiguration {
        self.inner.text_input_configuration(window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(len: usize, color: Hsla) -> TextRun {
        TextRun {
            len,
            font: gpui::font("JetBrains Mono"),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    /// Pas de face italique à la graisse du réglage (JetBrains Mono n'a pas de Medium Italic) :
    /// italique 400, jamais un faux italique synthétisé ; la face existe : sa graisse (report 17).
    #[test]
    fn italic_font_falls_back_to_regular_weight() {
        let mut base = gpui::font("JetBrains Mono");
        base.weight = FontWeight::MEDIUM;
        let missing = italic_font(&base, |f| f.weight != FontWeight::MEDIUM);
        assert_eq!(
            (missing.weight, missing.style),
            (FontWeight::NORMAL, FontStyle::Italic)
        );
        let present = italic_font(&base, |_| true);
        assert_eq!(
            (present.weight, present.style),
            (FontWeight::MEDIUM, FontStyle::Italic)
        );
        base.weight = FontWeight::BOLD;
        let bold = italic_font(&base, |f| f.weight == FontWeight::BOLD);
        assert_eq!(bold.weight, FontWeight::BOLD);
    }

    /// Double : deux traits de 1 px sur toute la largeur ; pointillé : points de 1 px ; tireté :
    /// tirets plus longs ; aucun ne dépasse la plage.
    #[test]
    fn underline_strokes_by_kind() {
        let at = point(px(10.), px(20.));
        let width = px(16.);
        let double = underline_strokes(UnderlineKind::Double, at, width);
        assert_eq!(double.len(), 2);
        assert!(double.iter().all(|b| b.size == size(width, px(1.))));
        assert_eq!(double[1].origin.y - double[0].origin.y, px(2.));
        let dotted = underline_strokes(UnderlineKind::Dotted, at, width);
        assert_eq!(dotted.len(), 8);
        assert!(dotted.iter().all(|b| b.size == size(px(1.), px(1.))));
        let dashed = underline_strokes(UnderlineKind::Dashed, at, width);
        assert!(dashed.len() >= 2 && dashed.len() < dotted.len());
        assert!(dashed[0].size.width > px(1.));
        for b in double.iter().chain(&dotted).chain(&dashed) {
            assert!(b.left() >= at.x && b.right() <= at.x + width, "{b:?}");
        }
    }

    /// Octets 2..7 sélectionnés sur deux passages (3 + 6 octets) : coupés aux bords, recolorés dedans.
    #[test]
    fn recolor_splits_runs_at_selection() {
        let (red, blue, sel) = (gpui::red(), gpui::blue(), gpui::green());
        let got: Vec<(usize, Hsla)> = recolor(&[run(3, red), run(6, blue)], 2..7, sel)
            .iter()
            .map(|r| (r.len, r.color))
            .collect();
        assert_eq!(got, [(2, red), (1, sel), (4, sel), (2, blue)]);
        // Colonnes au-delà du texte : jusqu'à sa fin.
        let input = LineInput {
            text: "aé b".into(),
            offsets: vec![0, 1, 3, 4],
            ..Default::default()
        };
        assert_eq!(input.bytes(&(1..9)), 1..5);
    }
}
