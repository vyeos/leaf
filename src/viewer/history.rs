//! Back and Forward: the places left by jumps, to return to. Scrolling and
//! turning pages one by one are not jumps.

use super::{PdfViewer, ViewMode, layout::PAGE_GAP};
use gpui::*;

/// Places remembered each way.
const PLACES_MAX: usize = 100;

/// Where in a document the view is, whatever the zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    page: usize,
    /// How far down the page the top of the view is, in heights of the page.
    /// Negative where the page starts below the top.
    down: f32,
}

impl Place {
    /// Near enough that going there would hardly show.
    fn like(&self, other: &Self) -> bool {
        self.page == other.page && (self.down - other.down).abs() < 0.03
    }
}

/// The places a tab has been.
#[derive(Default)]
pub struct History {
    back: Vec<Place>,
    forward: Vec<Place>,
    /// Where the find bar last went. Going from result to result is one jump,
    /// unless the reader has moved on from there.
    found: Option<Place>,
}

impl History {
    /// The reader jumped away from `from`.
    fn leave(&mut self, from: Place) {
        self.forward.clear();
        if self.back.last().is_none_or(|last| !last.like(&from)) {
            self.back.push(from);
        }
        if self.back.len() > PLACES_MAX {
            self.back.remove(0);
        }
    }

    /// The place to return to from `here`, one step back or forward.
    fn step(&mut self, here: Place, forward: bool) -> Option<Place> {
        let (from, to) = if forward { (&mut self.forward, &mut self.back) } else { (&mut self.back, &mut self.forward) };
        // Somewhere the reader is already is no step.
        let place = std::iter::from_fn(|| from.pop()).find(|place| !place.like(&here))?;
        to.push(here);
        Some(place)
    }
}

impl PdfViewer {
    fn here(&self) -> Option<Place> {
        let layout = self.layout();
        let slot = layout.slot(self.current_page)?;
        Some(Place { page: self.current_page, down: (self.scroll_position().1 - slot.y) / slot.h })
    }

    /// Makes a jump that Back returns from, if it leads anywhere else.
    fn jumping(&mut self, window: &mut Window, cx: &mut Context<Self>, jump: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>)) {
        let from = self.here();
        jump(self, window, cx);
        if let (Some(from), Some(to)) = (from, self.here())
            && !from.like(&to)
        {
            self.history.leave(from);
        }
    }

    /// Jumps to a page, as from the outline or the page box.
    pub(crate) fn go_to_page(&mut self, page: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.jumping(window, cx, |this, window, cx| this.jump_to_page(page, window, cx));
    }

    /// Jumps to a point `down` a page (0 to 1), as from a link.
    pub(crate) fn go_to_point(&mut self, page: usize, down: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.jumping(window, cx, |this, window, cx| {
            this.jump_to_page(page, window, cx);
            if let Some(slot) = this.layout().slot(this.current_page) {
                // Just below what floats over the pages.
                let above = this.frame.find_cover() + PAGE_GAP;
                let (x, y) = this.scroll_position();
                this.set_scroll_position(x, (slot.y + down * slot.h - above).max(y));
            }
        });
    }

    /// Runs what brings a find result into view.
    pub(crate) fn going_to_result(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        go: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        let still_there = self.history.found.zip(self.here()).is_some_and(|(found, here)| found.like(&here));
        if still_there {
            go(self, window, cx);
        } else {
            self.jumping(window, cx, go);
        }
        self.history.found = self.here();
    }

    pub(crate) fn can_step_history(&self, forward: bool) -> bool {
        !if forward { &self.history.forward } else { &self.history.back }.is_empty()
    }

    /// Back, or forward again.
    pub(crate) fn step_history(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = self.here().and_then(|here| self.history.step(here, forward)) else {
            return;
        };
        self.current_page = place.page;
        if let Some(slot) = self.layout().slot(place.page) {
            let x = if self.view_mode == ViewMode::SinglePage { 0. } else { self.scroll_position().0 };
            self.set_scroll_position(x, slot.y + place.down * slot.h);
        }
        self.sync_page_input(window, cx);
        self.reveal_thumbnail(place.page);
        self.save_soon(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{History, PLACES_MAX, Place};

    fn at(page: usize) -> Place {
        Place { page, down: 0. }
    }

    #[test]
    fn back_and_forward_again() {
        let mut h = History::default();
        h.leave(at(0));
        h.leave(at(10));
        // Read on for a page before going back.
        assert_eq!(h.step(at(21), false), Some(at(10)));
        assert_eq!(h.step(at(10), false), Some(at(0)));
        assert_eq!(h.step(at(0), false), None);
        assert_eq!(h.step(at(0), true), Some(at(10)));
        assert_eq!(h.step(at(10), true), Some(at(21)));
        assert_eq!(h.step(at(21), true), None);
    }

    #[test]
    fn a_new_jump_ends_forward() {
        let mut h = History::default();
        h.leave(at(0));
        h.step(at(5), false);
        h.leave(at(0));
        assert_eq!(h.step(at(9), true), None);
        assert_eq!(h.step(at(9), false), Some(at(0)));
    }

    #[test]
    fn places_alike_are_one() {
        let mut h = History::default();
        h.leave(at(3));
        h.leave(Place { page: 3, down: 0.01 });
        h.leave(Place { page: 3, down: 0.5 });
        assert_eq!(h.back.len(), 2);
        // Already there: the step before it.
        assert_eq!(h.step(Place { page: 3, down: 0.49 }, false), Some(at(3)));
        for page in 0..PLACES_MAX * 2 {
            h.leave(at(page));
        }
        assert_eq!(h.back.len(), PLACES_MAX);
    }
}
