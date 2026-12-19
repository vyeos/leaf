//! What is compiled into the binary, so Leaf is a single self-contained exe: the
//! icons (the family's, the same in every app), the logo, and the fonts where
//! the system has none of ours.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, SharedString};

use crate::family::icons::ICONS;

/// Fonts compiled into the binary (SIL Open Font License, see assets/fonts).
/// Windows brings the one for text itself (see `family::look`).
pub const FONTS: &[&[u8]] = &[
    #[cfg(not(windows))]
    include_bytes!("../assets/fonts/BarlowSemiCondensed-Regular.ttf"),
    #[cfg(not(windows))]
    include_bytes!("../assets/fonts/BarlowSemiCondensed-Medium.ttf"),
    #[cfg(not(windows))]
    include_bytes!("../assets/fonts/BarlowSemiCondensed-SemiBold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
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
