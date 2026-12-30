//! The PDF viewer: its state and behaviour. Rendering lives in [`crate::ui`].
//!
//! The behaviour is split by concern, each file adding methods to [`PdfViewer`]:
//!
//! - [`area`]: copying part of a page as a picture
//! - [`chrome`]: the controls fading in full screen
//! - [`context_menu`]: the menus a right click opens
//! - [`covers`]: the first pages of the recent files
//! - [`document`]: opening, closing, passwords, reading tone
//! - [`layout`]: where every page sits for the current zoom and view mode
//! - [`navigation`]: current page, scrolling, jumping, sidebar follow
//! - [`history`]: back and forward
//! - [`links`]: following links
//! - [`zoom`]: zoom levels, fit width / fit page, anchored zoom
//! - [`rendering`]: what the engine should draw, and the images kept
//! - [`images`]: images that are only on the GPU
//! - [`search`]: the find bar
//! - [`selection`]: text selection and copying
//! - [`keys`]: shortcuts and the page-number box
//! - [`printing`]: printing
//! - [`persistence`]: saving state between runs
//! - [`save_copy`]: saving a copy of the file
//! - [`tabs`]: several documents per window, and moving them between windows

mod area;
pub mod chrome;
mod context_menu;
pub mod covers;
pub mod document;
mod history;
pub mod images;
pub mod keys;
pub mod layout;
mod links;
mod navigation;
pub mod persistence;
mod printing;
pub mod rendering;
mod save_copy;
mod search;
mod selection;
pub mod tabs;
pub mod zoom;

use crate::prefs::Prefs;
use crate::{
    family::panel::{Closed, Page, Settings as FamilySettings},
    pdf::{DocRef, LinkTarget, OutlineItem, PageSize, PageTone, TextIndex, WakeSignal, WindowEngine, engine},
    settings::Settings,
    theme::size,
    ui::{input::TextInput, list_stop::ListStop, scrollbar::ScrollDrag},
};
use gpui::*;
use std::{
    cell::RefCell,
    collections::HashSet,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

pub use document::Opening;
pub use layout::{Frame, Layout};
pub use selection::TextSelection;
pub use tabs::{DraggedTab, Tab};
pub use zoom::ZoomMode;

/// How long an on-screen message stays up.
const OSD_FOR: Duration = Duration::from_millis(1600);
/// Errors stay up longer: there is more to read.
const OSD_ERROR_FOR: Duration = Duration::from_millis(4500);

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
            ViewMode::Continuous => "Continuous",
            ViewMode::SinglePage => "Single page",
            ViewMode::TwoPage => "Two pages",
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

/// The drop-down menu that is open, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    /// The active tab's file: its path, details, Copy path, Show in folder.
    Info,
    Zoom,
    View,
    More,
}

