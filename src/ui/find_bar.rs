//! The find bar, docked above the pages like Zed's buffer search: a toolbar
//! row with the query (match-case toggle inside it), the result count, the
//! previous/next buttons, and close on the far right.

use super::{
    theme::{color, size, space, text},
    widgets::icon_button,
};
use crate::viewer::PdfViewer;
use gpui_kit::{
    assets::IconName,
    component::{Disableable, Icon, Selectable, Sizable, input::Input},
    *,
};

pub fn render(viewer: &PdfViewer, cx: &mut Context<PdfViewer>) -> impl IntoElement {
    let status = viewer.search_status();
    let no_results = status.as_deref() == Some("No results");
    let has_results = !viewer.search_matches.is_empty();

    div()
        .id("find-bar")
        .flex_none()
        .h(px(size::FIND_BAR_H))
        .w_full()
        .flex()
        .items_center()
        .gap(px(space::BASE04))
        .px(px(space::BASE08))
        .bg(rgb(color::EDITOR))
        .border_b_1()
        .border_color(rgb(color::BORDER_VARIANT))
        // Keep clicks in the bar from reaching the page underneath.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div().flex_1().max_w(px(420.0)).min_w(px(160.0)).child(
                Input::new(&viewer.search_input)
                    .small()
                    .prefix(
                        Icon::new(IconName::Search)
                            .small()
                            .text_color(rgb(color::TEXT_PLACEHOLDER)),
                    )
                    .suffix(
                        icon_button("find-case", IconName::CaseSensitive, "Match case")
                            .xsmall()
                            .selected(viewer.search_match_case)
                            .on_click(cx.listener(|this, _, window, cx| this.toggle_match_case(window, cx))),
                    )
                    .cleanable(true)
                    .aria_label("Find in document"),
            ),
        )
        .child(
            icon_button("find-prev", IconName::ChevronUp, "Previous result (Shift+Enter)")
                .disabled(!has_results)
                .on_click(cx.listener(|this, _, window, cx| this.step_search(-1, window, cx))),
        )
        .child(
            icon_button("find-next", IconName::ChevronDown, "Next result (Enter)")
                .disabled(!has_results)
                .on_click(cx.listener(|this, _, window, cx| this.step_search(1, window, cx))),
        )
        .child(
            div()
                .pl(px(space::BASE04))
                .text_size(px(text::SMALL))
                .text_color(rgb(if no_results {
                    color::ERROR
                } else {
                    color::TEXT_MUTED
                }))
                .child(status.unwrap_or_default()),
        )
        .child(div().flex_1())
        .child(
            icon_button("find-close", IconName::X, "Close (Esc)")
                .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
        )
}
