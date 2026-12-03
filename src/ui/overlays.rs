//! Full-window layers: the welcome page (no document) and modal dialogs
//! (shortcuts, properties, password). Both follow Zed: the welcome page is
//! Zed's welcome layout (header, "Get Started" actions with their
//! keybindings, recent items) and dialogs are Zed's `Modal` surface.

use super::{
    theme::{color, modal_shadow, radius, space, text},
    widgets::{caption, icon_button, key_binding},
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

/// Height of a list row on the welcome page and in dialogs (Zed `ListItem`).
const ROW_H: f32 = 28.0;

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

        let header = div()
            .flex()
            .items_center()
            .gap(px(space::BASE12))
            .child(img(crate::assets::LOGO_PATH).size(px(40.0)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(text::HEADLINE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Welcome to Quire"),
                    )
                    .child(
                        div()
                            .text_size(px(text::DEFAULT))
                            .text_color(rgb(color::TEXT_MUTED))
                            .child("A calm, fast PDF reader"),
                    ),
            );

        let get_started = section("Get Started")
            .child(
                action_row_tinted("welcome-open", IconName::FolderOpen, color::ACCENT, "Open a PDF…")
                    .child(key_binding(&keys("Ctrl+O")))
                    .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
            )
            .child(
                action_row("welcome-shortcuts", IconName::Keyboard, "Keyboard shortcuts")
                    .child(key_binding("F1"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.overlay = Some(Overlay::Shortcuts);
                        cx.notify();
                    })),
            );

        let recents = section("Recent")
            .when(recent.is_empty(), |el| {
                el.child(
                    div()
                        .h(px(ROW_H))
                        .px(px(space::BASE08))
                        .flex()
                        .items_center()
                        .text_size(px(text::DEFAULT))
                        .text_color(rgb(color::TEXT_PLACEHOLDER))
                        .child("Files you open will appear here."),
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
                action_row(("recent", i), IconName::FileText, name)
                    .child(
                        div()
                            .flex_shrink(1.0)
                            .min_w_0()
                            .max_w(relative(0.55))
                            .text_size(px(text::SMALL))
                            .text_color(rgb(color::TEXT_PLACEHOLDER))
                            .truncate()
                            .child(dir),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_path(path.clone(), None, window, cx)
                    }))
            }));

        div()
            .id("welcome")
            .flex_1()
            .h_full()
            .overflow_y_scroll()
            .bg(rgb(color::EDITOR))
            .flex()
            .items_center()
            .justify_center()
            .p(px(space::BASE32))
            .child(
                div()
                    .w_full()
                    .max_w(px(440.0))
                    .flex()
                    .flex_col()
                    .gap(px(space::BASE32))
                    .child(header)
                    .child(get_started)
                    .child(recents)
                    .child(
                        div()
                            .px(px(space::BASE08))
                            .text_size(px(text::SMALL))
                            .text_color(rgb(color::TEXT_PLACEHOLDER))
                            .child("Tip: drop a PDF anywhere in this window to open it."),
                    ),
            )
    }

    pub(crate) fn render_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let overlay = self.overlay.clone()?;
        let (title, body): (&str, AnyElement) = match &overlay {
            Overlay::Shortcuts => ("Keyboard Shortcuts", shortcuts_body().into_any_element()),
            Overlay::Properties(rows) => ("Document Properties", properties_body(rows).into_any_element()),
            Overlay::Password { error, .. } => (
                "Password Required",
                self.password_body(error.clone(), cx).into_any_element(),
            ),
        };
        Some(modal(title, body, cx).into_any_element())
    }

    fn password_body(&self, error: Option<String>, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(space::BASE08))
            .child(
                div()
                    .text_size(px(text::DEFAULT))
                    .text_color(rgb(color::TEXT_MUTED))
                    .child("This PDF is protected. Enter its password to open it."),
            )
            .child(Input::new(&self.password_input).mask_toggle())
            .when_some(error, |el, error| {
                el.child(
                    div()
                        .text_size(px(text::SMALL))
                        .text_color(rgb(color::ERROR))
                        .child(error),
                )
            })
            // Zed's modal footer: a rule, then the actions on the right.
            .child(
                div()
                    .mt(px(space::BASE04))
                    .mx(px(-space::BASE12))
                    .px(px(space::BASE12))
                    .pt(px(space::BASE08))
                    .border_t_1()
                    .border_color(rgb(color::BORDER_VARIANT))
                    .flex()
                    .justify_end()
                    .gap(px(space::BASE04))
                    .child(
                        Button::new("password-cancel")
                            .ghost()
                            .small()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                    )
                    .child(
                        Button::new("password-open")
                            .primary()
                            .small()
                            .label("Open")
                            .on_click(cx.listener(|this, _, window, cx| this.submit_password(window, cx))),
                    ),
            )
    }
}

