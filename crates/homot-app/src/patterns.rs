//! Fill patterns for colour-blind users (replacing the patterns_canvas package).
//!
//! egui can't clip to a path, so each pattern is a small repeating alpha-mask
//! texture.  A shape is patterned by drawing it a second time as a textured
//! mesh whose UVs come from its position, tinted with the pattern colour.

use egui::{ColorImage, Context, TextureHandle, TextureOptions, TextureWrapMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PatternType {
    Dots,
    Crosshatch,
    Checkers,
    Raindrops,
    Texture,
    SubtlePatch,
    HorizontalLight,
    VerticalLight,
    DiagonalLight,
}

pub const ALL: [PatternType; 9] = [
    PatternType::Dots,
    PatternType::Crosshatch,
    PatternType::Checkers,
    PatternType::Raindrops,
    PatternType::Texture,
    PatternType::SubtlePatch,
    PatternType::HorizontalLight,
    PatternType::VerticalLight,
    PatternType::DiagonalLight,
];

const SIZE: usize = 64;
const SUPERSAMPLE: usize = 4;

/// Coverage (0..=1) of the pattern at a point in the unit tile.
fn coverage(p: PatternType, x: f32, y: f32) -> bool {
    let frac = |v: f32| v - v.floor();
    match p {
        // 2x2 dots per tile
        PatternType::Dots => {
            let (u, v) = (frac(x * 2.0) - 0.5, frac(y * 2.0) - 0.5);
            u * u + v * v < 0.22 * 0.22
        }
        PatternType::Crosshatch => {
            let w = 0.05;
            let d1 = frac(x * 2.0 + y * 2.0);
            let d2 = frac(x * 2.0 - y * 2.0);
            d1 < w || d1 > 1.0 - w || d2 < w || d2 > 1.0 - w
        }
        PatternType::Checkers => ((x * 4.0).floor() as i32 + (y * 4.0).floor() as i32) % 2 == 0,
        // offset rows of teardrops: a circle with a point on top
        PatternType::Raindrops => {
            let row = (y * 2.0).floor();
            let (u, v) = (frac(x * 2.0 + row * 0.5) - 0.5, frac(y * 2.0) - 0.6);
            let r = 0.16;
            (u * u + v * v < r * r) || (v < 0.0 && v > -0.4 && u.abs() < r * (1.0 + v / 0.4))
        }
        // deterministic speckle
        PatternType::Texture => {
            let (cx, cy) = ((x * 16.0).floor() as u32, (y * 16.0).floor() as u32);
            let mut h = cx.wrapping_mul(374_761_393) ^ cy.wrapping_mul(668_265_263);
            h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
            (h >> 24) % 5 == 0
        }
        PatternType::SubtlePatch => {
            let (u, v) = (frac(x * 4.0), frac(y * 4.0));
            let row = (y * 4.0).floor() as i32;
            let shift = if row % 2 == 0 { 0.0 } else { 0.5 };
            let u = frac(u + shift);
            (0.3..0.7).contains(&u) && (0.4..0.6).contains(&v)
        }
        PatternType::HorizontalLight => frac(y * 4.0) < 0.12,
        PatternType::VerticalLight => frac(x * 4.0) < 0.12,
        PatternType::DiagonalLight => frac(x * 4.0 + y * 4.0) < 0.17,
    }
}

fn render(p: PatternType) -> ColorImage {
    let mut rgba = Vec::with_capacity(SIZE * SIZE * 4);
    let n = (SUPERSAMPLE * SUPERSAMPLE) as f32;
    for py in 0..SIZE {
        for px in 0..SIZE {
            let mut hits = 0;
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let x = (px as f32 + (sx as f32 + 0.5) / SUPERSAMPLE as f32) / SIZE as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SUPERSAMPLE as f32) / SIZE as f32;
                    hits += coverage(p, x, y) as u32;
                }
            }
            let a = (hits as f32 / n * 255.0).round() as u8;
            rgba.extend_from_slice(&[255, 255, 255, a]);
        }
    }
    ColorImage::from_rgba_unmultiplied([SIZE, SIZE], &rgba)
}

pub struct Patterns {
    textures: Vec<(PatternType, TextureHandle)>,
}

impl Patterns {
    pub fn new(ctx: &Context) -> Self {
        let options = TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..TextureOptions::LINEAR };
        let textures = ALL
            .iter()
            .map(|&p| (p, ctx.load_texture(format!("pattern-{p:?}"), render(p), options)))
            .collect();
        Self { textures }
    }

    pub fn texture(&self, p: PatternType) -> egui::TextureId {
        self.textures.iter().find(|(t, _)| *t == p).map(|(_, h)| h.id()).expect("all patterns loaded")
    }
}
