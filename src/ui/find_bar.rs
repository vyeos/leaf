//! The floating find bar in the top-right of the document view.

use super::{
    theme::{color, radius, space},
    widgets::{divider, icon_button},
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
        .absolute()
        .top(px(space::SM))
        .right(px(space::LG + 8.0))
        .flex()
        .items_center()
        .gap(px(space::XS))
        .p(px(space::XS))
        .pl(px(space::SM))
        .rounded(px(radius::LG))
        .bg(rgb(color::ELEVATED))
        .border_1()
        .border_color(rgb(color::CHROME_BORDER))
        .shadow(super::theme::float_shadow())
        // Keep clicks in the bar from reaching the page underneath.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div().w(px(220.0)).child(
                Input::new(&viewer.search_input)
                    .small()
                    .prefix(Icon::new(IconName::Search).small().text_color(rgb(color::TEXT_MUTED)))
                    .cleanable(true)
                    .aria_label("Find in document"),
            ),
        )
        .child(
            div()
                .min_w(px(76.0))
                .text_xs()
                .text_color(rgb(if no_results {
                    color::DANGER_TEXT
                } else {
                    color::TEXT_SECONDARY
                }))
                .child(status.unwrap_or_default()),
        )
        .child(
            icon_button("find-case", IconName::CaseSensitive, "Match case")
                .small()
                .selected(viewer.search_match_case)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_match_case(window, cx))),
        )
        .child(divider())
        .child(
            icon_button("find-prev", IconName::ChevronUp, "Previous result (Shift+Enter)")
                .small()
                .disabled(!has_results)
                .on_click(cx.listener(|this, _, window, cx| this.step_search(-1, window, cx))),
        )
        .child(
            icon_button("find-next", IconName::ChevronDown, "Next result (Enter)")
                .small()
                .disabled(!has_results)
                .on_click(cx.listener(|this, _, window, cx| this.step_search(1, window, cx))),
        )
        .child(
            icon_button("find-close", IconName::X, "Close (Esc)")
                .small()
                .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
        )
}