/// A titled group on the welcome page: Zed's small muted label followed by a
/// rule that runs to the right edge, then the rows.
fn section(title: &'static str) -> Div {
    div().flex().flex_col().gap(px(space::BASE02)).child(
        div()
            .flex()
            .items_center()
            .gap(px(space::BASE08))
            .px(px(space::BASE08))
            .pb(px(space::BASE04))
            .child(caption(title))
            .child(div().flex_1().h(px(1.0)).bg(rgb(color::BORDER_VARIANT))),
    )
}

/// A clickable row in Zed's `ListItem` style: muted icon, label, then
/// whatever is pushed after it (a keybinding, a path) at the right.
fn action_row(id: impl Into<ElementId>, icon: IconName, label: impl Into<SharedString>) -> Stateful<Div> {
    action_row_tinted(id, icon, color::TEXT_MUTED, label)
}

/// [`action_row`] with its icon in a given colour (the accent marks the main action).
fn action_row_tinted(
    id: impl Into<ElementId>,
    icon: IconName,
    icon_color: u32,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(ROW_H))
        .px(px(space::BASE08))
        .flex()
        .items_center()
        .gap(px(space::BASE08))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(color::ELEMENT_HOVER)))
        .active(|s| s.bg(rgb(color::ELEMENT_ACTIVE)))
        .child(
            Icon::new(icon)
                .small()
                .flex_none()
                .text_color(rgb(icon_color)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(text::DEFAULT))
                .child(label.into()),
        )
}

/// Zed's `Modal`: an elevated surface with a header (title, close button),
/// a body, and no dimming behind it.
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
                .bg(rgb(color::ELEVATED_SURFACE))
                .border_1()
                .border_color(rgb(color::BORDER_VARIANT))
                .shadow(modal_shadow())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pl(px(space::BASE12))
                        .pr(px(space::BASE08))
                        .pt(px(space::BASE08))
                        .pb(px(space::BASE04))
                        .child(
                            div()
                                .text_size(px(text::DEFAULT))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title.to_string()),
                        )
                        .child(
                            icon_button("modal-close", IconName::X, "Close (Esc)")
                                .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                        ),
                )
                .child(
                    div()
                        .id("modal-body")
                        .px(px(space::BASE12))
                        .pb(px(space::BASE12))
                        .overflow_y_scroll()
                        .child(body),
                ),
        )
}

fn shortcuts_body() -> impl IntoElement {
    div().flex().flex_col().children(SHORTCUTS.iter().map(|(combo, action)| {
        div()
            .h(px(ROW_H))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(space::BASE16))
            .child(
                div()
                    .text_size(px(text::DEFAULT))
                    .text_color(rgb(color::TEXT_MUTED))
                    .child(*action),
            )
            .child(key_binding(&keys(combo)))
    }))
}

fn properties_body(rows: &[(&'static str, String)]) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(space::BASE06))
        .children(rows.iter().map(|(label, value)| {
            div()
                .flex()
                .items_baseline()
                .gap(px(space::BASE16))
                .child(
                    div()
                        .w(px(100.0))
                        .flex_none()
                        .text_size(px(text::SMALL))
                        .text_color(rgb(color::TEXT_PLACEHOLDER))
                        .child(*label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::DEFAULT))
                        .child(value.clone()),
                )
        }))
}
