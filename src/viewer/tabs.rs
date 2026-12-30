//! Tabs: several documents in one window, reordered by dragging, and moved
//! to another Leaf window (or a new one) by dragging them out.
//!
//! The viewer's own fields always hold the active tab's document. The other
//! tabs keep theirs parked in a [`TabState`]; switching swaps the two, so a tab
//! comes back with its scroll position as it left it. The last two tabs parked
//! keep what they had on screen and a few thumbnails near their page, the others
//! only the thumbnail of the page itself, and none the document's text or what
//! PDFium has loaded of it. So tabs in the background cost little memory.
//!
//! Their files stay open. That takes well under 1 MB each, and a file that was
//! changed, moved or deleted meanwhile can still be read on.
//!
//! A window always has at least one tab. A tab can be empty (the welcome page,
//! with the recent files): opening a file there fills it, and closing the last
//! document leaves one.
//!
//! Moving a tab to another window reopens its file there (page and zoom come
//! back from the shared settings) and closes it here. A window whose last tab
//! leaves closes.

use super::{OpenDocument, Opening, PdfViewer, ZoomMode, history::History, images::GpuImage, rendering::PageCache};
use crate::pdf::{PageTone, TileKey, engine};
use gpui::*;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_TAB_ID: AtomicU64 = AtomicU64::new(1);

