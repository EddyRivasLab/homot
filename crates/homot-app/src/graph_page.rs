//! The Taxonomic Display page (GraphPage): the radial graph, the control cards
//! in its corners, and the popups for a taxon and for removed taxa.

use egui::{Align2, Id, Pos2, Rect, RichText, Ui};
use homot_core::state::GraphState;

use crate::graph_view::{GraphEvent, GraphView, Style};
use crate::patterns::Patterns;

/// What happened that the rest of the app needs to react to.
#[derive(Debug, PartialEq, Eq)]
pub enum GraphAction {
    /// The node at the center changed: select the hits under it.
    CenterChanged,
    /// Nodes were removed or restored: recompute the hit lists.
    GraphChanged,
}

struct Popup {
    node: i64,
    pos: Pos2,
    /// Showing the list of removed nodes instead of the taxon's details.
    removed_list: bool,
}

#[derive(Default)]
pub struct GraphPage {
    pub view: GraphView,
    popup: Option<Popup>,
}

const CARD_W: f32 = 250.0;

impl GraphPage {
    pub fn ui(&mut self, ui: &mut Ui, g: &mut GraphState, style: &Style, patterns: &Patterns) -> Option<GraphAction> {
        let rect = ui.available_rect_before_wrap();
        let mut action = None;
        match self.view.ui(ui, g, style, patterns) {
            Some(GraphEvent::Select(node)) => {
                self.popup = None;
                if g.select(node) {
                    action = Some(GraphAction::CenterChanged);
                }
            }
            Some(GraphEvent::Context(node, pos)) => self.popup = Some(Popup { node, pos, removed_list: false }),
            Some(GraphEvent::Background) => self.popup = None,
            None => {}
        }
        let fill = style.scheme.surface.gamma_multiply(0.92);
        let text = style.scheme.on_surface;
        // A card floating in one corner of the graph.
        let ctx = ui.ctx().clone();
        let card = |_ui: &mut Ui, align: Align2, add: &mut dyn FnMut(&mut Ui)| {
            let corner = align.pos_in_rect(&rect.shrink(6.0));
            egui::Area::new(Id::unique(("graph-card", align.x() as u8, align.y() as u8)))
                .order(egui::Order::Middle)
                .fixed_pos(corner)
                .pivot(align)
                .constrain_to(rect)
                .show(&ctx, |ui| {
                    egui::Frame::new().fill(fill).corner_radius(10).inner_margin(6).show(ui, |ui| {
                        ui.set_width(CARD_W - 12.0);
                        add(ui)
                    });
                });
        };

        // history (top left)
        card(ui, Align2::LEFT_TOP, &mut |ui| {
            ui.horizontal(|ui| {
                if ui.add_enabled(g.history_index() > 0, egui::Button::new("Back")).on_hover_text("Back").clicked() && g.back() {
                    action = Some(GraphAction::CenterChanged);
                }
                ui.label(RichText::new("Graph Center History").color(text));
                let can_forward = g.history_index() + 1 < g.history().len();
                if ui.add_enabled(can_forward, egui::Button::new("Forward")).on_hover_text("Forward").clicked() && g.forward() {
                    action = Some(GraphAction::CenterChanged);
                }
            });
            egui::ScrollArea::vertical().id_salt("history").max_height(150.0).show(ui, |ui| {
                let current = g.history_index();
                let entries: Vec<(usize, String)> = g.history().iter().enumerate().map(|(i, &id)| (i, g.name(id).to_owned())).collect();
                for (i, name) in entries {
                    let label = if i == current { format!("(Current) {name}") } else { name };
                    if ui.selectable_label(i == current, label).clicked() && g.go_to(i) {
                        action = Some(GraphAction::CenterChanged);
                    }
                }
            });
        });

        // levels (top right)
        card(ui, Align2::RIGHT_TOP, &mut |ui| {
            let l = ui.label(RichText::new(format!("Levels Shown: {} ({} Requested)", g.levels_shown(), g.max_levels)).color(text));
            let top = g.depth.saturating_sub(1).max(1);
            ui.add(egui::Slider::new(&mut g.max_levels, 1..=top)).labelled_by(l.id);
        });

        // position (bottom left)
        let (w, h) = (rect.width(), rect.height());
        let view = &mut self.view;
        card(ui, Align2::LEFT_BOTTOM, &mut |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(RichText::new("X Position:").color(text));
                ui.add(egui::Slider::new(&mut view.pan.x, -w..=w).show_value(false).clamping(egui::SliderClamping::Never)).labelled_by(l.id);
            });
            ui.horizontal(|ui| {
                let l = ui.label(RichText::new("Y Position:").color(text));
                ui.add(egui::Slider::new(&mut view.pan.y, -h..=h).show_value(false).clamping(egui::SliderClamping::Never)).labelled_by(l.id);
            });
        });

        // rotation and scale (bottom right)
        card(ui, Align2::RIGHT_BOTTOM, &mut |ui| {
            let mut deg = view.rotation.to_degrees();
            ui.horizontal(|ui| {
                let l = ui.label(RichText::new("Rotation:").color(text));
                if ui.add(egui::Slider::new(&mut deg, 0.0..=360.0).suffix("°").fixed_decimals(0)).labelled_by(l.id).changed() {
                    view.rotation = deg.to_radians();
                }
            });
            ui.horizontal(|ui| {
                let l = ui.label(RichText::new("Scale:").color(text));
                ui.add(egui::Slider::new(&mut view.scale, 0.25..=5.0).logarithmic(true).clamping(egui::SliderClamping::Never).fixed_decimals(2)).labelled_by(l.id);
            });
            if ui.button("Reset View").clicked() {
                view.reset_view();
            }
        });

        if let Some(a) = self.popups(ui.ctx(), g, rect, style) {
            action = Some(a);
        }
        action
    }

    fn popups(&mut self, ctx: &egui::Context, g: &mut GraphState, rect: Rect, style: &Style) -> Option<GraphAction> {
        let popup = self.popup.as_mut()?;
        let node = g.node(popup.node)?.clone();
        let mut action = None;
        let mut close = false;
        let text = style.scheme.on_surface;
        egui::Area::new(Id::unique("graph-popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup.pos)
            .constrain_to(rect)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).fill(style.scheme.surface).show(ui, |ui| {
                    ui.set_max_width(rect.width() / 2.0);
                    if popup.removed_list {
                        ui.label(RichText::new("Removed Nodes").strong().color(text));
                        egui::ScrollArea::vertical().max_height(rect.height() / 2.0).show(ui, |ui| {
                            for id in g.deleted().to_vec() {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(g.name(id)).color(text));
                                    if ui.button("Restore").clicked() && g.restore_node(id) {
                                        action = Some(GraphAction::GraphChanged);
                                    }
                                });
                            }
                        });
                        if g.deleted().is_empty() || ui.button("Close").clicked() {
                            close = true;
                        }
                    } else {
                        let children: Vec<&str> = node.children.iter().map(|&c| g.name(c)).collect();
                        let info = format!(
                            "Taxon: {}\nRank: {}\nParent: {}\nChildren: {}\n{} hits at or below this node",
                            node.name,
                            node.rank,
                            g.name(node.parent),
                            children.join(", "),
                            node.hits_below
                        );
                        ui.add(egui::Label::new(RichText::new(info).color(text)).wrap());
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.add_enabled(g.can_delete(node.taxid), egui::Button::new("Remove Node from Graph")).clicked() && g.delete_node(node.taxid) {
                                action = Some(GraphAction::GraphChanged);
                                close = true;
                            }
                            if ui.add_enabled(!g.deleted().is_empty(), egui::Button::new("Show Removed Nodes")).clicked() {
                                popup.removed_list = true;
                            }
                            if ui.button("Close").clicked() {
                                close = true;
                            }
                        });
                    }
                });
            });
        if close {
            self.popup = None;
        }
        action
    }
}
