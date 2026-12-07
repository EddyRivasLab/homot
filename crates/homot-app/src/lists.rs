//! The list pages: hits by E-value (AllEvaluePage, SubtreeEvaluePage), hits
//! grouped by domain structure (AllStructurePage, SubtreeStructurePage, with
//! DrawCategory cards), and the Sequence page.
//!
//! egui's built-in virtual list needs equal row heights, but cards grow with
//! their number of domain rows.  Card heights don't depend on the window
//! width, so they're computed when the list's contents or the text settings
//! change; the list then binary-searches the running totals to draw only the
//! cards in view.

use std::collections::HashSet;

use egui::{Color32, CornerRadius, FontId, Label, Pos2, Rect, RichText, ScrollArea, TextWrapMode, Ui, UiBuilder, Vec2};
use homot_core::domains::{fmt_exp, max_length_of, DomainDisplay};
use homot_core::state::{GraphState, SearchState};
use homot_core::{Hit, SigCategory};

use crate::domain_view::{abbreviation_required, draw_hit, required_hit_width, DomainHitbox, DomainStyle, HitLayout, Metrics, EDGE_PAD, LEGEND_INDENT};

const CARD_GAP: f32 = 8.0;
const CARD_PAD: f32 = 4.0;
const BUTTON_W: f32 = 84.0;
const BUTTON_H: f32 = 24.0;

#[derive(PartialEq, Clone)]
struct LayoutKey {
    content: u64,
    metrics: Metrics,
    display: DomainDisplay,
}

/// Scrolling and card positions shared by the list pages.
struct VirtualList {
    salt: &'static str,
    key: Option<LayoutKey>,
    /// tops[i] is the y of card i; tops[n] is the total height.
    tops: Vec<f32>,
    scroll_to: Option<f32>,
    first_visible: usize,
    last_layout_ms: f64,
}

impl VirtualList {
    fn new(salt: &'static str) -> Self {
        Self { salt, key: None, tops: vec![0.0], scroll_to: None, first_visible: 0, last_layout_ms: 0.0 }
    }

    /// Recomputes card positions if `key` changed.  New contents start at the
    /// top; a change in text settings keeps the user's place.
    fn layout(&mut self, key: LayoutKey, heights: impl FnOnce() -> Vec<f32>) -> bool {
        if self.key.as_ref() == Some(&key) {
            return false;
        }
        let t0 = std::time::Instant::now();
        let new_contents = self.key.as_ref().is_none_or(|k| k.content != key.content);
        self.tops = std::iter::once(0.0)
            .chain(heights().into_iter().scan(0.0, |y, h| {
                *y += h + CARD_GAP;
                Some(*y)
            }))
            .collect();
        if new_contents {
            self.scroll_to = Some(0.0);
        } else {
            let i = self.first_visible.min(self.tops.len() - 1);
            self.scroll_to = Some(self.tops[i]);
        }
        self.key = Some(key);
        self.last_layout_ms = t0.elapsed().as_secs_f64() * 1000.0;
        true
    }

    fn len(&self) -> usize {
        self.tops.len() - 1
    }

    fn total_height(&self) -> f32 {
        *self.tops.last().unwrap()
    }

    fn jump_to(&mut self, i: usize) {
        if self.len() > 0 {
            self.scroll_to = Some(self.tops[i.min(self.len() - 1)]);
        }
    }

    /// Shows the cards in view; `card` draws card `i` in the given ui.
    fn show(&mut self, ui: &mut Ui, mut card: impl FnMut(&mut Ui, usize)) {
        let mut area = ScrollArea::vertical().id_salt(self.salt).auto_shrink(false);
        if let Some(y) = self.scroll_to.take() {
            area = area.vertical_scroll_offset(y);
        }
        let tops = &self.tops;
        let n = tops.len() - 1;
        let mut first_visible = self.first_visible;
        area.show_viewport(ui, |ui, viewport| {
            ui.set_height(*tops.last().unwrap());
            let width = ui.available_width();
            let origin = ui.max_rect().min;
            let first = tops.partition_point(|&y| y <= viewport.min.y).saturating_sub(1);
            first_visible = first;
            let mut i = first;
            while i < n && tops[i] < viewport.max.y {
                let rect = Rect::from_min_size(origin + Vec2::new(0.0, tops[i]), Vec2::new(width, tops[i + 1] - tops[i] - CARD_GAP));
                ui.scope_builder(UiBuilder::new().max_rect(rect).id_salt((self.salt, i)), |ui| card(ui, i));
                i += 1;
            }
        });
        self.first_visible = first_visible;
    }
}

