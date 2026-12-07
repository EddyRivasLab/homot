//! Radial taxonomy graph: a port of GraphPainter.drawNode / _writeIfFits.
//!
//! Geometry is built in screen units relative to the graph's center, at the
//! current zoom, so text and line widths stay a constant on-screen size (Dart
//! got the same effect by dividing them by the canvas scale).  The built shapes
//! are cached and only rebuilt when something other than the pan offset changes;
//! panning just translates the cached shapes.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::time::Instant;

use egui::epaint::{Mesh, PathShape, PathStroke, TextShape, Vertex, WHITE_UV};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Align2, Color32, FontId, Painter, Pos2, Sense, Shape, Stroke, Ui, Vec2};
use homot_core::radial::{layout_arcs, max_depth_below, Region, TrackRegions};
use homot_core::state::GraphState;
use homot_core::Node;

use crate::colors::{Scheme, GRAPH_COLORS, NUM_COLORS, SHADES_PER_COLOR};
use crate::patterns::{PatternType, Patterns};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum DrawType {
    Line,
    Outline,
    Fill,
}

#[derive(Clone, PartialEq)]
pub struct Style {
    pub draw_type: DrawType,
    pub line_width: f32,
    pub add_patterns: bool,
    pub font_size: f32,
    pub scheme: Scheme,
}

/// Everything that determines the cached geometry, except the pan offset.
#[derive(Clone, PartialEq)]
struct CacheKey {
    generation: u64,
    root: i64,
    max_levels: u32,
    rotation: f32,
    scale: f32,
    radius: f32,
    style: Style,
}

struct Built {
    key: CacheKey,
    shapes: Vec<Shape>,
    regions: std::sync::Arc<TrackRegions>,
    rad_per_level: f64,
    root_radius: f64,
    vertices: usize,
    labels: usize,
    build_ms: f64,
    /// (radius, angle) of the middle of each drawn node's own ring segment
    #[cfg_attr(not(test), allow(dead_code))]
    centers: HashMap<i64, (f32, f32)>,
}

pub struct Stats {
    pub last_build_ms: f64,
    pub rebuilds: u64,
    pub vertices: usize,
    pub labels: usize,
    pub shapes: usize,
    pub paint_ms: f64,
}

/// What the user did on the graph this frame.
pub enum GraphEvent {
    /// Clicked a taxon other than the displayed root.
    Select(i64),
    /// Right-clicked a taxon at this screen position.
    Context(i64, Pos2),
    /// Clicked somewhere that isn't a taxon (closes popups).
    Background,
}

/// How the graph is shown: the view transform and cached geometry.  The graph
/// itself and the user's position in it are in `GraphState`.
pub struct GraphView {
    pub rotation: f32, // radians, clockwise
    pub scale: f32,
    pub pan: Vec2,
    cache: Option<Built>,
    pub stats: Stats,
    last_origin: Pos2,
}

impl Default for GraphView {
    fn default() -> Self {
        Self {
            rotation: 0.0,
            scale: 1.0,
            pan: Vec2::ZERO,
            cache: None,
            stats: Stats { last_build_ms: 0.0, rebuilds: 0, vertices: 0, labels: 0, shapes: 0, paint_ms: 0.0 },
            last_origin: Pos2::ZERO,
        }
    }
}

