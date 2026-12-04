//! What shows instead of a document: nothing open (with the recent files),
//! and a file that wouldn't open. Both follow the house pattern: placed 9%
//! from the left, an accent label, one headline, one sentence, the buttons.

use std::path::PathBuf;

use gpui::{prelude::*, *};

use super::widgets::{ghost_button, label, primary_button};
use crate::theme::{self, MONO_FONT};
use crate::viewer::PdfViewer;
use crate::viewer::keyboard::keys;

/// How many recent files the empty state lists.
const RECENT_SHOWN: usize = 6;

impl PdfViewer {
    pub(crate) fn render_stage_state(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("stage-state")
            // The reading area when nothing is open: it holds focus and the
            // `Reader` key context, so "?" works here too.
            .track_focus(&self.focus_handle)
            .when(!self.dialog_open(), |d| d.key_context("Reader"))
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .bg(theme::stage())
            .map(|d| match self.open_error.clone() {
                Some((name, message)) => d.child(self.render_error(name, message, cx)),
                None => d.child(self.render_empty(cx)),
            })
    }

    fn render_empty(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let paths: Vec<PathBuf> = self.settings.recent.iter().filter(|p| p.exists()).take(RECENT_SHOWN).cloned().collect();
        let mut recent = Vec::with_capacity(paths.len());
        for (i, path) in paths.into_iter().enumerate() {
            recent.push(recent_row(i, path, cx));
        }

        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .child(
                // Oversized page outline as quiet texture, pushed off to the right.
                div()
                    .absolute()
                    .right(relative(0.08))
                    .top(relative(0.18))
                    .child(svg().path("icons/document.svg").size(px(240.)).text_color(theme::hover())),
            )
            .child(
                div()
                    .pl(relative(0.09))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .max_w(px(480.))
                    .child(label("No document").text_color(theme::accent()))
                    .child(
                        div()
                            .text_size(px(28.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .child("Open a PDF to read it"),
                    )
                    .child(
                        div()
                            .text_color(theme::text_muted())
                            .line_height(px(20.))
                            .child("Drop a file anywhere in this window, or browse for one. Press ? to see every shortcut."),
                    )
                    .child(
                        div()
                            .mt(px(8.))
                            .flex()
                            .gap(px(8.))
                            .child(
                                primary_button("open-file", "folder", "Open file", Some(&keys("Ctrl O")))
                                    .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
                            )
                            .child(
                                ghost_button("show-help", "Shortcuts", Some("?"))
                                    .on_click(cx.listener(|this, _, _, cx| this.toggle_shortcuts(cx))),
                            ),
                    )
                    .when(!recent.is_empty(), |d| {
                        d.child(
                            div()
                                .mt(px(28.))
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(label("Recent").text_color(theme::text_faint()).pb(px(6.)))
                                .children(recent),
                        )
                    }),
            )
    }

    fn render_error(&self, name: String, message: String, cx: &mut Context<Self>) -> impl IntoElement {
        div().absolute().inset_0().flex().items_center().child(
            div()
                .pl(relative(0.09))
                .flex()
                .flex_col()
                .gap(px(10.))
                .max_w(px(520.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(svg().path("icons/alert.svg").size(px(16.)).text_color(theme::accent()))
                        .child(label("Can't open this file").text_color(theme::accent())),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(22.))
                        .line_height(px(30.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(name),
                )
                .child(div().text_color(theme::text_muted()).line_height(px(20.)).child(message))
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .gap(px(8.))
                        .child(
                            primary_button("open-other", "folder", "Open another file", Some(&keys("Ctrl O")))
                                .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
                        )
                        .child(ghost_button("dismiss-error", "Back", Some("Esc")).on_click(cx.listener(|this, _, _, cx| {
                            this.open_error = None;
                            cx.notify();
                        }))),
                ),
        )
    }
}

/// One recent file: its name, then its folder in faint mono.
fn recent_row(i: usize, path: PathBuf, cx: &mut Context<PdfViewer>) -> impl IntoElement + use<> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let dir = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
    div()
        .id(("recent", i))
        .h(px(28.))
        .ml(px(-8.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(2.))
        .cursor_pointer()
        .hover(|s| s.bg(theme::hover()))
        .active(|s| s.bg(theme::active()))
        .child(div().flex_none().max_w(relative(0.5)).truncate().child(name))
        .child(div().flex_1().min_w_0().truncate().font_family(MONO_FONT).text_size(px(11.)).text_color(theme::text_faint()).child(dir))
        .on_click(cx.listener(move |this, _, window, cx| this.open_path(path.clone(), None, window, cx)))
}
