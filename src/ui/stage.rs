//! What shows instead of a document: nothing open (with the recent files),
//! and a file that wouldn't open. Both follow the house pattern (the empty
//! state centered, the error 9% from the left): an accent label, one headline, one sentence, the buttons.

use std::path::PathBuf;

use gpui::{prelude::*, *};

use super::widgets::{ghost_button, label, mono_beside_text, path_tip, primary_button};
use crate::settings::Settings;
use crate::theme::{self, MONO_FONT, UI_FONT};
use crate::viewer::PdfViewer;
use crate::viewer::keys::keys;

/// How many recent files the empty state lists.
const RECENT_SHOWN: usize = 6;
/// The empty state: the text and the leaf share one column centered in the
/// reading area, at most `COLUMN_MAX_W` wide with `COLUMN_MARGIN` each side.
const COLUMN_MAX_W: f32 = 880.;
const COLUMN_MARGIN: f32 = 40.;
/// The text: at most 480 px wide, with a gutter before the leaf.
const TEXT_MAX_W: f32 = 480.;
const TEXT_GUTTER: f32 = 32.;
/// The leaf at the column's right.
const ART_SIZE: f32 = 240.;
/// Narrowest column that shows the leaf beside full-width text.
const ART_MIN_WIDTH: f32 = TEXT_MAX_W + TEXT_GUTTER + ART_SIZE;

impl PdfViewer {
    pub(crate) fn render_stage_state(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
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
                None => d.child(self.render_empty(window, cx)),
            })
    }

    fn render_empty(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The leaf only shows where it fits beside the text.
        let stage_w = self.viewport_size().0;
        let outer_w = (stage_w - 2. * COLUMN_MARGIN).clamp(0., COLUMN_MAX_W);
        let show_art = outer_w >= ART_MIN_WIDTH;
        // The text's width, worked out the way the layout below does (the
        // centered column, the gutter and the leaf), for the recent rows.
        let art_w = if show_art { ART_SIZE } else { 0. };
        let column_w = (outer_w - TEXT_GUTTER - art_w).min(TEXT_MAX_W);
        // A recent row reaches 8 px into the indent but keeps 8 px of padding
        // each side; keep a pixel spare for rounding.
        let row_text_w = (column_w - 9.).max(0.);

        let paths: Vec<PathBuf> = cx.global::<Settings>().recent.iter().filter(|p| p.exists()).take(RECENT_SHOWN).cloned().collect();
        let mut recent = Vec::with_capacity(paths.len());
        for (i, path) in paths.into_iter().enumerate() {
            recent.push(recent_row(i, path, row_text_w, window, cx));
        }

        div().absolute().inset_0().flex().items_center().justify_center().child(
            div()
                .w_full()
                .max_w(px(COLUMN_MAX_W))
                .mx(px(COLUMN_MARGIN))
                .flex()
                .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pr(px(TEXT_GUTTER))
                    .child(
                        div()
                            .max_w(px(TEXT_MAX_W))
                            .flex()
                            .flex_col()
                            .gap(px(10.))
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
                                    .flex_wrap()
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
                    ),
            )
            .when(show_art, |d| {
                // Oversized brand leaf as quiet texture, level with the text.
                d.child(
                    div()
                        .flex_none()
                        .child(svg().path("icons/leaf.svg").size(px(ART_SIZE)).text_color(theme::hover())),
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

/// One recent file on one line: its name, then its folder in faint mono. A
/// line wider than `width` is cut short with "…", the folder first, and the
/// full path shows on hover.
///
/// The cutting is done here rather than with `truncate()`: GPUI 0.2.2 keeps a
/// no-wrap text's first measurement, so a text that a flex row later shrinks
/// is clipped mid-letter instead of ending in "…".
fn recent_row(i: usize, path: PathBuf, width: f32, window: &Window, cx: &mut Context<PdfViewer>) -> impl IntoElement + use<> {
    const GAP: f32 = 12.;
    /// Narrowest folder worth showing; below this only the name shows.
    const MIN_DIR: f32 = 48.;
    const DIR_SIZE: f32 = 11.;

    let full = path.display().to_string();
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let dir = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
    let name_w = text_width(window, &name, UI_FONT, theme::UI_SIZE);
    let (name, dir) = if name_w > width {
        (cut_to_width(window, &name, UI_FONT, theme::UI_SIZE, width), String::new())
    } else if width - name_w - GAP >= MIN_DIR {
        let dir = cut_to_width(window, &dir, MONO_FONT, DIR_SIZE, width - name_w - GAP);
        (name, dir)
    } else {
        (name, String::new())
    };

    div()
        .id(("recent", i))
        .h(px(28.))
        .ml(px(-8.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(12.))
        .overflow_hidden()
        .rounded(px(2.))
        .cursor_pointer()
        .hover(|s| s.bg(theme::hover()))
        .active(|s| s.bg(theme::active()))
        .tooltip(path_tip(full))
        .child(div().flex_none().whitespace_nowrap().child(name))
        .when(!dir.is_empty(), |d| {
            d.child(
                mono_beside_text(DIR_SIZE)
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(theme::text_faint())
                    .child(dir),
            )
        })
        .on_click(cx.listener(move |this, _, window, cx| this.open_path(path.clone(), None, window, cx)))
}

/// Width of one line of text in a regular face.
fn text_width(window: &Window, text: &str, family: &'static str, size: f32) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: font(family),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().layout_line(text, px(size), &[run], None).width)
}

/// `text` as it is if it fits in `width`, otherwise its longest beginning
/// that fits with "…" after it.
fn cut_to_width(window: &Window, text: &str, family: &'static str, size: f32, width: f32) -> String {
    if text_width(window, text, family, size) <= width {
        return text.to_string();
    }
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).skip(1).collect();
    // Binary search for the most characters that still fit with the ellipsis.
    let (mut lo, mut hi) = (0, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate = format!("{}…", text[..ends[mid - 1]].trim_end());
        if text_width(window, &candidate, family, size) <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    match lo {
        0 => "…".to_string(),
        n => format!("{}…", text[..ends[n - 1]].trim_end()),
    }
}
