//! The whole app, driven through the real `App` with kittest.
//!
//!     cargo test --release -p homot app_tests -- --nocapture

use std::collections::HashMap;
use std::path::PathBuf;

use egui::{Key, Modifiers, Vec2, ViewportCommand, ViewportEvent, ViewportId};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

use crate::settings::{Settings, ThemeMode, STORAGE_KEY};
use crate::{App, Dialog, Page};

fn app_harness(settings: Settings) -> Harness<'static, App> {
    let mut h = Harness::builder()
        .with_size(Vec2::new(1200.0, 800.0))
        .wgpu()
        .build_eframe(move |cc| App::new(&cc.egui_ctx, settings, None, Vec::new()));
    // The font list loads in the background with a spinner; wait so frames settle.
    h.state_mut().fonts.poll(true);
    h
}

fn request_close(h: &mut Harness<App>) {
    h.input_mut().viewports.entry(ViewportId::ROOT).or_default().events.push(ViewportEvent::Close);
    h.step();
}

fn sent(h: &Harness<App>, cmd: &ViewportCommand) -> bool {
    h.output().viewport_output.get(&ViewportId::ROOT).is_some_and(|v| v.commands.contains(cmd))
}

fn snapshot(h: &mut Harness<App>, name: &str) {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/homot-snapshots");
    std::fs::create_dir_all(&out).unwrap();
    h.render().unwrap().save(out.join(name)).unwrap();
}

#[test]
fn closing_the_window_asks_first() {
    let mut h = app_harness(Settings::default());
    h.run();

    // close button / Cmd-Q: cancelled, and a confirmation appears
    request_close(&mut h);
    assert!(sent(&h, &ViewportCommand::CancelClose), "close wasn't cancelled");
    h.run();
    assert!(h.query_by_label("Quit Homot?").is_some());
    snapshot(&mut h, "quit_dialog.png");

    // Cancel keeps the app open
    h.get_by_label("Cancel").click();
    h.run();
    assert!(h.state().dialog.is_none());
    assert!(!h.state().quit_confirmed);

    // Quit really closes
    request_close(&mut h);
    h.run();
    h.get_by_label("Quit").click();
    h.step();
    assert!(h.state().quit_confirmed);
    assert!(sent(&h, &ViewportCommand::Close), "Quit didn't close the window");

    // and a close request after confirming isn't cancelled again
    request_close(&mut h);
    assert!(!sent(&h, &ViewportCommand::CancelClose));
}

#[test]
fn menu_bar_shortcuts_and_about() {
    let mut h = app_harness(Settings::default());
    h.run();
    // in-window menu bar (no native menu in tests)
    h.get_by_label("Homot").click();
    h.run();
    // (menu items' accessible labels include their shortcut, e.g. "Settings… Ctrl+Comma")
    h.get_by_label_contains("Settings…").click();
    h.run();
    assert_eq!(h.state().page, Page::Settings);

    // data-dependent commands are disabled without data
    assert!(!h.state().enabled(crate::menus::Command::Export));
    assert!(!h.state().enabled(crate::menus::Command::LoadData));

    // keyboard shortcut: Cmd/Ctrl-Q goes through the same confirmation
    h.key_press_modifiers(Modifiers::COMMAND, Key::Q);
    h.step();
    h.run();
    assert!(matches!(h.state().dialog, Some(Dialog::ConfirmQuit)));
    h.get_by_label("Cancel").click();
    h.run();

    // About, with the licence list
    let ctx = h.ctx.clone();
    h.state_mut().run(crate::menus::Command::About, &ctx);
    h.run();
    h.get_by_label("Show Licenses").click();
    h.run();
    assert!(h.query_by_label_contains("egui 0.38.0").is_some(), "licence list not shown");
    snapshot(&mut h, "about_licenses.png");
}

