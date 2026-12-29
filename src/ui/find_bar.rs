//! The find bar: the query and the result count, match case, previous and next,
//! and close. An island at the top right of the pages, which is the field itself;
//! with one bar, a row above them with the field in it.

use gpui::{prelude::*, *};

use super::input::field_around;
use crate::family::kit::{self, ISLAND_GAP, TITLEBAR_H, chip, icon, icon_button, mono, tip};
use crate::theme::{self, size};
use crate::viewer::PdfViewer;
use crate::viewer::keys::keys;

/// Wide enough for a few words and "12 of 340".
const ISLAND_W: f32 = 400.;
const FIELD_W: f32 = 420.;

impl PdfViewer {
    /// Over the pages: the island, or the row while full screen has no room
    /// of its own for it. `None` when it is closed or [`Self::render_find_row`]
    /// draws it.
    pub(crate) fn render_find_over(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let frame = self.frame;
        if !frame.find || !(frame.islands || frame.fullscreen) {
            return None;
        }
        if !frame.islands {
            let row = self.render_find_row(window, cx).absolute().top(px(TITLEBAR_H)).left_0().right_0();
            return Some(row.occlude().bg(theme::elevated()).into_any_element());
        }
        let island = kit::island()
            .absolute()
            .top(px(frame.find_top()))
            .right(px(ISLAND_GAP))
            .w(px(ISLAND_W.min(frame.page_area().0 - ISLAND_GAP * 2.)))
            // The outline of what is typed into goes around all of it.
            .when(self.search_input.read(cx).is_focused(window), |d| d.border_color(theme::accent()))
            .child(self.render_find_controls(window, cx).w_full());
        Some(island.into_any_element())
    }

    /// The row above the pages, with one bar.
    pub(crate) fn render_find_row(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        div()
            .flex_none()
            .h(px(size::HEADER_H))
            .px(px(8.))
            .flex()
            .items_center()
            .child(self.render_find_controls(window, cx).w_full())
    }

    fn render_find_controls(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let status = self.search_status();
        let no_results = status.as_deref() == Some("No results");
        let has_results = self.search.total() > 0;

        kit::group()
            .child(
                field_around(&self.search_input, window, cx)
                    .min_w_0()
                    .map(|d| match self.frame.islands {
                        true => d.flex_1().px(px(7.)).bg(transparent_black()).border_color(transparent_black()),
                        false => d.flex_shrink(1.).w(px(FIELD_W)),
                    })
                    .mr(px(4.))
                    .gap(px(8.))
                    .child(icon("search", 14., theme::text_faint()))
                    .child(div().flex_1().min_w_0().h_full().child(self.search_input.clone()))
                    .children(status.map(|status| {
                        mono(11.)
                            .flex_none()
                            .whitespace_nowrap()
                            .text_color(if no_results { theme::danger() } else { theme::text_faint() })
                            .child(status)
                    })),
            )
            .child(
                chip("find-case", "Aa", self.search_match_case)
                    .tooltip(tip("Match case", None))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_match_case(window, cx))),
            )
            .child(
                icon_button("find-prev", "up", false, has_results)
                    .tooltip(tip("Previous result", Some(&keys("Shift Enter"))))
                    .on_click(cx.listener(|this, _, window, cx| this.step_search(true, window, cx))),
            )
            .child(
                icon_button("find-next", "down", false, has_results)
                    .tooltip(tip("Next result", Some(&keys("Enter"))))
                    .on_click(cx.listener(|this, _, window, cx| this.step_search(false, window, cx))),
            )
            // In a row wider than the field gets, close stays at the far end.
            .when(!self.frame.islands, |d| d.child(div().flex_1()))
            .child(
                icon_button("find-close", "close", false, true)
                    .tooltip(tip("Close", Some("Esc")))
                    .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
            )
    }
}
