//! Colors, fonts and sizes. The chrome uses the house building blocks; the
//! values here are still Zed's One Dark with Quire's amber accent.

use gpui::{BoxShadow, Hsla, Rgba, hsla as hsla_f, point, px, rgb, rgba};

pub const UI_FONT: &str = ".SystemUIFont";
pub const MONO_FONT: &str = ".SystemUIFont";

/// Base text size.
pub const UI_SIZE: f32 = 14.;

pub fn hsla(c: Rgba) -> Hsla {
    c.into()
}

/// Behind the pages.
pub fn stage() -> Hsla {
    hsla(rgb(0x282c33))
}
/// Toolbar and status bar.
pub fn chrome() -> Hsla {
    hsla(rgb(0x3b414d))
}
/// The sidebar.
pub fn panel() -> Hsla {
    hsla(rgb(0x2f343e))
}
/// Menus, dialogs, tooltips.
pub fn elevated() -> Hsla {
    hsla(rgb(0x2f343e))
}
pub fn border() -> Hsla {
    hsla(rgb(0x363c46))
}
pub fn border_strong() -> Hsla {
    hsla(rgb(0x464b57))
}
pub fn hover() -> Hsla {
    hsla(rgb(0x363c46))
}
pub fn active() -> Hsla {
    hsla(rgb(0x454a56))
}
pub fn text() -> Hsla {
    hsla(rgb(0xdce0e5))
}
pub fn text_muted() -> Hsla {
    hsla(rgb(0xa9afbc))
}
pub fn text_faint() -> Hsla {
    hsla(rgb(0x878a98))
}
/// Quire's amber.
pub fn accent() -> Hsla {
    hsla(rgb(0xe5a34b))
}
pub fn accent_hover() -> Hsla {
    hsla(rgb(0xedb365))
}
pub fn accent_subtle() -> Hsla {
    hsla(rgba(0xe5a34b24))
}
/// Text on top of the accent.
pub fn on_accent() -> Hsla {
    hsla(rgb(0x282c33))
}
pub fn error() -> Hsla {
    hsla(rgb(0xd07277))
}
pub fn scrim() -> Hsla {
    hsla(rgba(0x282c33e6))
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
    if dark_paper { hsla(rgba(0xdce0e514)) } else { hsla(rgba(0x282c3314)) }
}

/// The one shadow, for things that float (menus, dialogs).
pub fn float_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: hsla_f(0., 0., 0., 0.45),
        offset: point(px(0.), px(8.)),
        blur_radius: px(24.),
        spread_radius: px(0.),
    }]
}

pub mod size {
    /// Height of the top toolbar.
    pub const TOOLBAR_H: f32 = 34.0;
    /// Height of the bottom status bar.
    pub const STATUS_H: f32 = 28.0;
    /// The sidebar's Pages / Outline tabs.
    pub const TAB_BAR_H: f32 = 32.0;
    /// The find bar docked over the pages.
    pub const FIND_BAR_H: f32 = 40.0;
    pub const SIDEBAR_MIN_W: f32 = 150.0;
    pub const SIDEBAR_MAX_W: f32 = 420.0;
    pub const SIDEBAR_DEFAULT_W: f32 = 220.0;
}
