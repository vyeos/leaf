//! The top of the window: the sidebar's toggle and the tabs (see
//! [`super::tabs`]) at the left, the app's actions at the right. In full
//! screen the same two float over the pages.

use gpui::{prelude::*, *};

use crate::family::kit::{self, ISLAND_GAP, TITLEBAR_H, cluster, icon_button, tip};
use crate::family::panel::{Page, update_button};
use crate::theme;
use crate::viewer::document::format_bytes;
use crate::viewer::keys::keys;
use crate::viewer::{DraggedTab, PdfViewer, layout::ISLANDS_APART};

impl PdfViewer {
    pub(crate) fn render_titlebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let left = self.render_open_files(window, cx).occlude();
        let right = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .children(update_button(&self.family, cx))
            .child(cluster().child(self.render_app_actions(cx)));
        self.tabs_end(kit::titlebar(window, left, right, |window, _| window.remove_window()), cx)
    }

    /// Full screen: what the title bar holds, over the pages. Without the
    /// caption buttons, which the system ignores there.
    pub(crate) fn render_floating_titlebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let left = self.render_open_files(window, cx);
        let right = kit::group().children(update_button(&self.family, cx)).child(self.render_app_actions(cx));
        let bar = div().absolute().flex().items_center().justify_between();
        if theme::islands() {
            return bar
                .top(px(ISLAND_GAP))
                .left(px(ISLAND_GAP))
                .right(px(ISLAND_GAP))
                .gap(px(ISLANDS_APART))
                .child(kit::island().min_w_0().child(left))
                .child(kit::island().flex_none().child(right));
        }
        bar.top_0()
            .left_0()
            .right_0()
            .h(px(TITLEBAR_H))
            .px(px(8.))
            .gap(px(8.))
            .occlude()
            .bg(theme::elevated())
            .child(left)
            .child(right)
    }

    /// The sidebar's toggle, the tabs and the button for another.
    fn render_open_files(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let has_doc = self.doc.is_some();
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .min_w_0()
            // Never in the accent: whether it is open can be seen.
            .child(
                icon_button("toggle-sidebar", "sidebar", false, has_doc)
                    .tooltip(tip("Sidebar", Some(&keys("Ctrl B"))))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            )
            .child(self.render_tabs(window, cx))
            .child(
                icon_button("tab-new", "plus", false, true)
                    .tooltip(tip("New tab", Some(&keys("Ctrl T"))))
                    .on_click(cx.listener(|this, _, window, cx| this.new_tab(window, cx))),
            )
    }

    fn render_app_actions(&self, cx: &mut Context<Self>) -> Div {
        let shortcuts = self.shortcuts_open(cx);
        kit::group()
            .child(
                icon_button("tb-open", "folder", false, true)
                    .tooltip(tip("Open a PDF", Some(&keys("Ctrl O"))))
                    .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
            )
            .child(
                icon_button("tb-shortcuts", "keyboard", shortcuts, true)
                    .tooltip(tip("Shortcuts", Some("?")))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_settings(Page::Shortcuts, cx))),
            )
            .child(
                icon_button("tb-settings", "settings", self.settings_open() && !shortcuts, true)
                    .tooltip(tip("Settings", Some(&keys("Ctrl ,"))))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_settings(Page::Look, cx))),
            )
    }

    /// A tab let go past the last one moves to the end.
    fn tabs_end(&self, bar: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        bar.on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
            this.dragging_tab = None;
            if drag.window == window.window_handle() {
                this.reorder_tab(drag.tab_id, usize::MAX, cx);
            }
            cx.notify();
        }))
    }

    /// What is known about the file: its pages, its size, whether it is locked.
    pub(crate) fn facts(&self) -> Vec<(&'static str, String)> {
        let Some(doc) = self.doc.as_ref() else { return Vec::new() };
        let pages = doc.page_count();
        let mut facts = vec![("Pages", pages.to_string())];
        if doc.bytes > 0 {
            facts.push(("Size", format_bytes(doc.bytes)));
        }
        if doc.password.is_some() {
            facts.push(("Protected", "With a password".to_string()));
        }
        facts
    }
}
