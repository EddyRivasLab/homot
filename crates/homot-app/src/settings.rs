//! Settings (HSettings in main.dart) and the Settings page (settings_page.dart).
//!
//! Settings are saved through eframe's storage (the `persistence` feature),
//! which replaces shared_preferences.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use egui::{Color32, RichText, Ui};
use homot_core::domains::{DomainDisplay, InterproIdAs};
use homot_core::DataFileType;
use serde::{Deserialize, Serialize};

use crate::graph_view::DrawType;

pub const STORAGE_KEY: &str = "homot_settings";
pub const BASE_FONT_SIZE: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FileType {
    DomTblOut,
    Blast,
    #[default]
    Infer,
}

impl FileType {
    pub fn to_core(self) -> DataFileType {
        match self {
            FileType::DomTblOut => DataFileType::DomTblOut,
            FileType::Blast => DataFileType::Blast,
            FileType::Infer => DataFileType::Infer,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeMode,
    /// System font family; empty for egui's built-in font.
    pub font: String,
    pub scale: f32,
    pub draw_type: DrawType,
    pub line_width: f32,
    pub add_patterns: bool,
    pub data_type: FileType,
    pub use_seq_evals: bool,
    pub eval_min: f64,
    pub eval_max: f64,
    pub use_dom_evals: bool,
    pub dom_eval_min: f64,
    pub dom_eval_max: f64,
    pub display: DomainDisplay,
}

impl Default for Settings {
    /// The same defaults as main() in main.dart.
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            font: String::new(),
            scale: 1.0,
            draw_type: DrawType::Fill,
            line_width: 2.0,
            add_patterns: false,
            data_type: FileType::Infer,
            use_seq_evals: false,
            eval_min: 0.0,
            eval_max: 10.0,
            use_dom_evals: false,
            dom_eval_min: 0.0,
            dom_eval_max: 10.0,
            display: DomainDisplay::default(),
        }
    }
}

impl Settings {
    pub fn font_size(&self) -> f32 {
        BASE_FONT_SIZE * self.scale
    }

    /// E-value limits for fetch_graph: (seq max, seq min, dom max, dom min).
    pub fn evalue_limits(&self) -> (f64, f64, f64, f64) {
        let (smax, smin) = if self.use_seq_evals { (self.eval_max, self.eval_min) } else { (f64::INFINITY, 0.0) };
        let (dmax, dmin) = if self.use_dom_evals { (self.dom_eval_max, self.dom_eval_min) } else { (f64::INFINITY, 0.0) };
        (smax, smin, dmax, dmin)
    }

    /// Applies theme, font and text scale to the egui context.
    pub fn apply(&self, ctx: &egui::Context, fonts: &FontList) {
        ctx.set_theme(match self.theme {
            ThemeMode::Light => egui::ThemePreference::Light,
            ThemeMode::Dark => egui::ThemePreference::Dark,
            ThemeMode::System => egui::ThemePreference::System,
        });
        let scale = self.scale;
        ctx.all_styles_mut(|style| {
            use egui::TextStyle::*;
            for (ts, base) in [(Small, 10.0), (Body, BASE_FONT_SIZE), (Button, BASE_FONT_SIZE), (Monospace, 13.0), (Heading, 20.0)] {
                if let Some(f) = style.text_styles.get_mut(&ts) {
                    f.size = base * scale;
                }
            }
        });
        let mut defs = egui::FontDefinitions::default();
        if let Some((data, index)) = fonts.load(&self.font) {
            let mut fd = egui::FontData::from_owned(data);
            fd.index = index;
            defs.font_data.insert("user".into(), std::sync::Arc::new(fd));
            defs.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "user".into());
        }
        ctx.set_fonts(defs);
    }
}

/// Installed font families, enumerated on a background thread (takes a few
/// hundred ms) with fontdb.
pub struct FontList {
    rx: Option<mpsc::Receiver<fontdb::Database>>,
    db: Option<fontdb::Database>,
    families: Vec<String>,
}

impl FontList {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            let _ = tx.send(db);
        });
        Self { rx: Some(rx), db: None, families: Vec::new() }
    }

    /// Waits for enumeration if `block`; returns whether the list is ready.
    pub fn poll(&mut self, block: bool) -> bool {
        if let Some(rx) = &self.rx {
            let got = if block { rx.recv().ok() } else { rx.try_recv().ok() };
            if let Some(db) = got {
                let mut fams: Vec<String> = db.faces().filter_map(|f| f.families.first().map(|(n, _)| n.clone())).collect();
                fams.sort_by_key(|f| f.to_lowercase());
                fams.dedup();
                self.families = fams;
                self.db = Some(db);
                self.rx = None;
            }
        }
        self.db.is_some()
    }

    pub fn families(&self) -> &[String] {
        &self.families
    }

    /// The regular face of `family` as (font file bytes, index in collection).
    pub fn load(&self, family: &str) -> Option<(Vec<u8>, u32)> {
        if family.is_empty() {
            return None;
        }
        let db = self.db.as_ref()?;
        let id = db.query(&fontdb::Query { families: &[fontdb::Family::Name(family)], ..Default::default() })?;
        db.with_face_data(id, |data, index| (data.to_vec(), index))
    }
}

