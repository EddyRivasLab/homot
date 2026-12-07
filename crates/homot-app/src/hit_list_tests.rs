//! The list pages and the sequence page.
//! Snapshots go to target/homot-snapshots/ (list_*.png, structure_*.png, sequence_*.png).
//!
//!     cargo test --release -p homot hit_list -- --nocapture

use std::path::PathBuf;

use egui::Vec2;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use homot_core::domains::DomainDisplay;
use homot_core::state::{GraphState, SearchState};

use crate::colors;
use crate::domain_view::{DomainColors, DomainStyle};
use crate::lists::{CategoryList, HitList, SequencePage};
use crate::patterns::Patterns;
use crate::snapshot_tests::load_test_data;

pub(crate) struct Data {
    pub graph: GraphState,
    pub search: SearchState,
    pub ids: Vec<i64>,
    colors: DomainColors,
}

pub(crate) fn data() -> Option<Data> {
    let mut res = load_test_data()?;
    let graph = GraphState::new(std::mem::take(&mut res.graph), res.root, res.depth);
    let search = SearchState::new(&mut res);
    Some(Data { colors: DomainColors::new(&search.domains_contained), ids: (0..search.hits.len() as i64).collect(), graph, search })
}

pub(crate) fn out_dir() -> PathBuf {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/homot-snapshots");
    std::fs::create_dir_all(&out).unwrap();
    out
}

struct State {
    list: HitList,
    show_list: bool,
    patterns: bool,
    dark: bool,
}

fn list_harness(d: &Data, size: Vec2, ppp: f32) -> Harness<'_, State> {
    let display = DomainDisplay::default();
    let mut patterns: Option<Patterns> = None;
    let state = State { list: HitList::new("test-list"), show_list: true, patterns: false, dark: false };
    Harness::builder().with_size(size).with_pixels_per_point(ppp).wgpu().build_ui_state(
        move |ui, s: &mut State| {
            let p = patterns.get_or_insert_with(|| Patterns::new(ui.ctx()));
            let style = DomainStyle { display: &display, add_patterns: s.patterns, scheme: colors::scheme(s.dark), colors: &d.colors, patterns: p, font_size: 14.0 };
            egui::Frame::new().fill(colors::PRIMARY).inner_margin(4).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                if s.show_list {
                    s.list.ui(ui, &d.ids, 1, &d.search.hits, &d.graph, &style);
                } else {
                    ui.label("some other page");
                }
            });
        },
        state,
    )
}

#[test]
fn hit_list_snapshots() {
    let Some(d) = data() else { return };
    let out = out_dir();
    let mut h = list_harness(&d, Vec2::new(1100.0, 900.0), 2.0);
    h.run();
    eprintln!("{} hits, layout of all cards {:.1} ms, max length {}", d.search.hits.len(), h.state().list.last_layout_ms(), h.state().list.max_length);
    h.render().unwrap().save(out.join("list_light@2x.png")).unwrap();

    h.state_mut().patterns = true;
    h.run();
    h.render().unwrap().save(out.join("list_patterns@2x.png")).unwrap();

    h.state_mut().patterns = false;
    h.state_mut().dark = true;
    h.set_size(Vec2::new(700.0, 900.0)); // narrow, so some hits need expanding
    let long = d.search.hits.iter().position(|x| x.seq_length > h.state().list.max_length).unwrap_or(0);
    h.state_mut().list.scroll_to(long);
    h.run();
    let expand = h.query_all_by_label("Expand").next().is_some();
    if expand {
        h.query_all_by_label("Expand").next().unwrap().click();
        h.run();
    }
    eprintln!("expanded a long hit: {expand}");
    h.render().unwrap().save(out.join("list_dark_expanded@2x.png")).unwrap();
}

