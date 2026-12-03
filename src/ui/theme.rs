//! Design tokens, following Zed's design system.
//!
//! Colours are Zed's default dark theme, One Dark (`assets/themes/one/one.json`
//! in the Zed repository), under the same semantic names Zed uses. Sizes,
//! spacing, type and elevation follow Zed's `ui` crate. The mapping from Zed's
//! surfaces to Quire's regions:
//!
//! | Zed                   | Quire                               |
//! |-----------------------|-------------------------------------|
//! | title bar, status bar | toolbar, status bar (`BACKGROUND`)  |
//! | panel                 | sidebar (`PANEL`)                   |
//! | tab bar, tabs         | sidebar Pages / Outline tabs        |
//! | editor + toolbar      | page area + find bar (`EDITOR`)     |
//! | elevated / modal      | menus, tooltips, dialogs            |
//!
//! One deliberate departure: the accent is Quire's signature orange instead
//! of One Dark's blue, and the primary button is filled with it.

use gpui_kit::{
    App, BoxShadow, Hsla, hsla as hsla_f, point, px, rgb, rgba,
    component::{Theme, ThemeMode},
};

pub mod color {
    // Surfaces, from back to front.
    /// `background`: title bar and status bar.
    pub const BACKGROUND: u32 = 0x3B414D;
    /// `panel.background` / `surface.background`: the sidebar.
    pub const PANEL: u32 = 0x2F343E;
    /// `editor.background`: behind the pages, the active tab, the find bar.
    pub const EDITOR: u32 = 0x282C33;
    /// `elevated_surface.background`: menus, popovers, dialogs.
    pub const ELEVATED_SURFACE: u32 = 0x2F343E;

    // Borders.
    /// `border`: between regions (toolbar, sidebar, status bar, tabs).
    pub const BORDER: u32 = 0x464B57;
    /// `border.variant`: inside a region (dividers, section rules, dialogs).
    pub const BORDER_VARIANT: u32 = 0x363C46;
    /// `border.focused`, in Quire orange (dimmed so it outlines, not shouts).
    pub const BORDER_FOCUSED: u32 = 0x9C7440;

    // Interactive elements. Ghost elements share hover/active/selected.
    /// `element.background`: resting filled controls, key chips.
    pub const ELEMENT: u32 = 0x2E343E;
    /// `element.hover` / `ghost_element.hover`.
    pub const ELEMENT_HOVER: u32 = 0x363C46;
    /// `element.active` / `ghost_element.active`.
    pub const ELEMENT_ACTIVE: u32 = 0x454A56;
    /// `element.selected` / `ghost_element.selected`.
    pub const ELEMENT_SELECTED: u32 = 0x454A56;

    // Text and icons.
    /// `text` / `icon`.
    pub const TEXT: u32 = 0xDCE0E5;
    /// `text.muted` / `icon.muted`: secondary labels, most icons.
    pub const TEXT_MUTED: u32 = 0xA9AFBC;
    /// `text.placeholder` / `text.disabled`: hints, metadata, page numbers.
    pub const TEXT_PLACEHOLDER: u32 = 0x878A98;
    /// `text.accent` / `icon.accent`. Quire's signature orange replaces
    /// One Dark's blue; everything else is stock One Dark.
    pub const ACCENT: u32 = 0xE5A34B;
    pub const ACCENT_HOVER: u32 = 0xEDB365;
    pub const ACCENT_PRESSED: u32 = 0xD39136;

    // Status.
    /// `error`.
    pub const ERROR: u32 = 0xD07277;

    // Translucent overlays (0xRRGGBBAA).
    /// Accent wash for "you are here" rows (the accent at 14%).
    pub const ACCENT_SOFT: u32 = 0xE5A34B24;
    /// `players[0].selection`.
    pub const SELECTION: u32 = 0x74ADE83D;
    /// `search.match_background`: a yellow highlighter, distinct from the
    /// orange of the current match.
    pub const MATCH: u32 = 0xFFD54A59;
    /// `search.active_match_background`.
    pub const MATCH_ACTIVE: u32 = 0xFF8A00A6;
    /// Edge of the active match, the same hue fully opaque.
    pub const MATCH_ACTIVE_EDGE: u32 = ACCENT_PRESSED;
    /// Drop target over the whole window: an orange wash.
    pub const DROP_TINT: u32 = 0xE5A34B1F;
    /// Zed's modals don't dim what's behind them; the layer is only there
    /// to catch the click that dismisses.
    pub const SCRIM: u32 = 0x00000000;
    /// Page-number pill on thumbnails that aren't the current page.
    pub const PILL: u32 = 0x282C33E0;
    /// `scrollbar.thumb.background`.
    pub const SCROLLBAR_THUMB: u32 = 0xC8CCD44C;

