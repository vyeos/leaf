//! The find bar: query, case sensitivity, result navigation.

use super::selection::merge_rects_into_lines;
use super::{PdfViewer, ViewMode};
use crate::pdf::search_document;
use crate::ui::input::{InputEvent, TextInput};
use gpui::*;
use std::time::Duration;

/// Wait this long after the last keystroke before searching.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(160);

impl PdfViewer {
    pub(crate) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = true;
        self.search_input.focus_handle(cx).focus(window);
        self.search_input.update(cx, |input, cx| input.select_all_text(cx));
        cx.notify();
    }

    pub(crate) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = false;
        self.focus_handle.focus(window);
        cx.notify();
    }

    pub(crate) fn toggle_match_case(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_match_case = !self.search_match_case;
        self.run_search();
        if let Some(first) = self.active_match {
            self.scroll_to_match(first, window, cx);
        }
        cx.notify();
    }

    pub(crate) fn on_search_input_event(
        &mut self,
        input: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Changed => {
                self.search_query = input.read(cx).text().to_string();
                self.search_pending = true;
                self._search_task = Some(cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(SEARCH_DEBOUNCE).await;
                    _ = this.update_in(cx, |viewer, window, cx| {
                        viewer.run_search();
                        if let Some(first) = viewer.active_match {
                            viewer.scroll_to_match(first, window, cx);
                        }
                        cx.notify();
                    });
                }));
            }
            InputEvent::Submit { back } => {
                self.step_search(if *back { -1 } else { 1 }, window, cx);
            }
            _ => {}
        }
    }

    /// Searches the whole document. The first result at or after the current
    /// page becomes active, so searching doesn't yank the reader backwards.
    pub(crate) fn run_search(&mut self) {
        self.search_pending = false;
        self.search_matches.clear();
        self.matches_per_page.clear();
        self.active_match = None;

        let Some(doc) = &self.doc else {
            return;
        };
        if self.search_query.trim().is_empty() {
            return;
        }

        self.search_matches = search_document(&doc.handle, &self.search_query, self.search_match_case);
        for m in &mut self.search_matches {
            m.rects = merge_rects_into_lines(m.rects.iter().copied());
        }
        for m in &self.search_matches {
            *self.matches_per_page.entry(m.page_index).or_default() += 1;
        }
        if !self.search_matches.is_empty() {
            let from_here = self
                .search_matches
                .iter()
                .position(|m| m.page_index >= self.current_page)
                .unwrap_or(0);
            self.active_match = Some(from_here);
        }
    }

    pub(crate) fn step_search(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_matches.is_empty() {
            return;
        }
        let len = self.search_matches.len() as isize;
        let current = self.active_match.unwrap_or(0) as isize;
        let next = (current + delta).rem_euclid(len) as usize;
        self.active_match = Some(next);
        self.scroll_to_match(next, window, cx);
    }

    fn scroll_to_match(&mut self, match_idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.search_matches.get(match_idx).cloned() else {
            return;
        };
        if m.page_index != self.current_page || self.view_mode == ViewMode::SinglePage {
            self.current_page = m.page_index;
            self.sync_page_input(window, cx);
            self.reveal_thumbnail(m.page_index);
        }
        let Some(rect) = m.rects.first().copied() else {
            return;
        };
        let Some(slot) = self.layout().slot(m.page_index).copied() else {
            return;
        };

        // Bring the match into view with some context above it, and scroll
        // sideways only if it is off-screen.
        let (sx, sy) = self.scroll_position();
        let (vw, vh) = self.viewport_size();
        let match_x = slot.x + rect.left * slot.w;
        let match_y = slot.y + rect.top * slot.h;
        let match_w = rect.width * slot.w;
        let match_h = rect.height * slot.h;

        // Clear of what floats over the pages, the find bar itself above all.
        let top = self.frame.find_cover() + 40.0;
        let bottom = vh - self.frame.controls_cover().max(40.0);
        let y = if match_y < sy + top || match_y + match_h > sy + bottom {
            match_y - (vh * 0.3).max(top)
        } else {
            sy
        };
        let x = if match_x < sx || match_x + match_w > sx + vw {
            match_x - vw * 0.3
        } else {
            sx
        };
        self.set_scroll_position(x, y);
        cx.notify();
    }

    /// "3 of 12", "No results", or nothing when the query is empty.
    pub(crate) fn search_status(&self) -> Option<String> {
        if self.search_query.trim().is_empty() {
            return None;
        }
        if self.search_pending {
            return Some("Searching…".into());
        }
        if self.search_matches.is_empty() {
            return Some("No results".into());
        }
        Some(format!(
            "{} of {}",
            self.active_match.unwrap_or(0) + 1,
            self.search_matches.len()
        ))
    }
}
