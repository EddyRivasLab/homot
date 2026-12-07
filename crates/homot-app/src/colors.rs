//! Colour tables ported from main.dart.

use crate::patterns::PatternType;
use egui::Color32;

/// Flutter's Color(0xAARRGGBB), which is not premultiplied.
pub const fn argb(v: u32) -> Color32 {
    Color32::from_rgba_unmultiplied_const((v >> 16) as u8, (v >> 8) as u8, v as u8, (v >> 24) as u8)
}

pub const NUM_COLORS: usize = 8;
pub const SHADES_PER_COLOR: usize = 4;

pub struct GraphColor {
    pub fill: Color32,
    pub text: Color32,
    pub pattern: PatternType,
    // Patterns are drawn in black over the fill colour (patternFg/patternBg in Dart).
}

const fn gc(fill: u32, text: u32, pattern: PatternType) -> GraphColor {
    GraphColor { fill: argb(fill), text: argb(text), pattern }
}

use PatternType::*;
/// graphColorList: NUM_COLORS colours, each in SHADES_PER_COLOR shades.
pub const GRAPH_COLORS: [GraphColor; 32] = [
    gc(0xff009292, 0xffffffff, Dots),
    gc(0xaf009292, 0xffffffff, Crosshatch),
    gc(0x6f009292, 0xffffffff, Checkers),
    gc(0xcf009292, 0xffffffff, Raindrops),
    gc(0xffff6db6, 0xff000000, Crosshatch),
    gc(0xafff6db6, 0xffffffff, Checkers),
    gc(0x6fff6db6, 0xffffffff, Raindrops),
    gc(0xcfff6db6, 0xffffffff, Texture),
    gc(0xff490092, 0xffffffff, Checkers),
    gc(0xaf490092, 0xffffffff, Raindrops),
    gc(0x6f490092, 0xffffffff, Texture),
    gc(0xcf490092, 0xffffffff, SubtlePatch),
    gc(0xff006ddb, 0xffffffff, Raindrops),
    gc(0xaf006ddb, 0xffffffff, Texture),
    gc(0x6f006ddb, 0xffffffff, SubtlePatch),
    gc(0xcf006ddb, 0xffffffff, Dots),
    gc(0xffb66dff, 0xff000000, Texture),
    gc(0xafb66dff, 0xff000000, SubtlePatch),
    gc(0x6fb66dff, 0xffffffff, Dots),
    gc(0xcfb66dff, 0xff000000, Crosshatch),
    gc(0xff920000, 0xffffffff, SubtlePatch),
    gc(0xaf920000, 0xffffffff, Dots),
    gc(0x6f920000, 0xffffffff, Crosshatch),
    gc(0xcf920000, 0xffffffff, Checkers),
    gc(0xff24ff24, 0xff000000, Dots),
    gc(0xaf24ff24, 0xff000000, Crosshatch),
    gc(0x6f24ff24, 0xffffffff, Checkers),
    gc(0xcf24ff24, 0xff000000, Raindrops),
    gc(0xffffff6d, 0xff000000, Crosshatch),
    gc(0xafffff6d, 0xff000000, Checkers),
    gc(0x6fffff6d, 0xff000000, Raindrops),
    gc(0xcfffff6d, 0xff000000, Texture),
];

pub const PRIMARY: Color32 = argb(0xff5475b4);

/// The parts of the Material colour scheme the graph uses.
#[derive(Clone, Copy, PartialEq)]
pub struct Scheme {
    pub surface: Color32,
    pub on_surface: Color32,
}

pub fn scheme(dark: bool) -> Scheme {
    if dark {
        Scheme { surface: Color32::BLACK, on_surface: Color32::WHITE }
    } else {
        Scheme { surface: Color32::WHITE, on_surface: Color32::BLACK }
    }
}

/// domainColors: (fill, text, pattern) for domains, assigned in the order the
/// domains appear in the search results, cycling when there are more than 14.
pub const DOMAIN_COLORS: [GraphColor; 14] = [
    gc(0xff004949, 0xffffffff, Dots),
    gc(0xff009292, 0xffffffff, Crosshatch),
    gc(0xffff6db6, 0xff000000, Checkers),
    gc(0xffffb6db, 0xff000000, Raindrops),
    gc(0xff490092, 0xffffffff, Texture),
    gc(0xff006ddb, 0xffffffff, SubtlePatch),
    gc(0xffb66dff, 0xff000000, HorizontalLight),
    gc(0xff6db6ff, 0xff000000, VerticalLight),
    gc(0xffb6dbff, 0xff000000, DiagonalLight),
    gc(0xff920000, 0xffffffff, Dots),
    gc(0xff924900, 0xffffffff, Crosshatch),
    gc(0xffdb6d00, 0xffffffff, Checkers),
    gc(0xff24ff24, 0xff000000, Raindrops),
    gc(0xffffff6d, 0xff000000, Texture),
];

/// Used for domains with no assigned colour (e.g. the missing-sequence placeholder).
pub const UNKNOWN_DOMAIN: GraphColor = gc(0xff000000, 0xffffffff, SubtlePatch);
