//! Icons compiled into the binary, so Leaf is a single self-contained exe.
//! The icons are drawn for Leaf in the house hairline style (see docs/DESIGN.md).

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
    "alert", "check", "close", "copy", "document", "down", "folder", "fullscreen", "fullscreen-exit", "info",
    "keyboard", "lock", "more", "next", "page-text", "prev", "leaf", "save", "search", "settings", "sidebar", "up", "view",
    "win-close", "win-max", "win-min", "win-restore", "zoom-in", "zoom-out",
);

/// Fonts compiled into the binary (SIL Open Font License, see assets/fonts).
pub const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/BarlowSemiCondensed-Regular.ttf"),
    include_bytes!("../assets/fonts/BarlowSemiCondensed-Medium.ttf"),
    include_bytes!("../assets/fonts/BarlowSemiCondensed-SemiBold.ttf"),
    include_bytes!("../assets/fonts/AzeretMono-Regular.ttf"),
    include_bytes!("../assets/fonts/AzeretMono-Medium.ttf"),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS.iter().find(|(p, _)| *p == path).map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::ICONS;

    /// Every icon follows the house rules: a 24 px view box, and (apart from
    /// the filled brand mark and the platform-styled caption buttons) a
    /// hairline stroke with square caps and no fill.
    #[test]
    fn icons_follow_the_house_rules() {
        for (path, bytes) in ICONS {
            let svg = std::str::from_utf8(bytes).unwrap();
            assert!(svg.contains(r#"viewBox="0 0 24 24""#), "{path}: 24 px view box");
            if path.ends_with("leaf.svg") || path.contains("/win-") {
                continue;
            }
            assert!(svg.contains(r#"fill="none""#), "{path}: no fill");
            assert!(svg.contains(r#"stroke-linecap="square""#), "{path}: square caps");
            assert!(
                svg.contains(r#"stroke-width="1.5""#) || svg.contains(r#"stroke-width="0.5""#),
                "{path}: 1.5 stroke (0.5 for large decorative icons)"
            );
        }
    }
}
