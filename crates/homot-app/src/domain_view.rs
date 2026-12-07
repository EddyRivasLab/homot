//! Domain-structure diagrams: a port of DrawHit / DrawDomains / DomainPainter
//! from draw_data.dart.  Each hit shows its annotated domains ("structure")
//! above the regions the search queries matched ("query hit").

use std::collections::HashMap;
use std::f32::consts::PI;

use egui::epaint::{Mesh, PathShape, PathStroke, Vertex, WHITE_UV};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Galley, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use homot_core::domains::DomainDisplay;
use homot_core::{Domain, Hit};
use std::sync::Arc;

use crate::colors::{GraphColor, Scheme, DOMAIN_COLORS, UNKNOWN_DOMAIN};
use crate::patterns::Patterns;

pub const EDGE_PAD: f32 = 3.0;
pub const LEGEND_INDENT: f32 = 6.0;
const LINE_SPACE: f32 = 1.4;
const LINE_WIDTH: f32 = 2.0;
const PATTERN_TILE: f32 = 20.0;
const MISSING: &str = "Sequence not in annotation database";

/// Domain name -> index into DOMAIN_COLORS (SearchData._domainColors).
#[derive(Default)]
pub struct DomainColors(HashMap<String, usize>);

impl DomainColors {
    pub fn new(domains_contained: &[String]) -> Self {
        let mut map = HashMap::new();
        for d in domains_contained {
            if d != MISSING && !map.contains_key(d) {
                let i = map.len();
                map.insert(d.clone(), i % DOMAIN_COLORS.len());
            }
        }
        Self(map)
    }
    pub fn get(&self, name: &str) -> &'static GraphColor {
        self.0.get(name).map_or(&UNKNOWN_DOMAIN, |&i| &DOMAIN_COLORS[i])
    }
}

/// Everything about the current settings that the diagrams need.
pub struct DomainStyle<'a> {
    pub display: &'a DomainDisplay,
    pub add_patterns: bool,
    pub scheme: Scheme,
    pub colors: &'a DomainColors,
    pub patterns: &'a Patterns,
    pub font_size: f32,
}

impl DomainStyle<'_> {
    fn font(&self) -> FontId {
        FontId::proportional(self.font_size)
    }
}

/// Text measurements shared by layout and painting (_calcLegendDimensions).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// Height of one line of text: the height of a domain.
    pub line_h: f32,
    /// Width of the legend column, including its indent.
    pub legend_w: f32,
    /// Heights of the two legends.
    structure_legend_h: [f32; 2], // [annotations ("Domain\nStructure"), all domains ("Sequence\nDomains")]
    query_legend_h: f32,
}

impl Metrics {
    pub fn new(painter: &Painter, font_size: f32) -> Self {
        let font = FontId::proportional(font_size);
        let size = |t: &str| painter.layout_no_wrap(t.to_owned(), font.clone(), Color32::WHITE).size();
        Self {
            line_h: painter.fonts_mut(|f| f.row_height(&font)),
            legend_w: size("Domains\nStructure \nQuery\nHit\nSequence ").x + LEGEND_INDENT,
            structure_legend_h: [size(structure_legend(false)).y, size(structure_legend(true)).y],
            query_legend_h: size(QUERY_LEGEND).y,
        }
    }
}

fn structure_legend(all_domains: bool) -> &'static str {
    if all_domains {
        "Sequence\nDomains"
    } else {
        "Domain\nStructure "
    }
}
const QUERY_LEGEND: &str = "Query\nHit";

/// Rows and vertical positions of one hit's diagram (DomainVerticalLayout).
/// Independent of width, so list pages can compute every row's height up front.
#[derive(Clone, Debug)]
pub struct HitLayout {
    pub structure_rows: Vec<Vec<usize>>,
    pub query_rows: Vec<Vec<usize>>,
    structure_text_top: f32,
    structure_top: f32,
    query_text_top: f32,
    query_top: f32,
    pub total_height: f32,
}

impl HitLayout {
    pub fn new(hit: &Hit, all_domains: bool, display: &DomainDisplay, m: &Metrics) -> Self {
        let structure_rows = display.pack_rows(domains_of(hit, all_domains));
        let query_rows = display.pack_rows(&hit.queries);
        let h = m.line_h;
        let s_text = m.structure_legend_h[all_domains as usize];
        let s_rows = structure_rows.len() as f32 * LINE_SPACE * h;
        let s_block = s_text.max(s_rows);
        let q_text = m.query_legend_h;
        let q_rows = query_rows.len() as f32 * LINE_SPACE * h;
        let q_block = q_text.max(q_rows);
        let bottom_pad = (LINE_SPACE - 1.0) / 2.0 * h;
        Self {
            structure_text_top: (s_block - s_text) / 2.0,
            structure_top: (s_block - s_rows) / 2.0,
            query_text_top: s_block + (q_block - q_text) / 2.0,
            query_top: s_block + (q_block - q_rows) / 2.0,
            total_height: s_block + q_block + bottom_pad,
            structure_rows,
            query_rows,
        }
    }
}

