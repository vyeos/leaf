//! The find bar, docked above the pages: the query, a match-case chip, the
//! result count, previous / next, and close on the far right.

use gpui::{prelude::*, *};

use super::widgets::{chip, icon_button, tip};
use crate::theme::{self, MONO_FONT, size};
use crate::viewer::PdfViewer;
use crate::viewer::keyboard::keys;

pub fn render(viewer: &PdfViewer, cx: &mut Context<PdfViewer>) -> impl IntoElement {
    let status = viewer.search_status();
    let no_results = status.as_deref() == Some("No results");
    let has_results = !viewer.search_matches.is_empty();

    div()
        .id("find-bar")
        .flex_none()
        .h(px(size::HEADER_H))
        .w_full()
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(8.))
        .bg(theme::chrome())
        .border_b_1()
        .border_color(theme::border())
        // Keep clicks in the bar from reaching the page underneath.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(svg().flex_none().path("icons/search.svg").size(px(16.)).mx(px(4.)).text_color(theme::text_faint()))
        .child(div().flex_1().max_w(px(380.)).min_w(px(160.)).h(px(26.)).child(viewer.search_input.clone()))
        .child(
            chip("find-case", "Aa", viewer.search_match_case)
                .tooltip(tip("Match case", None))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_match_case(window, cx))),
        )
        .child(
            icon_button("find-prev", "up", false, has_results)
                .tooltip(tip("Previous result", Some(&keys("Shift Enter"))))
                .on_click(cx.listener(|this, _, window, cx| this.step_search(-1, window, cx))),
        )
        .child(
            icon_button("find-next", "down", false, has_results)
                .tooltip(tip("Next result", Some(&keys("Enter"))))
                .on_click(cx.listener(|this, _, window, cx| this.step_search(1, window, cx))),
        )
        .child(
            div()
                .pl(px(4.))
                .font_family(MONO_FONT)
                .text_size(px(12.))
                .text_color(if no_results { theme::accent() } else { theme::text_muted() })
                .child(status.unwrap_or_default()),
        )
        .child(div().flex_1())
        .child(
            icon_button("find-close", "close", false, true)
                .tooltip(tip("Close", Some("Esc")))
                .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
        )
}