#[test]
fn hit_list_jump_scroll_tooltip_and_details() {
    let Some(d) = data() else { return };
    let mut h = list_harness(&d, Vec2::new(1100.0, 900.0), 1.0);
    h.run();
    assert_eq!(h.state().list.first_visible(), 0);

    let target = 1000.min(d.search.hits.len() - 1);
    h.state_mut().list.scroll_to(target);
    h.run();
    assert_eq!(h.state().list.first_visible(), target);

    // leave the page and come back: same position
    h.state_mut().show_list = false;
    h.run();
    h.state_mut().show_list = true;
    h.run();
    assert_eq!(h.state().list.first_visible(), target, "scroll position lost after switching pages");

    // mouse wheel scrolls further down
    let mid = egui::Pos2::new(500.0, 500.0);
    h.event(egui::Event::PointerMoved(mid));
    h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, -3000.0), phase: egui::TouchPhase::Move, modifiers: Default::default(), source: egui::MouseWheelSource::Wheel });
    h.run_steps(60); // smooth scrolling animates over several frames
    let after_wheel = h.state().list.first_visible();
    assert!(after_wheel > target, "wheel didn't scroll ({after_wheel})");

    // hovering a query domain shows its tooltip
    let (hit, b) = h.state().list.hitboxes.iter().find(|(_, b)| b.query && b.rect.width() > 4.0 && b.rect.min.y > 60.0).map(|(c, b)| (*c, b.rect)).expect("a visible query domain");
    h.hover_at(b.center());
    h.run();
    let tip = format!("Query: {}", d.search.hits[hit].queries[0].name);
    assert!(h.query_by_label_contains(&tip).is_some(), "no tooltip containing {tip:?}");

    // header text is selectable (Flutter's SelectionArea)
    assert!(h.query_by_label_contains(&format!("Sequence: {}", d.search.hits[hit].name)).is_some());
    eprintln!("jump, page switch, wheel ({target} -> {after_wheel}) and tooltip OK");
}

#[test]
fn structure_list_snapshot_and_show_hits() {
    let Some(d) = data() else { return };
    let display = DomainDisplay::default();
    let mut patterns: Option<Patterns> = None;
    let chosen = std::cell::Cell::new(None);
    let mut h = Harness::builder().with_size(Vec2::new(1100.0, 900.0)).with_pixels_per_point(2.0).wgpu().build_ui_state(
        |ui, list: &mut CategoryList| {
            let p = patterns.get_or_insert_with(|| Patterns::new(ui.ctx()));
            let style = DomainStyle { display: &display, add_patterns: false, scheme: colors::scheme(false), colors: &d.colors, patterns: p, font_size: 14.0 };
            egui::Frame::new().fill(colors::PRIMARY).inner_margin(4).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                if let Some(i) = list.ui(ui, &d.search.root_hits, 1, &d.search, &d.graph, &style) {
                    chosen.set(Some(i));
                }
            });
        },
        CategoryList::new("test-structures"),
    );
    h.run();
    h.render().unwrap().save(out_dir().join("structure_list@2x.png")).unwrap();
    let first = &d.search.root_hits[0];
    let title = format!("{} hits with domain structure {}", first.hits.len(), d.search.structures[first.signature as usize]);
    assert!(h.query_by_label_contains(&title).is_some(), "missing card title {title:?}");
    h.query_all_by_label("Show Hits").next().unwrap().click();
    h.run();
    assert_eq!(chosen.get(), Some(0));
}

#[test]
fn sequence_page_snapshot() {
    let Some(d) = data() else { return };
    let display = DomainDisplay::default();
    // the hit with the most annotated domains is the most interesting to look at
    let hit = (0..d.search.hits.len()).max_by_key(|&i| d.search.hits[i].domains.len()).unwrap();
    let mut patterns: Option<Patterns> = None;
    let mut h = Harness::builder().with_size(Vec2::new(1100.0, 600.0)).with_pixels_per_point(2.0).wgpu().build_ui_state(
        |ui, page: &mut SequencePage| {
            let p = patterns.get_or_insert_with(|| Patterns::new(ui.ctx()));
            let style = DomainStyle { display: &display, add_patterns: false, scheme: colors::scheme(false), colors: &d.colors, patterns: p, font_size: 14.0 };
            egui::Frame::new().fill(colors::PRIMARY).inner_margin(4).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                page.ui(ui, &d.search.hits[hit], &d.graph, &style);
            });
        },
        SequencePage::default(),
    );
    h.run();
    h.render().unwrap().save(out_dir().join("sequence@2x.png")).unwrap();
}
