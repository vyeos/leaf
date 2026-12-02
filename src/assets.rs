//! Embedded assets: the component library's default icons plus the extra
//! Lucide icons this app uses. Only the icons listed here end up in the binary.

use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

gpui_kit::assets::icon_assets!(
    ExtraIcons,
    [
        Search,
        ZoomIn,
        ZoomOut,
        Copy,
        PanelLeft,
        ChevronLeft,
        ChevronRight,
        ChevronUp,
        ChevronDown,
        FolderOpen,
        X,
        CaseSensitive,
        Keyboard,
        CircleQuestionMark,
        Maximize,
        Sun,
        Moon,
        Coffee,
        FileText,
        Ellipsis,
        Columns2,
        Scroll,
        File,
        Save,
        Info,
        Images,
        ListTree,
        Lock,
        Clock
    ]
);

/// The app logo, for in-app use (`img(LOGO_PATH)`).
pub const LOGO_PATH: &str = "brand/logo.svg";
const LOGO_SVG: &[u8] = include_bytes!("../assets/brand/logo.svg");

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == LOGO_PATH {
            return Ok(Some(Cow::Borrowed(LOGO_SVG)));
        }
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}
