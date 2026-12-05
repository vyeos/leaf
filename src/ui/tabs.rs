//! The tabs in the title bar. One document shows as its name, as before; two
//! or more show as a row of tabs. Either way a tab can be dragged: along the
//! row to reorder, or out of the window to move it (see `viewer::tabs`).

use gpui::{prelude::*, *};

use super::widgets::{path_tip, tip};
use crate::theme;
use crate::viewer::keys::keys;
use crate::viewer::{DraggedTab, PdfViewer};

const TAB_H: f32 = 26.;
const TAB_MIN_W: f32 = 90.;
const TAB_MAX_W: f32 = 200.;

/// What follows the pointer while a tab is dragged.
pub fn tab_drag_preview(title: SharedString) -> impl IntoElement {
    div()
        .h(px(TAB_H))
        .max_w(px(TAB_MAX_W))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(px(3.))
        .bg(theme::elevated())
        .border_1()
        .border_color(theme::border_strong())
        .shadow(theme::float_shadow())
        .font_family(theme::UI_FONT)
        .text_size(px(theme::UI_SIZE))
        .text_color(theme::text())
        .child(div().min_w_0().truncate().child(title))
}

impl PdfViewer {
    /// Makes `element` drag the tab at `index`, if it holds a document.
    pub(crate) fn tab_draggable(
        &self,
        element: Stateful<Div>,
        index: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Some(title) = self.tab_title(index) else {
            return element;
        };
        let drag = DraggedTab { window: window.window_handle(), tab_id: self.tabs[index].id, title: title.into() };
        let viewer = cx.entity().downgrade();
        element.on_drag(drag, move |drag: &DraggedTab, _, _, cx: &mut App| {
            let id = drag.tab_id;
            _ = viewer.update(cx, |viewer, _| viewer.dragging_tab = Some(id));
            cx.new(|_| drag.clone())
        })
    }

    /// The row of tabs, for two or more.
    pub(crate) fn render_tab_strip(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs: Vec<_> = (0..self.tabs.len()).map(|i| self.render_tab(i, window, cx)).collect();
        div()
            .id("tabs")
            .flex()
            .items_center()
            .gap(px(2.))
            .min_w_0()
            .flex_1()
            .overflow_x_hidden()
            .children(tabs)
            // Let go past the last tab: move it to the end.
            .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                if drag.window == window.window_handle() {
                    this.reorder_tab(drag.tab_id, usize::MAX, cx);
                }
            }))
    }

    fn render_tab(&self, index: usize, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = self.tabs[index].id;
        let active = index == self.active_tab;
        let title = self.tab_title(index).unwrap_or_else(|| "New tab".into());
        let path = self.tab_path(index).map(|p| p.display().to_string());
        let group = SharedString::from(format!("tab-{id}"));

        let close = div()
            .id(("tab-close", id))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(18.))
            .rounded(px(2.))
            .cursor_pointer()
            .hover(|s| s.bg(theme::hover()))
            // Shown on the active tab and on hover, so the row stays quiet.
            .when(!active, |d| d.invisible().group_hover(group.clone(), |s| s.visible()))
            .tooltip(tip("Close tab", Some(&keys("Ctrl W"))))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                if let Some(i) = this.tab_index_by_id(id) {
                    this.close_tab(i, window, cx);
                }
            }))
            .child(svg().path("icons/close.svg").size(px(12.)).text_color(theme::text_muted()));

        let tab = div()
            .id(("tab", id))
            .group(group)
            .flex_none()
            .flex_shrink()
            .min_w(px(TAB_MIN_W))
            .max_w(px(TAB_MAX_W))
            .h(px(TAB_H))
            .pl(px(10.))
            .pr(px(4.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(3.))
            .border_1()
            .occlude()
            .cursor_pointer()
            .map(|d| {
                if active {
                    d.bg(theme::stage()).border_color(theme::border()).text_color(theme::text())
                } else {
                    d.border_color(gpui::transparent_black())
                        .text_color(theme::text_muted())
                        .hover(|s| s.bg(theme::hover()).text_color(theme::text()))
                }
            })
            .child(div().flex_1().min_w_0().truncate().child(title))
            .child(close)
            .when_some(path, |d, path| d.tooltip(path_tip(path)))
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(i) = this.tab_index_by_id(id) {
                    this.switch_tab(i, window, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    if let Some(i) = this.tab_index_by_id(id) {
                        this.close_tab(i, window, cx);
                    }
                }),
            )
            // Let go on a tab: take its place.
            .drag_over::<DraggedTab>(|s, _, _, _| s.bg(theme::accent_subtle()))
            .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                cx.stop_propagation();
                if drag.window == window.window_handle()
                    && let Some(target) = this.tab_index_by_id(id)
                {
                    this.reorder_tab(drag.tab_id, target, cx);
                }
            }));
        self.tab_draggable(tab, index, window, cx)
    }
}
