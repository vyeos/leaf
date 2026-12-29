//! The shared look ([`crate::family::look`]), and what only Leaf has: the
//! tints it draws over the pages, and its own sizes. The pages keep their own
//! reading tones (`pdf::PageTone`), whatever the theme.

use gpui::{BoxShadow, Hsla, black, hsla, point, px, rgba, white};

pub use crate::family::look::*;

/// Leaf's own accent: gold. The app icon stays amber.
pub const ACCENT: u32 = 0xebb83c;

// On the page: these sit over the paper, so they are made for all three of
// its tones and not for the window's background.

/// The accent at one lightness whatever the window's background, so a match
/// looks the same over a page in a dark window and in a light one.
fn marker(lightness: f32, alpha: f32) -> Hsla {
    let accent = accent();
    // On a light background the look darkens the accent, which also dulls it.
    let s = if light() { (accent.s * 1.35).min(1.) } else { accent.s };
    Hsla { h: accent.h, s, l: lightness, a: alpha }
}
/// Selected text: blue, apart from the accent of the find results.
pub fn selection() -> Hsla {
    rgba(0x74ade847).into()
}
/// Find results: the accent as a highlighter.
pub fn match_bg() -> Hsla {
    marker(0.58, 0.32)
}
/// The result Enter moves to: stronger, with an edge.
pub fn match_active(dark_paper: bool) -> Hsla {
    marker(0.55, if dark_paper { 0.36 } else { 0.5 })
}
pub fn match_active_edge(dark_paper: bool) -> Hsla {
    marker(if dark_paper { 0.68 } else { 0.38 }, 1.)
}
/// Skeleton bars on a page that hasn't rendered yet, per paper tone.
pub fn skeleton(dark_paper: bool) -> Hsla {
    if dark_paper { white().opacity(0.08) } else { black().opacity(0.08) }
}
/// Around a page: sheets on the stage, not floating panels.
pub fn page_shadow() -> Hsla {
    hsla(0., 0., 0., if light() { 0.16 } else { 0.4 })
}
/// Behind white numbers on a thumbnail.
pub fn badge() -> Hsla {
    hsla(0., 0., 0., 0.62)
}
/// Around a small page: a thumbnail, a cover.
pub fn small_page_shadow() -> Vec<BoxShadow> {
    let shadow = |y: f32, blur: f32, alpha: f32| BoxShadow {
        color: page_shadow().opacity(alpha),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    };
    vec![shadow(1., 3., 0.9), shadow(3., 10., 0.6)]
}

pub mod size {
    /// The strips heading the sidebar (Pages / Outline) and, with one bar,
    /// the pages (the find bar): one height, so what is in them lines up.
    pub const HEADER_H: f32 = 46.0;
    /// The ring drawn over the content area while a file is dragged in. It
    /// is an overlay, so it takes no room from the layout.
    pub const DROP_EDGE: f32 = 2.0;
    pub const SIDEBAR_MIN_W: f32 = 170.0;
    pub const SIDEBAR_MAX_W: f32 = 420.0;
    pub const SIDEBAR_DEFAULT_W: f32 = 220.0;
    /// The sidebar never leaves the pages less than this, whatever its width.
    pub const PAGES_MIN_W: f32 = 320.0;
}
