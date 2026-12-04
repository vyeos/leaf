//! The keyboard shortcuts panel ("?"), docked to the right over the content
//! area, like Glint's. A click outside it, Esc, "?" or F1 closes it.

use gpui::{prelude::*, *};

use super::widgets::{icon_button, kbd, label, tip};
use crate::theme;
use crate::viewer::PdfViewer;
use crate::viewer::keyboard::{SHORTCUTS, keys};

impl PdfViewer {
    pub(crate) fn render_help(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("help-scrim")
            .absolute()
            .inset_0()
            .bg(theme::scrim())
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| this.toggle_shortcuts(cx)))
            .child(
                div()
                    .id("help-panel")
                    .absolute()
                    .top(px(16.))
                    .bottom(px(16.))
                    .right(px(16.))
                    .w(px(360.))
                    .flex()
                    .flex_col()
                    .bg(theme::elevated())
                    .border_1()
                    .border_color(theme::border_strong())
                    .rounded(px(4.))
                    .shadow(theme::float_shadow())
                    .overflow_y_scroll()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_between()
                            .pl(px(16.))
                            .pr(px(8.))
                            .h(px(44.))
                            .border_b_1()
                            .border_color(theme::border())
                            .child(div().font_weight(FontWeight::SEMIBOLD).child("Keyboard shortcuts"))
                            .child(
                                icon_button("help-close", "close", false, true)
                                    .tooltip(tip("Close", Some("Esc")))
                                    .on_click(cx.listener(|this, _, _, cx| this.toggle_shortcuts(cx))),
                            ),
                    )
                    .children(SHORTCUTS.iter().map(|(group, rows)| {
                        div()
                            .flex_none()
                            .px(px(16.))
                            .py(px(12.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(label(group).text_color(theme::text_faint()))
                            .children(rows.iter().map(|(combo, what)| {
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(16.))
                                    .child(div().min_w_0().truncate().text_color(theme::text_muted()).child(*what))
                                    .child(kbd(&keys(combo)))
                            }))
                    })),
            )
    }
}