/// Text that can be selected and copied (Flutter's SelectionArea), clipped
/// to `rect` without wrapping.
fn clipped_text(ui: &mut Ui, rect: Rect, text: RichText) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        ui.add(Label::new(text).wrap_mode(TextWrapMode::Extend).selectable(true));
    });
}

fn hit_text(hit: &Hit, g: &GraphState) -> String {
    format!("Sequence: {}\nE-Value: {}\nTaxon: {}\nDescription: {}", hit.name, fmt_exp(hit.seq_evalue), g.name(hit.taxid), hit.description)
}

fn card_frame(ui: &mut Ui, style: &DomainStyle) -> Rect {
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, CornerRadius::same(12), style.scheme.surface);
    rect.shrink(CARD_PAD)
}

fn button_rect(inner: Rect, k: f32, top: f32) -> Rect {
    Rect::from_min_size(Pos2::new(inner.max.x - k * (BUTTON_W + 4.0), top + 2.0), Vec2::new(BUTTON_W, BUTTON_H))
}

/// Hits one per card, in the given order (AllEvaluePage / SubtreeEvaluePage).
pub struct HitList {
    list: VirtualList,
    layouts: Vec<HitLayout>,
    header_h: f32,
    /// Hits (by index into SearchState::hits) shown at full width.
    expanded: HashSet<usize>,
    jump_text: String,
    pub max_length: u32,
    /// Domains drawn last frame, by hit (for tests).
    pub hitboxes: Vec<(usize, DomainHitbox)>,
}

impl HitList {
    pub fn new(salt: &'static str) -> Self {
        Self { list: VirtualList::new(salt), layouts: Vec::new(), header_h: 0.0, expanded: HashSet::new(), jump_text: String::new(), max_length: 1, hitboxes: Vec::new() }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn first_visible(&self) -> usize {
        self.list.first_visible
    }
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn last_layout_ms(&self) -> f64 {
        self.list.last_layout_ms
    }
    pub fn total_height(&self) -> f32 {
        self.list.total_height()
    }
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn scroll_to(&mut self, i: usize) {
        self.list.jump_to(i);
    }
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn scroll_to_y(&mut self, y: f32) {
        self.list.scroll_to = Some(y);
    }

    /// `ids` are indices into `hits`; `content` must change when they do.
    /// Returns the hit whose Details button was clicked.
    pub fn ui(&mut self, ui: &mut Ui, ids: &[i64], content: u64, hits: &[Hit], g: &GraphState, style: &DomainStyle) -> Option<usize> {
        let m = Metrics::new(ui.painter(), style.font_size);
        let key = LayoutKey { content, metrics: m, display: style.display.clone() };
        let header_h = 4.0 * m.line_h;
        let (layouts, max_length) = (&mut self.layouts, &mut self.max_length);
        self.list.layout(key, || {
            *layouts = ids.iter().map(|&i| HitLayout::new(&hits[i as usize], false, style.display, &m)).collect();
            *max_length = max_length_of(ids.iter().map(|&i| hits[i as usize].seq_length));
            layouts.iter().map(|l| CARD_PAD * 2.0 + header_h + l.total_height).collect()
        });
        self.header_h = header_h;

        ui.horizontal(|ui| {
            let label = ui.label(RichText::new("Go to hit #").color(Color32::WHITE));
            let r = ui.add(egui::TextEdit::singleline(&mut self.jump_text).desired_width(70.0)).labelled_by(label.id);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Go").clicked() || enter {
                if let Ok(n) = self.jump_text.trim().parse::<usize>() {
                    self.list.jump_to(n.max(1) - 1);
                }
            }
        });

        let mut toggles = Vec::new();
        let mut open = None;
        let mut hitboxes = Vec::new();
        let (layouts, expanded, max_length) = (&self.layouts, &self.expanded, self.max_length);
        self.list.show(ui, |ui, i| {
            let h = ids[i] as usize;
            let hit = &hits[h];
            let width = ui.available_width();
            let ppr = (width - m.legend_w) / max_length.max(1) as f32;
            let inner = card_frame(ui, style);
            let text_rect = Rect::from_min_max(inner.min + Vec2::new(LEGEND_INDENT, 0.0), Pos2::new(inner.max.x - 2.0 * BUTTON_W - 12.0, inner.min.y + header_h));
            clipped_text(ui, text_rect, RichText::new(hit_text(hit, g)).color(style.scheme.on_surface).size(style.font_size));
            if ui.put(button_rect(inner, 1.0, inner.min.y), egui::Button::new("Details")).on_hover_text("Show this sequence").clicked() {
                open = Some(h);
            }
            let is_expanded = expanded.contains(&h);
            let show_expand = required_hit_width(hit, false, false, style, &m, ui.painter()) > width || hit.seq_length > max_length;
            if show_expand
                && ui
                    .put(button_rect(inner, 2.0, inner.min.y), egui::Button::new(if is_expanded { "Fit" } else { "Expand" }))
                    .on_hover_text("Show the hit at a width where every label fits")
                    .clicked()
            {
                toggles.push(h);
            }
            let body = Rect::from_min_max(Pos2::new(inner.min.x, inner.min.y + header_h), Pos2::new(inner.max.x - EDGE_PAD, inner.max.y));
            let boxes = ui
                .scope_builder(UiBuilder::new().max_rect(body), |ui| draw_hit(ui, ("hscroll", h), hit, &layouts[i], false, is_expanded, max_length, ppr, style, &m))
                .inner;
            hitboxes.extend(boxes.into_iter().map(|b| (h, b)));
        });
        for h in toggles {
            if !self.expanded.remove(&h) {
                self.expanded.insert(h);
            }
        }
        self.hitboxes = hitboxes;
        open
    }
}

