//! The Select Data page (MainPage, AnnDbSelect, DomtblSelect, DomtblEdit).
//!
//! Paths can be typed or chosen with the native pickers.  Typed paths are
//! checked on every edit (so Load Data never uses a stale path): an invalid
//! database path clears the selection, and an invalid results-file entry
//! disables Load Data until it's fixed.

use std::path::{Path, PathBuf};

use egui::{Color32, RichText, Ui};
use homot_core::paths::{is_annotations_database, resolve_typed_database, resolve_typed_file};

struct FileEntry {
    text: String,
    path: Option<PathBuf>,
}

pub struct DataPage {
    db_text: String,
    db: Option<PathBuf>,
    files: Vec<FileEntry>,
    new_file: String,
    /// Where the pickers start (the folder of the last choice).
    last_dir: Option<PathBuf>,
}

fn parent(p: &Path) -> Option<PathBuf> {
    p.parent().filter(|d| !d.as_os_str().is_empty()).map(Path::to_path_buf)
}

const ERROR: Color32 = Color32::from_rgb(0xf4, 0x6d, 0x43);

impl DataPage {
    pub fn new(db: Option<PathBuf>, files: Vec<PathBuf>) -> Self {
        let mut page = Self { db_text: String::new(), db: None, files: Vec::new(), new_file: String::new(), last_dir: None };
        if let Some(db) = db {
            page.set_db(db);
        }
        page.add_files(files);
        page
    }

    pub fn db(&self) -> Option<&Path> {
        self.db.as_deref()
    }

    pub fn files(&self) -> Vec<PathBuf> {
        self.files.iter().filter_map(|f| f.path.clone()).collect()
    }

    /// A database is chosen, there's at least one results file, and every
    /// results-file entry is a real file.
    pub fn can_load(&self) -> bool {
        self.db.is_some() && !self.files.is_empty() && self.files.iter().all(|f| f.path.is_some())
    }

    pub fn set_db(&mut self, dir: PathBuf) {
        self.db_text = dir.display().to_string();
        self.last_dir = parent(&dir).or(self.last_dir.take());
        self.db = is_annotations_database(&dir).then_some(dir);
    }

    pub fn add_files(&mut self, files: Vec<PathBuf>) {
        for f in files {
            if f.is_file() {
                self.last_dir = parent(&f);
                self.files.push(FileEntry { text: f.display().to_string(), path: Some(f) });
            }
        }
    }

    pub fn browse_db(&mut self) {
        let mut d = rfd::FileDialog::new().set_title("Select Annotations Database");
        if let Some(dir) = &self.last_dir {
            d = d.set_directory(dir);
        }
        if let Some(dir) = d.pick_folder() {
            self.set_db(dir);
        }
    }

    pub fn browse_files(&mut self) {
        let mut d = rfd::FileDialog::new().set_title("Select search result file(s)");
        if let Some(dir) = &self.last_dir {
            d = d.set_directory(dir);
        }
        if let Some(files) = d.pick_files() {
            self.add_files(files);
        }
    }

    /// Returns true when Load Data is clicked.  `loading` is the time spent
    /// loading so far, if a load is in progress.
    pub fn ui(&mut self, ui: &mut Ui, loading: Option<f64>, surface: Color32) -> bool {
        let mut load = false;
        let card = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)| {
            egui::Frame::new().fill(surface).corner_radius(8).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui)
            });
        };
        egui::ScrollArea::vertical().id_salt("data-page").auto_shrink(false).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.set_max_width(900.0);
                let label = ui.label(RichText::new("Annotations Database:").color(Color32::WHITE));
                card(ui, &mut |ui| {
                    ui.horizontal(|ui| {
                        let r = ui.add(egui::TextEdit::singleline(&mut self.db_text).hint_text("None Selected").desired_width(ui.available_width() - 90.0)).labelled_by(label.id);
                        if r.changed() {
                            self.db = resolve_typed_database(&self.db_text);
                        }
                        if ui.button("Browse…").clicked() {
                            self.browse_db();
                        }
                    });
                    if self.db.is_none() && !self.db_text.trim().is_empty() {
                        ui.label(RichText::new("Not an annotations database").color(ERROR));
                    }
                });

                ui.add_space(8.0);
                let label = ui.label(RichText::new("Search Result File(s):").color(Color32::WHITE));
                card(ui, &mut |ui| {
                    for (i, f) in self.files.iter_mut().enumerate() {
                        let r = ui.add(egui::TextEdit::singleline(&mut f.text).id_salt(("results-file", i)).desired_width(f32::INFINITY)).labelled_by(label.id);
                        if r.changed() {
                            f.path = resolve_typed_file(&f.text);
                        }
                        if f.path.is_none() {
                            ui.label(RichText::new("Must be valid filename").color(ERROR));
                        }
                    }
                    ui.horizontal(|ui| {
                        let r = ui
                            .add(egui::TextEdit::singleline(&mut self.new_file).hint_text("Select or enter search result file(s)").desired_width(ui.available_width() - 90.0))
                            .labelled_by(label.id);
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            if let Some(p) = resolve_typed_file(&self.new_file) {
                                self.add_files(vec![p]);
                                self.new_file.clear();
                            }
                        }
                        if ui.button("Browse…").clicked() {
                            self.browse_files();
                        }
                    });
                    if !self.new_file.trim().is_empty() && resolve_typed_file(&self.new_file).is_none() {
                        ui.label(RichText::new("Must be valid filename").color(ERROR));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        if ui.add_enabled(!self.files.is_empty(), egui::Button::new("Clear")).clicked() {
                            self.files.clear();
                        }
                    });
                });

                ui.add_space(12.0);
                let text = if loading.is_some() { "Loading…" } else { "Load Data" };
                if ui.add_enabled(loading.is_none() && self.can_load(), egui::Button::new(RichText::new(text).size(18.0)).min_size(egui::vec2(160.0, 36.0))).clicked() {
                    load = true;
                }
                if let Some(t) = loading {
                    ui.horizontal(|ui| {
                        ui.add_space(ui.available_width() / 2.0 - 60.0);
                        ui.spinner();
                        ui.label(RichText::new(format!("Loading data… {t:.1} s")).color(Color32::WHITE));
                    });
                }
            });
        });
        load
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_needs_db_and_valid_files() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("db");
        std::fs::create_dir(&db).unwrap();
        let f = dir.path().join("a.domtblout");
        std::fs::write(&f, "x").unwrap();

        let mut p = DataPage::new(Some(db.clone()), vec![f.clone()]);
        assert!(p.db().is_none(), "a folder without a version file isn't a database");
        assert!(!p.can_load());
        std::fs::write(db.join("version"), "1").unwrap();
        p.set_db(db.clone());
        assert!(p.can_load());

        // an entry edited into an invalid path blocks loading
        p.files[0].text.push('x');
        p.files[0].path = resolve_typed_file(&p.files[0].text);
        assert!(!p.can_load());
        p.files.clear();
        assert!(!p.can_load());
        p.add_files(vec![f, dir.path().join("missing")]);
        assert_eq!(p.files().len(), 1);
        assert!(p.can_load());
    }
}
