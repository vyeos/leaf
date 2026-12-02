//! The bottom bar: persistent facts (page, zoom, layout, selection) on the
//! left, the shortcuts cheat-sheet on the right. Events go to toasts instead.

use super::theme::{color, size, space};
use crate::viewer::{Overlay, PdfViewer, ZoomMode};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable,
        button::{Button, ButtonVariants},
    },
    *,
};

impl PdfViewer {
    pub(crate) fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut facts: Vec<String> = Vec::new();
        if self.has_document() {
            facts.push(format!("Page {} of {}", self.current_page + 1, self.page_count()));
            let zoom = format!("{:.0}%", self.zoom * 100.0);
            facts.push(match self.zoom_mode {
                ZoomMode::Custom(_) => zoom,
                mode => format!("{zoom} · {}", mode.label()),
            });
            facts.push(self.view_mode.label().to_string());
            if let Some(text) = self.selected_text() {
                facts.push(format!("{} characters selected", text.chars().count()));
            }
        } else {
            facts.push("No document open".into());
        }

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
            .child(
                div().flex().items_center().gap(px(space::SM)).children(
                    facts.into_iter().enumerate().flat_map(|(i, fact)| {
                        let sep = (i > 0).then(|| div().text_color(rgb(color::TEXT_MUTED)).child("·"));
                        sep.into_iter()
                            .map(IntoElement::into_any_element)
                            .chain(std::iter::once(div().child(fact).into_any_element()))
                    }),
                ),
            )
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
