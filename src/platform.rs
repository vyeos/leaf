//! What differs between Windows, macOS and Linux outside the viewer itself:
//! the app id, the macOS menu bar and Dock icon, Quit, and "Open with" paths.
//!
//! Windows takes its icon from the executable (see `build.rs`). Linux
//! desktops match the window's app id, `leaf`, to the installed
//! `leaf.desktop` file (see the README).

use crate::family::secondary;
use gpui::{App, CursorHideMode, KeyBinding, Keystroke, Menu, MenuItem, SystemMenuType, Window, actions};

actions!(leaf, [Quit, HideCursor]);

/// The window's app id on Linux. It must match the name of the `.desktop` file.
pub const APP_ID: &str = "leaf";

/// The 512×512 app icon, rendered from `assets/brand/logo.svg` by `build.rs`.
#[cfg(target_os = "macos")]
const ICON_PNG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon-512.png"));

/// Sets up Quit, and on macOS the menu bar and the Dock icon.
pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| crate::family::quit::quit(cx));
    // Being handled is all it is for.
    cx.on_action(|_: &HideCursor, _| ());
    cx.bind_keys([
        KeyBinding::new(secondary!("q"), Quit, None),
        KeyBinding::new(HIDE_CURSOR_KEY, HideCursor, None),
    ]);
    // Turning pages with the keys leaves the cursor be; full screen hides it.
    cx.set_cursor_hide_mode(CursorHideMode::Never);

    if cfg!(target_os = "macos") {
        cx.set_menus(vec![Menu {
            name: "Leaf".into(),
            items: vec![
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action("Quit Leaf", Quit),
            ],
            disabled: false,
        }]);
    }

    #[cfg(target_os = "macos")]
    set_dock_icon();
}

/// A key no keyboard has, bound to [`HideCursor`] for [`hide_cursor`].
const HIDE_CURSOR_KEY: &str = "ctrl-alt-shift-f24";

/// Hides the cursor until the pointer moves. GPUI only does that by itself, for
/// a key that did something: press one.
pub fn hide_cursor(window: &mut Window, cx: &mut App) {
    let before = cx.cursor_hide_mode();
    cx.set_cursor_hide_mode(CursorHideMode::OnTypingAndAction);
    window.dispatch_keystroke(Keystroke::parse(HIDE_CURSOR_KEY).expect("a key"), cx);
    cx.set_cursor_hide_mode(before);
}

/// Turns a `file://` URL from the system's "open file" event into a path,
/// decoding `%20`-style escapes. Other kinds of URL give `None`.
pub fn file_url_to_path(url: &str) -> Option<std::path::PathBuf> {
    let rest = url.strip_prefix("file://")?;
    // Skip an optional host ("file://localhost/...").
    let path = &rest[rest.find('/')?..];
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                decoded.push(hi * 16 + lo);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    let path = String::from_utf8(decoded).ok()?;
    // Windows-style "file:///C:/..." keeps the drive letter, not a leading slash.
    let path = match path.as_bytes() {
        [b'/', _, b':', ..] if cfg!(target_os = "windows") => path[1..].to_string(),
        _ => path,
    };
    Some(path.into())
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

#[cfg(test)]
mod tests {
    use super::file_url_to_path;

    #[test]
    fn decodes_file_urls() {
        let path = file_url_to_path("file:///Users/me/My%20Books/a%2Bb.pdf").unwrap();
        assert_eq!(path, std::path::PathBuf::from("/Users/me/My Books/a+b.pdf"));
        assert!(file_url_to_path("https://example.com/a.pdf").is_none());
    }
}
