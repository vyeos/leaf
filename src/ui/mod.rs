//! Everything that draws. Each file renders one region of the window:
//!
//! ```text
//! ┌──────────────────────── toolbar ─────────────────────────┐
//! │ sidebar │ document_view (+ find_bar docked on top)       │
//! ├──────────────────────── status_bar ──────────────────────┤
//! overlays: welcome screen, dialogs, drop target
//! ```
//!
//! [`widgets`] holds the small shared pieces (buttons, labels, keys,
//! tooltips, the on-screen message), [`menu`] the drop-down menus,
//! [`scrollbar`] the scroll bars and [`input`] the text box. Colors and fonts
//! are in [`crate::theme`].

mod document_view;
mod find_bar;
pub mod input;
mod menu;
mod overlays;
pub mod scrollbar;
mod sidebar;
mod status_bar;
mod toolbar;
pub mod widgets;

use crate::theme::{self, UI_FONT};
use crate::viewer::{PdfViewer, SidebarTab, ViewMode};
use gpui::{prelude::*, *};

impl Render for PdfViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prepare_frame(window, cx);

        // Work out which pages to build and ask the worker for their images.
        let layout = self.layout();
        let (_, scroll_y) = self.scroll_position();
        let (_, vh) = self.viewport_size();
        let visible: Vec<usize> = layout.visible(scroll_y, scroll_y + vh, 1).iter().map(|s| s.index).collect();
        let thumbs = (self.has_document() && self.sidebar_open && self.sidebar_tab == SidebarTab::Thumbnails)
            .then(|| self.visible_thumb_range());
        self.request_renders(&visible, thumbs);

        let main = div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .when(self.sidebar_open, |el| el.child(self.render_sidebar(cx)))
            .child(if self.has_document() {
                self.render_document_view(&layout, &visible, cx).into_any_element()
            } else {
                self.render_welcome(cx).into_any_element()
            })
            .when_some(self.osd.clone(), |d, text| d.child(widgets::osd(text, self.osd_gen)));

        div()
            .id("root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::stage())
            .font_family(UI_FONT)
            .text_size(px(theme::UI_SIZE))
            .text_color(theme::text())
            .when(self.resizing_sidebar, |el| el.cursor_col_resize())
            // Drags that started on a page, a scrollbar or the sidebar edge
            // keep working when the pointer leaves them.
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.resizing_sidebar {
                    this.resize_sidebar(event.position.x.into(), cx);
                } else if let Some(drag) = this.scroll_drag {
                    let pointer = if drag.axis == Axis::Vertical { event.position.y } else { event.position.x };
                    this.drag_scrollbar(pointer.into(), cx);
                } else if this.is_selecting && event.pressed_button == Some(MouseButton::Left) {
                    this.extend_selection(event.position, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.end_selection();
                    this.finish_sidebar_resize(cx);
                    if this.scroll_drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            // Drop a PDF anywhere to open it.
            .drag_over::<ExternalPaths>(|style, _, _, _| style.bg(theme::accent_subtle()))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let pdf = paths
                    .paths()
                    .iter()
                    .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))
                    .or_else(|| paths.paths().first())
                    .cloned();
                if let Some(path) = pdf {
                    this.open_path(path, None, window, cx);
                }
            }))
            .child(self.render_toolbar(window, cx))
            .child(main)
            .child(self.render_status_bar(cx))
            .children(self.render_overlay(cx))
            // An open menu closes on a press anywhere else; this layer sits under
            // the menu (which is deferred) and over everything else.
            .when(self.open_menu.is_some(), |d| {
                d.child(
                    div()
                        .id("menu-dismiss")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_menu(cx)))
                        .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| this.close_menu(cx))),
                )
            })
    }
}

impl PdfViewer {
    /// Per-frame bookkeeping before drawing: DPI, fit zoom, deferred jumps
    /// and the current page.
    fn prepare_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.scale_factor = window.scale_factor();
        self.update_viewport(window);
        if !self.has_document() {
            return;
        }
        self.refresh_fit_zoom(cx);

        if let Some(page) = self.pending_jump {
            // Wait until the view has a real size so the fit zoom is final.
            let laid_out = f32::from(self.scroll_handle.bounds().size.height) > 10.0;
            if laid_out {
                self.pending_jump = None;
                self.jump_to_page(page, window, cx);
            } else {
                cx.notify();
            }
        } else if self.view_mode != ViewMode::SinglePage {
            self.sync_current_page_from_scroll(window, cx);
        }
    }
}