impl GraphView {
    /// Where the middle of a drawn node is on screen, as of the last frame.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn screen_pos_of(&self, id: i64) -> Option<Pos2> {
        let built = self.cache.as_ref()?;
        let &(r, a) = built.centers.get(&id)?;
        let a = a + self.rotation;
        Some(self.last_origin + Vec2::new(r * a.cos(), r * a.sin()))
    }

    pub fn reset_view(&mut self) {
        self.scale = 1.0;
        self.pan = Vec2::ZERO;
        self.rotation = 0.0;
    }

    /// Draws the graph in the available space and handles pan/zoom.
    pub fn ui(&mut self, ui: &mut Ui, g: &GraphState, style: &Style, patterns: &Patterns) -> Option<GraphEvent> {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let base_radius = rect.width().min(rect.height()) / 2.0;

        // --- input: pan, zoom about the cursor
        if response.dragged_by(egui::PointerButton::Primary) || response.dragged_by(egui::PointerButton::Middle) {
            self.pan += response.drag_delta();
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = pinch * (scroll * 0.002).exp();
            if factor != 1.0 {
                let new_scale = (self.scale * factor).clamp(0.1, 200.0);
                if let Some(cursor) = response.hover_pos() {
                    let c = cursor - rect.center();
                    self.pan = c - (c - self.pan) * (new_scale / self.scale);
                }
                self.scale = new_scale;
            }
        }

        // --- (re)build geometry if needed
        let key = CacheKey {
            generation: g.generation(),
            root: g.current_root(),
            max_levels: g.max_levels,
            rotation: self.rotation,
            scale: self.scale,
            radius: base_radius,
            style: style.clone(),
        };
        if self.cache.as_ref().is_none_or(|b| b.key != key) {
            let built = build(&g.graph, key, ui.painter(), patterns);
            self.stats.last_build_ms = built.build_ms;
            self.stats.rebuilds += 1;
            self.stats.vertices = built.vertices;
            self.stats.labels = built.labels;
            self.stats.shapes = built.shapes.len();
            self.cache = Some(built);
        }
        let built = self.cache.as_ref().unwrap();
        let regions = built.regions.clone();
        let (rad_per_level, root_radius) = (built.rad_per_level, built.root_radius);

        // --- paint: translate the cached shapes to the current center
        let t0 = Instant::now();
        let origin = rect.center() + self.pan;
        self.last_origin = origin;
        let painter = ui.painter_at(rect);
        let offset = origin.to_vec2();
        painter.extend(built.shapes.iter().cloned().map(|mut s| {
            s.translate(offset);
            s
        }));
        self.stats.paint_ms = t0.elapsed().as_secs_f64() * 1000.0;

        // --- hit testing
        let rotation = self.rotation;
        let find = |pos: Pos2| -> Option<i64> {
            let rel = pos - origin;
            let (s, c) = (-rotation).sin_cos();
            // undo the display rotation
            let (dx, dy) = (rel.x * c - rel.y * s, rel.x * s + rel.y * c);
            regions.find_node(dx as f64, dy as f64, rad_per_level, root_radius)
        };
        if let Some(pos) = response.hover_pos() {
            if let Some(n) = find(pos).and_then(|id| g.node(id)) {
                response.clone().on_hover_text_at_pointer(format!("{} ({})\n{} hits", n.name, n.rank, n.hits_below));
            }
        }
        let pos = response.interact_pointer_pos();
        if response.clicked() {
            return Some(match pos.and_then(find) {
                Some(node) if node != g.current_root() => GraphEvent::Select(node),
                _ => GraphEvent::Background,
            });
        }
        if response.secondary_clicked() {
            return Some(match pos.and_then(|p| find(p).map(|n| (n, p))) {
                Some((node, p)) => GraphEvent::Context(node, p),
                None => GraphEvent::Background,
            });
        }
        None
    }
}

// ---------------------------------------------------------------- building

struct Builder<'a> {
    graph: &'a HashMap<i64, Node>,
    arcs: HashMap<i64, (f64, f64)>,
    painter: &'a Painter,
    patterns: &'a Patterns,
    style: &'a Style,
    rotation: f32,
    graph_radius: f32,
    root_radius: f32,
    rad_per_level: f32,
    start_level: u32,
    max_level: u32,
    regions: TrackRegions,
    shapes: Vec<Shape>,
    text_shapes: Vec<Shape>,
    pattern_tile: f32,
    centers: HashMap<i64, (f32, f32)>,
}