pub fn domains_of(hit: &Hit, all_domains: bool) -> &[Domain] {
    if all_domains {
        &hit.domains
    } else {
        &hit.structure_domains
    }
}

fn rect_top(section_top: f32, row: usize, h: f32) -> f32 {
    section_top + row as f32 * LINE_SPACE * h + (LINE_SPACE - 1.0) / 2.0 * h
}

/// Width needed to draw every label at full size (requiredHitWidth).
pub fn required_hit_width(hit: &Hit, all_domains: bool, show_sequence: bool, style: &DomainStyle, m: &Metrics, painter: &Painter) -> f32 {
    let mut per_char: f32 = 0.0;
    for d in hit.queries.iter().chain(domains_of(hit, all_domains)) {
        let w = text_width(painter, style.display.label(d), style.font()) + m.line_h;
        per_char = per_char.max(w / ((d.seq_end as f32 - d.seq_start as f32) + 1.0));
    }
    if show_sequence && !hit.sequence.is_empty() {
        per_char = per_char.max(text_width(painter, &hit.sequence, style.font()) / hit.sequence.len() as f32);
    }
    per_char * hit.seq_length as f32 + m.legend_w
}

/// Whether some label won't fit at `ppr` pixels per residue (abbreviationRequired).
pub fn abbreviation_required(hit: &Hit, all_domains: bool, ppr: f32, style: &DomainStyle, m: &Metrics, painter: &Painter) -> bool {
    let per_char = (required_hit_width(hit, all_domains, false, style, m, painter) - m.legend_w) / hit.seq_length.max(1) as f32;
    per_char > ppr
}

fn text_width(painter: &Painter, text: &str, font: FontId) -> f32 {
    painter.layout_no_wrap(text.to_owned(), font, Color32::WHITE).size().x
}

/// Where each drawn domain is, for hover tooltips.
pub struct DomainHitbox {
    pub rect: Rect,
    pub query: bool,
    pub index: usize,
}

/// Paints one hit's diagram with its top-left at `origin` (DomainPainter.paint).
/// `total_width` is where the sequence's baseline ends.
#[allow(clippy::too_many_arguments)]
pub fn paint_hit(painter: &Painter, origin: Pos2, total_width: f32, ppr: f32, hit: &Hit, layout: &HitLayout, all_domains: bool, style: &DomainStyle, m: &Metrics) -> Vec<DomainHitbox> {
    let mut shapes = Vec::new();
    let mut texts = Vec::new();
    let mut boxes = Vec::new();
    let on_surface = style.scheme.on_surface;
    let legend = |text: &str, top: f32| {
        let g = painter.layout_no_wrap(text.to_owned(), style.font(), on_surface);
        Shape::galley(origin + Vec2::new(LEGEND_INDENT, top), g, on_surface)
    };
    texts.push(legend(structure_legend(all_domains), layout.structure_text_top));
    texts.push(legend(QUERY_LEGEND, layout.query_text_top));

    let ctx = Ctx { painter, origin, ppr, style, m, shapes: &mut shapes, texts: &mut texts, boxes: &mut boxes, total_width };
    let domains = domains_of(hit, all_domains);
    ctx.draw_section(domains, &layout.structure_rows, layout.structure_top, false);
    let ctx = Ctx { painter, origin, ppr, style, m, shapes: &mut shapes, texts: &mut texts, boxes: &mut boxes, total_width };
    ctx.draw_section(&hit.queries, &layout.query_rows, layout.query_top, true);
    painter.extend(shapes);
    painter.extend(texts);
    boxes
}

struct Ctx<'a, 'b> {
    painter: &'a Painter,
    origin: Pos2,
    ppr: f32,
    style: &'a DomainStyle<'b>,
    m: &'a Metrics,
    shapes: &'a mut Vec<Shape>,
    texts: &'a mut Vec<Shape>,
    boxes: &'a mut Vec<DomainHitbox>,
    total_width: f32,
}

