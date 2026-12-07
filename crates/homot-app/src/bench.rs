//! Scripted interaction benchmark (experiment E2).  Enabled with HOMOT_BENCH=1:
//! once data has loaded, drives the graph through a series of phases, records
//! eframe's per-frame CPU time (UI + tessellation), prints a table to stdout,
//! and closes the window.

use std::time::Instant;

use egui::Vec2;

use homot_core::state::GraphState;

use crate::graph_view::GraphView;
use crate::lists::HitList;

const FRAMES: usize = 180;
const WARMUP: usize = 10;

#[derive(Clone, Copy)]
enum Phase {
    Idle { scale: f32 },
    Pan { scale: f32 },
    Zoom { from: f32, to: f32 },
    Rotate { levels: Option<u32>, patterns: bool },
    /// Hit list: scroll by this many points per frame.
    ListScroll { per_frame: f32, patterns: bool },
    /// Hit list: jump through the whole list over the phase.
    ListSweep,
}

const PHASES: [(&str, Phase); 10] = [
    ("idle redraw, zoom 1", Phase::Idle { scale: 1.0 }),
    ("pan, zoom 1 (cached)", Phase::Pan { scale: 1.0 }),
    ("pan, zoom 8 (cached)", Phase::Pan { scale: 8.0 }),
    ("pan, zoom 40 (cached)", Phase::Pan { scale: 40.0 }),
    ("zoom 1 -> 60 (rebuild/frame)", Phase::Zoom { from: 1.0, to: 60.0 }),
    ("rotate, 4 levels (rebuild/frame)", Phase::Rotate { levels: Some(4), patterns: false }),
    ("rotate, all levels + patterns", Phase::Rotate { levels: None, patterns: true }),
    ("hit list: scroll 40 pt/frame", Phase::ListScroll { per_frame: 40.0, patterns: false }),
    ("hit list: scroll 400 pt/frame + patt.", Phase::ListScroll { per_frame: 400.0, patterns: true }),
    ("hit list: sweep whole list", Phase::ListSweep),
];

pub struct Bench {
    phase: usize,
    frame: usize,
    cpu: Vec<f32>,
    rebuilds_start: u64,
    phase_start: Instant,
    rows: Vec<String>,
}

impl Bench {
    pub fn new() -> Self {
        Self { phase: 0, frame: 0, cpu: Vec::new(), rebuilds_start: 0, phase_start: Instant::now(), rows: Vec::new() }
    }

    /// Call once per frame before the graph is drawn.  `cpu_ms` is eframe's
    /// measurement of the previous frame.  Returns false when finished.
    /// `show_list` selects the hit-list page instead of the graph.
    pub fn step(&mut self, view: &mut GraphView, g: &mut GraphState, list: &mut HitList, show_list: &mut bool, patterns: &mut bool, cpu_ms: Option<f32>) -> bool {
        let Some(&(name, phase)) = PHASES.get(self.phase) else { return false };
        if self.frame == 0 {
            *show_list = false;
            view.reset_view();
            g.max_levels = 4;
            *patterns = false;
            self.rebuilds_start = view.stats.rebuilds;
            self.phase_start = Instant::now();
            self.cpu.clear();
        } else if self.frame > WARMUP {
            if let Some(ms) = cpu_ms {
                self.cpu.push(ms);
            }
        }
        let t = self.frame as f32 / FRAMES as f32;
        match phase {
            Phase::Idle { scale } => view.scale = scale,
            Phase::Pan { scale } => {
                view.scale = scale;
                let a = t * std::f32::consts::TAU;
                view.pan = Vec2::new(a.cos(), a.sin()) * 150.0 * scale.sqrt();
            }
            Phase::Zoom { from, to } => view.scale = from * (to / from).powf(t),
            Phase::ListScroll { per_frame, patterns: p } => {
                *show_list = true;
                *patterns = p;
                list.scroll_to_y(self.frame as f32 * per_frame);
            }
            Phase::ListSweep => {
                *show_list = true;
                list.scroll_to_y(t * list.total_height());
            }
            Phase::Rotate { levels, patterns: p } => {
                g.max_levels = levels.unwrap_or(g.depth.saturating_sub(1).max(1));
                *patterns = p;
                view.rotation = t * std::f32::consts::TAU;
            }
        }
        self.frame += 1;
        if self.frame > FRAMES {
            let mut v = self.cpu.clone();
            v.sort_by(f32::total_cmp);
            let pct = |p: f32| v.get(((v.len() as f32 - 1.0) * p) as usize).copied().unwrap_or(0.0);
            let avg = v.iter().sum::<f32>() / v.len().max(1) as f32;
            let fps = FRAMES as f64 / self.phase_start.elapsed().as_secs_f64();
            self.rows.push(format!(
                "{name:<34} {avg:7.2} {:7.2} {:7.2} {:9} {fps:7.1}",
                pct(0.95),
                pct(1.0),
                view.stats.rebuilds - self.rebuilds_start
            ));
            self.phase += 1;
            self.frame = 0;
        }
        true
    }

    pub fn report(&self, label: &str) {
        println!("\n{label}");
        println!("{:<34} {:>7} {:>7} {:>7} {:>9} {:>7}", "phase (CPU ms/frame)", "avg", "p95", "max", "rebuilds", "fps");
        for r in &self.rows {
            println!("{r}");
        }
    }
}
