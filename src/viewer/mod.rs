//! The PDF viewer: its state and behaviour. Rendering lives in [`crate::ui`].
//!
//! The behaviour is split by concern, each file adding methods to [`PdfViewer`]:
//!
//! - [`document`]: opening, closing, passwords, save-a-copy, reading tone
//! - [`layout`]: where every page sits for the current zoom and view mode
//! - [`navigation`]: current page, scrolling, jumping, sidebar follow
//! - [`zoom`]: zoom levels, fit width / fit page, anchored zoom
//! - [`rendering`]: image caches and requests to the render worker
//! - [`search`]: the find bar
//! - [`selection`]: text selection and copying
//! - [`keyboard`]: shortcuts and the page-number box
//! - [`persistence`]: saving state between runs

mod document;
pub mod keyboard;
pub mod layout;
mod navigation;
mod persistence;
mod rendering;
mod search;
mod selection;
pub mod zoom;

use crate::{
    pdf::{OutlineItem, PageChar, PageSize, PageTone, RenderWorker, SearchMatch},
    settings::Settings,
    ui::theme::size,
};
use gpui_kit::{
    component::{
        WindowExt,
        input::InputState,
        notification::{Notification, NotificationType},
    },
    *,
};
use pdfium_render::prelude::PdfDocument;
use std::{collections::HashMap, path::PathBuf, sync::Arc};

pub use layout::Layout;
pub use selection::TextSelection;
pub use zoom::ZoomMode;

/// How pages are arranged in the document view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    /// All pages stacked vertically.
    Continuous,
    /// One page at a time.
    SinglePage,
    /// Pages side by side in pairs, stacked vertically.
    TwoPage,
}

impl ViewMode {
    pub const ALL: [ViewMode; 3] = [ViewMode::Continuous, ViewMode::SinglePage, ViewMode::TwoPage];

    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Continuous => "Continuous scroll",
            ViewMode::SinglePage => "Single page",
            ViewMode::TwoPage => "Two-page spread",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ViewMode::Continuous => "continuous",
            ViewMode::SinglePage => "single",
            ViewMode::TwoPage => "two_page",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarTab {
    Thumbnails,
    Outline,
}

/// A modal layer drawn over the whole window.
#[derive(Clone, Debug, PartialEq)]
pub enum Overlay {
    Shortcuts,
    Properties(Vec<(&'static str, String)>),
    Password {
        path: PathBuf,
        error: Option<String>,
    },
}

/// The document currently open, plus everything derived from it.
pub struct OpenDocument {
    pub path: PathBuf,
    pub password: Option<String>,
    pub handle: PdfDocument<'static>,
    pub page_sizes: Vec<PageSize>,
    /// Largest page width/height in points, used by the fit modes.
    pub max_width_pts: f32,
    pub max_height_pts: f32,
    pub outline: Vec<OutlineItem>,
}

impl OpenDocument {
    pub fn page_count(&self) -> usize {
        self.page_sizes.len()
    }

    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| self.path.display().to_string())
    }
}

pub struct PdfViewer {
    pub(crate) focus_handle: FocusHandle,
    pub(crate) scroll_handle: ScrollHandle,
    pub(crate) thumb_scroll_handle: ScrollHandle,
    pub(crate) outline_scroll_handle: ScrollHandle,

    pub(crate) doc: Option<OpenDocument>,
    /// Bumped whenever rendered images go stale (new file, new tone).
    pub(crate) render_generation: u64,
    pub(crate) current_page: usize,
    /// Page to scroll to once the next layout (with final zoom) is known.
    pub(crate) pending_jump: Option<usize>,

    // View settings
    pub(crate) zoom: f32,
    pub(crate) zoom_mode: ZoomMode,
    pub(crate) view_mode: ViewMode,
    pub(crate) tone: PageTone,
    pub(crate) scale_factor: f32,
    /// Page-area size for the current frame (see `update_viewport`).
    pub(crate) viewport: (f32, f32),

    // Sidebar
    pub(crate) sidebar_open: bool,
    pub(crate) sidebar_width: f32,
    pub(crate) sidebar_tab: SidebarTab,
    pub(crate) resizing_sidebar: bool,

    // Rendering
    pub(crate) worker: RenderWorker,
    pub(crate) page_cache: HashMap<(usize, u32), Arc<RenderImage>>,
    pub(crate) thumb_cache: HashMap<usize, Arc<RenderImage>>,
    pub(crate) page_chars_cache: HashMap<usize, Vec<PageChar>>,
    pub(crate) is_zooming: bool,
    pub(crate) zoom_generation: u64,
    pub(crate) _zoom_task: Option<Task<()>>,

    // Page number box
    pub(crate) page_input: Entity<InputState>,