impl Ctx<'_, '_> {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        self.origin + Vec2::new(x, y)
    }

    fn line(&mut self, a: Pos2, b: Pos2) {
        self.shapes.push(Shape::line_segment([a, b], Stroke::new(LINE_WIDTH, self.style.scheme.on_surface)));
    }

    /// _drawDomains: one section (structure or queries).
    fn draw_section(mut self, domains: &[Domain], rows: &[Vec<usize>], top: f32, query: bool) {
        let h = self.m.line_h;
        let x0 = self.m.legend_w;
        let row_y = |i: usize| i as f32 * LINE_SPACE * h + top;
        let mid_y = |i: usize| (i as f32 + 0.5) * LINE_SPACE * h + top;
        for (i, row) in rows.iter().enumerate() {
            if !query {
                self.line(self.p(x0, row_y(i)), self.p(x0, row_y(i + 1)));
            }
            let mut last_end = x0;
            for &k in row {
                let d = &domains[k];
                let start = d.seq_start as f32 * self.ppr + x0;
                let end = d.seq_end as f32 * self.ppr + x0;
                if start > last_end && !query {
                    self.line(self.p(last_end, mid_y(i)), self.p(start, mid_y(i)));
                }
                let y = rect_top(top, i, h);
                self.draw_domain(d, start, y, end - start, query);
                self.boxes.push(DomainHitbox { rect: Rect::from_min_size(self.p(start, y), Vec2::new(end - start, h)), query, index: k });
                last_end = end;
            }
            if !query && last_end <= self.total_width {
                let w = self.total_width;
                self.line(self.p(last_end, mid_y(i)), self.p(w, mid_y(i)));
                self.line(self.p(w, row_y(i)), self.p(w, row_y(i + 1)));
            }
        }
    }

    /// _drawDomain: one domain at (x, y) (top-left of its rectangle), `w` wide.
    fn draw_domain(&mut self, d: &Domain, x: f32, y: f32, w: f32, query: bool) {
        let h = self.m.line_h;
        let colors = self.style.colors.get(&d.name);
        let (outline, triangles) = domain_outline(x, y, w, h, d.full_match_start, d.full_match_end);
        let outline: Vec<Pos2> = outline.into_iter().map(|(x, y)| self.p(x, y)).collect();
        let tris: Vec<[Pos2; 3]> = triangles.into_iter().map(|t| t.map(|(x, y)| self.p(x, y))).collect();
        let fill = if query { self.style.scheme.on_surface } else { colors.fill };
        if self.style.add_patterns {
            // pattern colours: black features over the domain's colour
            self.shapes.push(mesh(&tris, colors.fill, None));
            self.shapes.push(mesh(&tris, Color32::BLACK, Some(self.style.patterns.texture(colors.pattern))));
        } else {
            self.shapes.push(mesh(&tris, fill, None));
        }
        self.shapes.push(Shape::Path(PathShape::closed_line(outline, PathStroke::new(LINE_WIDTH, self.style.scheme.on_surface))));

        // Label: full size at the top if it fits, otherwise the largest size that fits, centered.
        let (fg, bg) = if query {
            (self.style.scheme.surface, self.style.scheme.on_surface)
        } else if self.style.add_patterns {
            (Color32::WHITE, Color32::BLACK)
        } else {
            (colors.text, Color32::TRANSPARENT)
        };
        let name = self.style.display.label(d);
        let center_x = x + w / 2.0;
        for (k, scale) in [1.0, 0.9, 0.8, 0.7, 0.6, 0.5].into_iter().enumerate() {
            let g = label_galley(self.painter, name, self.style.font_size * scale, fg, bg);
            if g.size().x <= w - h {
                let ty = if k == 0 { y } else { y + (h - g.size().y) / 2.0 };
                let pos = self.p(center_x - g.size().x / 2.0, ty);
                self.texts.push(Shape::galley(pos, g, fg));
                break;
            }
        }
    }
}

fn label_galley(painter: &Painter, text: &str, size: f32, color: Color32, background: Color32) -> Arc<Galley> {
    let job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: FontId::proportional(size), color, background, ..Default::default() });
    painter.layout_job(job)
}

fn mesh(tris: &[[Pos2; 3]], color: Color32, texture: Option<egui::TextureId>) -> Shape {
    let mut m = match texture {
        Some(t) => Mesh::with_texture(t),
        None => Mesh::default(),
    };
    for t in tris {
        let base = m.vertices.len() as u32;
        for &pos in t {
            let uv = if texture.is_some() { Pos2::new(pos.x / PATTERN_TILE, pos.y / PATTERN_TILE) } else { WHITE_UV };
            m.vertices.push(Vertex { pos, uv, color });
        }
        m.add_triangle(base, base + 1, base + 2);
    }
    Shape::mesh(m)
}

type P = (f32, f32);

