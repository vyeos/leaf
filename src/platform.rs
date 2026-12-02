//! What differs between Windows, macOS and Linux outside the viewer itself:
//! the app icon, the macOS menu bar and Quit.
//!
//! Windows takes its icon from the executable (see `build.rs`). On Linux the
//! window gets the icon directly (X11), and Wayland desktops match the window's
//! app id, `quire`, to the installed `quire.desktop` file (see the README).

use gpui_kit::*;
use std::sync::Arc;

actions!(quire, [Quit]);

/// The window's app id on Linux. It must match the name of the `.desktop` file.
pub const APP_ID: &str = "quire";

/// The 256×256 app icon, rendered from `assets/brand/logo.svg` by `build.rs`.
const ICON_PNG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon-256.png"));

/// Sets up Quit, and on macOS the menu bar and the Dock icon.
pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());

    if cfg!(target_os = "macos") {
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.set_menus([Menu {
            name: "Quire".into(),
            items: vec![
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action("Quit Quire", Quit),
            ],
            disabled: false,
        }]);
    }

    #[cfg(target_os = "macos")]
    set_dock_icon();
}

/// The window icon, for systems that take it from the window (Linux on X11).
pub fn window_icon() -> Option<Arc<image::RgbaImage>> {
    if !cfg!(any(target_os = "linux", target_os = "freebsd")) {
        return None;
    }
    let icon = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png).ok()?;
    Some(Arc::new(icon.into_rgba8()))
}

/// A binary started from a terminal has no bundle icon, so the Dock would
/// show a generic one; set it from the embedded PNG instead.
#[cfg(target_os = "macos")]
fn set_dock_icon() {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(ICON_PNG);
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: on the main thread, with a valid, non-nil image.
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}