fn build(graph: &HashMap<i64, Node>, key: CacheKey, painter: &Painter, patterns: &Patterns) -> Built {
    let t0 = Instant::now();
    let style = &key.style;
    let graph_radius = key.radius * key.scale;
    let mut shapes = Vec::new();
    let mut regions = TrackRegions::new(0);
    let (mut rad_per_level, mut root_radius) = (0.0, 0.0);
    let mut labels = 0;
    let mut centers = HashMap::new();

    if let Some(root) = graph.get(&key.root) {
        let max_depth = max_depth_below(graph, key.root);
        let drawn_levels = max_depth.saturating_sub(root.ranknum).min(key.max_levels);
        let max_level = root.ranknum + drawn_levels;
        let root_frac = if root.children.is_empty() { 1.0 } else { 0.025 };
        let rpl = (1.0 - root_frac) * graph_radius / drawn_levels.max(1) as f32;
        let mut b = Builder {
            graph,
            arcs: layout_arcs(graph, key.root, max_level),
            painter,
            patterns,
            style,
            rotation: key.rotation,
            graph_radius,
            root_radius: root_frac * graph_radius,
            rad_per_level: rpl,
            start_level: root.ranknum,
            max_level,
            regions: TrackRegions::new((1 + max_level - root.ranknum) as usize),
            shapes: Vec::new(),
            text_shapes: Vec::new(),
            pattern_tile: key.radius * key.scale / 12.0,
            centers: HashMap::new(),
        };
        b.shapes.push(Shape::circle_filled(Pos2::ZERO, graph_radius, style.scheme.surface));
        b.draw_node(key.root, key.root, 0, 0);
        if root.children.is_empty() {
            let msg = if root.hits.len() == 1 {
                format!("{} has no descendants.\n1 homolog was found at this taxon.", root.name)
            } else {
                format!("{} has no descendants.\n{} homologs were found at this taxon.", root.name, root.hits.len())
            };
            // Drawn upright regardless of rotation, as in Dart.
            let g = b.galley(msg, style.scheme.surface, style.scheme.on_surface, style.font_size + 2.0);
            let pos = Pos2::ZERO - g.rect.center().to_vec2();
            b.text_shapes.push(Shape::galley(pos, g, Color32::WHITE));
        }
        labels = b.text_shapes.len();
        rad_per_level = rpl as f64;
        root_radius = b.root_radius as f64;
        regions = std::mem::take(&mut b.regions);
        centers = std::mem::take(&mut b.centers);
        shapes = std::mem::take(&mut b.shapes);
        shapes.append(&mut b.text_shapes); // text on top of everything
    }
    let vertices = shapes
        .iter()
        .map(|s| match s {
            Shape::Mesh(m) => m.vertices.len(),
            Shape::Path(p) => p.points.len() * 2,
            _ => 4,
        })
        .sum();
    Built {
        key,
        shapes,
        regions: std::sync::Arc::new(regions),
        rad_per_level,
        root_radius,
        vertices,
        labels,
        build_ms: t0.elapsed().as_secs_f64() * 1000.0,
        centers,
    }
}