/// Hits grouped by domain structure, one card per structure showing an example
/// hit (AllStructurePage / SubtreeStructurePage with DrawCategory).
pub struct CategoryList {
    list: VirtualList,
    layouts: Vec<HitLayout>,
    /// Structures (by signature) shown at full width.
    expanded: HashSet<u32>,
    max_length: u32,
}

impl CategoryList {
    pub fn new(salt: &'static str) -> Self {
        Self { list: VirtualList::new(salt), layouts: Vec::new(), expanded: HashSet::new(), max_length: 1 }
    }

    /// Returns the category whose "Show Hits" button was clicked.
    pub fn ui(&mut self, ui: &mut Ui, cats: &[SigCategory], content: u64, s: &SearchState, g: &GraphState, style: &DomainStyle) -> Option<usize> {
        let m = Metrics::new(ui.painter(), style.font_size);
        let key = LayoutKey { content, metrics: m, display: style.display.clone() };
        let title_font = FontId::proportional(style.font_size * 22.0 / 14.0);
        let title_h = ui.painter().fonts_mut(|f| f.row_height(&title_font));
        let text_h = 3.0 * m.line_h;
        let example = |c: &SigCategory| &s.hits[c.hits[0] as usize];
        let (layouts, max_length) = (&mut self.layouts, &mut self.max_length);
        self.list.layout(key, || {
            *layouts = cats.iter().map(|c| HitLayout::new(example(c), false, style.display, &m)).collect();
            *max_length = max_length_of(cats.iter().map(|c| example(c).seq_length));
            layouts.iter().map(|l| CARD_PAD * 2.0 + title_h + text_h + l.total_height).collect()
        });

        let mut toggles = Vec::new();
        let mut chosen = None;
        let (layouts, expanded, max_length) = (&self.layouts, &self.expanded, self.max_length);
        self.list.show(ui, |ui, i| {
            let c = &cats[i];
            let hit = example(c);
            let width = ui.available_width();
            let ppr = (width - m.legend_w) / max_length.max(1) as f32;
            let inner = card_frame(ui, style);
            let on_surface = style.scheme.on_surface;

            let plural = if c.hits.len() == 1 { "hit" } else { "hits" };
            let title = format!("{} {plural} with domain structure {}", c.hits.len(), s.structures[c.signature as usize]);
            let g_title = ui.painter().layout_no_wrap(title.clone(), title_font.clone(), on_surface);
            let title_x = (inner.center().x - g_title.size().x / 2.0).max(inner.min.x);
            clipped_text(ui, Rect::from_min_max(Pos2::new(title_x, inner.min.y), Pos2::new(inner.max.x, inner.min.y + title_h)), RichText::new(title).font(title_font.clone()).color(on_surface));

            let top = inner.min.y + title_h;
            let text = format!("Example: {}\nTaxon: {}\nDescription: {}", hit.name, g.name(hit.taxid), hit.description);
            let text_rect = Rect::from_min_max(Pos2::new(inner.min.x + LEGEND_INDENT, top), Pos2::new(inner.max.x - 2.0 * BUTTON_W - 12.0, top + text_h));
            clipped_text(ui, text_rect, RichText::new(text).color(on_surface).size(style.font_size));
            if ui.put(button_rect(inner, 1.0, top), egui::Button::new("Show Hits")).on_hover_text("List every hit with this domain structure").clicked() {
                chosen = Some(i);
            }
            let is_expanded = expanded.contains(&c.signature);
            if (hit.seq_length > max_length || abbreviation_required(hit, false, ppr, style, &m, ui.painter()))
                && ui.put(button_rect(inner, 2.0, top), egui::Button::new(if is_expanded { "Fit" } else { "Expand" })).clicked()
            {
                toggles.push(c.signature);
            }
            let body = Rect::from_min_max(Pos2::new(inner.min.x, top + text_h), Pos2::new(inner.max.x - EDGE_PAD, inner.max.y));
            ui.scope_builder(UiBuilder::new().max_rect(body), |ui| draw_hit(ui, ("cat-hscroll", c.signature), hit, &layouts[i], false, is_expanded, max_length, ppr, style, &m));
        });
        for sig in toggles {
            if !self.expanded.remove(&sig) {
                self.expanded.insert(sig);
            }
        }
        chosen
    }
}

