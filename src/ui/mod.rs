//! Everything that draws. Each file renders one region of the window:
//!
//! ```text
//! ┌─ titlebar: sidebar toggle, tabs ───────────── the app's actions ─┐
//! │ sidebar │ document_view, with the find_bar over or above it      │
//! │         │   or stage: nothing open / can't open                  │
//! │         │          bars: the controls, as islands or one bar     │
//! overlays: dialogs (properties, password) and Settings
//! full screen: the title bar and the controls float over the pages
//! ```
//!
//! The pieces they are made of are in [`crate::family::kit`]; what only Leaf
//! needs is here: [`scrollbar`] and [`text`]. Colors and sizes are in
//! [`crate::theme`]; the rules behind them in docs/DESIGN.md.

mod bars;
mod document_view;
mod find_bar;
pub(crate) mod list_stop;
mod overlays;
#[cfg(target_os = "linux")]
pub mod print_dialog;
pub mod scrollbar;
mod sidebar;
mod stage;
mod tabs;
mod text;
mod titlebar;

pub use crate::family::input;

pub use tabs::tab_drag_preview;

use crate::family::kit::{self, ISLAND_H};
use crate::theme::{self, size};
use crate::viewer::chrome::{Chrome, FADE};
use crate::viewer::layout::ISLANDS_APART;
use crate::viewer::{Layout, PdfViewer, SidebarTab, ViewMode};
use gpui::{prelude::*, *};

/// Narrowest page area where a message in the middle clears the find bar.
const MESSAGE_BESIDE_FIND_W: f32 = 1100.;

impl Render for PdfViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prepare_frame(window, cx);

        // Work out which pages to build, and ask the engine for their images.
        let layout = self.layout();
        let (_, scroll_y) = self.scroll_position();
        let (_, vh) = self.viewport_size();
        let visible: Vec<usize> = layout.visible(scroll_y, scroll_y + vh, 1).iter().map(|s| s.index).collect();
        let thumbs = (self.has_document() && self.sidebar_open && self.sidebar_tab == SidebarTab::Thumbnails)
            .then(|| self.visible_thumb_range());
        self.plan_images(&layout, thumbs, cx);
        self.empty_trash(window, cx);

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
            .when(self.frame.sidebar > 0., |d| d.child(self.render_sidebar(cx)))
            .child(self.render_page_area(&layout, &visible, window, cx))
            // Drop a PDF anywhere to open it. The ring is drawn over the content
            // rather than as its border, so it takes no room when nothing is dragged.
            .child(
                div()
                    .id("drop-ring")
                    .absolute()
                    .inset(px(size::DROP_GAP))
                    .rounded(theme::r(theme::round::CARD))
                    .border(px(size::DROP_EDGE))
                    .border_color(gpui::transparent_black())
                    .drag_over::<ExternalPaths>(|style, _, _, _| {
                        style.border_color(theme::accent()).bg(theme::accent_subtle())
                    }),
            );

        let fullscreen = self.frame.fullscreen;
        let root = kit::window_root("root", &self.focus_handle, window).key_context(self.root_key_context(cx));
        self.on_actions(root, cx)
            .when(self.resizing_sidebar, |el| el.cursor_col_resize())
            .child(watch_pointer(cx))
            .child(document_view::hold_images(self.images_to_hold(), cx))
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
                    cx.notify();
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
            .when(!fullscreen, |d| d.child(self.render_titlebar(window, cx)))
            .child(main)
            .when(!fullscreen && !self.frame.islands && self.has_document(), |d| {
                d.child(self.render_controls(window, cx))
            })
            .children(self.render_overlay(window, cx))
            // An open menu closes on a press anywhere else; this layer sits under
            // the menu (which is deferred) and over everything else.
            .when(self.open_menu.is_some(), |d| {
                d.child(
                    kit::dismiss_layer()
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_menu(cx)))
                        .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| this.close_menu(cx))),
                )
            })
    }
}

/// Rounds the stage's corner between the title bar and the sidebar, by painting
/// what is outside of it in their color: a page can't be clipped to a round box.
fn inner_corner() -> impl IntoElement {
    let radius = theme::r(theme::round::CARD);
    // A border that reaches the square corner past the round one.
    let edge = radius * 0.5;
    div().absolute().top_0().left_0().size(radius).overflow_hidden().child(
        div()
            .absolute()
            .top(-edge)
            .left(-edge)
            .size(radius * 3. + edge)
            .rounded_tl(radius + edge)
            .border_t(edge)
            .border_l(edge)
            .border_color(theme::window()),
    )
}

