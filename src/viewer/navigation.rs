//! Which page is current, moving between pages, scrolling, and keeping the
//! sidebar in step with the document.

use super::{
    PdfViewer, SidebarTab, ViewMode,
    layout::PAGE_GAP,
};
use crate::theme::size;
use gpui::*;

impl PdfViewer {
    /// Current scroll position as positive numbers.
    pub(crate) fn scroll_position(&self) -> (f32, f32) {
        let offset = self.scroll_handle.offset();
        (
            (-offset.x).max(Pixels::ZERO).into(),
            (-offset.y).max(Pixels::ZERO).into(),
        )
    }

    /// Scrolls the document, clamped to the content.
    pub(crate) fn set_scroll_position(&self, x: f32, y: f32) {
        let layout = self.layout();
        let (vw, vh) = self.viewport_size();
        let x = x.clamp(0.0, (layout.content_w - vw).max(0.0));
        let y = y.clamp(0.0, (layout.content_h - vh).max(0.0));
        self.scroll_handle.set_offset(point(px(-x), px(-y)));
    }

    /// Updates the current page from the scroll position (continuous modes).
    pub(crate) fn sync_current_page_from_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.doc.is_none() || self.view_mode == ViewMode::SinglePage || self.pending_jump.is_some() {
            return;
        }
        let (_, scroll_y) = self.scroll_position();
        let (_, vh) = self.viewport_size();
        let layout = self.layout();
        let Some(page) = layout.page_at(scroll_y + vh * 0.3, self.current_page) else {
            return;
        };
        if page != self.current_page {
            self.current_page = page;
            self.sync_page_input(window, cx);
            self.reveal_thumbnail(page);
            self.save_soon(cx);
        }
    }

    pub(crate) fn jump_to_page(&mut self, page_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.page_count();
        if count == 0 {
            return;
        }
        let target = page_index.min(count - 1);
        self.current_page = target;

        if self.view_mode == ViewMode::SinglePage {
            self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
        } else if let Some(slot) = self.layout().slot(target).copied() {
            let (x, _) = self.scroll_position();
            self.set_scroll_position(x, slot.y - PAGE_GAP);
        }

        self.sync_page_input(window, cx);
        self.reveal_thumbnail(target);
        self.save_soon(cx);
        cx.notify();
    }

    /// Previous/next page (or spread, in two-page mode).
    pub(crate) fn change_page(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.page_count();
        if count == 0 {
            return;
        }
        let step = if self.view_mode == ViewMode::TwoPage { 2 } else { 1 };
        let base = if step == 2 {
            self.current_page - self.current_page % 2
        } else {
            self.current_page
        };
        let next = (base as isize + delta * step).clamp(0, count as isize - 1) as usize;
        self.jump_to_page(next, window, cx);
    }

    /// How far Space scrolls: what can be seen of the pages, less a few lines.
    pub(crate) fn screenful(&self) -> f32 {
        let (_, vh) = self.viewport_size();
        (vh - self.frame.controls_cover()).max(100.0) * 0.85
    }

    /// Scrolls by a number of pixels; in single-page mode, running off the
    /// end of a page moves to the next one.
    pub(crate) fn scroll_by(&mut self, dy: f32, window: &mut Window, cx: &mut Context<Self>) {
        if self.doc.is_none() {
            return;
        }
        let (x, y) = self.scroll_position();
        if self.view_mode == ViewMode::SinglePage {
            let layout = self.layout();
            let (_, vh) = self.viewport_size();
            let max_y = (layout.content_h - vh).max(0.0);
            if dy > 0.0 && y >= max_y - 1.0 {
                self.change_page(1, window, cx);
                return;
            }
            if dy < 0.0 && y <= 1.0 {
                if self.current_page > 0 {
                    self.change_page(-1, window, cx);
                    // Land at the bottom of the previous page.
                    self.set_scroll_position(x, f32::MAX);
                }
                return;
            }
        }
        self.set_scroll_position(x, y + dy);
        cx.notify();
    }

    /// Scrolls the thumbnail list just enough to show `page_index`.
    pub(crate) fn reveal_thumbnail(&mut self, page_index: usize) {
        let Some(doc) = &self.doc else {
            return;
        };
        if !self.sidebar_open || self.sidebar_tab != SidebarTab::Thumbnails {
            return;
        }
        let top = self.thumb_y_offset(page_index);
        let bottom = top + self.thumb_card_height(doc, page_index);
        let scroll: f32 = (-self.thumb_scroll_handle.offset().y).max(Pixels::ZERO).into();
        let vh: f32 = self.thumb_scroll_handle.bounds().size.height.into();
        if vh <= 0.0 {
            // The list hasn't been drawn yet: see `prepare_frame`.
            self.thumb_to_reveal = Some(page_index);
            return;
        }
        // Some of the pages beside it, to go on from.
        let margin = 24.0;
        let new_scroll = if top < scroll + margin {
            (top - margin).max(0.0)
        } else if bottom > scroll + vh - margin {
            bottom - vh + margin
        } else {
            return;
        };
        self.thumb_scroll_handle
            .set_offset(point(px(0.0), px(-new_scroll)));
    }

    /// Scrolls the outline to the section being read once that is another one,
    /// and leaves it where the reader puts it until then.
    pub(crate) fn follow_outline(&mut self, current: Option<usize>, count: usize, row: f32) {
        let view: f32 = self.outline_scroll_handle.bounds().size.height.into();
        if current == self.outline_shown || view <= 0.0 {
            return;
        }
        self.outline_shown = current;
        let Some(current) = current else { return };
        let (top, scroll) = (current as f32 * row, -f32::from(self.outline_scroll_handle.offset().y));
        // Two rows of what is before and after it.
        let to = if top < scroll + row * 2.0 {
            (top - row * 2.0).max(0.0)
        } else if top + row * 3.0 > scroll + view {
            (top + row * 3.0 - view).max(0.0)
        } else {
            return;
        };
        let to = to.min((count as f32 * row - view).max(0.0));
        self.outline_scroll_handle.set_offset(point(px(0.0), px(-to)));
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        // With nothing open there is nothing to list, so the sidebar stays hidden.
        if !self.has_document() {
            return;
        }
        self.sidebar_open = !self.sidebar_open;
        if self.sidebar_open {
            self.outline_shown = None;
            self.reveal_thumbnail(self.current_page);
        }
        self.save_soon(cx);
        cx.notify();
    }

    pub(crate) fn set_sidebar_tab(&mut self, tab: SidebarTab, cx: &mut Context<Self>) {
        self.sidebar_tab = tab;
        self.outline_shown = None;
        self.reveal_thumbnail(self.current_page);
        cx.notify();
    }

    pub(crate) fn resize_sidebar(&mut self, width: f32, cx: &mut Context<Self>) {
        let width = width.clamp(size::SIDEBAR_MIN_W, size::SIDEBAR_MAX_W);
        if (width - self.sidebar_width).abs() > 0.5 {
            self.sidebar_width = width;
            cx.notify();
        }
    }

    pub(crate) fn finish_sidebar_resize(&mut self, cx: &mut Context<Self>) {
        if self.resizing_sidebar {
            self.resizing_sidebar = false;
            self.reveal_thumbnail(self.current_page);
            self.save_soon(cx);
            cx.notify();
        }
    }

    /// Index of the outline entry for the current page (the last entry that
    /// starts at or before it).
    pub(crate) fn current_outline_index(&self) -> Option<usize> {
        let doc = self.doc.as_ref()?;
        doc.outline
            .as_ref()?
            .iter()
            .enumerate()
            .filter(|(_, item)| item.page_index.is_some_and(|p| p <= self.current_page))
            .max_by_key(|(i, item)| (item.page_index, *i))
            .map(|(i, _)| i)
    }
}
