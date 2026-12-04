//! The bottom bar: where the open file lives and how much text is selected on
//! the left, the shortcuts list on the right.

use gpui::{prelude::*, *};

use super::widgets::{icon_button, tip};
use crate::theme::{self, size};
use crate::viewer::{Overlay, PdfViewer};

impl PdfViewer {
    pub(crate) fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // Page, zoom and layout are already on the toolbar; this bar only
        // carries what the toolbar doesn't show.
        let location = match &self.doc {
            Some(doc) => doc.path.parent().map(|d| d.display().to_string()).unwrap_or_default(),
            None => "No document open".into(),
        };
        let selection = self.selected_text().map(|text| format!("{} characters selected", text.chars().count()));

        div()
            .h(px(size::STATUS_H))
            .w_full()
            .flex_none()
            .px(px(4.))
            .flex()
            .items_center()
            .justify_between()
            .bg(theme::chrome())
            .border_t_1()
            .border_color(theme::border())
            .text_size(px(12.))
            .text_color(theme::text_muted())
            .gap(px(16.))
            .child(div().flex_1().min_w_0().pl(px(4.)).truncate().text_color(theme::text_faint()).child(location))
            .when_some(selection, |el, s| el.child(div().flex_none().child(s)))
            .child(
                icon_button("shortcuts", "keyboard", false, true)
                    .size(px(24.))
                    .tooltip(tip("Keyboard shortcuts", Some("F1")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.overlay = Some(Overlay::Shortcuts);
                        cx.notify();
                    })),
            )
    }
}