/// Pointer moves and releases anywhere in the window, whatever they are over:
/// an island in the way must not stop a drag.
fn watch_pointer(cx: &mut Context<PdfViewer>) -> impl IntoElement + use<> {
    let view = cx.entity().downgrade();
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            let moves = view.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    _ = moves.update(cx, |viewer, cx| viewer.pointer_moved(event, window, cx));
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    _ = view.update(cx, |viewer, cx| viewer.pointer_released(event.position, window, cx));
                }
            });
        },
    )
    .absolute()
    .size_0()
}

impl PdfViewer {
    /// The pages (or what shows instead of them) and all that floats over
    /// them. Everything is placed in this box, so it keeps clear of the sidebar.
    fn render_page_area(
        &mut self,
        layout: &Layout,
        visible: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let has_doc = self.has_document();
        let frame = self.frame;
        let chrome = self.chrome.shown(frame.fullscreen);
        let message_top = match (frame.fullscreen, frame.find && frame.page_area().0 < MESSAGE_BESIDE_FIND_W) {
            (_, true) if frame.find_cover() > 0. => frame.find_cover() - ISLANDS_APART,
            (true, _) if chrome => ISLAND_H + ISLANDS_APART,
            _ => 0.,
        };
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(if has_doc {
                self.render_document_view(layout, visible, window, cx).into_any_element()
            } else {
                self.render_stage_state(cx).into_any_element()
            })
            .when(frame.sidebar > 0. && frame.islands && !frame.fullscreen, |d| d.child(inner_corner()))
            .children(if has_doc { self.render_note() } else { None })
            .when(has_doc && chrome && (frame.islands || frame.fullscreen), |d| {
                let controls = self.render_controls(window, cx);
                d.child(self.fade("controls", controls))
            })
            .when(frame.fullscreen && chrome, |d| {
                let bar = self.render_floating_titlebar(window, cx);
                d.child(self.fade("floating-titlebar", bar))
            })
            .children(self.render_find_over(window, cx))
            .when_some(self.osd.clone(), |d, text| {
                let at = div().absolute().top(px(message_top)).left_0().right_0();
                d.child(at.child(kit::osd(text, self.osd_gen)))
            })
    }

    /// `el` as full screen shows and hides it; as it is in a window.
    fn fade(&self, id: &'static str, el: Div) -> AnyElement {
        if !self.frame.fullscreen || theme::still() {
            return el.into_any_element();
        }
        let visible = self.chrome.visible;
        el.with_animation(
            (id, self.chrome.generation),
            Animation::new(FADE).with_easing(ease_out_quint()),
            move |el, t| el.opacity(if visible { t } else { 1. - t }),
        )
        .into_any_element()
    }

    /// Per-frame bookkeeping before drawing: DPI, fit zoom, deferred jumps
    /// and the current page.
    fn prepare_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.scale_factor = window.scale_factor();
        // Nothing drawn for a second: what page images are sent to the graphics
        // card through can go (see patches/README.md).
        #[cfg(windows)]
        {
            self._still = Some(cx.spawn(async move |_, cx| {
                let mut wait = 1000;
                loop {
                    cx.background_executor().timer(std::time::Duration::from_millis(wait)).await;
                    if !gpui_renderer_d3d11::release_upload_memory() {
                        break;
                    }
                    wait = 100;
                }
            }));
        }
        #[cfg(target_os = "linux")]
        if self.overlay != Some(crate::viewer::Overlay::Print) {
            // Closed, whichever way: what waits for its answer sees it go.
            self.print_dialog = None;
        }
        let was_fullscreen = self.frame.fullscreen;
        self.update_frame(window);
        if self.frame.fullscreen != was_fullscreen {
            self.chrome = Chrome::new();
            self.reveal_chrome(window, cx);
        }
        if !self.has_document() {
            return;
        }
        self.refresh_fit_zoom(cx);

        if let Some(page) = self.pending_jump {
            self.pending_jump = None;
            self.jump_to_page(page, window, cx);
        } else if self.view_mode != ViewMode::SinglePage {
            self.sync_current_page_from_scroll(window, cx);
        }

        if let Some(page) = self.thumb_to_reveal.take() {
            self.reveal_thumbnail(page);
        }
        // The pages may have moved under the pointer.
        self.find_hovered_link(window.mouse_position());
        // Drawn for the first time in this frame, the lists know their height in
        // the next.
        let outline_waits = self.sidebar_open
            && self.sidebar_tab == SidebarTab::Outline
            && self.outline_scroll_handle.bounds().size.height <= px(0.)
            && self.doc.as_ref().is_some_and(|d| d.outline.as_ref().is_some_and(|o| !o.is_empty()));
        if self.thumb_to_reveal.is_some() || outline_waits {
            window.request_animation_frame();
        }
    }
}
