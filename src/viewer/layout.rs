//! Page geometry. Everything here is plain arithmetic in logical pixels, which
//! keeps it testable and keeps the drawing code free of layout maths.

use super::{OpenDocument, PdfViewer, ViewMode, ZoomMode};
use crate::family::kit::{BAR_H, ISLAND_GAP, ISLAND_H, TITLEBAR_H};
use crate::pdf::PageSize;
use crate::theme::{self, size};
use gpui::{Pixels, Window};
use std::{ops::Range, rc::Rc};

/// Logical pixels per PDF point at 100% zoom (96 dpi screen / 72 pt per inch),
/// so "Actual size" matches the paper size.
pub const PX_PER_PT: f32 = 96.0 / 72.0;
/// Space between pages.
pub const PAGE_GAP: f32 = 16.0;
/// Space between the pages and the edge of the view.
pub const PAGE_PADDING: f32 = 24.0;
/// Between islands.
pub const ISLANDS_APART: f32 = 8.0;

/// Thumbnails in the sidebar: each on a card, with its page's number under it.
pub const THUMB_PAD: f32 = 10.0;
pub const THUMB_SIDE_PAD: f32 = 20.0;
pub const THUMB_GAP: f32 = 2.0;
/// Beside the cards.
pub const THUMB_SIDE_INSET: f32 = 10.0;
/// The number's own height, before the theme's text size, and what is above
/// and below it.
pub const THUMB_NUMBER_H: f32 = 18.0;
pub const THUMB_NUMBER_GAP: f32 = 6.0;
/// Thumbnail renders are rounded up to a multiple of this many device pixels,
/// so resizing the sidebar re-renders only when it grows past a step.
pub const THUMB_RENDER_STEP: f32 = 40.0;

/// What stands around and over the pages in the frame being built. The page
/// area is worked out from this, not from the last frame's layout, so toggling
/// the sidebar or the theme's bars re-fits the pages in the same frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub window: (f32, f32),
    /// The sidebar's width; 0 when it is closed.
    pub sidebar: f32,
    /// The controls float on islands; otherwise they are one bar.
    pub islands: bool,
    pub fullscreen: bool,
    /// The find bar is open.
    pub find: bool,
    /// There are controls: a document is open.
    pub controls: bool,
    /// How much taller the controls are than one row, where they wrap.
    pub extra_rows: f32,
}

impl Frame {
    /// Width and height of the page area. Islands take no room from it, and in
    /// full screen nothing but the sidebar does.
    pub fn page_area(&self) -> (f32, f32) {
        let w = self.window.0 - self.sidebar;
        let mut h = self.window.1;
        if !self.fullscreen {
            h -= TITLEBAR_H;
            if !self.islands {
                h -= if self.find { size::HEADER_H } else { 0.0 };
                h -= if self.controls { BAR_H + self.extra_rows } else { 0.0 };
            }
        }
        (w.max(100.0), h.max(100.0))
    }

    /// How much of the page area's bottom the controls float over.
    pub fn controls_cover(&self) -> f32 {
        match (self.controls, self.islands) {
            (false, _) => 0.0,
            (true, true) => ISLAND_H + ISLAND_GAP * 2.0 + self.extra_rows,
            (true, false) if self.fullscreen => BAR_H + self.extra_rows,
            (true, false) => 0.0,
        }
    }

    /// Space under the last page, so it can be scrolled clear of the controls.
    /// In full screen they fade, so a page fitted whole takes their room too.
    pub fn below_pages(&self, fit_page: bool) -> f32 {
        if self.fullscreen && fit_page { PAGE_PADDING } else { self.controls_cover().max(PAGE_PADDING) }
    }

    /// From the page area's top to the find bar, where it floats: below the
    /// tabs, which float too in full screen.
    pub fn find_top(&self) -> f32 {
        match (self.islands, self.fullscreen) {
            (true, false) => ISLAND_GAP,
            (true, true) => ISLAND_GAP + ISLAND_H + ISLANDS_APART,
            (false, true) => TITLEBAR_H,
            (false, false) => 0.0,
        }
    }

    /// How much of the page area's top the open find bar and what is above it
    /// float over.
    pub fn find_cover(&self) -> f32 {
        match (self.find, self.islands) {
            (false, _) => 0.0,
            (true, true) => self.find_top() + ISLAND_H,
            (true, false) if self.fullscreen => self.find_top() + size::HEADER_H,
            (true, false) => 0.0,
        }
    }
}

/// One page's position inside the scrollable content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSlot {
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// Sorted by `y`, then `x`.
    pub slots: Vec<PageSlot>,
    pub content_w: f32,
    pub content_h: f32,
}

