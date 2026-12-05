//! Tabs: several documents in one window, reordered by dragging, and moved
//! to another Leaf window (or a new one) by dragging them out.
//!
//! The viewer's own fields always hold the active tab's document. The other
//! tabs keep theirs parked in a [`TabState`]; switching swaps the two, so a tab
//! comes back with its scroll position as it left it. A parked tab keeps only
//! the rendered page it was on and the thumbnails near it, so tabs in the
//! background cost little memory.
//!
//! A window always has at least one tab. Only a lone tab can be empty (the
//! welcome page): opening a file there fills it, and closing the last document
//! leaves it.
//!
//! Moving a tab to another window reopens its file there (page and zoom come
//! back from the shared settings) and closes it here. A window whose last tab
//! leaves closes.

use super::{OpenDocument, PdfViewer, ZoomMode};
use crate::pdf::PageTone;
use gpui::*;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

static NEXT_TAB_ID: AtomicU64 = AtomicU64::new(1);

/// Thumbnails either side of its page that a tab in the background keeps.
const PARKED_THUMBS: usize = 6;

pub struct Tab {
    /// Stable across reordering; names the tab's elements and drags.
    pub id: u64,
    /// The document of a tab in the background. `None` for the active tab,
    /// whose document lives in the viewer itself.
    pub parked: Option<TabState>,
}

impl Tab {
    pub fn new() -> Self {
        Self { id: NEXT_TAB_ID.fetch_add(1, Ordering::Relaxed), parked: None }
    }
}

/// Everything about one document that switching tabs puts away.
pub struct TabState {
    doc: Option<OpenDocument>,
    current_page: usize,
    pending_jump: Option<usize>,
    zoom: f32,
    zoom_mode: ZoomMode,
    scroll_handle: ScrollHandle,
    thumb_scroll_handle: ScrollHandle,
    outline_scroll_handle: ScrollHandle,
    page_cache: HashMap<(usize, u32), Arc<RenderImage>>,
    thumb_cache: HashMap<usize, Arc<RenderImage>>,
    page_chars_cache: HashMap<usize, Vec<crate::pdf::PageChar>>,
    /// The tone the cached images were rendered in.
    tone: PageTone,
}

impl TabState {
    fn empty(tone: PageTone) -> Self {
        Self {
            doc: None,
            current_page: 0,
            pending_jump: None,
            zoom: 1.0,
            zoom_mode: ZoomMode::FitWidth,
            scroll_handle: ScrollHandle::new(),
            thumb_scroll_handle: ScrollHandle::new(),
            outline_scroll_handle: ScrollHandle::new(),
            page_cache: HashMap::new(),
            thumb_cache: HashMap::new(),
            page_chars_cache: HashMap::new(),
            tone,
        }
    }

    /// Lets go of what a tab in the background doesn't need: every rendered
    /// page but the one it was left on (and the next, which two-page and
    /// continuous views show beside it), and thumbnails beyond a few either
    /// side. Coming back shows that page at once; the rest render again, with
    /// the thumbnail standing in meanwhile.
    fn trim_for_background(&mut self, cx: &mut App) {
        let cur = self.current_page;
        let keep_page = |idx: usize| idx == cur || idx == cur + 1;
        let pages: Vec<_> = self.page_cache.keys().copied().filter(|&(idx, _)| !keep_page(idx)).collect();
        for key in pages {
            if let Some(img) = self.page_cache.remove(&key) {
                cx.drop_image(img, None);
            }
        }
        let thumbs: Vec<_> = self.thumb_cache.keys().copied().filter(|i| i.abs_diff(cur) > PARKED_THUMBS).collect();
        for key in thumbs {
            if let Some(img) = self.thumb_cache.remove(&key) {
                cx.drop_image(img, None);
            }
        }
        // Character boxes come back on the first click or drag.
        self.page_chars_cache = HashMap::new();
    }

    /// Lets go of a closed tab: its images, and its document (closed under
    /// the PDFium lock by [`crate::pdf::engine::DocHandle`] once the render
    /// worker lets go of it too).
    fn discard(self, cx: &mut App) {
        for img in self.page_cache.into_values().chain(self.thumb_cache.into_values()) {
            cx.drop_image(img, None);
        }
    }
}

/// What a tab drag carries, and what follows the pointer while it goes.
#[derive(Clone)]
pub struct DraggedTab {
    pub window: AnyWindowHandle,
    pub tab_id: u64,
    pub title: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        crate::ui::tab_drag_preview(self.title.clone())
    }
}

impl PdfViewer {
    /// Swaps the viewer's document fields with `state`.
    fn swap_tab_state(&mut self, state: &mut TabState) {
        std::mem::swap(&mut self.doc, &mut state.doc);
        std::mem::swap(&mut self.current_page, &mut state.current_page);
        std::mem::swap(&mut self.pending_jump, &mut state.pending_jump);
        std::mem::swap(&mut self.zoom, &mut state.zoom);
        std::mem::swap(&mut self.zoom_mode, &mut state.zoom_mode);
        std::mem::swap(&mut self.scroll_handle, &mut state.scroll_handle);
        std::mem::swap(&mut self.thumb_scroll_handle, &mut state.thumb_scroll_handle);
        std::mem::swap(&mut self.outline_scroll_handle, &mut state.outline_scroll_handle);
        std::mem::swap(&mut self.page_cache, &mut state.page_cache);
        std::mem::swap(&mut self.thumb_cache, &mut state.thumb_cache);
        std::mem::swap(&mut self.page_chars_cache, &mut state.page_chars_cache);
        // Not the tone: that is the window's. `state.tone` only records what
        // the parked images were rendered in.
    }

