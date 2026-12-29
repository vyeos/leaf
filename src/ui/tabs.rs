//! The tabs in the title bar, always shown, as in a browser. A tab drags
//! along the row to reorder (the others slide aside as it passes), or out of
//! the window into another Leaf window or a new one (see `viewer::tabs`).

use gpui::{prelude::*, *};

use super::list_stop::step;
use super::text::text_width;
use crate::family::focus::control;
use crate::family::kit::{self, SHOW_IN_FOLDER, file_info, icon, menu_row, menu_separator, one_line, path_tip, popover, tip};
use crate::family::panel::update_button;
use crate::theme::{self, fs, r, round};
use crate::viewer::keys::keys;
use crate::viewer::{DraggedTab, MenuKind, PdfViewer};

const TAB_H: f32 = 30.;
const TAB_MIN_W: f32 = 104.;
const TAB_MAX_W: f32 = 220.;
/// Around a tab's name: the padding, the close button and, on the active tab,
/// the chevron, with the gaps between.
const TAB_AROUND: f32 = 41.;
const CHEVRON: f32 = 17.;
const TAB_GAP: f32 = 4.;
/// The title bar without the tabs: the sidebar's toggle and the new-tab
/// button, the app's actions, the window's own buttons, and a stretch left
/// empty to drag the window by.
const AROUND_TABS: f32 = 8. + 68. + 40. + 112. + 138.;
/// The update button, while there is one.
const UPDATE_W: f32 = 150.;

/// What an empty tab is called.
const NEW_TAB: &str = "New tab";

/// The widest a tab gets: more with larger text, to show as much of a name.
fn max_w() -> Pixels {
    fs(TAB_MAX_W).max(px(TAB_MAX_W))
}

/// `widths`, the widest cut back until they fit in `room` or reach `min`.
fn shrink_to_fit(widths: &[f32], room: f32, min: f32) -> Vec<f32> {
    let mut sorted = widths.to_vec();
    sorted.sort_by(f32::total_cmp);
    // The widest any tab may be: the narrow ones keep their width, the rest share.
    let mut left = room;
    let mut widest = f32::INFINITY;
    for (i, &w) in sorted.iter().enumerate() {
        let share = left / (sorted.len() - i) as f32;
        if w > share {
            widest = share.floor().max(min);
            break;
        }
        left -= w;
    }
    widths.iter().map(|w| w.min(widest)).collect()
}