impl Layout {
    /// `below`: the space under the last page ([`Frame::below_pages`]).
    pub fn compute(
        sizes: &[PageSize],
        zoom: f32,
        mode: ViewMode,
        current_page: usize,
        viewport_w: f32,
        below: f32,
    ) -> Self {
        if sizes.is_empty() {
            return Self::default();
        }
        let scale = PX_PER_PT * zoom;
        let page_px = |i: usize| (sizes[i].width_pts * scale, sizes[i].height_pts * scale);

        // Pages from `first` up to `last`, `across` in a row.
        let (first, last, across) = match mode {
            ViewMode::Continuous => (0, sizes.len(), 1),
            ViewMode::TwoPage => (0, sizes.len(), 2),
            ViewMode::SinglePage => {
                let page = current_page.min(sizes.len() - 1);
                (page, page + 1, 1)
            }
        };
        let rows = || (first..last).step_by(across).map(|i| i..(i + across).min(last));

        let row_width = |row: Range<usize>| {
            let gaps = PAGE_GAP * (row.len() - 1) as f32;
            row.map(|i| page_px(i).0).sum::<f32>() + gaps
        };
        let widest = rows().map(row_width).fold(0.0, f32::max);
        let content_w = (widest + PAGE_PADDING * 2.0).max(viewport_w);

        let mut slots = Vec::with_capacity(last - first);
        let mut y = PAGE_PADDING;
        for row in rows() {
            let mut x = (content_w - row_width(row.clone())) * 0.5;
            let mut row_h: f32 = 0.0;
            for i in row {
                let (w, h) = page_px(i);
                slots.push(PageSlot { index: i, x, y, w, h });
                x += w + PAGE_GAP;
                row_h = row_h.max(h);
            }
            y += row_h + PAGE_GAP;
        }
        let content_h = y - PAGE_GAP + below;

        Self {
            slots,
            content_w,
            content_h,
        }
    }

    pub fn slot(&self, page_index: usize) -> Option<&PageSlot> {
        // Every page in order, or one.
        let first = self.slots.first()?.index;
        self.slots.get(page_index.checked_sub(first)?)
    }

    /// Slots that intersect `[top, bottom]`, plus `buffer` rows either side.
    pub fn visible(&self, top: f32, bottom: f32, buffer: usize) -> &[PageSlot] {
        let last = self.slots.partition_point(|s| s.y <= bottom);
        // From the row at `top` on, less what ends above it. Two pages side by
        // side can end apart, so where pages end isn't in order.
        let row = self.row_at(top).min(last);
        let first = row + self.slots[row..last].iter().take_while(|s| s.y + s.h < top).count();
        let first = first.saturating_sub(buffer * 2);
        let last = (last + buffer * 2).min(self.slots.len());
        &self.slots[first.min(last)..last]
    }

    /// Where the last row starting above the given content y begins in `slots`.
    fn row_at(&self, y: f32) -> usize {
        let last = self.slots.partition_point(|s| s.y <= y).saturating_sub(1);
        self.slots.get(last).map_or(0, |last| self.slots.partition_point(|s| s.y < last.y))
    }

    /// The page that owns the given content y: the first page of the last row
    /// starting above it, or `current` if it is in that row too.
    pub fn page_at(&self, y: f32, current: usize) -> Option<usize> {
        let first = self.slots.get(self.row_at(y))?;
        let beside = self.slot(current).is_some_and(|s| s.y == first.y);
        Some(if beside { current } else { first.index })
    }
}

/// A thumbnail's card without the page: the space above it and its number.
fn thumb_around() -> f32 {
    THUMB_PAD + THUMB_NUMBER_GAP * 2.0 + f32::from(theme::fs(THUMB_NUMBER_H))
}

/// What a [`Layout`] depends on.
#[derive(Clone, Copy, PartialEq)]
pub struct LayoutKey {
    doc: u64,
    zoom: f32,
    mode: ViewMode,
    page: usize,
    width: f32,
    below: f32,
}

impl PdfViewer {
    /// Size of the page area for the frame being built (see [`Frame`]).
    pub(crate) fn viewport_size(&self) -> (f32, f32) {
        self.frame.page_area()
    }

    pub(crate) fn update_frame(&mut self, window: &Window) {
        let win = window.viewport_size();
        let window_w = f32::from(win.width);
        self.frame = Frame {
            window: (window_w, win.height.into()),
            sidebar: if self.sidebar_open && self.doc.is_some() { self.sidebar_shown_width(window_w) } else { 0.0 },
            islands: theme::islands(),
            fullscreen: window.is_fullscreen(),
            find: self.search_open && self.doc.is_some(),
            controls: self.doc.is_some(),
            extra_rows: self.frame.extra_rows,
        };
    }

    /// The sidebar's width in a window this wide: what it was dragged to, as
    /// long as the pages keep enough room.
    fn sidebar_shown_width(&self, window_w: f32) -> f32 {
        self.sidebar_width.min(window_w - size::PAGES_MIN_W).max(size::SIDEBAR_MIN_W)
    }