    /// Puts the active tab's document away into its tab, leaving the viewer empty.
    pub(crate) fn park_active_tab(&mut self, cx: &mut App) {
        self.remember_doc_state(cx);
        let mut state = TabState::empty(self.tone);
        self.swap_tab_state(&mut state);
        state.trim_for_background(cx);
        self.tabs[self.active_tab].parked = Some(state);
    }

    /// Brings the active tab's parked document into the viewer and points the
    /// render worker, the find results and the window title at it.
    fn unpark_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut state = self.tabs[self.active_tab].parked.take().unwrap_or_else(|| TabState::empty(self.tone));
        let stale = state.tone != self.tone;
        self.swap_tab_state(&mut state);
        // `state` now holds the viewer's empty fields.
        drop(state);
        if stale {
            self.clear_image_caches(cx);
        }

        self.render_generation += 1;
        match &self.doc {
            Some(doc) => self.worker.set_document(self.render_generation, doc.handle.clone(), self.tone),
            None => self.worker.clear_document(self.render_generation),
        }
        self.selection = None;
        self.is_selecting = false;
        self.open_error = None;
        self.open_menu = None;
        if matches!(self.overlay, Some(super::Overlay::Properties(_))) {
            self.overlay = None;
        }
        self.run_search();
        self.update_window_title(window);
        self.sync_page_input(window, cx);
        self.save_soon(cx);
        self.focus_handle.focus(window);
        cx.notify();
    }

    pub(crate) fn update_window_title(&self, window: &mut Window) {
        match &self.doc {
            Some(doc) => window.set_window_title(&format!("{} — Leaf", doc.file_name())),
            None => window.set_window_title("Leaf"),
        }
    }

    fn tab_doc(&self, index: usize) -> Option<&OpenDocument> {
        if index == self.active_tab {
            self.doc.as_ref()
        } else {
            self.tabs.get(index)?.parked.as_ref()?.doc.as_ref()
        }
    }

    /// The file name a tab shows; `None` for an empty tab.
    pub(crate) fn tab_title(&self, index: usize) -> Option<String> {
        self.tab_doc(index).map(|d| d.file_name())
    }

    pub(crate) fn tab_path(&self, index: usize) -> Option<PathBuf> {
        self.tab_doc(index).map(|d| d.path.clone())
    }

    pub(crate) fn tab_index_of(&self, path: &Path) -> Option<usize> {
        (0..self.tabs.len()).find(|&i| self.tab_doc(i).is_some_and(|d| d.path == path))
    }

    pub(crate) fn tab_index_by_id(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    pub(crate) fn switch_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index == self.active_tab || index >= self.tabs.len() {
            return;
        }
        self.park_active_tab(cx);
        self.active_tab = index;
        self.unpark_active_tab(window, cx);
    }

    /// Next (`1`) or previous (`-1`) tab, wrapping around.
    pub(crate) fn cycle_tab(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.tabs.len() as isize;
        if count < 2 {
            return;
        }
        let next = (self.active_tab as isize + step).rem_euclid(count) as usize;
        self.switch_tab(next, window, cx);
    }

    /// Closes a tab. The last one goes back to the welcome page instead.
    pub(crate) fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        if index != self.active_tab {
            if let Some(state) = self.tabs.remove(index).parked {
                state.discard(cx);
            }
            if index < self.active_tab {
                self.active_tab -= 1;
            }
            cx.notify();
            return;
        }

        // The active tab: put its document away for good.
        self.park_active_tab(cx);
        if let Some(state) = self.tabs[index].parked.take() {
            state.discard(cx);
        }
        if self.tabs.len() > 1 {
            self.tabs.remove(index);
            self.active_tab = index.min(self.tabs.len() - 1);
        }
        self.unpark_active_tab(window, cx);
    }

    pub(crate) fn close_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_document() {
            self.close_tab(self.active_tab, window, cx);
        }
    }

    /// Moves the dragged tab so it sits where `target` is now.
    pub(crate) fn reorder_tab(&mut self, tab_id: u64, target: usize, cx: &mut Context<Self>) {
        let Some(from) = self.tab_index_by_id(tab_id) else {
            return;
        };
        let to = target.min(self.tabs.len() - 1);
        if from == to {
            return;
        }
        let active_id = self.tabs[self.active_tab].id;
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active_tab = self.tab_index_by_id(active_id).unwrap_or(0);
        cx.notify();
    }

    /// A tab let go outside this window: into the Leaf window under the
    /// pointer, or into a new window there.
    pub(crate) fn drop_tab_outside(&mut self, tab_id: u64, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.tab_index_by_id(tab_id) else {
            return;
        };
        let Some(path) = self.tab_path(index) else {
            return;
        };
        let password = self.tab_doc(index).and_then(|d| d.password.clone());
        let screen = window.bounds().origin + position;
        let source = window.window_handle();

        // Out of this window, then into the other one once this update is done.
        let was_last = self.tabs.len() == 1;
        self.close_tab(index, window, cx);
        if was_last {
            window.remove_window();
        }
        // App-level, so it still runs if this window (and viewer) just closed.
        App::defer(cx, move |cx| {
            let target = cx
                .windows()
                .into_iter()
                .filter(|w| w.window_id() != source.window_id())
                .filter_map(|w| w.downcast::<PdfViewer>())
                .find(|w| w.update(cx, |_, window, _| window.bounds().contains(&screen)).unwrap_or(false));
            match target {
                Some(target) => {
                    _ = target.update(cx, |viewer, window, cx| {
                        viewer.open_path(path, password, window, cx);
                        window.activate_window();
                    });
                }
                None => {
                    crate::open_window(Some(screen), Some((path, password)), cx);
                }
            }
        });
    }
}
