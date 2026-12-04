//! Dialogs over the whole window: the shortcuts list, document properties and
//! the password prompt. Each is an elevated panel over a scrim.

use gpui::{prelude::*, *};

use super::widgets::{ghost_button, icon_button, kbd, primary_button, tip};
use crate::theme;
use crate::viewer::{
    Overlay, PdfViewer,
    keyboard::{SHORTCUTS, keys},
};

/// Height of a row in a dialog.
const ROW_H: f32 = 28.0;

impl PdfViewer {
    pub(crate) fn render_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let overlay = self.overlay.clone()?;
        let (title, body): (&str, AnyElement) = match &overlay {
            Overlay::Shortcuts => ("Keyboard shortcuts", shortcuts_body().into_any_element()),
            Overlay::Properties(rows) => ("Document properties", properties_body(rows).into_any_element()),
            Overlay::Password { error, .. } => ("Password required", self.password_body(error.clone(), cx).into_any_element()),
        };
        Some(modal(title, body, cx).into_any_element())
    }

    fn password_body(&self, error: Option<String>, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().text_color(theme::text_muted()).child("This PDF is protected. Enter its password to open it."))
            .child(div().h(px(32.)).child(self.password_input.clone()))
            .when_some(error, |el, error| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_color(theme::accent())
                        .child(svg().path("icons/alert.svg").size(px(14.)).text_color(theme::accent()))
                        .child(error),
                )
            })
            .child(
                div()
                    .mt(px(6.))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        ghost_button("password-cancel", "Cancel", Some("Esc"))
                            .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                    )
                    .child(
                        primary_button("password-open", "lock", "Open", Some("Enter"))
                            .on_click(cx.listener(|this, _, window, cx| this.submit_password(window, cx))),
                    ),
            )
    }
}

/// A shortcut as keys; alternatives separated by " / " sit side by side.
fn shortcut(combo: &str) -> Div {
    let mut row = div().flex().items_center().gap(px(4.));
    for (n, alt) in combo.split(" / ").enumerate() {
        if n > 0 {
            row = row.child(div().text_size(px(12.)).text_color(theme::text_faint()).child("/"));
        }
        row = row.child(kbd(alt));
    }
    row
}

/// A dialog: an elevated panel with a title and close button, over a scrim.
fn modal(title: &str, body: AnyElement, cx: &mut Context<PdfViewer>) -> impl IntoElement {
    div()
        .id("modal-scrim")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme::scrim())
        .occlude()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_overlay(window, cx)))
        .child(
            div()
                .id("modal")
                .w(px(460.))
                .max_h(relative(0.85))
                .flex()
                .flex_col()
                .rounded(px(4.))
                .bg(theme::elevated())
                .border_1()
                .border_color(theme::border_strong())
                .shadow(theme::float_shadow())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
                        .child(
                            icon_button("modal-close", "close", false, true)
                                .tooltip(tip("Close", Some("Esc")))
                                .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                        ),
                )
                .child(div().id("modal-body").p(px(16.)).overflow_y_scroll().child(body)),
        )
}

fn shortcuts_body() -> impl IntoElement {
    div().flex().flex_col().children(SHORTCUTS.iter().map(|(combo, action)| {
        div()
            .h(px(ROW_H))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .child(div().text_color(theme::text_muted()).child(*action))
            .child(shortcut(&keys(combo)))
    }))
}

fn properties_body(rows: &[(&'static str, String)]) -> impl IntoElement {
    div().flex().flex_col().gap(px(8.)).children(rows.iter().map(|(name, value)| {
        div()
            .flex()
            .items_baseline()
            .gap(px(16.))
            .child(div().w(px(100.)).flex_none().text_size(px(12.)).text_color(theme::text_faint()).child(*name))
            .child(div().flex_1().min_w_0().child(value.clone()))
    }))
}