/// A modal layer drawn over the whole window.
#[derive(Clone, Debug, PartialEq)]
pub enum Overlay {
    /// The window shared with Still and Reel ([`crate::family`]), the
    /// shortcuts included.
    Settings,
    /// The file's own rows, and what the document says about itself.
    Properties([Vec<(&'static str, String)>; 2]),
    /// Leaf's own print dialog: see [`crate::ui::print_dialog`].
    #[cfg(target_os = "linux")]
    Print,
    Password {
        path: PathBuf,
        error: Option<String>,
    },
}

/// The document currently open, plus everything derived from it.
pub struct OpenDocument {
    pub path: PathBuf,
    /// File size in bytes, as of opening.
    pub bytes: u64,
    pub password: Option<String>,
    /// Keeps it open in the engine.
    pub handle: DocRef,
    pub page_sizes: Vec<PageSize>,
    /// The heights of all pages before each, if every page were 1 wide: where
    /// its thumbnail starts. One more than there are pages.
    pub heights_above: Vec<f64>,
    /// Largest page width/height in points, used by the fit modes.
    pub max_width_pts: f32,
    pub max_height_pts: f32,
    /// `None` until the engine has read it, soon after opening.
    pub outline: Option<Vec<OutlineItem>>,
    /// The text, for searching, from when the find bar opens until it has been
    /// closed for a while or the tab goes to the background.
    pub text: Option<Arc<TextIndex>>,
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
    /// Until nothing was drawn for a while (see `prepare_frame`).
    #[cfg(windows)]
    pub(crate) _still: Option<Task<()>>,
    /// The thumbnails and the tabs, as Tab and the arrows go through them.
    pub(crate) thumb_stop: ListStop,
    pub(crate) tab_stop: ListStop,
    pub(crate) scroll_handle: ScrollHandle,
    pub(crate) thumb_scroll_handle: ScrollHandle,
    pub(crate) outline_scroll_handle: ScrollHandle,

    pub(crate) doc: Option<OpenDocument>,
    /// Files on their way from the engine, and whether that is taking long
    /// enough to say so.
    pub(crate) opening: usize,
    pub(crate) opening_slow: bool,
    /// Recent files that are gone, as of the last look.
    pub(crate) missing_recent: HashSet<PathBuf>,
    pub(crate) covers: covers::Covers,
    pub(crate) current_page: usize,
    /// Page to scroll to once the next layout (with final zoom) is known.
    pub(crate) pending_jump: Option<usize>,
    /// Where jumps left from, for Back.
    pub(crate) history: history::History,

    // View settings
    pub(crate) zoom: f32,
    pub(crate) zoom_mode: ZoomMode,
    pub(crate) view_mode: ViewMode,
    pub(crate) tone: PageTone,
    pub(crate) scale_factor: f32,
    /// What is around the pages in the current frame (see `update_frame`).
    pub(crate) frame: Frame,
    /// The controls in full screen.
    pub(crate) chrome: chrome::Chrome,

    // Sidebar
    pub(crate) sidebar_open: bool,
    pub(crate) sidebar_width: f32,
    pub(crate) sidebar_tab: SidebarTab,
    /// A page whose thumbnail to scroll to once the list has been drawn.
    pub(crate) thumb_to_reveal: Option<usize>,
    /// The section the outline was last scrolled to.
    pub(crate) outline_shown: Option<usize>,
    pub(crate) resizing_sidebar: bool,

    // Drawing pages (see `rendering`)
    pub(crate) engine: WindowEngine,
    /// The engine's way of saying that something is ready.
    pub(crate) signal: Arc<WakeSignal>,
    /// Goes up whenever the images go stale (another file or tone).
    pub(crate) epoch: u64,
    pub(crate) cache: rendering::PageCache,
    pub(crate) resting: rendering::Resting,
    /// Images whose textures go when the window next draws.
    pub(crate) trash: Vec<Arc<RenderImage>>,
    pub(crate) last_layout: RefCell<Option<(layout::LayoutKey, Rc<Layout>)>>,
    pub(crate) last_scroll_y: f32,
    pub(crate) going_up: bool,
    /// When the view last moved on, unless it jumped.
    pub(crate) scrolled_at: Option<Instant>,
    /// Since when part of what is on screen has been missing.
    pub(crate) drawing_since: Option<Instant>,
    /// Since when a page on screen has had nothing at all to show.
    pub(crate) blank_since: Option<Instant>,
    pub(crate) is_zooming: bool,
    pub(crate) zoom_generation: u64,
    pub(crate) _zoom_task: Option<Task<()>>,

    // Page number box
    pub(crate) page_input: Entity<TextInput>,

    // Find bar
    pub(crate) search_open: bool,
    pub(crate) search_input: Entity<TextInput>,
    pub(crate) search_query: String,
    pub(crate) search_match_case: bool,
    pub(crate) search: search::Search,
    /// Since the find bar was closed, until the document's text goes.
    pub(crate) _forget_text: Option<Task<()>>,

    // Text selection
    pub(crate) selection: Option<TextSelection>,
    pub(crate) press: Option<selection::Press>,
    pub(crate) is_selecting: bool,

    /// Choosing part of a page to copy as a picture.
    pub(crate) area: area::AreaPick,

    // Links: the one under the pointer and the one pressed, each with its page
    /// The pointer is on the pages, with nothing over them there.
    pub(crate) pointer_on_pages: bool,
    pub(crate) hovered_link: Option<(usize, LinkTarget)>,
    pub(crate) pressed_link: Option<((usize, LinkTarget), Point<Pixels>)>,

    /// Why the last file failed to open, shown in place of the welcome page
    /// while nothing else is open: (file name, message).
    pub(crate) open_error: Option<(String, String)>,

    // Modal layers
    pub(crate) overlay: Option<Overlay>,
    pub(crate) password_input: Entity<TextInput>,
    /// What [`Overlay::Settings`] shows.
    pub(crate) family: Entity<FamilySettings>,
    _family_events: [Subscription; 3],
    pub(crate) prefs: Entity<Prefs>,

    /// From choosing Print until the pages are handed over.
    pub(crate) printing: bool,
    #[cfg(target_os = "linux")]
    pub(crate) print_dialog: Option<crate::ui::print_dialog::PrintDialog>,

    // Menus, scrollbars, the on-screen message
    pub(crate) open_menu: Option<MenuKind>,
    pub(crate) scroll_drag: Option<ScrollDrag>,
    pub(crate) osd: Option<SharedString>,
    pub(crate) osd_gen: usize,
    pub(crate) _osd_task: Option<Task<()>>,

    // Tabs: the active tab's document is in the fields above (see `tabs`).
    pub(crate) tabs: Vec<Tab>,
    pub(crate) active_tab: usize,
    /// The row of tabs, where there are too many to fit, and the (active tab,
    /// tab count, window width) it was last scrolled for.
    pub(crate) tabs_scroll: ScrollHandle,
    pub(crate) tab_in_view: (usize, usize, i32),
    /// The tab being dragged, if any, to catch it let go outside the window.
    pub(crate) dragging_tab: Option<u64>,

    // Persistence
    pub(crate) _save_task: Option<Task<()>>,

    pub(crate) _subscriptions: Vec<Subscription>,
    pub(crate) _render_task: Task<()>,
}

impl PdfViewer {
    /// A new window's viewer, showing `initial` once it is open.
    pub fn new(initial: Option<Opening>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let page_input = cx.new(|cx| TextInput::new("", window, cx));
        let search_input = cx.new(|cx| TextInput::new("Find in document", window, cx));
        let password_input = cx.new(|cx| TextInput::new("Password", window, cx).masked());
        // One theme and update state for all windows, so a second window
        // doesn't schedule its own update checks.
        let family = FamilySettings::shared(&crate::APP, keys::shortcuts, cx);
        let prefs = Prefs::shared(&family, cx);
        let family_events = [
            cx.subscribe_in(&family, window, |this, _, closed: &Closed, window, cx| {
                if closed.window == window.window_handle().window_id() && this.settings_open() {
                    this.close_overlay(window, cx);
                }
            }),
            // The title bar shows the update button.
            cx.observe(&family, |_, _, cx| cx.notify()),
            cx.observe(&prefs, |_, _, cx| cx.notify()),
        ];

        let (thumb_stop, tab_stop) = (ListStop::new(cx), ListStop::new(cx));
        let subscriptions = vec![
            // The ring starts on the page and the tab that are open, brought into view.
            cx.on_focus(&thumb_stop.focus, window, |this, _, cx| {
                this.reveal_thumbnail(this.current_page);
                cx.notify();
            }),
            cx.on_blur(&thumb_stop.focus, window, |this, _, _| this.thumb_stop.at = None),
            cx.on_focus(&tab_stop.focus, window, |this, _, cx| {
                this.tabs_scroll.scroll_to_item(this.active_tab);
                cx.notify();
            }),
            cx.on_blur(&tab_stop.focus, window, |this, _, _| this.tab_stop.at = None),
            cx.subscribe_in(&page_input, window, Self::on_page_input_event),
            cx.subscribe_in(&search_input, window, Self::on_search_input_event),
            cx.subscribe_in(&password_input, window, Self::on_password_input_event),
        ];

        let (engine, signal) = engine().window();
        let woken = signal.clone();
        let render_task = cx.spawn_in(window, async move |this, cx| {
            loop {
                woken.wait().await;
                if this.update_in(cx, |viewer, window, cx| viewer.collect_done(window, cx)).is_err() {
                    break;
                }
            }
        });

        let settings = cx.global::<Settings>().clone();
        let sidebar_width = settings.sidebar_width.clamp(size::SIDEBAR_MIN_W, size::SIDEBAR_MAX_W);

        let mut viewer = Self {
            #[cfg(windows)]
            _still: None,
            focus_handle,
            thumb_stop,
            tab_stop,
            scroll_handle: ScrollHandle::new(),
            thumb_scroll_handle: ScrollHandle::new(),
            outline_scroll_handle: ScrollHandle::new(),
            doc: None,
            opening: 0,
            opening_slow: false,
            missing_recent: HashSet::new(),
            covers: Default::default(),
            current_page: 0,
            pending_jump: None,
            history: Default::default(),
            zoom: 1.0,
            zoom_mode: ZoomMode::FitWidth,
            view_mode: ViewMode::from_key(&settings.view_mode).unwrap_or(ViewMode::Continuous),
            tone: PageTone::from_key(&settings.tone).unwrap_or_default(),
            scale_factor: window.scale_factor(),
            frame: Frame::default(),
            chrome: chrome::Chrome::new(),
            sidebar_open: settings.sidebar_open,
            sidebar_width,
            sidebar_tab: SidebarTab::Thumbnails,
            thumb_to_reveal: None,
            outline_shown: None,
            resizing_sidebar: false,
            engine,
            signal,
            epoch: 0,
            cache: Default::default(),
            resting: Default::default(),
            trash: Vec::new(),
            last_layout: RefCell::new(None),
            last_scroll_y: 0.0,
            going_up: false,
            scrolled_at: None,
            drawing_since: None,
            blank_since: None,
            is_zooming: false,
            zoom_generation: 0,
            _zoom_task: None,
            page_input,
            search_open: false,
            search_input,
            search_query: String::new(),
            search_match_case: false,
            search: Default::default(),
            _forget_text: None,
            selection: None,
            press: None,
            is_selecting: false,
            area: Default::default(),
            pointer_on_pages: false,
            hovered_link: None,
            pressed_link: None,
            open_error: None,
            overlay: None,
            password_input,
            family,
            _family_events: family_events,
            prefs,
            printing: false,
            #[cfg(target_os = "linux")]
            print_dialog: None,
            open_menu: None,
            scroll_drag: None,
            osd: None,
            osd_gen: 0,
            _osd_task: None,
            tabs: vec![Tab::new()],
            active_tab: 0,
            tabs_scroll: ScrollHandle::new(),
            tab_in_view: (0, 1, 0),
            dragging_tab: None,
            _save_task: None,
            _subscriptions: subscriptions,
            _render_task: render_task,
        };

        // Without a file, start on the welcome page, which lists recent files.
        match initial {
            Some(opening) => viewer.wait_for(opening, window, cx),
            None => viewer.check_recent(cx),
        }

        viewer
    }

    pub fn page_count(&self) -> usize {
        self.doc.as_ref().map_or(0, |d| d.page_count())
    }

    pub fn has_document(&self) -> bool {
        self.doc.is_some()
    }

    /// A short message over the pages.
    pub(crate) fn show_osd(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.show_osd_for(text, OSD_FOR, cx);
    }

    /// Something went wrong: a message like [`Self::show_osd`], up for longer.
    pub(crate) fn show_error(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.show_osd_for(text, OSD_ERROR_FOR, cx);
    }

    fn show_osd_for(&mut self, text: impl Into<SharedString>, duration: Duration, cx: &mut Context<Self>) {
        self.osd = Some(text.into());
        self.osd_gen += 1;
        let generation = self.osd_gen;
        self._osd_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            _ = this.update(cx, |viewer, cx| {
                if viewer.osd_gen == generation {
                    viewer.osd = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(crate) fn settings_open(&self) -> bool {
        self.overlay == Some(Overlay::Settings)
    }

    /// Settings are open at the shortcuts.
    pub(crate) fn shortcuts_open(&self, cx: &App) -> bool {
        self.settings_open() && self.family.read(cx).page() == Page::Shortcuts
    }

    /// Opens Settings at `page`, or closes it if that is what it shows.
    /// Doesn't replace a dialog (a password prompt stays until answered).
    pub(crate) fn toggle_settings(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.dialog_open() {
            return;
        }
        let open = self.settings_open();
        let open = self.family.update(cx, |family, cx| family.toggle(page, open, cx));
        self.overlay = open.then_some(Overlay::Settings);
        self.open_menu = None;
        cx.notify();
    }

    pub(crate) fn toggle_menu(&mut self, menu: MenuKind, cx: &mut Context<Self>) {
        self.open_menu = if self.open_menu == Some(menu) { None } else { Some(menu) };
        cx.notify();
    }

    pub(crate) fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.open_menu.take().is_some() {
            cx.notify();
        }
    }
}
