//! Full-window layers: the welcome screen (no document), the drop target, and
//! modal dialogs (shortcuts, properties, password).

use super::{
    theme::{color, radius, space},
    widgets::{caption, icon_button, key_chip},
};
use crate::viewer::{
    Overlay, PdfViewer,
    keyboard::{SHORTCUTS, keys},
};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable,
        button::{Button, ButtonVariants},
        input::Input,
    },
    prelude::FluentBuilder,
    *,
};

impl PdfViewer {
    /// Shown in place of the document view when nothing is open.
    pub(crate) fn render_welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let recent: Vec<_> = self
            .settings
            .recent
            .iter()
            .filter(|p| p.exists())
            .take(6)
            .cloned()
            .collect();

        div()
            .flex_1()
            .h_full()
            .bg(rgb(color::CANVAS))
            .flex()
            .items_center()
            .justify_center()
            .p(px(space::XXL))
            .child(
                div()
                    .w(px(440.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space::LG))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(space::MD))
                            .p(px(space::XXL))
                            .rounded(px(radius::LG))
                            .border_2()
                            .border_dashed()
                            .border_color(rgb(color::CHROME_BORDER))
                            .child(img(crate::assets::LOGO_PATH).size(px(72.0)))
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(FontWeight::BOLD)
                                    .child("Quire"),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .text_color(rgb(color::TEXT_SECONDARY))
                                    .child("Open a PDF to start reading"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(color::TEXT_SECONDARY))
                                    .child("Drop a file anywhere in this window, or"),
                            )
                            .child(
                                Button::new("welcome-open")
                                    .primary()
                                    .large()
                                    .icon(Icon::new(IconName::FolderOpen))
                                    .label("Open PDF…")
                                    .tooltip(keys("Ctrl+O"))
                                    .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
                            ),
                    )
                    .when(!recent.is_empty(), |el| {
                        el.child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(div().px(px(space::SM)).pb(px(space::XS)).child(caption("Recent files")))
                                .children(recent.into_iter().enumerate().map(|(i, path)| {
                                    let name = path
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_default();
                                    let dir = path
                                        .parent()
                                        .map(|d| d.display().to_string())
                                        .unwrap_or_default();
                                    div()
                                        .id(("recent", i))
                                        .flex()
                                        .items_center()
                                        .gap(px(space::SM))
                                        .px(px(space::SM))
                                        .py(px(6.0))
                                        .rounded(px(radius::MD))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(rgb(color::SURFACE_HOVER)))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_path(path.clone(), None, window, cx)
                                        }))
                                        .child(
                                            Icon::new(IconName::FileText)
                                                .small()
                                                .text_color(rgb(color::TEXT_MUTED)),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .child(div().text_sm().truncate().child(name))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(rgb(color::TEXT_MUTED))
                                                        .truncate()
                                                        .child(dir),
                                                ),
                                        )
                                })),
                        )
                    }),
            )
    }

    pub(crate) fn render_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let overlay = self.overlay.clone()?;
        let (title, body): (&str, AnyElement) = match &overlay {
            Overlay::Shortcuts => ("Keyboard shortcuts", shortcuts_body().into_any_element()),
            Overlay::Properties(rows) => ("Document properties", properties_body(rows).into_any_element()),
            Overlay::Password { error, .. } => (
                "Password required",
                self.password_body(error.clone(), cx).into_any_element(),
            ),
        };
        Some(modal(title, body, cx).into_any_element())
    }

    fn password_body(&self, error: Option<String>, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(space::MD))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(color::TEXT_SECONDARY))
                    .child("This PDF is protected. Enter its password to open it."),
            )
            .child(Input::new(&self.password_input).mask_toggle())
            .when_some(error, |el, error| {
                el.child(div().text_sm().text_color(rgb(color::DANGER_TEXT)).child(error))
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(space::SM))
                    .child(
                        Button::new("password-cancel")
                            .ghost()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                    )
                    .child(
                        Button::new("password-open")
                            .primary()
                            .icon(Icon::new(IconName::Lock))
                            .label("Open")
                            .on_click(cx.listener(|this, _, window, cx| this.submit_password(window, cx))),
                    ),
            )
    }
}

fn modal(title: &str, body: AnyElement, cx: &mut Context<PdfViewer>) -> impl IntoElement {
    div()
        .id("modal-scrim")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(color::SCRIM))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
        )
        .child(
            div()
                .id("modal")
                .w(px(460.0))
                .max_h(relative(0.85))
                .flex()
                .flex_col()
                .rounded(px(radius::LG))
                .bg(rgb(color::ELEVATED))
                .border_1()
                .border_color(rgb(color::CHROME_BORDER))
                .shadow_xl()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pl(px(space::LG))
                        .pr(px(space::SM))
                        .py(px(space::SM))
                        .border_b_1()
                        .border_color(rgb(color::CHROME_BORDER))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
                        .child(
                            icon_button("modal-close", IconName::X, "Close (Esc)")
                                .small()
                                .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                        ),
                )
                .child(
                    div()
                        .id("modal-body")
                        .p(px(space::LG))
                        .overflow_y_scroll()
                        .child(body),
                ),
        )
}

fn shortcuts_body() -> impl IntoElement {
    div().flex().flex_col().gap(px(space::SM)).children(SHORTCUTS.iter().map(|(combo, action)| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(space::LG))
            .child(div().text_sm().text_color(rgb(color::TEXT_SECONDARY)).child(*action))
            .child(
                div()
                    .flex()
                    .gap(px(space::XS))
                    .children(keys(combo).split(" / ").map(key_chip)),
            )
    }))
}

fn properties_body(rows: &[(&'static str, String)]) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(space::SM))
        .children(rows.iter().map(|(label, value)| {
            div()
                .flex()
                .gap(px(space::LG))
                .child(
                    div()
                        .w(px(100.0))
                        .flex_none()
                        .text_sm()
                        .text_color(rgb(color::TEXT_MUTED))
                        .child(*label),
                )
                .child(div().flex_1().min_w_0().text_sm().child(value.clone()))
        }))
}