/// What follows the pointer while a tab is dragged.
pub fn tab_drag_preview(title: SharedString) -> impl IntoElement {
    kit::surface()
        .h(px(TAB_H))
        .max_w(max_w())
        .px(px(10.))
        .justify_center()
        .rounded(r(round::ROW))
        .font_weight(FontWeight::MEDIUM)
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

    /// The row of tabs. They shrink to [`TAB_MIN_W`], then the row scrolls,
    /// with the active one kept in view.
    pub(crate) fn render_tabs(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let in_view = (self.active_tab, self.tabs.len(), self.frame.window.0 as i32);
        if self.tab_in_view != in_view {
            self.tab_in_view = in_view;
            self.tabs_scroll.scroll_to_item(self.active_tab);
            // Once more when the row has its new width: this time it goes by the last one.
            let (scroll, active, view) = (self.tabs_scroll.clone(), self.active_tab, cx.entity_id());
            window.on_next_frame(move |_, cx| {
                scroll.scroll_to_item(active);
                cx.notify(view);
            });
        }
        let widths = self.tab_widths(window, cx);
        let tabs: Vec<_> = widths.into_iter().enumerate().map(|(i, w)| self.render_tab(i, w, window, cx)).collect();
        div()
            .id("tabs")
            .flex()
            .items_center()
            .gap(px(TAB_GAP))
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(&self.tabs_scroll)
            .children(tabs)
    }

    /// Every tab as wide as its name, within bounds; with too many for the
    /// title bar, the widest give way first.
    fn tab_widths(&self, window: &Window, cx: &App) -> Vec<f32> {
        let name_w = |i: usize| {
            let name = self.tab_title(i).unwrap_or_else(|| NEW_TAB.into());
            text_width(window, &name, FontWeight::MEDIUM) + 1. + self.around_name(i)
        };
        let names: Vec<f32> = (0..self.tabs.len()).map(|i| name_w(i).ceil().clamp(TAB_MIN_W, f32::from(max_w()))).collect();
        let update = if update_button(&self.family, cx).is_some() { UPDATE_W } else { 0. };
        let room = if self.frame.fullscreen { self.frame.page_area().0 } else { self.frame.window.0 };
        shrink_to_fit(&names, room - AROUND_TABS - update - TAB_GAP * names.len() as f32, TAB_MIN_W)
    }

    fn around_name(&self, index: usize) -> f32 {
        let has_info = index == self.active_tab && self.tab_path(index).is_some();
        TAB_AROUND + if has_info { CHEVRON } else { 0. }
    }

    fn render_tab(&self, index: usize, width: f32, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = self.tabs[index].id;
        let active = index == self.active_tab;
        let title = self.tab_title(index).unwrap_or_else(|| NEW_TAB.into());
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
            .size(px(20.))
            .rounded(r(round::CHIP))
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
            .child(icon("close", 12., theme::text_muted()));

        let count = self.tabs.len();
        let tab = div().id(("tab", id));
        let tab = if index == self.tab_stop.at.unwrap_or(self.active_tab).min(count - 1) {
            control(tab, |s| s.border_2().border_color(theme::accent()).pl(px(9.)).pr(px(3.)))
                .track_focus(&self.tab_stop.focus)
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                    if let Some(to) = step(&event.keystroke, index, count, true) {
                        cx.stop_propagation();
                        this.tab_stop.at = Some(to);
                        this.tabs_scroll.scroll_to_item(to);
                        cx.notify();
                    }
                }))
        } else {
            tab
        };
        let tab = tab
            .group(group)
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(TAB_H))
            .pl(px(11.))
            .pr(px(5.))
            .flex()
            .items_center()
            .gap(px(5.))
            .rounded(r(round::ROW))
            .occlude()
            .cursor_pointer()
            // The dragged tab leaves a faint copy where it will land.
            .when(self.dragging_tab == Some(id), |d| d.opacity(0.35))
            .map(|d| {
                if active {
                    d.bg(theme::active()).text_color(theme::text())
                } else {
                    d.text_color(theme::text_muted()).hover(|s| s.bg(theme::hover()).text_color(theme::text()))
                }
            })
            .child(one_line(title).flex_1().font_weight(FontWeight::MEDIUM))
            .when(has_info, |d| {
                d.child(icon("down", 12., if info_open { theme::text() } else { theme::text_faint() }))
            })
            .child(close)
            .map(|d| match path {
                Some(_) if info_open => d,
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

    /// The active tab's file: its folder, what is known about it, Copy path, Show in folder.
    fn render_file_info(&self, path: std::path::PathBuf, cx: &mut Context<Self>) -> impl IntoElement {
        let full = path.to_string_lossy().into_owned();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let folder = path.parent().map(|p| p.to_string_lossy().into_owned());
        let panel = file_info("file-info", name.into(), folder, self.facts())
            .child(menu_separator())
            .child(menu_row("info-copy", "Copy path", None, true, None).on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                cx.write_to_clipboard(ClipboardItem::new_string(full.clone()));
                this.close_menu(cx);
            })))
            .child(menu_row("info-show", SHOW_IN_FOLDER, None, true, None).on_click(cx.listener(
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    cx.reveal_path(&path);
                    this.close_menu(cx);
                },
            )));
        popover(Anchor::BottomLeft, Anchor::TopLeft, panel)
    }
}

#[cfg(test)]
mod tests {
    use super::shrink_to_fit;

    #[test]
    fn wide_tabs_give_way_first() {
        assert_eq!(shrink_to_fit(&[100., 200., 150.], 500., 90.), [100., 200., 150.]);
        assert_eq!(shrink_to_fit(&[100., 200., 150.], 400., 90.), [100., 150., 150.]);
        assert_eq!(shrink_to_fit(&[100., 200., 150.], 320., 90.), [100., 110., 110.]);
        // Not past the least: then the row scrolls.
        assert_eq!(shrink_to_fit(&[100., 200., 150.], 100., 90.), [90., 90., 90.]);
        assert!(shrink_to_fit(&[], 100., 90.).is_empty());
    }
}
