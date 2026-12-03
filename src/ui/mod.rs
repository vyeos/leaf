//! Everything that draws. Each file renders one region of the window:
//!
//! ```text
//! ┌──────────────────────── toolbar ─────────────────────────┐
//! │ sidebar │ document_view (+ find_bar floating top-right)  │
//! ├──────────────────────── status_bar ──────────────────────┤
//! overlays: welcome screen, dialogs, drop target
//! ```
//!
//! [`theme`] holds the design tokens; [`widgets`] small shared pieces.

mod document_view;
mod find_bar;
mod overlays;
mod sidebar;
mod status_bar;
pub mod theme;
mod toolbar;
mod widgets;

use crate::viewer::{PdfViewer, SidebarTab, ViewMode};
use gpui_kit::{prelude::FluentBuilder, *};
use theme::color;

impl Render for PdfViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prepare_frame(window, cx);

        // Work out which pages to build and ask the worker for their images.
        let layout = self.layout();
        let (_, scroll_y) = self.scroll_position();
        let (_, vh) = self.viewport_size();
        let visible: Vec<usize> = layout
            .visible(scroll_y, scroll_y + vh, 1)
            .iter()
            .map(|s| s.index)
            .collect();
        let thumbs = (self.has_document()
            && self.sidebar_open
            && self.sidebar_tab == SidebarTab::Thumbnails)
            .then(|| self.visible_thumb_range());
        self.request_renders(&visible, thumbs);

        let main = div()
            .flex()
            .flex_1()
            .min_h_0()
            .when(self.sidebar_open, |el| el.child(self.render_sidebar(cx)))
            .child(if self.has_document() {
                self.render_document_view(&layout, &visible, cx).into_any_element()
            } else {
                self.render_welcome(cx).into_any_element()
            });

        div()
            .id("root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(color::BACKGROUND))
            .text_color(rgb(color::TEXT))
            .when(self.resizing_sidebar, |el| el.cursor_col_resize())
            // Drags that started on a page or the sidebar edge keep working
            // when the pointer leaves them.
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.resizing_sidebar {
                    this.resize_sidebar(event.position.x.into(), cx);
                } else if this.is_selecting && event.pressed_button == Some(MouseButton::Left) {
                    this.extend_selection(event.position, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.end_selection();
                    this.finish_sidebar_resize(cx);
                }),
            )
            // Drop a PDF anywhere to open it.
            .drag_over::<ExternalPaths>(|style, _, _, _| style.bg(rgba(color::DROP_TINT)))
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
