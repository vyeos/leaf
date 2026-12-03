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

        // Two columns, left-aligned: what to do on the left, where you were on
        // the right. They wrap into one column when the window is narrow.
        let column = || div().flex_1().flex_basis(px(280.0)).min_w(px(240.0)).flex().flex_col();

        let intro = column()
            .gap(px(space::LG))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .child(img(crate::assets::LOGO_PATH).size(px(28.0)))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(color::TEXT_SECONDARY))
                            .child("Quire"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::SM))
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(relative(1.15))
                            .child("Open a PDF to start reading"),
                    )
                    .child(
                        div()
                            .max_w(px(400.0))
                            .text_sm()
                            .line_height(relative(1.5))
                            .text_color(rgb(color::TEXT_SECONDARY))
                            .child("Drop a file anywhere in this window, or pick one from disk."),
                    ),
            )
            .child(
                div()
                    .pt(px(space::XS))
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .child(
                        Button::new("welcome-open")
                            .primary()
                            .large()
                            .icon(Icon::new(IconName::FolderOpen))
                            .label("Open PDF…")
                            .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(space::XS))
                            .children(keys("Ctrl+O").split('+').map(|k| key_chip(k).text_color(rgb(color::TEXT_SECONDARY)))),
                    ),
            );

        let recents = column()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pb(px(space::SM))
                    .border_b_1()
                    .border_color(rgb(color::CHROME_BORDER))
                    .child(caption("Recent"))
                    .when(!recent.is_empty(), |el| {
                        el.child(caption(format!("{}", recent.len())))
                    }),
            )
            .when(recent.is_empty(), |el| {
                el.child(
                    div()
                        .mt(px(space::MD))
                        .flex()
                        .items_start()
                        .gap(px(space::MD))
                        .p(px(space::LG))
                        .rounded(px(radius::LG))
                        .bg(rgb(color::SURFACE))
                        .child(
                            Icon::new(IconName::FileText)
                                .text_color(rgb(color::TEXT_MUTED)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(div().text_sm().child("Nothing here yet"))
                                .child(
                                    div()
                                        .text_xs()
                                        .line_height(relative(1.5))
                                        .text_color(rgb(color::TEXT_MUTED))
                                        .child("Files you open appear here, so you can pick up where you left off."),
                                ),
                        ),
                )
            })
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
                    .gap(px(space::MD))
                    .px(px(space::SM))
                    .py(px(space::SM))
                    .mx(px(-space::SM))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(color::SURFACE_HOVER)))
                    .active(|s| s.bg(rgb(color::SURFACE_ACTIVE)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_path(path.clone(), None, window, cx)
                    }))
                    .child(
                        Icon::new(IconName::FileText)
                            .small()
                            .flex_none()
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
            }));

        div()
            .id("welcome")
            .flex_1()
            .h_full()
            .overflow_y_scroll()
            .bg(rgb(color::CANVAS))
            .flex()
            .items_center()
            .justify_center()
            .p(px(space::XXL))
            .child(
                div()
                    .w_full()
                    .max_w(px(760.0))
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x(px(space::XXL * 2.0))
                    .gap_y(px(space::XXL))
                    .child(intro)
                    .child(recents),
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
                .shadow(super::theme::float_shadow())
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
