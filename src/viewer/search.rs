//! The find bar: the query, case sensitivity, and going from result to result.
//!
//! The engine reads the document's text once, from the current page on, when
//! the find bar opens ([`TextIndex`]). Searching it happens on another thread
//! and takes milliseconds, so it starts anew with every key press, and results
//! show while the rest of a long document is still being read.

use super::{Layout, PdfViewer, ViewMode, selection::merge_into_lines};
use crate::pdf::{CharRange, NormRect, Query, TextIndex, engine};
use crate::ui::input::{InputEvent, TextInput};
use gpui::*;
use std::{sync::Arc, time::Duration};

/// How long after the find bar closes the document's text is kept, to find
/// something else in without reading it again.
const TEXT_KEPT_FOR: Duration = Duration::from_secs(60);

/// The results for the current query, as they come in.
#[derive(Default)]
pub struct Search {
    query: Option<Arc<Query>>,
    /// By page; `None` where the text hasn't been searched yet.
    pages: Vec<Option<Box<[CharRange]>>>,
    /// How many characters each page searched has: about where on it a result
    /// is, before the characters' own places are here.
    lengths: Vec<u32>,
    /// The result stepped to: its page, and which on that page.
    active: Option<(usize, usize)>,
    /// A result to scroll to once its page's characters are here.
    pub target: Option<(usize, usize)>,
    /// The first result at or after this page becomes active, so searching
    /// doesn't yank the reader backwards.
    origin: usize,
    /// A search of the text read so far is under way; dropped, it ends.
    task: Option<Task<()>>,
}

impl Search {
    pub fn count_on(&self, page: usize) -> usize {
        self.pages.get(page).and_then(Option::as_ref).map_or(0, |m| m.len())
    }

    pub fn total(&self) -> usize {
        self.pages.iter().flatten().map(|m| m.len()).sum()
    }

    /// Looking, with more to come.
    pub fn busy(&self) -> bool {
        self.query.is_some() && self.pages.iter().any(Option::is_none)
    }

    /// The active result's number, from 1.
    fn rank(&self) -> Option<usize> {
        let (page, k) = self.active?;
        Some((0..page).map(|p| self.count_on(p)).sum::<usize>() + k + 1)
    }

    /// The first result from the origin on and around, unless pages before it
    /// are still to be searched.
    fn first(&self) -> Option<(usize, usize)> {
        let n = self.pages.len();
        let origin = self.origin.min(n);
        for page in (origin..n).chain(0..origin) {
            match &self.pages[page] {
                None => return None,
                Some(found) if !found.is_empty() => return Some((page, 0)),
                Some(_) => {}
            }
        }
        None
    }

    /// The result after (or before) the active one, around the ends.
    fn step(&self, back: bool) -> Option<(usize, usize)> {
        let (page, k) = self.active?;
        if back && k > 0 {
            return Some((page, k - 1));
        }
        if !back && k + 1 < self.count_on(page) {
            return Some((page, k + 1));
        }
        let n = self.pages.len();
        let next = (1..=n)
            .map(|d| if back { (page + n - d) % n } else { (page + d) % n })
            .find(|&p| self.count_on(p) > 0)?;
        Some((next, if back { self.count_on(next) - 1 } else { 0 }))
    }
}

