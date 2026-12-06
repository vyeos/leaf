//! Everything that draws. Each file renders one region of the window:
//!
//! ```text
//! ┌──────────────────────── titlebar ────────────────────────┐
//! │ sidebar │ document_view (find_bar docked on top)          │
//! │         │   or stage: nothing open / can't open           │
//! ├──────────────────────── bars: control bar ───────────────┤
//! help: the "?" shortcuts panel, over the content
//! overlays: dialogs (properties, password)
//! full screen: the title bar hides
//! ```
//!
//! [`widgets`] holds the small shared pieces (buttons, labels, keys,
//! tooltips, the on-screen message), [`menu`] the drop-down menus,
//! [`scrollbar`] the scroll bars and [`input`] the text box. Colors and fonts
//! are in [`crate::theme`]; the rules behind them in docs/DESIGN.md.

mod bars;
mod document_view;
mod find_bar;
mod help;
mod info;
pub mod input;
mod menu;
mod overlays;
pub mod scrollbar;
mod sidebar;
mod stage;
mod tabs;
mod titlebar;
pub mod widgets;

pub use tabs::tab_drag_preview;

use crate::theme::{self, UI_FONT, size};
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

        // The content: sidebar and pages (or the empty state). Focus lives in the
        // reading area inside it (see `document_view` and `stage`), not on the window
        // root: GPUI marks mouse-downs inside a focusable element as handled, which on
        // Windows would swallow the title bar's press and stop the OS dragging the window.
        let main = div()
            .id("content")
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .when(self.sidebar_open && self.has_document(), |el| el.child(self.render_sidebar(cx)))
            .child(if self.has_document() {
                self.render_document_view(&layout, &visible, cx).into_any_element()
            } else {
                self.render_stage_state(window, cx).into_any_element()
            })
            .when_some(self.osd.clone(), |d, text| d.child(widgets::osd(text, self.osd_gen)))
            // Drop a PDF anywhere to open it. The ring is drawn over the content
            // rather than as its border, so it takes no room when nothing is dragged.
            .child(
                div()
                    .id("drop-ring")
                    .absolute()
                    .inset_0()
                    .border(px(size::DROP_EDGE))
                    .border_color(gpui::transparent_black())
                    .drag_over::<ExternalPaths>(|style, _, _, _| style.border_color(theme::accent()).bg(theme::accent_subtle())),
            )
            .when(self.shortcuts_open(), |d| d.child(self.render_help(cx)))
            .when(self.settings_open(), |d| d.child(self.family.clone()));

        let root = div().id("root").key_context(self.root_key_context());
        self.on_actions(root, cx)
            .relative()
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
                    this.resize_sidebar(f32::from(event.position.x), cx);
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
                    let was_dragging_tab = this.dragging_tab.take().is_some();
                    if this.scroll_drag.take().is_some() || was_dragging_tab {
                        cx.notify();
                    }
                }),
            )
            // A tab let go outside the window moves to the window under the
            // pointer, or a new one. The OS keeps sending the mouse to this
            // window while the button is down, so the release lands here.
            // This also fires over occluding children inside the window, so
            // check the pointer really left.
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    let Some(tab_id) = this.dragging_tab.take() else {
                        return;
                    };
                    let size = window.viewport_size();
                    let p = event.position;
                    let inside = p.x >= px(0.) && p.y >= px(0.) && p.x < size.width && p.y < size.height;
                    if !inside {
                        this.drop_tab_outside(tab_id, p, window, cx);
                    }
                }),
            )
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
            .when(!window.is_fullscreen(), |d| d.child(self.render_titlebar(window, cx)))
            .child(main)
            .child(self.render_control_bar(window, cx))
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
