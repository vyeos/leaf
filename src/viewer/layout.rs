//! Page geometry. Everything here is plain arithmetic in logical pixels, which
//! keeps it testable and keeps the drawing code free of layout maths.

use super::{OpenDocument, PdfViewer, ViewMode};
use crate::pdf::PageSize;
use crate::theme::size;
use gpui::{Pixels, Window};

/// Logical pixels per PDF point at 100% zoom (96 dpi screen / 72 pt per inch),
/// so "Actual size" matches the paper size.
pub const PX_PER_PT: f32 = 96.0 / 72.0;
/// Space between pages.
pub const PAGE_GAP: f32 = 16.0;
/// Space between the pages and the edge of the view.
pub const PAGE_PADDING: f32 = 24.0;

/// Thumbnail card geometry (sidebar).
pub const THUMB_PAD: f32 = 6.0;
pub const THUMB_GAP: f32 = 6.0;
pub const THUMB_SIDE_INSET: f32 = 10.0;
/// Thumbnail renders are rounded up to a multiple of this many device pixels,
/// so resizing the sidebar re-renders only when it grows past a step.
pub const THUMB_RENDER_STEP: f32 = 40.0;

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
    pub fn compute(
        sizes: &[PageSize],
        zoom: f32,
        mode: ViewMode,
        current_page: usize,
        viewport_w: f32,
    ) -> Self {
        if sizes.is_empty() {
            return Self::default();
        }
        let scale = PX_PER_PT * zoom;
        let page_px = |i: usize| (sizes[i].width_pts * scale, sizes[i].height_pts * scale);

        let rows: Vec<Vec<usize>> = match mode {
            ViewMode::Continuous => (0..sizes.len()).map(|i| vec![i]).collect(),
            ViewMode::TwoPage => (0..sizes.len())
                .step_by(2)
                .map(|i| (i..(i + 2).min(sizes.len())).collect())
                .collect(),
            ViewMode::SinglePage => vec![vec![current_page.min(sizes.len() - 1)]],
        };

        let row_width = |row: &[usize]| {
            row.iter().map(|&i| page_px(i).0).sum::<f32>() + PAGE_GAP * (row.len() - 1) as f32
        };
        let widest = rows.iter().map(|r| row_width(r)).fold(0.0, f32::max);
        let content_w = (widest + PAGE_PADDING * 2.0).max(viewport_w);

        let mut slots = Vec::with_capacity(sizes.len());
        let mut y = PAGE_PADDING;
        for row in &rows {
            let mut x = (content_w - row_width(row)) * 0.5;
            let mut row_h: f32 = 0.0;
            for &i in row {
                let (w, h) = page_px(i);
                slots.push(PageSlot { index: i, x, y, w, h });
                x += w + PAGE_GAP;
                row_h = row_h.max(h);
            }
            y += row_h + PAGE_GAP;
        }
        let content_h = y - PAGE_GAP + PAGE_PADDING;

        Self {
            slots,
            content_w,
            content_h,
        }
    }

    pub fn slot(&self, page_index: usize) -> Option<&PageSlot> {
        self.slots.iter().find(|s| s.index == page_index)
    }

    /// Slots that intersect `[top, bottom]`, plus `buffer` rows either side.
    pub fn visible(&self, top: f32, bottom: f32, buffer: usize) -> &[PageSlot] {
        let first = self.slots.partition_point(|s| s.y + s.h < top);
        let last = self.slots.partition_point(|s| s.y <= bottom);
        let first = first.saturating_sub(buffer * 2);
        let last = (last + buffer * 2).min(self.slots.len());
        &self.slots[first.min(last)..last]
    }

    /// The page that owns the given content y (the last page starting above it).
    pub fn page_at(&self, y: f32) -> Option<usize> {
        let idx = self.slots.partition_point(|s| s.y <= y);
        self.slots.get(idx.saturating_sub(1)).map(|s| s.index)
    }
}

impl PdfViewer {
    /// Size of the page area for the frame being built. Worked out from the
    /// window and the chrome around it, not from the last frame's layout, so
    /// toggling or resizing the sidebar re-fits the pages in the same frame.
    pub(crate) fn viewport_size(&self) -> (f32, f32) {
        self.viewport
    }

    pub(crate) fn update_viewport(&mut self, window: &Window) {
        let win = window.viewport_size();
        let sidebar = if self.sidebar_open && self.doc.is_some() { self.sidebar_width } else { 0.0 };
        let w = f32::from(win.width) - sidebar;
        let find_bar = if self.search_open { size::HEADER_H } else { 0.0 };
        // The title bar is hidden in full screen.
        let title_bar = if window.is_fullscreen() { 0.0 } else { size::TITLEBAR_H };
        let h = f32::from(win.height) - title_bar - size::CONTROL_BAR_H - find_bar;
        self.viewport = (w.max(100.0), h.max(100.0));
    }

    pub(crate) fn layout(&self) -> Layout {
        let Some(doc) = &self.doc else {
            return Layout::default();
        };
        let (vw, _) = self.viewport_size();
        Layout::compute(&doc.page_sizes, self.zoom, self.view_mode, self.current_page, vw)
    }

    /// Width of a thumbnail image in the sidebar.
    pub(crate) fn thumb_width(&self) -> f32 {
        (self.sidebar_width - THUMB_SIDE_INSET * 2.0 - THUMB_PAD * 2.0).max(60.0)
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
        self.thumb_image_height(doc, page_index) + THUMB_PAD * 2.0
    }

    pub(crate) fn thumb_y_offset(&self, page_index: usize) -> f32 {
        let Some(doc) = &self.doc else {
            return 0.0;
        };
        (0..page_index.min(doc.page_count()))
            .map(|i| self.thumb_card_height(doc, i) + THUMB_GAP)
            .sum()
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

        let mut y = 0.0;
        let mut first = None;
        let mut last = 0;
        for i in 0..n {
            let h = self.thumb_card_height(doc, i);
            if y + h >= top && y <= top + vh {
                first.get_or_insert(i);
                last = i;
            } else if first.is_some() {
                break;
            }
            y += h + THUMB_GAP;
        }
        match first {
            Some(first) => (first.saturating_sub(3), (last + 3).min(n - 1)),
            None => {
                let p = self.current_page.min(n - 1);
                (p.saturating_sub(3), (p + 5).min(n - 1))
            }
        }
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
        let l = Layout::compute(&sizes(3), 1.0, ViewMode::Continuous, 0, 2000.0);
        assert_eq!(l.slots.len(), 3);
        let w = 600.0 * PX_PER_PT;
        assert!((l.slots[0].x - (2000.0 - w) / 2.0).abs() < 0.01);
        assert!((l.slots[1].y - (PAGE_PADDING + 800.0 * PX_PER_PT + PAGE_GAP)).abs() < 0.01);
        assert_eq!(l.page_at(l.slots[1].y + 5.0), Some(1));
    }

    #[test]
    fn two_page_pairs_side_by_side() {
        let l = Layout::compute(&sizes(3), 1.0, ViewMode::TwoPage, 0, 100.0);
        assert_eq!(l.slots[0].y, l.slots[1].y);
        assert!(l.slots[1].x > l.slots[0].x);
        assert!(l.slots[2].y > l.slots[0].y);
    }

    #[test]
    fn single_page_shows_only_current() {
        let l = Layout::compute(&sizes(5), 1.0, ViewMode::SinglePage, 3, 100.0);
        assert_eq!(l.slots.len(), 1);
        assert_eq!(l.slots[0].index, 3);
    }
}
