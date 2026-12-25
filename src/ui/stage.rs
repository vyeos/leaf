//! What shows instead of a document: nothing open (with the recent files),
//! and a file that wouldn't open.

use std::path::PathBuf;

use gpui::{prelude::*, *};

use super::text::{Face, cut_to_width, text_width};
use crate::family::focus::{control, ring};
use crate::family::kit::{self, Kind, button, heading, hint, icon, mono, path_tip};
use crate::family::panel::Page;
use crate::settings::Settings;
use crate::theme::{self, r};
use crate::viewer::PdfViewer;
use crate::viewer::keys::keys;

/// How many recent files the empty state lists, where the window is tall enough.
const RECENT_SHOWN: usize = 6;
const RECENT_H: f32 = 34.;
const RECENT_PAD: f32 = 10.;
/// The kit's empty screen: its column, the space around it, and how tall it
/// is without the recent files.
const COLUMN_W: f32 = 440.;
const COLUMN_MARGIN: f32 = 24.;
const COLUMN_H: f32 = 222.;

impl PdfViewer {
    pub(crate) fn render_stage_state(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("stage-state")
            // The reading area when nothing is open: it holds focus and the
            // `Reader` key context, so "?" works here too.
            .track_focus(&self.focus_handle)
            .when(self.overlay.is_none(), |d| d.key_context("Reader"))
            .relative()
            .size_full()
            .overflow_hidden()
            .map(|d| match self.open_error.clone() {
                Some((name, message)) => d.child(self.render_error(name, message, cx)),
                // A file is on its way: no welcome page flashing by.
                None if self.opening > 0 => d.when(self.opening_slow, |d| d.child(kit::loading_line())),
                None => d.child(self.render_empty(window, cx)),
            })
    }

    fn render_empty(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let actions = div()
            .flex()
            .gap(px(8.))
            .child(
                button("open-file", "Open file", Kind::Primary, true)
                    .child(hint(&keys("Ctrl O"), Kind::Primary))
                    .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
            )
            .child(
                button("show-shortcuts", "Shortcuts", Kind::Plain, true)
                    .child(hint("?", Kind::Plain))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_settings(Page::Shortcuts, cx))),
            );
        kit::empty_state(
            crate::assets::LOGO,
            "Open a PDF to read it",
            "Drop one anywhere in this window, or browse for it.",
            actions,
            self.render_recent(window, cx),
        )
    }

    /// The last files read, as many as the window has the height for.
    fn render_recent(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        const HEADING: f32 = 26. + 28.;
        let (w, h) = self.viewport_size();
        let room = h - COLUMN_MARGIN * 2. - COLUMN_H - HEADING;
        let fit = ((room / RECENT_H).max(0.) as usize).min(RECENT_SHOWN);
        let recent = cx.global::<Settings>().recent.iter();
        let paths: Vec<PathBuf> =
            recent.filter(|p| !self.missing_recent.contains(*p)).take(fit).cloned().collect();
        if paths.is_empty() {
            return None;
        }
        // Inside the row: the icon and its gap; a pixel spare for rounding.
        let text_w = (w - COLUMN_MARGIN * 2.).min(COLUMN_W) - RECENT_PAD * 2. - 16. - GAP - 1.;
        let rows: Vec<_> = paths.into_iter().enumerate().map(|(i, path)| recent_row(i, path, text_w, window, cx)).collect();
        let list = div()
            .flex()
            .flex_col()
            .child(heading("Recent").h(px(28.)).px(px(RECENT_PAD)).text_color(theme::text_faint()))
            .children(rows);
        Some(list.into_any_element())
    }

    fn render_error(&self, name: String, message: String, cx: &mut Context<Self>) -> impl IntoElement {
        let actions = div()
            .flex()
            .gap(px(8.))
            .child(
                button("open-other", "Open another file", Kind::Primary, true)
                    .child(hint(&keys("Ctrl O"), Kind::Primary))
                    .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
            )
            .child(button("dismiss-error", "Back", Kind::Plain, true).on_click(cx.listener(|this, _, _, cx| {
                this.open_error = None;
                cx.notify();
            })));
        kit::error_state("Can't open this file", name.into(), message, actions)
    }
}

/// Between a recent file's icon, name and folder.
const GAP: f32 = 10.;

/// One recent file on one line: its name, and its folder in faint mono. A
/// line wider than `width` is cut short with "…", the folder first, and the
/// full path shows on hover.
///
fn recent_row(i: usize, path: PathBuf, width: f32, window: &Window, cx: &mut Context<PdfViewer>) -> impl IntoElement + use<> {
    /// Narrowest folder worth showing; below this only the name shows.
    const MIN_DIR: f32 = 48.;
    let (ui, small) = (Face::ui(FontWeight::NORMAL), Face::mono(11.));

    let full = path.display().to_string();
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let dir = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
    let name_w = text_width(window, &name, &ui);
    let (name, dir) = if name_w > width {
        (cut_to_width(window, &name, &ui, width), String::new())
    } else if width - name_w - GAP >= MIN_DIR {
        let dir = cut_to_width(window, &dir, &small, width - name_w - GAP);
        (name, dir)
    } else {
        (name, String::new())
    };

    control(div().id(("recent", i)), ring(0., RECENT_PAD))
        .flex_none()
        .h(px(RECENT_H))
        .px(px(RECENT_PAD))
        .flex()
        .items_center()
        .gap(px(GAP))
        .overflow_hidden()
        .rounded(r(9.))
        .cursor_pointer()
        .hover(|s| s.bg(theme::hover()))
        .active(|s| s.bg(theme::active()))
        .tooltip(path_tip(full))
        .child(icon("page-text", 16., theme::text_muted()))
        .child(div().flex_none().whitespace_nowrap().child(name))
        .when(!dir.is_empty(), |d| {
            let dir = mono(11.).flex_none().whitespace_nowrap().text_color(theme::text_faint()).child(dir);
            d.child(div().flex_1().flex().justify_end().child(dir))
        })
        .on_click(cx.listener(move |this, _, window, cx| this.open_path(path.clone(), None, window, cx)))
}