    // Find bar
    pub(crate) search_open: bool,
    pub(crate) search_input: Entity<InputState>,
    pub(crate) search_query: String,
    pub(crate) search_match_case: bool,
    pub(crate) search_matches: Vec<SearchMatch>,
    pub(crate) matches_per_page: HashMap<usize, usize>,
    pub(crate) active_match: Option<usize>,
    pub(crate) search_pending: bool,
    pub(crate) _search_task: Option<Task<()>>,

    // Text selection
    pub(crate) selection: Option<TextSelection>,
    pub(crate) is_selecting: bool,

    // Modal layers
    pub(crate) overlay: Option<Overlay>,
    pub(crate) password_input: Entity<InputState>,

    // Persistence
    pub(crate) settings: Settings,
    pub(crate) _save_task: Option<Task<()>>,

    pub(crate) _subscriptions: Vec<Subscription>,
    pub(crate) _render_task: Task<()>,
}

impl PdfViewer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let page_input = cx.new(|cx| InputState::new(window, cx).default_value(""));
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Find in document"));
        let password_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Password")
                .masked(true)
        });

        let subscriptions = vec![
            cx.subscribe_in(&page_input, window, Self::on_page_input_event),
            cx.subscribe_in(&search_input, window, Self::on_search_input_event),
            cx.subscribe_in(&password_input, window, Self::on_password_input_event),
        ];

        let (worker, signal) = RenderWorker::spawn();
        let render_task = cx.spawn(async move |this, cx| {
            loop {
                signal.wait().await;
                if this
                    .update(cx, |viewer, cx| viewer.collect_rendered_images(cx))
                    .is_err()
                {
                    break;
                }
            }
        });

        let settings = Settings::load();
        let sidebar_width = settings
            .sidebar_width
            .clamp(size::SIDEBAR_MIN_W, size::SIDEBAR_MAX_W);

        let mut viewer = Self {
            focus_handle,
            scroll_handle: ScrollHandle::new(),
            thumb_scroll_handle: ScrollHandle::new(),
            outline_scroll_handle: ScrollHandle::new(),
            doc: None,
            render_generation: 0,
            current_page: 0,
            pending_jump: None,
            zoom: 1.0,
            zoom_mode: ZoomMode::FitWidth,
            view_mode: ViewMode::from_key(&settings.view_mode).unwrap_or(ViewMode::Continuous),
            tone: PageTone::from_key(&settings.tone).unwrap_or_default(),
            scale_factor: window.scale_factor(),
            viewport: (900.0, 700.0),
            sidebar_open: settings.sidebar_open,
            sidebar_width,
            sidebar_tab: SidebarTab::Thumbnails,
            resizing_sidebar: false,
            worker,
            page_cache: HashMap::new(),
            thumb_cache: HashMap::new(),
            page_chars_cache: HashMap::new(),
            is_zooming: false,
            zoom_generation: 0,
            _zoom_task: None,
            page_input,
            search_open: false,
            search_input,
            search_query: String::new(),
            search_match_case: false,
            search_matches: Vec::new(),
            matches_per_page: HashMap::new(),
            active_match: None,
            search_pending: false,
            _search_task: None,
            selection: None,
            is_selecting: false,
            overlay: None,
            password_input,
            settings,
            _save_task: None,
            _subscriptions: subscriptions,
            _render_task: render_task,
        };

        // Open the file given on the command line (`quire file.pdf`, or a
        // desktop "Open with"), otherwise reopen where the user left off.
        let from_args = std::env::args_os()
            .nth(1)
            .map(|arg| std::path::absolute(&arg).unwrap_or_else(|_| arg.into()));
        if let Some(path) = from_args {
            viewer.open_path(path, None, window, cx);
        } else if let Some(last) = viewer.settings.last_file.clone() {
            if last.exists() {
                viewer.open_path(last, None, window, cx);
            }
        }

        viewer
    }

    pub fn page_count(&self) -> usize {
        self.doc.as_ref().map_or(0, |d| d.page_count())
    }

    pub fn has_document(&self) -> bool {
        self.doc.is_some()
    }

    /// A short-lived message in the corner of the window.
    pub(crate) fn toast(
        &self,
        kind: NotificationType,
        message: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let note = Notification::new()
            .message(message)
            .with_type(kind)
            .placement(Anchor::BottomCenter);
        window.push_notification(note, cx);
    }

    /// True while the user is typing into one of our text boxes, so plain
    /// keys (arrows, space, letters) should go to the box, not the viewer.
    pub(crate) fn text_input_focused(&self, window: &Window, cx: &App) -> bool {
        self.search_input.focus_handle(cx).is_focused(window)
            || self.page_input.focus_handle(cx).is_focused(window)
            || self.password_input.focus_handle(cx).is_focused(window)
    }
}