/// SequencePage: one hit with all of its domains and its sequence.
#[derive(Default)]
pub struct SequencePage {
    full_width: bool,
}

impl SequencePage {
    pub fn ui(&mut self, ui: &mut Ui, hit: &Hit, g: &GraphState, style: &DomainStyle) {
        let m = Metrics::new(ui.painter(), style.font_size);
        let layout = HitLayout::new(hit, true, style.display, &m);
        let on_surface = style.scheme.on_surface;
        ScrollArea::vertical().id_salt("sequence-page").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().fill(style.scheme.surface).corner_radius(12).inner_margin(CARD_PAD).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.add_space(LEGEND_INDENT);
                    ui.add(Label::new(RichText::new(hit_text(hit, g)).color(on_surface).size(style.font_size)).selectable(true));
                    let show_expand = required_hit_width(hit, true, true, style, &m, ui.painter()) > ui.ctx().content_rect().width();
                    if show_expand {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                            if ui.button(if self.full_width { "Fit" } else { "Expand" }).clicked() {
                                self.full_width = !self.full_width;
                            }
                        });
                    }
                });
                let ppr = (ui.available_width() - m.legend_w) / hit.seq_length.max(1) as f32;
                draw_hit(ui, "sequence-hscroll", hit, &layout, true, self.full_width, hit.seq_length, ppr, style, &m);
                ui.add_space(4.0);
                egui::Frame::new().inner_margin(egui::Margin { left: LEGEND_INDENT as i8, ..Default::default() }).show(ui, |ui| {
                    ui.label(RichText::new("Sequence:").color(on_surface).size(style.font_size));
                    // break anywhere: the sequence has no spaces
                    let job = egui::text::LayoutJob {
                        wrap: egui::text::TextWrapping { break_anywhere: true, max_width: ui.available_width(), ..Default::default() },
                        ..egui::text::LayoutJob::simple(hit.sequence.clone(), FontId::monospace(style.font_size), on_surface, ui.available_width())
                    };
                    ui.add(Label::new(job).selectable(true));
                });
            });
        });
    }
}