/// A yellow notice at the bottom of the page (the Dart SnackBars).
pub struct Toast {
    text: String,
    until: Instant,
}

/// The Settings page.  Text fields hold what the user is typing; values are
/// only committed when a field loses focus or Enter is pressed, and invalid
/// input reverts to the current value (as in settings_page.dart).
pub struct SettingsPage {
    eval_min: String,
    eval_max: String,
    dom_eval_min: String,
    dom_eval_max: String,
    font_filter: String,
    pub toast: Option<Toast>,
}

impl SettingsPage {
    pub fn new(s: &Settings) -> Self {
        Self {
            eval_min: s.eval_min.to_string(),
            eval_max: s.eval_max.to_string(),
            dom_eval_min: s.dom_eval_min.to_string(),
            dom_eval_max: s.dom_eval_max.to_string(),
            font_filter: String::new(),
            toast: None,
        }
    }

    fn notify(&mut self, text: &str) {
        self.toast = Some(Toast { text: text.to_owned(), until: Instant::now() + Duration::from_secs(3) });
    }

    /// Returns true if anything that needs `Settings::apply` changed.
    pub fn ui(&mut self, ui: &mut Ui, s: &mut Settings, fonts: &mut FontList) -> bool {
        let before = (s.theme, s.font.clone(), s.scale);
        let surface = ui.visuals().panel_fill;
        egui::ScrollArea::vertical().id_salt("settings").auto_shrink(false).show(ui, |ui| {
            let card = |ui: &mut Ui, title: &str, body: &mut dyn FnMut(&mut Ui)| {
                egui::Frame::new().fill(surface).corner_radius(12).inner_margin(10).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.heading(title);
                    body(ui);
                });
                ui.add_space(8.0);
            };
            card(ui, "Brightness", &mut |ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut s.theme, ThemeMode::Light, "Light");
                    ui.radio_value(&mut s.theme, ThemeMode::Dark, "Dark");
                    ui.radio_value(&mut s.theme, ThemeMode::System, "System");
                });
            });
            card(ui, "Font Settings", &mut |ui| {
                let ready = fonts.poll(false);
                ui.horizontal(|ui| {
                    let label = ui.label("Font Family");
                    let shown = if s.font.is_empty() { "egui default" } else { s.font.as_str() };
                    let combo = egui::ComboBox::from_id_salt("font-family").selected_text(shown).width(260.0).height(400.0).show_ui(ui, |ui| {
                        let r = ui.add(egui::TextEdit::singleline(&mut self.font_filter).hint_text("filter"));
                        r.request_focus();
                        ui.selectable_value(&mut s.font, String::new(), "egui default");
                        if !ready {
                            ui.spinner();
                        }
                        let filter = self.font_filter.to_lowercase();
                        for f in fonts.families().iter().filter(|f| f.to_lowercase().contains(&filter)) {
                            ui.selectable_value(&mut s.font, f.clone(), f);
                        }
                    });
                    combo.response.labelled_by(label.id);
                    if !ready {
                        ui.spinner();
                        ui.ctx().request_repaint_after(Duration::from_millis(100));
                    }
                });
                ui.add(egui::Slider::new(&mut s.scale, 0.5..=2.5).step_by(0.1).text("Font Scale Factor"));
            });
            card(ui, "Draw Taxonomy As", &mut |ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut s.draw_type, DrawType::Line, "Lines");
                    ui.radio_value(&mut s.draw_type, DrawType::Outline, "Arc Segments");
                    ui.radio_value(&mut s.draw_type, DrawType::Fill, "Filled Arc Segments");
                });
                ui.add(egui::Slider::new(&mut s.line_width, 0.5..=10.0).step_by(0.5).text("Graph Line Width"));
                ui.checkbox(&mut s.add_patterns, "Add Patterns to Filled Regions in Taxonomy and Structure");
            });
            card(ui, "Search Result File Type", &mut |ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut s.data_type, FileType::DomTblOut, "HMMER domtblout");
                    ui.radio_value(&mut s.data_type, FileType::Blast, "BLAST tabular");
                    ui.radio_value(&mut s.data_type, FileType::Infer, "Infer from file contents");
                });
            });
            let mut notes = Vec::new();
            card(ui, "E-value Filters", &mut |ui| {
                evalue_row(ui, "Only show sequences with E-values in range", &mut s.use_seq_evals, [(&mut self.eval_min, &mut s.eval_min, "seq-min"), (&mut self.eval_max, &mut s.eval_max, "seq-max")], &mut notes);
                evalue_row(ui, "Only show domains with E-values in range", &mut s.use_dom_evals, [(&mut self.dom_eval_min, &mut s.dom_eval_min, "dom-min"), (&mut self.dom_eval_max, &mut s.dom_eval_max, "dom-max")], &mut notes);
            });
            let bad_range = (s.use_seq_evals && s.eval_min > s.eval_max) || (s.use_dom_evals && s.dom_eval_min > s.dom_eval_max);
            if !notes.is_empty() {
                self.notify(if bad_range {
                    "E-Value maximum threshold is below E-Value minimum threshold, no hits will be shown on reload."
                } else {
                    "Data must be re-loaded for changes to e-value settings to take effect."
                });
            }
            card(ui, "InterPro Annotations (No Effect if Database Annotated From Another Source)", &mut |ui| {
                let d = &mut s.display;
                ui.label("Show Annotations of Type(s)");
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut d.show_superfamily, "Superfamily");
                    ui.checkbox(&mut d.show_family, "Family");
                    ui.checkbox(&mut d.show_domain, "Domain");
                    ui.checkbox(&mut d.show_repeat, "Repeat");
                    ui.checkbox(&mut d.show_site, "Site");
                    ui.checkbox(&mut d.show_other, "Other");
                });
                ui.label("Show InterPro Annotations As");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut d.interpro_id_as, InterproIdAs::Id, "InterPro ID");
                    ui.radio_value(&mut d.interpro_id_as, InterproIdAs::ShortName, "InterPro Short Name (If Available)");
                    ui.radio_value(&mut d.interpro_id_as, InterproIdAs::LongName, "InterPro Long Name (If Available)");
                });
                ui.label("Show Domain Names From");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut d.pfam_names, true, "Pfam (If Available)");
                    ui.radio_value(&mut d.pfam_names, false, "InterPro");
                });
            });
        });
        if let Some(t) = &self.toast {
            if Instant::now() < t.until {
                egui::Area::new(egui::Id::unique("settings-toast")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -16.0]).show(ui.ctx(), |ui| {
                    egui::Frame::new().fill(Color32::YELLOW).corner_radius(6).inner_margin(10).show(ui, |ui| {
                        ui.label(RichText::new(&t.text).color(Color32::BLACK));
                    });
                });
                ui.ctx().request_repaint_after(Duration::from_millis(250));
            } else {
                self.toast = None;
            }
        }
        before != (s.theme, s.font.clone(), s.scale)
    }
}