    /// Where the pages are. Asked for several times a frame, so the last
    /// answer is kept.
    pub(crate) fn layout(&self) -> Rc<Layout> {
        self.layout_for(self.current_page)
    }

    /// [`Self::layout`] with another page as the current one, which only
    /// matters with one page at a time.
    pub(crate) fn layout_for(&self, page: usize) -> Rc<Layout> {
        let Some(doc) = &self.doc else {
            return Rc::default();
        };
        let (vw, _) = self.viewport_size();
        let key = LayoutKey {
            doc: doc.handle.id(),
            zoom: self.zoom,
            mode: self.view_mode,
            page: if self.view_mode == ViewMode::SinglePage { page } else { 0 },
            width: vw,
            below: self.frame.below_pages(self.zoom_mode == ZoomMode::FitPage),
        };
        let compute = || Rc::new(Layout::compute(&doc.page_sizes, key.zoom, key.mode, page, key.width, key.below));
        if page != self.current_page {
            return compute();
        }
        match &mut *self.last_layout.borrow_mut() {
            Some((last, layout)) if *last == key => layout.clone(),
            last => {
                let layout = compute();
                *last = Some((key, layout.clone()));
                layout
            }
        }
    }

    /// Width of a thumbnail image in the sidebar.
    pub(crate) fn thumb_width(&self) -> f32 {
        (self.sidebar_shown_width(self.frame.window.0) - (THUMB_SIDE_INSET + THUMB_SIDE_PAD) * 2.0).max(60.0)
    }

    /// Width in device pixels to render thumbnails at: the sidebar's, rounded
    /// up to a [`THUMB_RENDER_STEP`]. A thumbnail costs width × height × 4
    /// bytes, so it is never rendered wider than it is shown.
    pub(crate) fn thumb_render_width(&self) -> i32 {
        let device = self.thumb_width() * self.scale_factor;
        ((device / THUMB_RENDER_STEP).ceil() * THUMB_RENDER_STEP) as i32
    }

    pub(crate) fn thumb_image_height(&self, doc: &OpenDocument, page_index: usize) -> f32 {
        let size = doc.page_sizes[page_index];
        self.thumb_width() * size.height_pts / size.width_pts
    }

    pub(crate) fn thumb_card_height(&self, doc: &OpenDocument, page_index: usize) -> f32 {
        self.thumb_image_height(doc, page_index) + thumb_around()
    }

    pub(crate) fn thumb_y_offset(&self, page_index: usize) -> f32 {
        let Some(doc) = &self.doc else {
            return 0.0;
        };
        let page = page_index.min(doc.page_count());
        doc.heights_above[page] as f32 * self.thumb_width() + page as f32 * (thumb_around() + THUMB_GAP)
    }