#[test]
fn settings_page_validates_evalues_on_blur() {
    let mut h = app_harness(Settings::default());
    h.state_mut().page = Page::Settings;
    h.run();
    snapshot(&mut h, "settings_page.png");

    h.get_by_label("Only show sequences with E-values in range").click();
    h.run();
    assert!(h.state().settings.use_seq_evals);

    let set_field = |h: &mut Harness<App>, index: usize, text: &str| {
        h.get_all_by_label("Minimum:").chain(h.get_all_by_label("Maximum:")).nth(index).unwrap().focus();
        h.run();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.run();
        h.get_all_by_label("Minimum:").chain(h.get_all_by_label("Maximum:")).nth(index).unwrap().type_text(text);
        h.run();
        h.key_press(Key::Enter); // commits like losing focus
        h.run();
    };
    // fields in query order: [seq min, dom min, seq max, dom max]

    // invalid input is rejected and the field reverts
    set_field(&mut h, 0, "abc");
    assert_eq!(h.state().settings.eval_min, 0.0);
    assert_eq!(h.get_all_by_label("Minimum:").next().unwrap().value().as_deref(), Some("0"));

    // valid input is committed, with a reminder to reload
    set_field(&mut h, 0, "1e-5");
    assert_eq!(h.state().settings.eval_min, 1e-5);
    assert!(h.query_by_label_contains("Data must be re-loaded").is_some());

    // max below min: a different warning
    set_field(&mut h, 2, "1e-9");
    assert_eq!(h.state().settings.eval_max, 1e-9);
    assert!(h.query_by_label_contains("no hits will be shown").is_some());

    // theme change applies to the context
    h.get_by_label("Dark").click();
    h.run();
    assert_eq!(h.state().settings.theme, ThemeMode::Dark);
    assert!(h.ctx.global_style().visuals.dark_mode);
    snapshot(&mut h, "settings_page_dark.png");
}

/// An in-memory eframe::Storage, to test App::save and the startup load.
#[derive(Default)]
struct MemStorage(HashMap<String, String>);

impl eframe::Storage for MemStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

#[test]
fn settings_are_saved_and_restored() {
    let mut h = app_harness(Settings::default());
    h.run();
    h.state_mut().settings.scale = 1.4;
    h.state_mut().settings.line_width = 5.0;
    h.state_mut().settings.display.show_family = false;
    let mut storage = MemStorage::default();
    eframe::App::save(h.state_mut(), &mut storage);

    let restored: Settings = eframe::get_value(&storage, STORAGE_KEY).expect("saved");
    assert_eq!(restored, h.state().settings);

    // a fresh app started with the stored settings uses them
    let mut h2 = app_harness(restored);
    h2.run();
    assert_eq!(h2.state().settings.scale, 1.4);
    let body = h2.ctx.global_style().text_styles[&egui::TextStyle::Body].size;
    assert!((body - 14.0 * 1.4).abs() < 0.01, "text scale not applied: {body}");
}

/// Starts the app with the test data and waits for it to load.
fn loaded_app() -> Option<Harness<'static, App>> {
    let (db, results) = crate::snapshot_tests::data_paths()?;
    let mut h = Harness::builder()
        .with_size(Vec2::new(1400.0, 900.0))
        .wgpu()
        .build_eframe(move |cc| {
            let mut app = App::new(&cc.egui_ctx, Settings::default(), Some(db), vec![results]);
            app.start_load(&cc.egui_ctx);
            app
        });
    h.state_mut().fonts.poll(true);
    for _ in 0..600 {
        h.step();
        if h.state().loaded.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(h.state().loaded.is_some(), "data didn't load");
    h.run();
    Some(h)
}

fn click(h: &mut Harness<App>, pos: egui::Pos2, button: egui::PointerButton) {
    h.event(egui::Event::PointerMoved(pos));
    h.event(egui::Event::PointerButton { pos, button, pressed: true, modifiers: Default::default() });
    h.step();
    h.event(egui::Event::PointerButton { pos, button, pressed: false, modifiers: Default::default() });
    h.run();
}

