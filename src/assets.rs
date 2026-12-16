//! Icons compiled into the binary, so Leaf is a single self-contained exe.
//! The icons are the house set, the same in Still and Reel (see docs/DESIGN.md).

use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, SharedString};

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[
            $((concat!("icons/", $name, ".svg"), include_bytes!(concat!("../assets/icons/", $name, ".svg")))),*
        ];
    };
}

icons!(
    "alert", "check", "close", "down", "folder", "fullscreen", "fullscreen-exit", "keyboard", "look",
    "more", "next", "page-text", "plus", "prev", "search", "settings", "sidebar", "up", "update", "view",
    "win-close", "win-max", "win-min", "win-restore", "zoom-in", "zoom-out",
);

/// Fonts compiled into the binary (SIL Open Font License, see assets/fonts).
/// Windows brings its own (see `family::look`), so it carries none.
#[cfg(windows)]
pub const FONTS: &[&[u8]] = &[];
#[cfg(not(windows))]
pub const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/BarlowSemiCondensed-Regular.ttf"),
    include_bytes!("../assets/fonts/BarlowSemiCondensed-Medium.ttf"),
    include_bytes!("../assets/fonts/BarlowSemiCondensed-SemiBold.ttf"),
    include_bytes!("../assets/fonts/AzeretMono-Regular.ttf"),
    include_bytes!("../assets/fonts/AzeretMono-Medium.ttf"),
];

/// The app icon in colour, for the empty screen, rendered from `assets/brand`
/// by `build.rs`.
pub const LOGO: &str = "brand/logo.png";
const BRAND: &[(&str, &[u8])] = &[(LOGO, include_bytes!(concat!(env!("OUT_DIR"), "/icon-512.png")))];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS.iter().chain(BRAND).find(|(p, _)| *p == path).map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .chain(BRAND)
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::ICONS;

    /// Every icon follows the house rules: a 24 px view box and, apart from
    /// the caption buttons and the dots of `more`, round 1.7 strokes.
    #[test]
    fn icons_follow_the_house_rules() {
        for (path, bytes) in ICONS {
            let svg = std::str::from_utf8(bytes).unwrap();
            assert!(svg.contains(r#"viewBox="0 0 24 24""#), "{path}: 24 px view box");
            if path.contains("/win-") || path.ends_with("/more.svg") {
                continue;
            }
            assert!(svg.contains(r#"fill="none""#), "{path}: no fill");
            assert!(svg.contains(r#"stroke-width="1.7""#), "{path}: 1.7 stroke");
            assert!(svg.contains(r#"stroke-linecap="round""#), "{path}: round caps");
        }
    }
}