    /// First and last thumbnail worth drawing, with a few spare each side.
    pub(crate) fn visible_thumb_range(&self) -> (usize, usize) {
        let Some(doc) = &self.doc else {
            return (0, 0);
        };
        let n = doc.page_count();
        let top: f32 = (-self.thumb_scroll_handle.offset().y).max(Pixels::ZERO).into();
        let vh: f32 = {
            let h: f32 = self.thumb_scroll_handle.bounds().size.height.into();
            if h > 10.0 { h } else { 700.0 }
        };

        // The first and last cards that end below the top and start above the
        // bottom, going by where each one starts.
        let starts_before = |y: f32| {
            let (mut low, mut high) = (0, n);
            while low < high {
                let mid = (low + high) / 2;
                if self.thumb_y_offset(mid) <= y { low = mid + 1 } else { high = mid }
            }
            low.saturating_sub(1)
        };
        let (first, last) = (starts_before(top), starts_before(top + vh));
        (first.saturating_sub(3), (last + 3).min(n - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes(n: usize) -> Vec<PageSize> {
        vec![
            PageSize {
                width_pts: 600.0,
                height_pts: 800.0,
            };
            n
        ]
    }

    #[test]
    fn continuous_stacks_and_centers() {
        let l = Layout::compute(&sizes(3), 1.0, ViewMode::Continuous, 0, 2000.0, PAGE_PADDING);
        assert_eq!(l.slots.len(), 3);
        let w = 600.0 * PX_PER_PT;
        assert!((l.slots[0].x - (2000.0 - w) / 2.0).abs() < 0.01);
        assert!((l.slots[1].y - (PAGE_PADDING + 800.0 * PX_PER_PT + PAGE_GAP)).abs() < 0.01);
        assert_eq!(l.page_at(l.slots[1].y + 5.0, 0), Some(1));
    }

    #[test]
    fn two_page_pairs_side_by_side() {
        let l = Layout::compute(&sizes(3), 1.0, ViewMode::TwoPage, 0, 100.0, PAGE_PADDING);
        assert_eq!(l.slots[0].y, l.slots[1].y);
        assert!(l.slots[1].x > l.slots[0].x);
        assert!(l.slots[2].y > l.slots[0].y);
    }

    #[test]
    fn a_spread_is_at_its_left_page() {
        let l = Layout::compute(&sizes(6), 1.0, ViewMode::TwoPage, 0, 1980.0, PAGE_PADDING);
        assert_eq!(l.page_at(0.0, 0), Some(0));
        assert_eq!(l.page_at(200.0, 0), Some(0));
        let second = l.slots[2].y + 5.0;
        assert_eq!(l.page_at(second, 0), Some(2));
        assert_eq!(l.page_at(second, 5), Some(2));
        // Gone to by its number, the right page stays the current one.
        assert_eq!(l.page_at(second, 3), Some(3));
    }

    #[test]
    fn a_page_beside_a_shorter_one_is_seen() {
        let mut pages = sizes(4);
        pages[1].height_pts = 300.0;
        let l = Layout::compute(&pages, 1.0, ViewMode::TwoPage, 0, 1980.0, PAGE_PADDING);
        let seen = |top: f32, bottom: f32| l.visible(top, bottom, 0).iter().map(|s| s.index).collect::<Vec<_>>();
        // Below the end of the short right page, and the other way around.
        let below_short = PAGE_PADDING + 300.0 * PX_PER_PT + 50.0;
        assert!(seen(below_short, below_short + 100.0).contains(&0));
        assert_eq!(seen(below_short, below_short + 2000.0).last(), Some(&3));
        pages.swap(0, 1);
        let l = Layout::compute(&pages, 1.0, ViewMode::TwoPage, 0, 1980.0, PAGE_PADDING);
        let seen: Vec<_> = l.visible(below_short, below_short + 100.0, 0).iter().map(|s| s.index).collect();
        assert_eq!(seen, [1]);
        assert!(Layout::default().visible(0.0, 100.0, 1).is_empty());
    }

    #[test]
    fn single_page_shows_only_current() {
        let l = Layout::compute(&sizes(5), 1.0, ViewMode::SinglePage, 3, 100.0, PAGE_PADDING);
        assert_eq!(l.slots.len(), 1);
        assert_eq!(l.slots[0].index, 3);
    }

    const READING: Frame = Frame {
        window: (1200.0, 720.0),
        sidebar: 220.0,
        islands: true,
        fullscreen: false,
        find: false,
        controls: true,
        extra_rows: 0.0,
    };

    #[test]
    fn islands_float_and_one_bar_takes_room() {
        assert_eq!(READING.page_area(), (980.0, 720.0 - TITLEBAR_H));
        let bar = Frame { islands: false, ..READING };
        assert_eq!(bar.page_area(), (980.0, 720.0 - TITLEBAR_H - BAR_H));
        assert_eq!(bar.controls_cover(), 0.0);
        // Nothing open: no controls.
        assert_eq!(Frame { controls: false, ..bar }.page_area().1, 720.0 - TITLEBAR_H);
        // A second row of controls.
        assert_eq!(Frame { extra_rows: 45.0, ..bar }.page_area().1, bar.page_area().1 - 45.0);
        assert_eq!(Frame { extra_rows: 50.0, ..READING }.controls_cover(), READING.controls_cover() + 50.0);
    }

    #[test]
    fn the_find_bar_takes_room_only_with_one_bar() {
        let find = Frame { find: true, ..READING };
        assert_eq!(find.page_area(), READING.page_area());
        assert_eq!(find.find_cover(), ISLAND_GAP + ISLAND_H);
        let bar = Frame { islands: false, ..find };
        assert_eq!(bar.page_area().1, 720.0 - TITLEBAR_H - BAR_H - size::HEADER_H);
        assert_eq!(bar.find_cover(), 0.0);
    }

    #[test]
    fn full_screen_gives_the_pages_everything_but_the_sidebar() {
        for islands in [true, false] {
            let full = Frame { fullscreen: true, find: true, islands, ..READING };
            assert_eq!(full.page_area(), (980.0, 720.0));
            assert!(full.find_cover() > full.find_top());
            // Fitted whole, a page takes the room of the controls, which fade.
            assert_eq!(full.below_pages(true), PAGE_PADDING);
            assert!(full.below_pages(false) > PAGE_PADDING);
        }
    }

    #[test]
    fn the_last_page_scrolls_clear_of_the_islands() {
        let below = READING.below_pages(false);
        let l = Layout::compute(&sizes(3), 1.0, ViewMode::Continuous, 0, 980.0, below);
        let (_, vh) = READING.page_area();
        let last = l.slots[2];
        let bottom_on_screen = last.y + last.h - (l.content_h - vh);
        assert_eq!(bottom_on_screen, vh - READING.controls_cover());
    }
}