    /// Skeleton bars on a page that hasn't rendered yet, per paper tone.
    pub const SKELETON_ON_LIGHT: u32 = 0x282C3314;
    pub const SKELETON_ON_DARK: u32 = 0xDCE0E514;
}

/// Zed's `DynamicSpacing` at its default density, in px.
pub mod space {
    pub const BASE02: f32 = 2.0;
    pub const BASE04: f32 = 4.0;
    pub const BASE06: f32 = 6.0;
    pub const BASE08: f32 = 8.0;
    pub const BASE12: f32 = 12.0;
    pub const BASE16: f32 = 16.0;
    pub const BASE32: f32 = 32.0;
}

/// Zed's corner radii: small controls are barely rounded, floating surfaces
/// a little more.
pub mod radius {
    /// Buttons, inputs, list rows, chips (`rounded_sm`).
    pub const SM: f32 = 4.0;
    /// Menus, popovers, dialogs (`rounded_lg`).
    pub const LG: f32 = 8.0;
}

/// Zed's label sizes (`LabelSize`), in px.
pub mod text {
    pub const DEFAULT: f32 = 14.0;
    pub const SMALL: f32 = 12.0;
    /// `HeadlineSize::Large` (1.27rem).
    pub const HEADLINE: f32 = 20.0;
}

pub mod size {
    /// Height of the top toolbar: Zed's title bar.
    pub const TOOLBAR_H: f32 = 34.0;
    /// Height of the bottom status bar.
    pub const STATUS_H: f32 = 28.0;
    /// Zed's tab bar (`DynamicSpacing::Base32`).
    pub const TAB_BAR_H: f32 = 32.0;
    /// The docked find bar under the toolbar, like Zed's buffer search.
    pub const FIND_BAR_H: f32 = 40.0;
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

fn shadow(y: f32, blur: f32, alpha: f32) -> BoxShadow {
    BoxShadow {
        color: hsla_f(0.0, 0.0, 0.0, alpha),
        offset: point(px(0.0), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
        inset: false,
    }
}

/// Zed's `ElevationIndex::ModalSurface` shadow: dialogs.
pub fn modal_shadow() -> Vec<BoxShadow> {
    vec![
        shadow(2.0, 3.0, 0.12),
        shadow(3.0, 6.0, 0.08),
        shadow(6.0, 12.0, 0.04),
        shadow(1.0, 0.0, 0.12),
    ]
}

/// Switches the component library to dark mode and gives it Zed's palette,
/// so buttons, inputs, menus and tooltips match the app chrome.
pub fn apply(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        // Zed's labels default to 14px; the library sizes controls from this.
        theme.font_size = px(text::DEFAULT);

        theme.background = hsla(color::BACKGROUND);
        theme.foreground = hsla(color::TEXT);
        theme.border = hsla(color::BORDER_VARIANT);
        theme.input = hsla(color::BORDER);
        theme.muted = hsla(color::ELEMENT);
        theme.muted_foreground = hsla(color::TEXT_MUTED);
        theme.popover = hsla(color::ELEVATED_SURFACE);
        theme.popover_foreground = hsla(color::TEXT);

        // Ghost buttons and menu rows.
        theme.accent = hsla(color::ELEMENT_HOVER);
        theme.accent_foreground = hsla(color::TEXT);
        theme.list_hover = hsla(color::ELEMENT_HOVER);
        theme.list_active = hsla(color::ELEMENT_SELECTED);
        theme.list_active_border = hsla(color::BORDER_FOCUSED);

        theme.secondary = hsla(color::ELEMENT);
        theme.secondary_hover = hsla(color::ELEMENT_HOVER);
        theme.secondary_active = hsla(color::ELEMENT_ACTIVE);
        theme.secondary_foreground = hsla(color::TEXT);

        // The one place Quire departs from Zed's quiet buttons: the primary
        // action is filled with the signature orange.
        theme.primary = hsla(color::ACCENT);
        theme.primary_hover = hsla(color::ACCENT_HOVER);
        theme.primary_active = hsla(color::ACCENT_PRESSED);
        theme.primary_foreground = hsla(color::EDITOR);
        theme.button_primary = theme.primary;
        theme.button_primary_hover = theme.primary_hover;
        theme.button_primary_active = theme.primary_active;
        theme.button_primary_foreground = theme.primary_foreground;

        theme.radius = px(radius::SM);
        theme.radius_lg = px(radius::LG);

        theme.ring = hsla(color::ACCENT);
        theme.caret = hsla(color::ACCENT);
        theme.selection = hsla_a(color::SELECTION);
        theme.scrollbar = hsla_a(0x00000000);
        theme.scrollbar_thumb = hsla_a(color::SCROLLBAR_THUMB);
        theme.scrollbar_thumb_hover = hsla(color::ELEMENT_HOVER);
    });
}