impl PdfViewer {
    pub(crate) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = std::mem::replace(&mut self.search_open, true);
        self.search_input.focus_handle(cx).focus(window, cx);
        self.search_input.update(cx, |input, cx| input.select_all_text(cx));
        if !was_open {
            self.search.origin = self.current_page;
            self._forget_text = None;
            self.read_text();
            // The query may be left from another document.
            if self.search.query.is_none() {
                self.run_search(window, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = false;
        self.search.target = None;
        if let Some(doc) = &self.doc {
            engine().stop_reading(&doc.handle);
        }
        self._forget_text = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TEXT_KEPT_FOR).await;
            // The results stay.
            _ = this.update(cx, |this, _| this.doc.as_mut().map(|doc| doc.text = None));
        }));
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn toggle_match_case(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_match_case = !self.search_match_case;
        self.run_search(window, cx);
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
                // Typing on keeps looking from where it began, unless the reader
                // has gone elsewhere since.
                let moved = self.search.active.is_none_or(|(page, _)| page.abs_diff(self.current_page) > 1);
                if self.search_query.trim().is_empty() || moved {
                    self.search.origin = self.current_page;
                }
                self.search_query = input.read(cx).text().to_string();
                self.run_search(window, cx);
            }
            InputEvent::Submit { back } => self.step_search(*back, window, cx),
            _ => {}
        }
    }

    /// Has the engine read whatever text of the document it hasn't yet.
    fn read_text(&mut self) {
        let Some(doc) = &mut self.doc else { return };
        let count = doc.page_sizes.len();
        let index = doc.text.get_or_insert_with(|| Arc::new(TextIndex::new(count)));
        engine().read_text(&doc.handle, index, self.search.origin, &self.signal);
    }

    /// The document changed: searches it if the find bar is open, or forgets
    /// the results.
    pub(crate) fn search_other_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = Search { origin: self.current_page, ..Search::default() };
        if self.search_open && self.has_document() {
            self.read_text();
            self.run_search(window, cx);
        }
    }

    /// Searches anew, with the query and the document as they are now.
    fn run_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let origin = self.search.origin;
        let query = Query::new(&self.search_query, self.search_match_case).map(Arc::new);
        let pages = vec![None; self.page_count()];
        let lengths = vec![0; pages.len()];
        self.search = Search { query, pages, lengths, origin, ..Search::default() };
        self.search_more(window, cx);
        cx.notify();
    }

    /// Searches the pages read since the last time, off the UI thread.
    pub(crate) fn search_more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.task.is_some() {
            return;
        }
        let (Some(query), Some(index)) = (&self.search.query, self.doc.as_ref().and_then(|d| d.text.as_ref())) else {
            return;
        };
        let pages = index.unseen(|page| self.search.pages[page].is_some());
        if pages.is_empty() {
            return;
        }
        let query = Arc::clone(query);
        self.search.task = Some(cx.spawn_in(window, async move |this, cx| {
            let found = cx.background_executor().spawn(async move {
                let mut scratch = String::new();
                pages
                    .into_iter()
                    .map(|(page, text)| {
                        let found = query.find_in(&text, &mut scratch).into_boxed_slice();
                        let length = if found.is_empty() { 0 } else { text.chars().count() as u32 };
                        (page, found, length)
                    })
                    .collect::<Vec<_>>()
            });
            let found = found.await;
            _ = this.update_in(cx, |viewer, window, cx| viewer.add_results(found, window, cx));
        }));
    }

    fn add_results(&mut self, found: Vec<(usize, Box<[CharRange]>, u32)>, window: &mut Window, cx: &mut Context<Self>) {
        // It is this task that is running: let it finish rather than drop it.
        if let Some(task) = self.search.task.take() {
            task.detach();
        }
        for (page, matches, length) in found {
            self.search.pages[page] = Some(matches);
            self.search.lengths[page] = length;
        }
        if self.search.active.is_none()
            && let Some(first) = self.search.first()
        {
            self.go_to_result(first, window, cx);
        }
        // More may have been read meanwhile.
        self.search_more(window, cx);
        cx.notify();
    }

    pub(crate) fn step_search(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.search.step(back) {
            self.search.origin = next.0;
            self.go_to_result(next, window, cx);
        }
    }

    fn go_to_result(&mut self, result: (usize, usize), window: &mut Window, cx: &mut Context<Self>) {
        self.search.active = Some(result);
        self.search.target = Some(result);
        self.scroll_to_target(window, cx);
        cx.notify();
    }

    /// Where a result is on its page, one box a line. Empty until the page's
    /// characters are here.
    fn result_rects(&self, page: usize, k: usize) -> Vec<NormRect> {
        let chars = self.cache.chars.get(&page);
        let found = self.search.pages.get(page).and_then(Option::as_ref).and_then(|m| m.get(k));
        let (Some(chars), Some(found)) = (chars, found) else { return Vec::new() };
        merge_into_lines(chars.get(found.range()).unwrap_or_default())
    }

    /// The results on a page, and whether each is the active one.
    pub(crate) fn results_on(&self, page: usize) -> Vec<(NormRect, bool)> {
        if !self.search_open {
            return Vec::new();
        }
        (0..self.search.count_on(page))
            .flat_map(|k| {
                let active = self.search.active == Some((page, k));
                self.result_rects(page, k).into_iter().map(move |r| (r, active))
            })
            .collect()
    }

    /// How far down the pages each result is, and whether it is the active one,
    /// for the marks on the scroll bar. Exact on the pages whose characters are
    /// here, and as far down as its share of the text on the others.
    pub(crate) fn result_heights<'a>(&'a self, layout: &'a Layout) -> impl Iterator<Item = (f32, bool)> + 'a {
        layout.slots.iter().flat_map(move |slot| {
            let page = slot.index;
            let found = self.search.pages.get(page).and_then(Option::as_ref).map_or(&[][..], |m| m);
            let length = self.search.lengths.get(page).copied().unwrap_or(0).max(1) as f32;
            let chars = self.cache.chars.get(&page);
            found.iter().enumerate().map(move |(k, range)| {
                let exact = chars.and_then(|c| c.get(range.range())?.iter().map(|c| c.rect).find(|r| r.height > 0.));
                let down = exact.map_or(range.start as f32 / length, |r| r.top + r.height / 2.);
                (slot.y + down * slot.h, self.search.active == Some((page, k)))
            })
        })
    }

    /// Brings the result stepped to into view, if its place is known yet. The
    /// plan asks for its page's characters, which lead back here.
    pub(crate) fn scroll_to_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((page, k)) = self.search.target else { return };
        if !self.cache.chars.contains_key(&page) {
            return;
        }
        self.search.target = None;
        self.going_to_result(window, cx, |this, window, cx| this.scroll_to_result(page, k, window, cx));
    }

    fn scroll_to_result(&mut self, page: usize, k: usize, window: &mut Window, cx: &mut Context<Self>) {
        if page != self.current_page || self.view_mode == ViewMode::SinglePage {
            self.current_page = page;
            self.sync_page_input(window, cx);
            self.reveal_thumbnail(page);
        }
        let rect = self.result_rects(page, k).first().copied().unwrap_or_default();
        let Some(slot) = self.layout().slot(page).copied() else { return };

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

    /// "3 of 12" ("3 of 12+" while there may be more), "No results", or
    /// nothing when the query is empty.
    pub(crate) fn search_status(&self) -> Option<String> {
        self.search.query.as_ref()?;
        let busy = self.search.busy();
        match self.search.rank() {
            Some(rank) => Some(format!("{rank} of {}{}", self.search.total(), if busy { "+" } else { "" })),
            None if busy => Some("Searching…".into()),
            None => Some("No results".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CharRange, Search};

    /// Results on each page; `None` where not searched yet.
    fn search(origin: usize, counts: &[Option<u32>]) -> Search {
        let matches = |n: u32| (0..n).map(|start| CharRange { start, len: 1 }).collect();
        Search { pages: counts.iter().map(|c| c.map(matches)).collect(), origin, ..Search::default() }
    }

    #[test]
    fn starts_from_the_page_being_read() {
        assert_eq!(search(2, &[Some(1), Some(0), Some(0), Some(2)]).first(), Some((3, 0)));
        assert_eq!(search(2, &[Some(1), Some(0), Some(0), Some(0)]).first(), Some((0, 0)));
        // Page 2 isn't searched yet, and may come first.
        assert_eq!(search(2, &[Some(1), Some(0), None, Some(2)]).first(), None);
        assert_eq!(search(0, &[]).first(), None);
    }

    #[test]
    fn steps_around_the_ends() {
        let mut s = search(0, &[Some(2), Some(0), Some(1)]);
        let mut seen = Vec::new();
        s.active = Some((0, 0));
        for _ in 0..3 {
            seen.push((s.active.unwrap(), s.rank().unwrap()));
            s.active = s.step(false);
        }
        assert_eq!(seen, [((0, 0), 1), ((0, 1), 2), ((2, 0), 3)]);
        assert_eq!(s.active, Some((0, 0)));
        assert_eq!(s.step(true), Some((2, 0)));
        // A single result leads back to itself.
        let mut s = search(0, &[Some(0), Some(1)]);
        s.active = Some((1, 0));
        assert_eq!((s.step(false), s.step(true)), (Some((1, 0)), Some((1, 0))));
    }
}
