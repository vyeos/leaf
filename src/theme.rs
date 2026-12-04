//! Colors, fonts and sizes. The house's cool charcoal neutrals with Quire's
//! amber accent (see docs/DESIGN.md). Only the chrome uses these: the pages
//! keep their own reading tones (`pdf::PageTone`).

use gpui::{BoxShadow, Hsla, Rgba, hsla as hsla_f, point, px, rgb, rgba};

// Bundled faces (see assets::FONTS): a semi-condensed grotesk for words, a mono for numbers.
// DirectWrite files the semi-condensed cut under the family "Barlow" with a narrower
// stretch, and GPUI looks fonts up at normal stretch, so Windows asks for "Barlow".
#[cfg(windows)]
pub const UI_FONT: &str = "Barlow";
#[cfg(not(windows))]
pub const UI_FONT: &str = "Barlow Semi Condensed";
pub const MONO_FONT: &str = "Azeret Mono";

/// Base text size. Barlow is narrow, so it runs a size up from a typical UI face.
pub const UI_SIZE: f32 = 14.;

pub fn hsla(c: Rgba) -> Hsla {
    c.into()
}

/// Off-black stage behind the pages.
pub fn stage() -> Hsla {
    hsla(rgb(0x111317))
}
/// Title bar, control bar, sidebar and find bar.
pub fn chrome() -> Hsla {
    hsla(rgb(0x1d2026))
}
/// Menus, dialogs, tooltips.
pub fn elevated() -> Hsla {
    hsla(rgb(0x262a32))
}
pub fn border() -> Hsla {
    hsla(rgb(0x30353e))
}
pub fn border_strong() -> Hsla {
    hsla(rgb(0x3d434e))
}
pub fn hover() -> Hsla {
    hsla(rgb(0x2a2e36))
}
pub fn active() -> Hsla {
    hsla(rgb(0x343a44))
}
pub fn text() -> Hsla {
    hsla(rgb(0xdce0e5))
}
pub fn text_muted() -> Hsla {
    hsla(rgb(0xa2a8b5))
}
pub fn text_faint() -> Hsla {
    hsla(rgb(0x6b7280))
}
/// The accent: Quire's amber.
pub fn accent() -> Hsla {
    hsla(rgb(0xe5a34b))
}
pub fn accent_hover() -> Hsla {
    hsla(rgb(0xedb365))
}
pub fn accent_subtle() -> Hsla {
    hsla(rgba(0xe5a34b24))
}
/// Text on top of the accent: a near-black tinted toward it.
pub fn on_accent() -> Hsla {
    hsla(rgb(0x1a1409))
}
/// Close button hover only.
pub fn danger() -> Hsla {
    hsla(rgb(0xc42b1c))
}
pub fn scrim() -> Hsla {
    hsla(rgba(0x111317e6))
}

// On the page: these sit over the paper, whatever its tone.

/// Selected text.
pub fn selection() -> Hsla {
    hsla(rgba(0x74ade83d))
}
/// Find results: a yellow highlighter, apart from the amber current match.
pub fn match_bg() -> Hsla {
    hsla(rgba(0xffd54a59))
}
pub fn match_active() -> Hsla {
    hsla(rgba(0xff8a00a6))
}
pub fn match_active_edge() -> Hsla {
    hsla(rgb(0xd39136))
}
/// Skeleton bars on a page that hasn't rendered yet, per paper tone.
pub fn skeleton(dark_paper: bool) -> Hsla {
    if dark_paper { hsla(rgba(0xdce0e514)) } else { hsla(rgba(0x11131714)) }
}

/// The one shadow, for things that float (menus, dialogs): 24 px blur, 8 px down.
pub fn float_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: hsla_f(0., 0., 0., 0.45),
        offset: point(px(0.), px(8.)),
        blur_radius: px(24.),
        spread_radius: px(0.),
    }]
}

pub mod size {
    /// The title bar; taller on macOS, for the traffic lights.
    pub const TITLEBAR_H: f32 = if cfg!(target_os = "macos") { 38.0 } else { 34.0 };
    /// The control bar along the bottom.
    pub const CONTROL_BAR_H: f32 = 44.0;
    /// The strips heading the sidebar (Pages / Outline) and the pages (the
    /// find bar): one height, so their bottom rules line up.
    pub const HEADER_H: f32 = 40.0;
    /// The ring drawn over the content area while a file is dragged in. It
    /// is an overlay, so it takes no room from the layout.
    pub const DROP_EDGE: f32 = 2.0;
    pub const SIDEBAR_MIN_W: f32 = 150.0;
    pub const SIDEBAR_MAX_W: f32 = 420.0;
    pub const SIDEBAR_DEFAULT_W: f32 = 220.0;
}
