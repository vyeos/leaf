//! The bottom bar: where the open file lives and how much text is selected on
//! the left, the shortcuts cheat-sheet on the right. Events go to toasts.

use super::theme::{color, size, space};
use crate::viewer::{Overlay, PdfViewer};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable,
        button::{Button, ButtonVariants},
    },
    prelude::FluentBuilder,
    *,
};

impl PdfViewer {
    pub(crate) fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // Page, zoom and layout are already on the toolbar; this bar only
        // carries what the toolbar doesn't show.
        let location = match &self.doc {
            Some(doc) => doc
                .path
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default(),
            None => "No document open".into(),
        };
        let selection = self
            .selected_text()
            .map(|text| format!("{} characters selected", text.chars().count()));

        div()
            .h(px(size::STATUS_H))
            .w_full()
            .flex_none()
            .px(px(space::MD))
            .flex()
            .items_center()
            .justify_between()
            .bg(rgb(color::CHROME))
            .border_t_1()
            .border_color(rgb(color::CHROME_BORDER))
            .text_xs()
            .text_color(rgb(color::TEXT_SECONDARY))
            .gap(px(space::LG))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(color::TEXT_MUTED))
                    .child(location),
            )
            .when_some(selection, |el, s| el.child(div().flex_none().child(s)))
            .child(
                Button::new("shortcuts")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::Keyboard))
                    .label("Shortcuts")
                    .tooltip("Keyboard shortcuts (F1)")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.overlay = Some(Overlay::Shortcuts);
                        cx.notify();
                    })),
            )
    }
}
