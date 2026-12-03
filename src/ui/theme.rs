//! Design tokens: the one place colours, spacing, radii and sizes are defined.
//!
//! Text colours are chosen to meet WCAG AA (4.5:1) on both `CHROME` and
//! `CANVAS`. Orange (`ACCENT`) is reserved for the single primary action and
//! for "you are here" indicators.

use gpui_kit::{
    App, Hsla, rgb, rgba,
    component::{Theme, ThemeMode},
};

pub mod color {
    /// Toolbar, sidebar and status bar.
    pub const CHROME: u32 = 0x1B1B1E;
    /// Hairlines between chrome regions.
    pub const CHROME_BORDER: u32 = 0x2E2E33;
    /// Behind the pages; lighter than the chrome so page edges read clearly.
    pub const CANVAS: u32 = 0x2A2A2F;
    /// Cards, inputs and resting controls.
    pub const SURFACE: u32 = 0x26262B;
    pub const SURFACE_HOVER: u32 = 0x323238;
    pub const SURFACE_ACTIVE: u32 = 0x3B3B42;
    /// Floating panels (find bar, dialogs).
    pub const ELEVATED: u32 = 0x2F2F35;

    /// Primary text: ~14:1 on CHROME.
    pub const TEXT: u32 = 0xEDEDF0;
    /// Secondary text: ~8:1 on CHROME.
    pub const TEXT_SECONDARY: u32 = 0xB9B9C1;
    /// Tertiary text: ~5:1 on CANVAS, ~6:1 on CHROME.
    pub const TEXT_MUTED: u32 = 0x9E9EA8;

    pub const ACCENT: u32 = 0xE5A34B;
    pub const ACCENT_HOVER: u32 = 0xEDB365;
    pub const ACCENT_PRESSED: u32 = 0xD39136;
    pub const ON_ACCENT: u32 = 0x1B1B1E;
    pub const DANGER_TEXT: u32 = 0xF08A80;

    // Translucent overlays (0xRRGGBBAA).
    pub const ACCENT_SOFT: u32 = 0xE5A34B24;
    pub const SELECTION: u32 = 0x3D8BFD59;
    pub const MATCH: u32 = 0xFFD54A59;
    pub const MATCH_ACTIVE: u32 = 0xFF8A00A6;
    /// Outline of the current search hit on the page.
    pub const MATCH_ACTIVE_EDGE: u32 = ACCENT_PRESSED;
    /// Behind modals. Tinted to the chrome hue rather than pure black.
    pub const SCRIM: u32 = 0x0E0E10B8;
    pub const DROP_TINT: u32 = 0xE5A34B1F;
    /// Page-number pill on thumbnails that aren't the current page.
    pub const PILL: u32 = 0x1B1B1ED9;
    /// Shadow colour for pages and floating panels (chrome hue, not black).
    pub const SHADOW: u32 = 0x0E0E10;

    /// Skeleton bars on a page that hasn't rendered yet, per paper tone.
    pub const SKELETON_ON_LIGHT: u32 = 0x1B1B1E14;
    pub const SKELETON_ON_DARK: u32 = 0xEDEDF014;
}

/// 4px spacing scale.
pub mod space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XXL: f32 = 32.0;
}

/// Tight, near-square corners: controls read as tools, not bubbles.
pub mod radius {
    pub const SM: f32 = 2.0;
    pub const MD: f32 = 3.0;
    pub const LG: f32 = 4.0;
}

pub mod size {
    /// Height of the top toolbar.
    pub const TOOLBAR_H: f32 = 48.0;
    /// Height of the bottom status bar.
    pub const STATUS_H: f32 = 28.0;
    pub const SIDEBAR_MIN_W: f32 = 150.0;
    pub const SIDEBAR_MAX_W: f32 = 420.0;
    pub const SIDEBAR_DEFAULT_W: f32 = 220.0;
}

pub fn hsla(color: u32) -> Hsla {
    rgb(color).into()
}

pub fn hsla_a(color: u32) -> Hsla {
    rgba(color).into()
}

/// A soft, wide shadow tinted to the chrome, for anything that floats.
pub fn float_shadow() -> Vec<gpui_kit::BoxShadow> {
    use gpui_kit::{BoxShadow, point, px};
    let tint = |alpha: f32| {
        let mut c = hsla(color::SHADOW);
        c.a = alpha;
        c
    };
    vec![
        BoxShadow {
            color: tint(0.55),
            offset: point(px(0.0), px(16.0)),
            blur_radius: px(40.0),
            spread_radius: px(-12.0),
            inset: false,
        },
        BoxShadow {
            color: tint(0.4),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(6.0),
            spread_radius: px(0.0),
            inset: false,
        },
    ]
}

/// Switches the component library to dark mode and aligns its palette with
/// our tokens, so buttons, inputs, menus and tooltips match the app chrome.
pub fn apply(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        theme.background = hsla(color::CHROME);
        theme.foreground = hsla(color::TEXT);
        theme.border = hsla(color::CHROME_BORDER);
        theme.input = hsla(color::CHROME_BORDER);
        theme.muted = hsla(color::SURFACE);
        theme.muted_foreground = hsla(color::TEXT_MUTED);
        theme.popover = hsla(color::ELEVATED);
        theme.popover_foreground = hsla(color::TEXT);
        theme.accent = hsla(color::SURFACE_HOVER);
        theme.accent_foreground = hsla(color::TEXT);
        theme.secondary = hsla(color::SURFACE);
        theme.secondary_hover = hsla(color::SURFACE_HOVER);
        theme.secondary_active = hsla(color::SURFACE_ACTIVE);
        theme.secondary_foreground = hsla(color::TEXT);

        theme.primary = hsla(color::ACCENT);
        theme.primary_hover = hsla(color::ACCENT_HOVER);
        theme.primary_active = hsla(color::ACCENT_PRESSED);
        theme.primary_foreground = hsla(color::ON_ACCENT);
        theme.button_primary = hsla(color::ACCENT);
        theme.button_primary_hover = hsla(color::ACCENT_HOVER);
        theme.button_primary_active = hsla(color::ACCENT_PRESSED);
        theme.button_primary_foreground = hsla(color::ON_ACCENT);

        // Library controls (buttons, inputs, menus, tooltips) follow our radii.
        theme.radius = gpui_kit::px(radius::MD);
        theme.radius_lg = gpui_kit::px(radius::LG);

        theme.ring = hsla(color::ACCENT);
        theme.caret = hsla(color::ACCENT);
        theme.selection = hsla_a(color::SELECTION);
        theme.scrollbar = hsla_a(0x00000000);
        theme.scrollbar_thumb = hsla_a(0xFFFFFF33);
        theme.scrollbar_thumb_hover = hsla_a(0xFFFFFF59);
    });
}