/// Tabs in the background that keep what they had on screen, and thumbnails:
/// those left last.
const PARKED_SHARP: usize = 2;
/// Thumbnails either side of its page that such a tab keeps.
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
    pub(super) doc: Option<OpenDocument>,
    current_page: usize,
    pending_jump: Option<usize>,
    zoom: f32,
    zoom_mode: ZoomMode,
    scroll_handle: ScrollHandle,
    thumb_scroll_handle: ScrollHandle,
    outline_scroll_handle: ScrollHandle,
    history: History,
    pub(super) cache: PageCache,
    /// The tone the cached images were drawn in.
    tone: PageTone,
    /// Counts up as tabs are put away.
    parked: u64,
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
            history: History::default(),
            cache: PageCache::default(),
            tone,
            parked: 0,
        }
    }

    /// Takes out what a tab in the background doesn't need, and gives back the
    /// images: all but the tiles that were `on_screen` and a few thumbnails.
    /// Coming back shows that at once; the rest is drawn again.
    fn trim_for_background(&mut self, on_screen: &HashSet<TileKey>) -> Vec<Rc<GpuImage>> {
        // Text, characters and links are soon read again.
        self.cache.chars = Default::default();
        self.cache.links = Default::default();
        if let Some(doc) = &mut self.doc {
            doc.text = None;
        }
        self.keep_images(PARKED_THUMBS, |key| on_screen.contains(key))
    }

    /// Takes out the images that a tab left longer ago doesn't need: all but
    /// its page's thumbnail, which stands in when it comes back.
    fn trim_further(&mut self) -> Vec<Rc<GpuImage>> {
        self.keep_images(0, |_| false)
    }

    fn keep_images(&mut self, thumbs_around: usize, keep: impl Fn(&TileKey) -> bool) -> Vec<Rc<GpuImage>> {
        let page = self.current_page;
        let tiles = self.cache.tiles.extract_if(|key, _| !keep(key)).map(|(_, t)| t);
        let thumbs = self.cache.thumbs.extract_if(|p, _| p.abs_diff(page) > thumbs_around).map(|(_, (_, t))| t);
        tiles.chain(thumbs).collect()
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
        std::mem::swap(&mut self.history, &mut state.history);
        std::mem::swap(&mut self.cache, &mut state.cache);
        self.thumb_to_reveal = None;
        // Not the tone: that is the window's. `state.tone` only records what
        // the parked images were rendered in.
    }

    /// Puts the active tab's document away into its tab, leaving the viewer empty.
    pub(crate) fn park_active_tab(&mut self, cx: &mut App) {
        self.remember_doc_state(cx);
        if let Some(doc) = &self.doc {
            engine().stop_reading(&doc.handle);
            // Without waiting for the engine to have nothing to do.
            engine().ask_later(&doc.handle, |doc| doc.rest());
        }
        let on_screen = self.tiles_on_screen();
        let mut state = TabState::empty(self.tone);
        self.swap_tab_state(&mut state);
        let mut gone = state.trim_for_background(&on_screen);
        state.parked = NEXT_TAB_ID.fetch_add(1, Ordering::Relaxed);
        self.tabs[self.active_tab].parked = Some(state);

        let mut parked: Vec<_> = self.tabs.iter_mut().filter_map(|t| t.parked.as_mut()).collect();
        parked.sort_by_key(|t| std::cmp::Reverse(t.parked));
        for tab in parked.into_iter().skip(PARKED_SHARP) {
            gone.extend(tab.trim_further());
        }
        self.free_images(gone);
    }

    /// Brings the active tab's parked document into the viewer, with the find
    /// results and the window title to match.
    fn unpark_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut state = self.tabs[self.active_tab].parked.take().unwrap_or_else(|| TabState::empty(self.tone));
        let stale = state.tone != self.tone;
        self.swap_tab_state(&mut state);
        // `state` now holds the viewer's empty fields.
        drop(state);
        if stale {
            self.clear_images();
        }
        self.epoch += 1;
        match self.doc {
            None => self.check_recent(cx),
            Some(_) => self.drop_covers(),
        }
        self.outline_shown = None;
        self.selection = None;
        self.press = None;
        self.is_selecting = false;
        self.area = Default::default();
        self.open_error = None;
        self.open_menu = None;
        if matches!(self.overlay, Some(super::Overlay::Properties(_))) {
            self.overlay = None;
        }
        self.search_other_document(window, cx);
        self.update_window_title(window);
        self.sync_page_input(window, cx);
        self.save_soon(cx);
        self.focus_handle.focus(window, cx);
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

    /// An empty tab, to open one of the recent files or another. There is no use
    /// for two: if there is one already, that one.
    pub(crate) fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_document() {
            self.open_error = None;
            self.check_recent(cx);
            cx.notify();
            return;
        }
        if let Some(empty) = (0..self.tabs.len()).find(|&i| self.tab_doc(i).is_none()) {
            self.switch_tab(empty, window, cx);
            return;
        }
        self.park_active_tab(cx);
        self.active_tab += 1;
        self.tabs.insert(self.active_tab, Tab::new());
        self.unpark_active_tab(window, cx);
    }

    /// Goes to the tab at `index`, which has the file that was asked for. An
    /// empty tab it was asked for in goes.
    pub(crate) fn switch_to_open_file(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let empty = (!self.has_document()).then(|| self.tabs[self.active_tab].id);
        self.switch_tab(index, window, cx);
        if let Some(index) = empty.and_then(|id| self.tab_index_by_id(id)) {
            self.close_tab(index, window, cx);
        }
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
            if let Some(mut state) = self.tabs.remove(index).parked {
                self.free_images(state.cache.take_images());
            }
            if index < self.active_tab {
                self.active_tab -= 1;
            }
            cx.notify();
            return;
        }

        // The active tab: put its document away for good.
        self.park_active_tab(cx);
        if let Some(mut state) = self.tabs[index].parked.take() {
            self.free_images(state.cache.take_images());
        }
        if self.tabs.len() > 1 {
            self.tabs.remove(index);
            self.active_tab = index.min(self.tabs.len() - 1);
        }
        self.unpark_active_tab(window, cx);
    }

    pub(crate) fn close_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_document() || self.tabs.len() > 1 {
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
        // This window may be the only one, and it goes first.
        crate::window_to_come(cx);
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
                    crate::open_window(Some(screen), Some(Opening::start(path, password)), cx).detach();
                }
            }
            crate::window_came(cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{GpuImage, TabState};
    use crate::pdf::{PageTone, Raster, TileKey};
    use gpui::RenderImage;
    use image::{Frame, RgbaImage};
    use std::{collections::HashSet, rc::Rc, sync::Arc};

    #[test]
    fn tabs_left_longer_ago_keep_one_thumbnail() {
        let image = || Rc::new(GpuImage::new(Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(1, 1))]))));
        let tile = |page| TileKey { raster: Raster { page, w: 800, h: 1000 }, col: 0, row: 0 };
        let mut tab = TabState::empty(PageTone::Light);
        tab.current_page = 10;
        tab.cache.tiles.extend((9..13).map(|page| (tile(page), image())));
        tab.cache.thumbs.extend((0..30).map(|page| (page, (100, image()))));
        let kept = |tab: &TabState| {
            let mut thumbs: Vec<_> = tab.cache.thumbs.keys().copied().collect();
            thumbs.sort();
            (tab.cache.tiles.len(), thumbs)
        };

        let gone = tab.trim_for_background(&HashSet::from([tile(10), tile(11)]));
        assert_eq!(kept(&tab), (2, (4..=16).collect()));
        assert_eq!(gone.len(), 2 + 17);
        let gone = tab.trim_further();
        assert_eq!(kept(&tab), (0, vec![10]));
        assert_eq!(gone.len(), 2 + 12);
        assert!(tab.trim_further().is_empty());
    }
}
