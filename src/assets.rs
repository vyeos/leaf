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
        BookOpen,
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

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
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
