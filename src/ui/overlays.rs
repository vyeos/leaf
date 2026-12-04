//! Full-window layers: the welcome page (no document) and modal dialogs
//! (shortcuts, properties, password).

use gpui::{prelude::*, *};

use super::widgets::{brand_mark, ghost_button, icon_button, kbd, label, primary_button, tip};
use crate::theme::{self, MONO_FONT};
use crate::viewer::{
    Overlay, PdfViewer,
    keyboard::{SHORTCUTS, keys},
};

/// Height of a list row on the welcome page and in dialogs.
const ROW_H: f32 = 28.0;

impl PdfViewer {
    /// Shown in place of the document view when nothing is open.
    pub(crate) fn render_welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let recent: Vec<_> = self.settings.recent.iter().filter(|p| p.exists()).take(6).cloned().collect();

        let header = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(brand_mark())
            .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child("Welcome to Quire"));

        let get_started = section("Get started")
            .child(
                action_row("welcome-open", "folder", true, "Open a PDF…")
                    .child(shortcut(&keys("Ctrl+O")))
                    .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
            )
            .child(
                action_row("welcome-shortcuts", "keyboard", false, "Keyboard shortcuts")
                    .child(shortcut("F1"))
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
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .text_color(theme::text_faint())
                        .child("Files you open will appear here."),
                )
            })
            .children(recent.into_iter().enumerate().map(|(i, path)| {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let dir = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
                action_row(("recent", i), "page-text", false, name)
                    .child(
                        div()
                            .flex_shrink()
                            .min_w_0()
                            .max_w(relative(0.55))
                            .font_family(MONO_FONT)
                            .text_size(px(11.))
                            .text_color(theme::text_faint())
                            .truncate()
                            .child(dir),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| this.open_path(path.clone(), None, window, cx)))
            }));

        div()
            .id("welcome")
            .flex_1()
            .h_full()
            .overflow_y_scroll()
            .bg(theme::stage())
            .flex()
            .items_center()
            .justify_center()
            .p(px(32.))
            .child(
                div()
                    .w_full()
                    .max_w(px(440.))
                    .flex()
                    .flex_col()
                    .gap(px(32.))
                    .child(header)
                    .child(get_started)
                    .child(recents)
                    .child(
                        div()
                            .px(px(8.))
                            .text_size(px(12.))
                            .text_color(theme::text_faint())
                            .child("Drop a PDF anywhere in this window to open it."),
                    ),
            )
    }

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
            .when_some(error, |el, error| el.child(div().text_size(px(12.)).text_color(theme::error()).child(error)))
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

/// A titled group on the welcome page: a tracked-capital label and a rule.
fn section(title: &'static str) -> Div {
    div().flex().flex_col().gap(px(2.)).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .pb(px(4.))
            .child(label(title).text_color(theme::text_faint()))
            .child(div().flex_1().h(px(1.)).bg(theme::border())),
    )
}

/// A clickable row: an icon (in the accent for the main action), the label,
/// then whatever is pushed after it (a shortcut, a path) at the right.
fn action_row(id: impl Into<ElementId>, icon: &'static str, main: bool, text: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(ROW_H))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(2.))
        .cursor_pointer()
        .hover(|s| s.bg(theme::hover()))
        .active(|s| s.bg(theme::active()))
        .child(
            svg()
                .flex_none()
                .path(format!("icons/{icon}.svg"))
                .size(px(16.))
                .text_color(if main { theme::accent() } else { theme::text_muted() }),
        )
        .child(div().flex_1().min_w_0().truncate().child(text.into()))
}

/// A shortcut as keys; alternatives separated by " / " sit side by side.
pub(crate) fn shortcut(combo: &str) -> Div {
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
    div().flex().flex_col().gap(px(6.)).children(rows.iter().map(|(name, value)| {
        div()
            .flex()
            .items_baseline()
            .gap(px(16.))
            .child(div().w(px(100.)).flex_none().text_size(px(12.)).text_color(theme::text_faint()).child(*name))
            .child(div().flex_1().min_w_0().child(value.clone()))
    }))
}
