//! Dialogs over the whole window: document properties, the password prompt,
//! and Settings, which the family draws itself.

use gpui::{prelude::*, *};

use super::input::text_field;
use crate::family::kit::{Kind, button, card, dialog, dialog_layer, dialog_title, hint, icon, mono, one_line};
use crate::theme::{self, fs};
use crate::viewer::{Overlay, PdfViewer, keys::keys};

impl PdfViewer {
    pub(crate) fn render_overlay(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let card = match self.overlay.as_ref()? {
            Overlay::Settings => return Some(self.family.clone().into_any_element()),
            #[cfg(target_os = "linux")]
            Overlay::Print => self.render_print_dialog(window, cx)?,
            Overlay::Properties(cards) => self.render_properties(cards, cx),
            Overlay::Password { path, error } => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.render_password(name, error.clone(), window, cx)
            }
        };
        let layer = dialog_layer("dialog-layer", card)
            .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx)));
        Some(layer.into_any_element())
    }

    fn render_password(
        &self,
        name: String,
        error: Option<String>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        dialog("password", 400.)
            .child(
                div()
                    .child(dialog_title("This PDF is locked"))
                    .child(mono(12.).mt(px(3.)).line_height(fs(18.)).text_color(theme::text_muted()).child(one_line(name))),
            )
            .child(text_field(&self.password_input, window, cx).mt(px(6.)))
            .children(error.map(error_line))
            .child(
                buttons()
                    .child(
                        button("password-cancel", "Cancel", Kind::Plain, true)
                            .child(hint("Esc", Kind::Plain))
                            .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                    )
                    .child(
                        button("password-open", "Open", Kind::Primary, true)
                            .child(hint(&keys("Enter"), Kind::Primary))
                            .on_click(cx.listener(|this, _, window, cx| this.submit_password(window, cx))),
                    ),
            )
    }

    /// The file on one card, what the document says about itself on another.
    fn render_properties(&self, cards: &[Vec<(&'static str, String)>; 2], cx: &mut Context<Self>) -> Stateful<Div> {
        let row = |(name, value): &(&'static str, String)| {
            div()
                .flex_none()
                .py(px(5.))
                .flex()
                .items_start()
                .gap(px(14.))
                .line_height(fs(18.))
                .child(div().flex_none().w(fs(84.)).text_color(theme::text_faint()).child(*name))
                .child(div().flex_1().min_w_0().child(value.clone()))
        };
        let cards = cards.iter().filter(|rows| !rows.is_empty());
        let cards: Vec<_> = cards.map(|rows| card().flex_none().children(rows.iter().map(row))).collect();
        dialog("properties", 460.)
            .child(dialog_title("Document properties"))
            .child(
                div()
                    .id("properties-rows")
                    .mt(px(4.))
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .children(cards),
            )
            .child(
                buttons().child(
                    button("properties-close", "Close", Kind::Plain, true)
                        .child(hint("Esc", Kind::Plain))
                        .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                ),
            )
    }
}

/// What is wrong with what was typed.
pub(super) fn error_line(error: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(fs(12.5))
        .text_color(theme::danger())
        .child(icon("alert", 14., theme::danger()))
        .child(error)
}

/// A dialog's buttons, at its right.
pub(super) fn buttons() -> Div {
    div().flex_none().mt(px(8.)).flex().justify_end().gap(px(8.))
}
