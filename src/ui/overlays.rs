//! Dialogs over the whole window: document properties, the password prompt,
//! and Settings, which the family draws itself.

use gpui::{prelude::*, *};

use super::input::text_field;
use crate::family::kit::{Kind, button, dialog, dialog_layer, dialog_title, hint, icon};
use crate::theme::{self, fs};
use crate::viewer::{Overlay, PdfViewer, keys::keys};

impl PdfViewer {
    pub(crate) fn render_overlay(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let card = match self.overlay.as_ref()? {
            Overlay::Settings => return Some(self.family.clone().into_any_element()),
            #[cfg(target_os = "linux")]
            Overlay::Print => self.render_print_dialog(window, cx)?,
            Overlay::Properties(rows) => self.render_properties(rows, cx),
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
            .child(dialog_title("Password required"))
            .child(
                div()
                    .line_height(fs(20.))
                    .text_color(theme::text_muted())
                    .child(format!("{name} is protected. Enter its password to open it.")),
            )
            .child(text_field(&self.password_input, window, cx).mt(px(4.)))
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

    fn render_properties(&self, rows: &[(&'static str, String)], cx: &mut Context<Self>) -> Stateful<Div> {
        dialog("properties", 460.)
            .child(dialog_title("Document properties"))
            .child(
                div().id("properties-rows").min_h_0().overflow_y_scroll().flex().flex_col().children(
                    rows.iter().enumerate().map(|(i, (name, value))| {
                        div()
                            .flex_none()
                            .py(px(7.))
                            .flex()
                            .items_start()
                            .gap(px(14.))
                            .line_height(fs(18.))
                            .when(i > 0, |d| d.border_t_1().border_color(theme::border()))
                            .child(div().flex_none().w(fs(96.)).text_color(theme::text_faint()).child(*name))
                            .child(div().flex_1().min_w_0().child(value.clone()))
                    }),
                ),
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
