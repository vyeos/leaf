//! The tabs in the title bar, always shown, as in a browser. A tab drags
//! along the row to reorder (the others slide aside as it passes), or out of
//! the window into another Leaf window or a new one (see `viewer::tabs`).

use gpui::{prelude::*, *};

use super::widgets::{path_tip, tip};
use crate::theme;
use crate::viewer::keys::keys;
use super::info;
use crate::viewer::{DraggedTab, MenuKind, PdfViewer};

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
            _ = viewer.update(cx, |viewer, cx| {
                viewer.dragging_tab = Some(id);
                cx.notify();
            });
            cx.new(|_| drag.clone())
        })
    }

    /// The row of tabs, and a button to open another.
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
            .child(
                div()
                    .id("tab-new")
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(24.))
                    .rounded(px(3.))
                    .occlude()
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::hover()))
                    .tooltip(tip("Open a PDF in a new tab", Some(&keys("Ctrl T"))))
                    .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx)))
                    .child(svg().path("icons/plus.svg").size(px(14.)).text_color(theme::text_muted())),
            )
            // Let go past the last tab: move it to the end.
            .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                this.dragging_tab = None;
                if drag.window == window.window_handle() {
                    this.reorder_tab(drag.tab_id, usize::MAX, cx);
                }
                cx.notify();
            }))
    }

    fn render_tab(&self, index: usize, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = self.tabs[index].id;
        let active = index == self.active_tab;
        let title = self.tab_title(index).unwrap_or_else(|| "New tab".into());
        let file = self.tab_path(index);
        let path = self.tab_path(index).map(|p| p.display().to_string());
        // The active tab is the file's name: a click on it opens the file's info.
        let has_info = active && file.is_some();
        let info_open = has_info && self.open_menu == Some(MenuKind::Info);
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
            .relative()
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
            // The dragged tab leaves a faint copy where it will land.
            .when(self.dragging_tab == Some(id), |d| d.opacity(0.35))
            .map(|d| {
                if active {
                    d.bg(theme::stage()).border_color(theme::border()).text_color(theme::text())
                } else {
                    d.border_color(gpui::transparent_black())
                        .text_color(theme::text_muted())
                        .hover(|s| s.bg(theme::hover()).text_color(theme::text()))
                }
            })
            .when(info_open, |d| d.bg(theme::active()))
            .child(div().flex_1().min_w_0().truncate().child(title))
            .when(has_info, |d| {
                d.child(svg().flex_none().path("icons/down.svg").size(px(12.)).text_color(theme::text_faint()))
            })
            .child(close)
            .map(|d| match path {
                Some(_) if has_info => d.tooltip(tip("File info", None)),
                Some(path) => d.tooltip(path_tip(path)),
                None => d,
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(i) = this.tab_index_by_id(id) {
                    if i == this.active_tab && this.tab_path(i).is_some() {
                        cx.stop_propagation();
                        this.toggle_menu(MenuKind::Info, cx);
                    } else {
                        this.switch_tab(i, window, cx);
                    }
                }
            }))
            .when_some(file.filter(|_| info_open), |d, file| d.child(self.render_file_info(file, cx)))
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    if let Some(i) = this.tab_index_by_id(id) {
                        this.close_tab(i, window, cx);
                    }
                }),
            )
            // A tab dragged along the row takes this one's place as soon as
            // the pointer passes its middle, so the row slides as it goes.
            .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<DraggedTab>, window, cx| {
                let drag = event.drag(cx);
                if drag.window != window.window_handle() || drag.tab_id == id {
                    return;
                }
                let pointer = event.event.position;
                let bounds = event.bounds;
                if !bounds.contains(&pointer) {
                    return;
                }
                let (Some(from), Some(target)) = (this.tab_index_by_id(drag.tab_id), this.tab_index_by_id(id)) else {
                    return;
                };
                // Past the middle in the direction of travel, so swapping
                // with a wider or narrower tab doesn't swap straight back.
                let mid = bounds.origin.x + bounds.size.width / 2.;
                if (target > from && pointer.x > mid) || (target < from && pointer.x < mid) {
                    let tab_id = drag.tab_id;
                    this.reorder_tab(tab_id, target, cx);
                }
            }))
            // Let go on a tab: stop there (it's already in place).
            .on_drop(cx.listener(move |this, _: &DraggedTab, _, cx| {
                cx.stop_propagation();
                this.dragging_tab = None;
                cx.notify();
            }));
        self.tab_draggable(tab, index, window, cx)
    }

    /// The active tab's file: full path, details, Copy path, Show in folder.
    fn render_file_info(&self, path: std::path::PathBuf, cx: &mut Context<Self>) -> impl IntoElement {
        let full = path.to_string_lossy().into_owned();
        info::popover(
            info::panel(&full, self.details())
                .child(info::row("info-copy", "Copy path").on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(full.clone()));
                    this.close_menu(cx);
                })))
                .child(info::row("info-show", info::SHOW_IN_FOLDER).on_click(cx.listener(move |this, _, _, cx| {
                    cx.reveal_path(&path);
                    this.close_menu(cx);
                }))),
        )
    }
}