#[test]
fn full_workflow() {
    let Some(mut h) = loaded_app() else {
        eprintln!("skipping: test data not found");
        return;
    };
    // after loading: all hits by structure, as in Flutter
    assert_eq!(h.state().page, Page::AllStructure);
    assert!(!h.state().available(Page::SubtreeStructure));
    assert!(!h.state().available(Page::SubtreeEvalue));
    assert!(!h.state().available(Page::Sequence));
    assert!(h.query_by_label_contains("hits found, with").is_some(), "title missing");
    snapshot(&mut h, "app_all_structure.png");

    // Show Hits on the first structure -> selected hits by E-value
    h.get_all_by_label("Show Hits").next().unwrap().click();
    h.run();
    assert_eq!(h.state().page, Page::SubtreeEvalue);
    assert!(h.query_by_label_contains("hits found with structure").is_some());
    let n_selected = h.state().loaded.as_ref().unwrap().search.selected_hits().len();
    assert_eq!(h.state().export_rows().unwrap().len(), n_selected + 1); // + header

    // Details -> sequence page
    h.query_all_by_label("Details").find(|n| n.rect().min.y > 100.0).unwrap().click();
    h.run();
    assert_eq!(h.state().page, Page::Sequence);
    assert_eq!(h.state().export_rows().unwrap().len(), 2);
    snapshot(&mut h, "app_sequence.png");

    // graph: pick the largest child of the root
    h.state_mut().page = Page::Graph;
    h.state_mut().loaded.as_mut().unwrap().graph.max_levels = 4;
    h.run();
    let (child, name, hits_before) = {
        let l = h.state().loaded.as_ref().unwrap();
        let root = l.graph.graph_root;
        let c = *l.graph.graph[&root].children.iter().max_by_key(|c| l.graph.graph[c].hits_below).unwrap();
        (c, l.graph.graph[&c].name.clone(), l.graph.graph[&root].hits_below)
    };
    snapshot(&mut h, "app_graph.png");
    let pos = h.state().loaded.as_ref().unwrap().graph_page.view.screen_pos_of(child).unwrap();
    click(&mut h, pos, egui::PointerButton::Primary);
    {
        let l = h.state().loaded.as_ref().unwrap();
        assert_eq!(l.graph.current_root(), child);
        assert_eq!(l.search.selected_by, homot_core::state::SelectedBy::Subtree);
    }
    assert!(h.state().available(Page::SubtreeStructure));
    assert!(h.query_by_label_contains(&format!("(Current) {name}")).is_some(), "history not updated");

    // right-click a grandchild and remove it
    let (grandchild, gc_hits) = {
        let l = h.state().loaded.as_ref().unwrap();
        let c = *l.graph.graph[&child].children.iter().max_by_key(|c| l.graph.graph[c].hits_below).unwrap();
        (c, l.graph.graph[&c].hits_below)
    };
    h.run();
    let pos = h.state().loaded.as_ref().unwrap().graph_page.view.screen_pos_of(grandchild).expect("grandchild drawn");
    click(&mut h, pos, egui::PointerButton::Secondary);
    assert!(h.query_by_label_contains("hits at or below this node").is_some(), "node popup missing");
    snapshot(&mut h, "app_graph_popup.png");
    h.get_by_label("Remove Node from Graph").click();
    h.run();
    {
        let l = h.state().loaded.as_ref().unwrap();
        assert_eq!(l.graph.graph[&l.graph.graph_root].hits_below, hits_before - gc_hits);
        let n: usize = l.search.root_hits.iter().map(|c| c.hits.len()).sum();
        assert_eq!(n as i64, hits_before - gc_hits, "hit lists not refreshed");
    }

    // and restore it from the removed-nodes list
    let pos = h.state().loaded.as_ref().unwrap().graph_page.view.screen_pos_of(child).unwrap();
    click(&mut h, pos, egui::PointerButton::Secondary);
    h.get_by_label("Show Removed Nodes").click();
    h.run();
    h.get_by_label("Restore").click();
    h.run();
    {
        let l = h.state().loaded.as_ref().unwrap();
        assert_eq!(l.graph.graph[&l.graph.graph_root].hits_below, hits_before);
        assert!(l.graph.deleted().is_empty());
    }

    // subtree pages
    h.state_mut().page = Page::SubtreeStructure;
    h.run();
    assert!(h.query_by_label_contains(&format!("found under {name}")).is_some());
    snapshot(&mut h, "app_subtree_structure.png");
    assert!(h.state().export_rows().unwrap().len() > 2);

    // back to the whole graph: the subtree structure page goes away
    h.state_mut().loaded.as_mut().unwrap().graph.go_to(0);
    h.state_mut().page = Page::Data;
    h.run();
    assert!(!h.state().available(Page::SubtreeStructure));
    snapshot(&mut h, "app_data.png");
    assert!(h.state().export_rows().is_none());
}
