//! Offscreen renders of the radial graph (experiment E1), written to
//! target/homot-snapshots/ for side-by-side comparison with Flutter.
//!
//! Needs real data: set HOMOT_TEST_DB and HOMOT_TEST_RESULTS (a results file),
//! otherwise defaults to homot/swissprot-26_03_annotated_noclan and
//! ~/example.domtblout, and skips if those don't exist.
//!
//!     cargo test -p homot --release -- --nocapture

use std::path::PathBuf;

use egui::Vec2;
use egui_kittest::Harness;
use homot_core::{fetch_graph, DataFileType};

use crate::colors;
use crate::graph_view::{DrawType, GraphEvent, GraphView, Style};
use homot_core::state::GraphState;
use crate::patterns::Patterns;

pub(crate) fn data_paths() -> Option<(PathBuf, PathBuf)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let db = std::env::var_os("HOMOT_TEST_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("homot/swissprot-26_03_annotated_noclan"));
    let results = std::env::var_os("HOMOT_TEST_RESULTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("example.domtblout"));
    (db.exists() && results.exists()).then_some((db, results))
}

struct Case {
    name: &'static str,
    draw_type: DrawType,
    patterns: bool,
    dark: bool,
    rotation_deg: f32,
    scale: f32,
    pan: Vec2,
    levels: u32,
}

const BASE: Case = Case { name: "", draw_type: DrawType::Fill, patterns: false, dark: false, rotation_deg: 0.0, scale: 1.0, pan: Vec2::ZERO, levels: 4 };

#[test]
fn render_radial_graph_snapshots() {
    let Some((db, results)) = data_paths() else {
        eprintln!("skipping: test data not found");
        return;
    };
    let t0 = std::time::Instant::now();
    let res = fetch_graph(
        db.to_string_lossy().into(),
        vec![results.to_string_lossy().into()],
        f64::INFINITY, 0.0, f64::INFINITY, 0.0,
        DataFileType::Infer,
        true, true, true, true, true, true, true,
    );
    assert!(res.succeeded, "{}", res.message);
    eprintln!("loaded {} hits / {} taxa, depth {}, in {:.2?}", res.hits.len(), res.graph.len(), res.depth, t0.elapsed());

    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/homot-snapshots");
    std::fs::create_dir_all(&out).unwrap();

    let cases = [
        Case { name: "fill_all_levels", levels: 0, ..BASE },
        Case { name: "fill", ..BASE },
        Case { name: "fill_6levels", levels: 6, ..BASE },
        Case { name: "fill_rot100", rotation_deg: 100.0, ..BASE },
        Case { name: "fill_patterns", patterns: true, ..BASE },
        Case { name: "outline", draw_type: DrawType::Outline, ..BASE },
        Case { name: "line_dark", draw_type: DrawType::Line, dark: true, ..BASE },
        Case { name: "fill_zoom4_pan", scale: 4.0, pan: Vec2::new(-900.0, 300.0), ..BASE },
    ];

    for ppp in [1.0f32, 2.0] {
        for case in &cases {
            let mut g = GraphState::new(res.graph.clone(), res.root, res.depth);
            let mut view = GraphView::default();
            view.rotation = case.rotation_deg.to_radians();
            view.scale = case.scale;
            view.pan = case.pan;
            if case.levels > 0 {
                g.max_levels = case.levels;
            }
            let style = Style {
                draw_type: case.draw_type,
                line_width: 2.0,
                add_patterns: case.patterns,
                font_size: 14.0,
                scheme: colors::scheme(case.dark),
            };
            let mut patterns: Option<Patterns> = None;
            let mut harness = Harness::builder()
                .with_size(Vec2::new(900.0, 900.0))
                .with_pixels_per_point(ppp)
                .wgpu()
                .build_ui_state(
                    move |ui, (view, g): &mut (GraphView, GraphState)| {
                        let p = patterns.get_or_insert_with(|| Patterns::new(ui.ctx()));
                        egui::Frame::new().fill(colors::PRIMARY).show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            view.ui(ui, g, &style, p);
                        });
                    },
                    (view, g),
                );
            harness.run();
            let s = &harness.state().0.stats;
            eprintln!(
                "{:>16} @{ppp}x: build {:7.2} ms, {} shapes, {} labels, ~{} verts",
                case.name, s.last_build_ms, s.shapes, s.labels, s.vertices
            );
            let img = harness.render().expect("render");
            img.save(out.join(format!("{}@{}x.png", case.name, ppp))).unwrap();
        }
    }
    eprintln!("snapshots in {}", out.display());
}