impl Builder<'_> {
    fn pt(&self, r: f32, angle: f32) -> Pos2 {
        let a = angle + self.rotation;
        Pos2::new(r * a.cos(), r * a.sin())
    }

    fn segments(r: f32, sweep: f32) -> usize {
        ((sweep.abs() * r / 3.0).ceil() as usize).clamp(1, 720)
    }

    fn arc_points(&self, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
        let n = Self::segments(r, a1 - a0);
        (0..=n).map(|i| self.pt(r, a0 + (a1 - a0) * i as f32 / n as f32)).collect()
    }

    /// Annular sector as a triangle strip (egui only fills convex paths).
    /// With a texture, the UVs tile it with the pattern in the graph's frame,
    /// so the pattern rotates with the graph.
    fn sector_mesh(&self, r0: f32, r1: f32, a0: f32, a1: f32, color: Color32, texture: Option<egui::TextureId>) -> Shape {
        let n = Self::segments(r1, a1 - a0);
        let mut mesh = match texture {
            Some(t) => Mesh::with_texture(t),
            None => Mesh::default(),
        };
        let tile = self.pattern_tile;
        for i in 0..=n {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            for r in [r0, r1] {
                let pos = self.pt(r, a);
                let uv = match texture {
                    Some(_) => Pos2::new(r * a.cos() / tile, r * a.sin() / tile),
                    None => WHITE_UV,
                };
                mesh.vertices.push(Vertex { pos, uv, color });
            }
            if i > 0 {
                let k = (2 * i) as u32;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k + 1, k);
            }
        }
        Shape::mesh(mesh)
    }

    fn sector(&mut self, r0: f32, r1: f32, a0: f32, a1: f32, fill: Color32, pattern: Option<PatternType>) {
        self.shapes.push(self.sector_mesh(r0, r1, a0, a1, fill, None));
        if let Some(p) = pattern {
            let tex = self.patterns.texture(p);
            self.shapes.push(self.sector_mesh(r0, r1, a0, a1, Color32::BLACK, Some(tex)));
        }
    }

    fn galley(&self, text: String, color: Color32, background: Color32, size: f32) -> std::sync::Arc<egui::Galley> {
        let mut job = LayoutJob::single_section(
            text,
            TextFormat { font_id: FontId::proportional(size), color, background, ..Default::default() },
        );
        job.halign = Align::Center;
        self.painter.layout_job(job)
    }

    /// _willTextFit + _writeIfFits.  Returns whether the label fit (and was added).
    #[allow(clippy::too_many_arguments)]
    fn write_if_fits(&mut self, text: &str, angle: f32, start_r: f32, end_r: f32, region_angle: f32, color: Color32, bg: Color32, move_inward: bool, draw: bool) -> bool {
        let g = self.galley(text.to_owned(), color, bg, self.style.font_size);
        let (w, h) = (g.size().x, g.size().y);
        let region = region_angle.min(PI); // text height isn't an issue past 180 degrees
        let avail_len = end_r - start_r;
        let avail_h = 2.0 * (end_r - w) * (region / 2.0).sin();
        if avail_len < w || avail_h < h {
            return false;
        }
        if !draw {
            return true;
        }
        let mut slide_in = 0.0;
        if move_inward {
            let min_radius = h / (2.0 * (region / 2.0).sin());
            slide_in = if min_radius < end_r - avail_len / 2.0 - w / 2.0 {
                avail_len / 2.0 - w / 2.0 // plenty of room: center in the wedge
            } else {
                end_r - (min_radius + w)
            };
        }
        let center_r = end_r - w / 2.0 - slide_in - 2.0 * self.style.line_width;
        let screen_angle = (angle + self.rotation).rem_euclid(TAU);
        let text_angle = if (PI / 2.0..3.0 * PI / 2.0).contains(&screen_angle) {
            screen_angle + PI // keep text right side up
        } else {
            screen_angle
        };
        let center = self.pt(center_r, angle);
        let pos = center - g.rect.center().to_vec2();
        let shape = TextShape::new(pos, g, color).with_angle_and_anchor(text_angle, Align2::CENTER_CENTER);
        self.text_shapes.push(shape.into());
        true
    }

    fn draw_node(&mut self, id: i64, parent_id: i64, major: usize, minor: usize) {
        let graph = self.graph;
        let node = &graph[&id];
        let mut draw_children = node.ranknum < self.max_level;
        let (a0, a1) = self.arcs[&id];
        let (a0, a1) = (a0 as f32, a1 as f32);
        let lw = self.style.line_width;
        let scheme = self.style.scheme;

        let (node_color, fill, fill_text, pattern) = if id == parent_id {
            (scheme.on_surface, scheme.on_surface, Color32::WHITE, PatternType::Dots)
        } else {
            let c = &GRAPH_COLORS[major * SHADES_PER_COLOR + minor];
            (GRAPH_COLORS[major * SHADES_PER_COLOR].fill, c.fill, c.text, c.pattern)
        };
        let (root_radius, start_level, rad_per_level) = (self.root_radius, self.start_level, self.rad_per_level);
        let level_r = |rank: u32| root_radius + (rank - start_level) as f32 * rad_per_level;
        let mut my_r = level_r(node.ranknum.min(self.max_level));
        if self.style.draw_type != DrawType::Fill && my_r >= self.graph_radius - lw / 2.0 {
            my_r = self.graph_radius - lw / 2.0; // make sure the outer border fits
        }
        let my_angle = (a0 + a1) / 2.0;
        let parent = &graph[&parent_id];
        let parent_r = level_r(parent.ranknum);

        if id == parent_id {
            self.regions.add_region(0, Region { start_angle: 0.0, end_angle: std::f64::consts::TAU, node_id: id });
            self.shapes.push(Shape::circle_filled(Pos2::ZERO, self.root_radius, node_color));
            self.centers.insert(id, (0.0, 0.0));
        } else {
            for level in (parent.ranknum + 1)..=node.ranknum.min(self.max_level) {
                self.regions.add_region((level - self.start_level) as usize, Region { start_angle: a0 as f64, end_angle: a1 as f64, node_id: id });
            }
            self.centers.insert(id, ((parent_r + level_r(node.ranknum.min(self.max_level))) / 2.0, my_angle));
            let text = format!("{}\n{}", node.name, node.hits_below);
            let fits = self.write_if_fits(&text, my_angle, parent_r, my_r, a1 - a0, scheme.on_surface, Color32::TRANSPARENT, false, false);
            if fits {
                let stroke = |c: Color32| PathStroke::new(lw, c);
                match self.style.draw_type {
                    DrawType::Line => {
                        self.shapes.push(Shape::line_segment([self.pt(parent_r, my_angle), self.pt(my_r, my_angle)], Stroke::new(lw, node_color)));
                        self.shapes.push(Shape::Path(PathShape::line(self.arc_points(my_r, a0, a1), stroke(node_color))));
                    }
                    DrawType::Outline => {
                        let inner_d = (lw / 2.0) / (2.0 * parent_r.max(1e-3));
                        let outer_d = (lw / 2.0) / (2.0 * my_r);
                        let mut pts = self.arc_points(parent_r, a0 + inner_d, a1 - inner_d);
                        let mut outer = self.arc_points(my_r, a0 + outer_d, a1 - outer_d);
                        outer.reverse();
                        pts.extend(outer);
                        self.shapes.push(Shape::Path(PathShape::closed_line(pts, stroke(fill))));
                        self.shapes.push(Shape::Path(PathShape::line(self.arc_points(my_r, a0, a1), stroke(fill))));
                    }
                    DrawType::Fill => {
                        self.sector(parent_r, my_r, a0, a1, fill, None);
                        self.shapes.push(Shape::Path(PathShape::line(self.arc_points(my_r, a0, a1), stroke(fill))));
                    }
                }
                let color = if self.style.draw_type == DrawType::Fill { fill_text } else { scheme.on_surface };
                self.write_if_fits(&text, my_angle, parent_r, my_r, a1 - a0, color, Color32::TRANSPARENT, false, true);
            } else if node.ranknum != self.start_level {
                // No room for the label: draw a wedge out to the edge of the graph
                // and don't draw the children.
                draw_children = false;
                let outer_r = level_r(self.max_level);
                if self.style.add_patterns {
                    self.sector(parent_r, outer_r, a0, a1, fill, Some(pattern));
                    self.write_if_fits(&text, my_angle, parent_r, outer_r, a1 - a0, Color32::WHITE, Color32::BLACK, true, true);
                } else {
                    self.sector(parent_r, outer_r, a0, a1, fill, None);
                    self.write_if_fits(&text, my_angle, parent_r, outer_r, a1 - a0, fill_text, Color32::TRANSPARENT, true, true);
                }
                for level in (node.ranknum + 1)..=self.max_level {
                    self.regions.add_region((level - self.start_level) as usize, Region { start_angle: a0 as f64, end_angle: a1 as f64, node_id: id });
                }
            }
        }

        if draw_children {
            let mut minor = minor;
            for (i, &child) in node.children.iter().enumerate() {
                let major = if node.ranknum == self.start_level {
                    minor = 0;
                    i % NUM_COLORS
                } else {
                    minor = (minor + 1) % SHADES_PER_COLOR;
                    major
                };
                if graph.contains_key(&child) && self.arcs.contains_key(&child) {
                    self.draw_node(child, id, major, minor);
                }
            }
        }
    }
}