/// The outline of a domain (closed polygon) and a triangulation of its inside.
/// Narrow domains are rectangles; wider ones get round ends where the match
/// reached the end of the domain's model, and jagged ends where it didn't.
fn domain_outline(x: f32, y: f32, w: f32, h: f32, full_start: bool, full_end: bool) -> (Vec<P>, Vec<[P; 3]>) {
    if w <= h {
        let (a, b, c, d) = ((x, y), (x + w, y), (x + w, y + h), (x, y + h));
        return (vec![a, b, c, d], vec![[a, b, c], [a, c, d]]);
    }
    let r = h / 2.0;
    let (l, rt) = (x + r, x + w - r); // inner edges of the end caps
    let mut outline = vec![(l, y + h)];
    let mut tris = vec![[(l, y), (rt, y), (rt, y + h)], [(l, y), (rt, y + h), (l, y + h)]];
    let arc = |cx: f32, a0: f32| -> Vec<P> {
        let n = 12;
        (1..=n).map(|i| a0 + PI * i as f32 / n as f32).map(|a| (cx + r * a.cos(), y + r + r * a.sin())).collect()
    };
    // left end, from bottom to top
    if full_start {
        let pts = arc(l, PI / 2.0);
        let mut prev = (l, y + h);
        for &q in &pts {
            tris.push([(l, y + r), prev, q]);
            prev = q;
        }
        outline.extend(pts);
    } else {
        let k = h / 6.0;
        outline.extend([(x, y + 5.0 * k), (l, y + 4.0 * k), (x, y + 3.0 * k), (l, y + 2.0 * k), (x, y + k), (l, y)]);
        for i in 0..3 {
            let b = y + h - 2.0 * k * i as f32;
            tris.push([(l, b), (x, b - k), (l, b - 2.0 * k)]);
        }
    }
    outline.push((rt, y)); // top edge
    // right end, from top to bottom
    if full_end {
        let pts = arc(rt, 3.0 * PI / 2.0);
        let mut prev = (rt, y);
        for &q in &pts {
            tris.push([(rt, y + r), prev, q]);
            prev = q;
        }
        outline.extend(pts);
    } else {
        let k = h / 6.0;
        let xr = x + w;
        outline.extend([(xr, y + k), (rt, y + 2.0 * k), (xr, y + 3.0 * k), (rt, y + 4.0 * k), (xr, y + 5.0 * k), (rt, y + h)]);
        for i in 0..3 {
            let t = y + 2.0 * k * i as f32;
            tris.push([(rt, t), (xr, t + k), (rt, t + 2.0 * k)]);
        }
    }
    (outline, tris)
}

/// DrawHit: a hit's diagram, either fitted to `avail_w` or at full size in a
/// horizontal scroll area, plus optionally its sequence.  Shows tooltips.
#[allow(clippy::too_many_arguments)]
pub fn draw_hit(ui: &mut Ui, id: impl egui::AsIdSalt, hit: &Hit, layout: &HitLayout, all_domains: bool, full_width: bool, max_length: u32, ppr: f32, style: &DomainStyle, m: &Metrics) -> Vec<DomainHitbox> {
    let avail_w = ui.available_width();
    if full_width {
        let per_char = required_hit_width(hit, all_domains, false, style, m, ui.painter()) / hit.seq_length.max(1) as f32;
        let eppr = per_char.max(ppr);
        let len = hit.seq_length.max(max_length);
        let width = len as f32 * eppr + m.legend_w;
        egui::ScrollArea::horizontal().id_salt(id).show(ui, |ui| diagram(ui, width, eppr, hit, layout, all_domains, style, m)).inner
    } else {
        let (width, adj) = if hit.seq_length >= max_length {
            (avail_w - EDGE_PAD, ppr * max_length as f32 / hit.seq_length.max(1) as f32)
        } else {
            (hit.seq_length as f32 * ppr + m.legend_w, ppr)
        };
        let adj = if hit.seq_length > max_length { adj } else { ppr };
        diagram(ui, width, adj, hit, layout, all_domains, style, m)
    }
}

#[allow(clippy::too_many_arguments)]
fn diagram(ui: &mut Ui, width: f32, ppr: f32, hit: &Hit, layout: &HitLayout, all_domains: bool, style: &DomainStyle, m: &Metrics) -> Vec<DomainHitbox> {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, layout.total_height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return Vec::new();
    }
    let boxes = paint_hit(ui.painter(), rect.min, width, ppr, hit, layout, all_domains, style, m);
    if let Some(pos) = response.hover_pos() {
        if let Some(b) = boxes.iter().rev().find(|b| b.rect.contains(pos)) {
            let d = if b.query { &hit.queries[b.index] } else { &domains_of(hit, all_domains)[b.index] };
            response.on_hover_text_at_pointer(style.display.tooltip(d, b.query, hit.seq_length, hit.seq_evalue));
        }
    }
    boxes
}