/// E2.5: clicking the middle of a taxon makes it the root, under combinations of
/// rotation, zoom and pan.  Uses real pointer events through the harness.
#[test]
fn click_selects_taxon_under_pointer() {
    let Some((db, results)) = data_paths() else {
        eprintln!("skipping: test data not found");
        return;
    };
    let res = fetch_graph(
        db.to_string_lossy().into(),
        vec![results.to_string_lossy().into()],
        f64::INFINITY, 0.0, f64::INFINITY, 0.0,
        DataFileType::Infer,
        true, true, true, true, true, true, true,
    );
    assert!(res.succeeded, "{}", res.message);
    let root = res.root;
    let mut children: Vec<i64> = res.graph[&root].children.clone();
    children.sort_by_key(|c| -res.graph[c].hits_below);
    children.truncate(3);

    let style = Style { draw_type: DrawType::Fill, line_width: 2.0, add_patterns: false, font_size: 14.0, scheme: colors::scheme(false) };
    let mut checked = 0;
    for (rot_deg, scale, pan) in [(0.0, 1.0, Vec2::ZERO), (100.0, 1.0, Vec2::ZERO), (250.0, 2.5, Vec2::new(120.0, -80.0)), (37.0, 0.6, Vec2::new(-60.0, 40.0))] {
        for &child in &children {
            let mut g = GraphState::new(res.graph.clone(), root, res.depth);
            g.max_levels = 4;
            let mut view = GraphView::default();
            view.rotation = f32::to_radians(rot_deg);
            view.scale = scale;
            view.pan = pan;
            let mut patterns: Option<Patterns> = None;
            let style = style.clone();
            let mut harness = Harness::builder().with_size(Vec2::new(900.0, 900.0)).build_ui_state(
                move |ui, (view, g): &mut (GraphView, GraphState)| {
                    let p = patterns.get_or_insert_with(|| Patterns::new(ui.ctx()));
                    if let Some(GraphEvent::Select(node)) = view.ui(ui, g, &style, p) {
                        g.select(node);
                    }
                },
                (view, g),
            );
            harness.run();
            let Some(pos) = harness.state().0.screen_pos_of(child) else { continue };
            if !egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(900.0)).contains(pos) {
                continue; // panned/zoomed off screen
            }
            harness.event(egui::Event::PointerMoved(pos));
            harness.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
            harness.step();
            harness.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
            harness.run();
            assert_eq!(
                harness.state().1.current_root(),
                child,
                "rotation {rot_deg}, scale {scale}, pan {pan:?}: clicked {} at {pos:?}",
                res.graph[&child].name
            );
            checked += 1;
        }
    }
    assert!(checked >= 8, "only {checked} clicks were on screen");
    eprintln!("{checked} clicks hit the right taxon");
}

/// Loads the test data set, or prints a note and returns None if it isn't available.
pub(crate) fn load_test_data() -> Option<homot_core::SearchResults> {
    let Some((db, results)) = data_paths() else {
        eprintln!("skipping: test data not found");
        return None;
    };
    let res = fetch_graph(
        db.to_string_lossy().into(),
        vec![results.to_string_lossy().into()],
        f64::INFINITY, 0.0, f64::INFINITY, 0.0,
        DataFileType::Infer,
        true, true, true, true, true, true, true,
    );
    assert!(res.succeeded, "{}", res.message);
    Some(res)
}