/// A checkbox plus "Minimum:"/"Maximum:" fields.  Pushes to `changed` when a
/// value is committed.
fn evalue_row(ui: &mut Ui, label: &str, enabled: &mut bool, fields: [(&mut String, &mut f64, &str); 2], changed: &mut Vec<()>) {
    ui.horizontal(|ui| {
        ui.checkbox(enabled, label);
        for ((text, value, id), name) in fields.into_iter().zip(["Minimum:", "Maximum:"]) {
            let l = ui.label(name);
            ui.add_enabled_ui(*enabled, |ui| {
                let r = ui.add(egui::TextEdit::singleline(text).id_salt(id).desired_width(80.0)).labelled_by(l.id);
                let invalid = !matches!(text.trim().parse::<f64>(), Ok(v) if v >= 0.0);
                if invalid && r.has_focus() {
                    ui.colored_label(Color32::RED, "Enter a number >= 0");
                }
                if r.lost_focus() {
                    match commit_evalue(text, *value) {
                        Some(v) => {
                            *value = v;
                            changed.push(());
                        }
                        None => *text = value.to_string(),
                    }
                }
            });
        }
    });
}

/// The new value if `text` is a valid E-value different from `current`.
pub fn commit_evalue(text: &str, current: f64) -> Option<f64> {
    match text.trim().parse::<f64>() {
        Ok(v) if v >= 0.0 && v.is_finite() && v != current => Some(v),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evalue_commit_rules() {
        assert_eq!(commit_evalue("1e-5", 10.0), Some(1e-5));
        assert_eq!(commit_evalue(" 3 ", 10.0), Some(3.0));
        assert_eq!(commit_evalue("10", 10.0), None); // unchanged
        assert_eq!(commit_evalue("-1", 10.0), None);
        assert_eq!(commit_evalue("abc", 10.0), None);
    }

    #[test]
    fn settings_round_trip_and_tolerate_missing_fields() {
        let mut s = Settings { scale: 1.3, font: "Helvetica".into(), ..Default::default() };
        s.display.show_site = false;
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), s);
        // older saved settings without newer fields still load, with defaults
        let partial: Settings = serde_json::from_str(r#"{"scale": 2.0}"#).unwrap();
        assert_eq!(partial.scale, 2.0);
        assert_eq!(partial.eval_max, 10.0);
    }

    #[test]
    fn fonts_enumerate_and_load() {
        let mut f = FontList::start();
        assert!(f.poll(true));
        assert!(!f.families().is_empty());
        let fam = f.families()[0].clone();
        assert!(f.load(&fam).is_some(), "couldn't load {fam}");
        assert!(f.load("").is_none());
    }
}
