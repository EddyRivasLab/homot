//! Homot: a graphical viewer for homology search results.
//!
//! Usage: homot [ANNOTATIONS_DB [RESULTS_FILE...]]
//! With both, loading starts immediately.

mod bench;
mod colors;
mod data_page;
mod domain_view;
mod graph_page;
mod graph_view;
mod lists;
mod menus;
mod patterns;
mod settings;
#[cfg(test)]
mod app_tests;
#[cfg(test)]
mod hit_list_tests;
#[cfg(test)]
mod snapshot_tests;

use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{Color32, Id, RichText};
use homot_core::state::{GraphState, SearchState, SelectedBy};
use homot_core::{export, fetch_graph, SearchResults};

use data_page::DataPage;
use domain_view::{DomainColors, DomainStyle};
use graph_page::{GraphAction, GraphPage};
use graph_view::Style;
use lists::{CategoryList, HitList, SequencePage};
use menus::{Command, Page};
use settings::{FontList, Settings, SettingsPage};

pub const APP_ID: &str = "homot";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const LICENSES: &str = include_str!("../licenses.txt");

static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

enum Dialog {
    ConfirmQuit,
    About { licenses: bool },
    Message { title: String, text: String },
}

fn main() -> eframe::Result {
    START.get_or_init(Instant::now);
    let mut args = std::env::args().skip(1);
    let db = args.next().map(PathBuf::from);
    let files: Vec<PathBuf> = args.map(PathBuf::from).collect();
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([800.0, 500.0])
            .with_title("Homot")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../../../homot/assets/icon_256x256.png")).expect("app icon")),
        ..Default::default()
    };
    menus::disable_default_menu(&mut options);
    eframe::run_native(
        APP_ID,
        options,
        Box::new(move |cc| {
            let settings: Settings = cc.storage.and_then(|s| eframe::get_value(s, settings::STORAGE_KEY)).unwrap_or_default();
            let mut app = App::new(&cc.egui_ctx, settings, db, files);
            #[cfg(target_os = "macos")]
            {
                app.native_menu = Some(menus::NativeMenu::install(&cc.egui_ctx));
            }
            if app.data.can_load() {
                app.start_load(&cc.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    )
}

struct LoadResult {
    results: SearchResults,
    elapsed: Duration,
}

/// Everything that exists once data is loaded.
struct Loaded {
    graph: GraphState,
    search: SearchState,
    colors: DomainColors,
    /// 0..n, the "all hits" list.
    all_ids: Vec<i64>,
    graph_page: GraphPage,
    all_structure: CategoryList,
    subtree_structure: CategoryList,
    all_evalue: HitList,
    subtree_evalue: HitList,
    sequence: SequencePage,
    load_id: u64,
}

impl Loaded {
    fn new(mut r: SearchResults, load_id: u64) -> Self {
        let graph = GraphState::new(std::mem::take(&mut r.graph), r.root, r.depth);
        let search = SearchState::new(&mut r);
        Self {
            colors: DomainColors::new(&search.domains_contained),
            all_ids: (0..search.hits.len() as i64).collect(),
            graph,
            search,
            graph_page: GraphPage::default(),
            all_structure: CategoryList::new("all-structure"),
            subtree_structure: CategoryList::new("subtree-structure"),
            all_evalue: HitList::new("all-evalue"),
            subtree_evalue: HitList::new("subtree-evalue"),
            sequence: SequencePage::default(),
            load_id,
        }
    }

    /// Changes whenever any list's contents change.
    fn content(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.load_id, self.search.generation(), self.graph.generation()).hash(&mut h);
        h.finish()
    }

    fn available(&self, page: Page) -> bool {
        match page {
            Page::Data | Page::Settings | Page::Graph | Page::AllStructure | Page::AllEvalue => true,
            Page::SubtreeStructure => self.graph.subtree_shown(),
            Page::SubtreeEvalue => self.search.selected_by != SelectedBy::None,
            Page::Sequence => self.search.selected_hit.is_some(),
        }
    }

    fn title(&self, page: Page) -> String {
        let s = &self.search;
        let hits = |n: usize| if n == 1 { "hit" } else { "hits" };
        let structures = |n: usize| if n == 1 { "domain structure" } else { "different domain structures" };
        let root = self.graph.name(self.graph.current_root());
        match page {
            Page::AllStructure => format!("{} {} found, with {} {}", s.hits.len(), hits(s.hits.len()), s.root_hits.len(), structures(s.root_hits.len())),
            Page::AllEvalue => format!("{} hits found", s.hits.len()),
            Page::SubtreeStructure => {
                let n: usize = s.current_hits.iter().map(|c| c.hits.len()).sum();
                format!("{n} {} found under {root}, with {} {}", hits(n), s.current_hits.len(), structures(s.current_hits.len()))
            }
            Page::SubtreeEvalue => {
                let n = s.selected_hits().len();
                let structure = s.selected_structure_name().unwrap_or_default();
                match s.selected_by {
                    SelectedBy::Subtree => format!("{n} hits found under node {root}"),
                    SelectedBy::SubtreeStructure => format!("{n} hits found with structure {structure} under node {root}"),
                    SelectedBy::Structure => format!("{n} hits found with structure {structure}"),
                    SelectedBy::None => String::new(),
                }
            }
            Page::Sequence => s.selected_hit.map_or_else(String::new, |h| format!("Sequence {}", s.hits[h].name)),
            p => p.label().to_owned(),
        }
    }
}

struct App {
    settings: Settings,
    settings_page: SettingsPage,
    fonts: FontList,
    /// Installed by main(); absent in tests, which use the in-window menu bar.
    #[cfg(target_os = "macos")]
    native_menu: Option<menus::NativeMenu>,
    data: DataPage,
    loading: Option<(mpsc::Receiver<LoadResult>, Instant)>,
    loaded: Option<Loaded>,
    load_count: u64,
    status: Option<String>,
    patterns: patterns::Patterns,
    page: Page,
    dialog: Option<Dialog>,
    quit_confirmed: bool,
    bench: Option<bench::Bench>,
}

impl App {
    fn new(ctx: &egui::Context, settings: Settings, db: Option<PathBuf>, files: Vec<PathBuf>) -> Self {
        let mut fonts = FontList::start();
        if !settings.font.is_empty() {
            fonts.poll(true); // the saved font is needed for the first frame
        }
        settings.apply(ctx, &fonts);
        let bench = std::env::var_os("HOMOT_BENCH").map(|_| bench::Bench::new());
        Self {
            settings_page: SettingsPage::new(&settings),
            settings,
            fonts,
            #[cfg(target_os = "macos")]
            native_menu: None,
            data: DataPage::new(db, files),
            loading: None,
            loaded: None,
            load_count: 0,
            status: None,
            patterns: patterns::Patterns::new(ctx),
            page: Page::Data,
            dialog: None,
            quit_confirmed: false,
            bench,
        }
    }

    fn available(&self, page: Page) -> bool {
        match &self.loaded {
            Some(l) => l.available(page),
            None => matches!(page, Page::Data | Page::Settings),
        }
    }

    fn start_load(&mut self, ctx: &egui::Context) {
        let Some(db) = self.data.db().map(PathBuf::from) else { return };
        let files: Vec<String> = self.data.files().iter().map(|f| f.to_string_lossy().into_owned()).collect();
        let (smax, smin, dmax, dmin) = self.settings.evalue_limits();
        let file_type = self.settings.data_type;
        let d = self.settings.display.clone();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let results = fetch_graph(
                db.to_string_lossy().into_owned(),
                files,
                smax,
                smin,
                dmax,
                dmin,
                file_type.to_core(),
                d.show_superfamily,
                d.show_family,
                d.show_domain,
                d.show_repeat,
                d.show_site,
                d.show_other,
                d.pfam_names,
            );
            let _ = tx.send(LoadResult { results, elapsed: t0.elapsed() });
            ctx.request_repaint();
        });
        self.loading = Some((rx, Instant::now()));
        self.status = None;
    }

    fn poll_load(&mut self) {
        let Some((rx, _)) = &self.loading else { return };
        let Ok(LoadResult { results, elapsed }) = rx.try_recv() else { return };
        self.loading = None;
        // A successful load with no hits still returns a one-node graph (the
        // taxonomy root), so check the hit list rather than the graph.
        if !results.succeeded || results.hits.is_empty() || results.graph.is_empty() {
            let text = if results.succeeded { "No hits found that met reporting criteria".to_owned() } else { format!("Data load failed.\n{}", results.message) };
            self.dialog = Some(Dialog::Message { title: "Couldn't load data".into(), text });
            return;
        }
        self.status = Some(format!("Loaded {} hits, {} taxa in {:.2} s", results.hits.len(), results.graph.len(), elapsed.as_secs_f64()));
        self.load_count += 1;
        self.loaded = Some(Loaded::new(results, self.load_count));
        self.page = Page::AllStructure;
    }

    fn enabled(&self, c: Command) -> bool {
        match c {
            Command::Quit => true,
            _ if self.dialog.is_some() => false,
            Command::LoadData => self.loading.is_none() && self.data.can_load(),
            Command::Export => self.loaded.is_some() && matches!(self.page, Page::AllStructure | Page::AllEvalue | Page::SubtreeStructure | Page::SubtreeEvalue | Page::Sequence),
            Command::Show(p) => self.available(p),
            _ => true,
        }
    }

    fn run(&mut self, c: Command, ctx: &egui::Context) {
        match c {
            Command::About => self.dialog = Some(Dialog::About { licenses: false }),
            Command::Settings => self.page = Page::Settings,
            Command::Quit => {
                if self.quit_confirmed {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    self.dialog = Some(Dialog::ConfirmQuit);
                }
            }
            Command::OpenDatabase => {
                self.data.browse_db();
                self.page = Page::Data;
            }
            Command::AddResults => {
                self.data.browse_files();
                self.page = Page::Data;
            }
            Command::LoadData => self.start_load(ctx),
            Command::Export => self.export(),
            Command::Show(p) => {
                if self.available(p) {
                    self.page = p;
                }
            }
        }
    }

    /// The current page's rows, if it has any to export.
    fn export_rows(&self) -> Option<export::Rows> {
        let l = self.loaded.as_ref()?;
        let (s, d) = (&l.search, &self.settings.display);
        let by_index = |ids: &[i64]| export::hits_by_evalue(ids.iter().map(|&i| &s.hits[i as usize]), d);
        Some(match self.page {
            Page::AllStructure => export::hits_by_structure(&s.root_hits, &s.hits, &s.structures, d),
            Page::SubtreeStructure => export::hits_by_structure(&s.current_hits, &s.hits, &s.structures, d),
            Page::AllEvalue => export::hits_by_evalue(&s.hits, d),
            Page::SubtreeEvalue => by_index(s.selected_hits()),
            Page::Sequence => export::sequence(&s.hits[s.selected_hit?], d),
            _ => return None,
        })
    }

    /// Writes the current page as CSV.  The native save dialog asks before
    /// replacing an existing file.
    fn export(&mut self) {
        let Some(rows) = self.export_rows() else { return };
        let Some(path) = rfd::FileDialog::new().set_title("Export as CSV").add_filter("CSV", &["csv"]).set_file_name("homot.csv").save_file() else {
            return;
        };
        match export::write_csv(&path, &rows) {
            Ok(()) => self.status = Some(format!("Exported {} rows to {}", rows.len(), path.display())),
            Err(e) => self.dialog = Some(Dialog::Message { title: "Export failed".into(), text: format!("Couldn't write {}:\n{e}", path.display()) }),
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &mut self.dialog else { return };
        let mut close = false;
        let mut quit = false;
        let response = egui::Modal::new(Id::unique("dialog")).show(ctx, |ui| match dialog {
            Dialog::ConfirmQuit => {
                ui.heading("Quit Homot?");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Quit").clicked() {
                        quit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            }
            Dialog::About { licenses } => {
                ui.set_max_width(520.0);
                ui.heading("About Homot");
                ui.label(format!("Version {VERSION}"));
                ui.add_space(8.0);
                if *licenses {
                    egui::ScrollArea::vertical().min_scrolled_height(360.0).max_height(360.0).show(ui, |ui| ui.monospace(LICENSES));
                }
                ui.horizontal(|ui| {
                    if ui.button(if *licenses { "Hide Licenses" } else { "Show Licenses" }).clicked() {
                        *licenses = !*licenses;
                    }
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
            }
            Dialog::Message { title, text } => {
                ui.heading(title.as_str());
                ui.label(RichText::new(text.as_str()).color(Color32::from_rgb(0xf4, 0x6d, 0x43)));
                if ui.button("Close").clicked() {
                    close = true;
                }
            }
        });
        // clicking outside or Escape closes any dialog (cancelling a quit)
        if close || response.should_close() {
            self.dialog = None;
        }
        if quit {
            self.dialog = None;
            self.quit_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn title_bar(&mut self, ui: &mut egui::Ui) {
        let title = match &self.loaded {
            Some(l) => l.title(self.page),
            None => self.page.label().to_owned(),
        };
        egui::Panel::top("title").frame(egui::Frame::new().fill(colors::PRIMARY).inner_margin(egui::Margin::symmetric(10, 6))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(20.0 * self.settings.scale).color(Color32::WHITE));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(self.page != Page::Settings, egui::Button::new("Settings")).on_hover_text("Settings").clicked() {
                        self.page = Page::Settings;
                    }
                    if let Some(s) = &self.status {
                        ui.label(RichText::new(s).small().color(Color32::WHITE));
                    }
                });
            });
        });
    }

    fn nav_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("nav").frame(egui::Frame::new().fill(colors::PRIMARY).inner_margin(6)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for p in Page::NAV {
                    let selected = self.page == p;
                    let text = RichText::new(p.label()).color(if selected { Color32::WHITE } else { Color32::from_gray(235) });
                    if ui.add_enabled(self.available(p), egui::Button::selectable(selected, text)).clicked() {
                        self.page = p;
                    }
                }
            });
        });
    }

    fn page(&mut self, ui: &mut egui::Ui) {
        let scheme = colors::scheme(ui.visuals().dark_mode);
        let s = &self.settings;
        let style = Style { draw_type: s.draw_type, line_width: s.line_width, add_patterns: s.add_patterns, font_size: s.font_size(), scheme };
        let page = self.page;
        if page == Page::Settings {
            if self.settings_page.ui(ui, &mut self.settings, &mut self.fonts) {
                self.settings.apply(ui.ctx(), &self.fonts);
            }
            return;
        }
        if page == Page::Data {
            let loading = self.loading.as_ref().map(|(_, t)| t.elapsed().as_secs_f64());
            if loading.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
            if self.data.ui(ui, loading, ui.visuals().panel_fill) {
                self.start_load(ui.ctx());
            }
            return;
        }
        let Some(l) = &mut self.loaded else { return };
        let ds = DomainStyle { display: &self.settings.display, add_patterns: s.add_patterns, scheme, colors: &l.colors, patterns: &self.patterns, font_size: s.font_size() };
        let content = l.content();
        let mut error = None;
        match page {
            Page::Graph => match l.graph_page.ui(ui, &mut l.graph, &style, &self.patterns) {
                Some(GraphAction::CenterChanged) => error = l.search.select_subtree(&l.graph).err(),
                Some(GraphAction::GraphChanged) => error = l.search.refresh(&l.graph).err(),
                None => {}
            },
            Page::AllStructure => {
                if let Some(i) = l.all_structure.ui(ui, &l.search.root_hits, content, &l.search, &l.graph, &ds) {
                    l.search.select_structure(SelectedBy::Structure, i);
                    self.page = Page::SubtreeEvalue;
                }
            }
            Page::SubtreeStructure => {
                if let Some(i) = l.subtree_structure.ui(ui, &l.search.current_hits, content, &l.search, &l.graph, &ds) {
                    l.search.select_structure(SelectedBy::SubtreeStructure, i);
                    self.page = Page::SubtreeEvalue;
                }
            }
            Page::AllEvalue => {
                if let Some(h) = l.all_evalue.ui(ui, &l.all_ids, l.load_id, &l.search.hits, &l.graph, &ds) {
                    l.search.selected_hit = Some(h);
                    self.page = Page::Sequence;
                }
            }
            Page::SubtreeEvalue => {
                if let Some(h) = l.subtree_evalue.ui(ui, l.search.selected_hits(), content, &l.search.hits, &l.graph, &ds) {
                    l.search.selected_hit = Some(h);
                    self.page = Page::Sequence;
                }
            }
            Page::Sequence => {
                if let Some(h) = l.search.selected_hit {
                    l.sequence.ui(ui, &l.search.hits[h], &l.graph, &ds);
                }
            }
            Page::Data | Page::Settings => unreachable!(),
        }
        if let Some(e) = error {
            self.dialog = Some(Dialog::Message { title: "Couldn't update the hits".into(), text: e });
        }
    }
}

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, settings::STORAGE_KEY, &self.settings);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.cumulative_frame_nr() == 0 && std::env::var_os("HOMOT_STARTUP_TIMING").is_some() {
            println!("first frame {:.0} ms after launch", START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0);
            self.quit_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.poll_load();

        // Window close button, Cmd-Q and the Quit menu item all ask first.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit_confirmed {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::ConfirmQuit);
        }

        if let (Some(b), Some(l)) = (&mut self.bench, &mut self.loaded) {
            let cpu_ms = frame.info().cpu_usage.map(|s| s * 1000.0);
            let mut show_list = self.page == Page::AllEvalue;
            let more = b.step(&mut l.graph_page.view, &mut l.graph, &mut l.all_evalue, &mut show_list, &mut self.settings.add_patterns, cpu_ms);
            self.page = if show_list { Page::AllEvalue } else { Page::Graph };
            if more {
                ctx.request_repaint();
            } else {
                b.report(&format!("{} taxa, {} hits, window {:?} @ {} px/pt", l.graph.graph.len(), l.search.hits.len(), ctx.content_rect().size(), ctx.pixels_per_point()));
                self.bench = None;
                self.quit_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        // menus and shortcuts
        let enabled = |c| self.enabled(c);
        #[cfg(target_os = "macos")]
        let native = self.native_menu.as_ref().map(|m| m.poll(&enabled));
        #[cfg(not(target_os = "macos"))]
        let native: Option<Vec<Command>> = None;
        let commands = native.unwrap_or_else(|| {
            let mut cmds = menus::shortcuts(&ctx, &enabled);
            egui::Panel::top("menu").show(ui, |ui| cmds.extend(menus::menu_bar(ui, &enabled)));
            cmds
        });
        for c in commands {
            self.run(c, &ctx);
        }

        // a page whose selection went away (e.g. after removing nodes)
        if !self.available(self.page) {
            self.page = if self.loaded.is_some() { Page::Graph } else { Page::Data };
        }

        self.title_bar(ui);
        self.nav_bar(ui);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(colors::PRIMARY).inner_margin(4)).show(ui, |ui| self.page(ui));
        self.dialogs(&ctx);
    }
}
