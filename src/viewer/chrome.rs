//! Full screen: the tabs and the controls float over the pages, fade when the
//! pointer rests, and take the cursor with them.

use super::{PdfViewer, layout::ISLANDS_APART};
use crate::family::kit::{ISLAND_GAP, ISLAND_H};
use crate::platform;
use gpui::*;
use std::time::{Duration, Instant};

/// How long the pointer rests before the controls fade.
const HIDE_AFTER: Duration = Duration::from_secs(2);
pub const FADE: Duration = Duration::from_millis(180);

pub struct Chrome {
    pub visible: bool,
    /// Faded out and gone, so it no longer takes the pointer.
    pub gone: bool,
    /// Counts the changes, so each fade runs once.
    pub generation: usize,
    last_move: Instant,
    pointer: Point<Pixels>,
    _task: Option<Task<()>>,
}

impl Chrome {
    pub fn new() -> Self {
        Self {
            visible: true,
            gone: false,
            generation: 0,
            last_move: Instant::now(),
            pointer: Point::default(),
            _task: None,
        }
    }

    /// Whether to draw it in a window that is (or isn't) in full screen.
    pub fn shown(&self, fullscreen: bool) -> bool {
        !fullscreen || !self.gone
    }
}

impl PdfViewer {
    /// The pointer moved, or full screen began or ended.
    pub(crate) fn reveal_chrome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chrome.last_move = Instant::now();
        let waiting = self.chrome.visible && self.chrome._task.is_some();
        if !window.is_fullscreen() || waiting {
            return;
        }
        if !self.chrome.visible {
            self.chrome.visible = true;
            self.chrome.generation += 1;
        }
        self.chrome.gone = false;
        self.chrome._task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut wait = HIDE_AFTER;
            loop {
                cx.background_executor().timer(wait).await;
                let Ok(next) = this.update_in(cx, |viewer, window, cx| viewer.hide_if_idle(window, cx)) else { return };
                match next {
                    Some(again) => wait = again,
                    None => break,
                }
            }
            cx.background_executor().timer(FADE).await;
            _ = this.update(cx, |viewer, cx| {
                viewer.chrome.gone = !viewer.chrome.visible;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Starts the fade once the pointer has rested long enough and nothing
    /// needs the controls; until then, returns when to look again.
    fn hide_if_idle(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Duration> {
        if !window.is_fullscreen() {
            self.chrome._task = None;
            return None;
        }
        let rested = self.chrome.last_move.elapsed();
        if rested < HIDE_AFTER {
            return Some(HIDE_AFTER - rested);
        }
        if self.needs_chrome(window, cx) {
            return Some(HIDE_AFTER);
        }
        self.chrome.visible = false;
        self.chrome.generation += 1;
        // Once this view is free again: the key comes back to it.
        window.defer(cx, platform::hide_cursor);
        cx.notify();
        None
    }

    /// Something is open or being typed, or the pointer is on the tabs or the
    /// controls.
    fn needs_chrome(&self, window: &Window, cx: &App) -> bool {
        let pointer = window.mouse_position();
        let (x, y) = (f32::from(pointer.x), f32::from(pointer.y));
        let over_pages = x >= self.frame.sidebar;
        let on_tabs = y <= ISLAND_GAP + ISLAND_H + ISLANDS_APART;
        let on_controls = y >= self.frame.window.1 - self.frame.controls_cover();
        self.doc.is_none()
            || self.open_menu.is_some()
            || self.overlay.is_some()
            || self.search_open
            || self.page_input.read(cx).is_focused(window)
            || self.scroll_drag.is_some()
            || self.dragging_tab.is_some()
            || (over_pages && (on_tabs || on_controls))
    }

    /// The pointer anywhere in the window, whatever is under it. Drags that
    /// started on a page, a scrollbar or the sidebar's edge keep going when it
    /// leaves them.
    pub(crate) fn pointer_moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The system also reports moves that go nowhere.
        if event.position != self.chrome.pointer {
            self.chrome.pointer = event.position;
            self.reveal_chrome(window, cx);
        }
        if self.resizing_sidebar {
            self.resize_sidebar(f32::from(event.position.x), cx);
        } else if let Some(drag) = self.scroll_drag {
            let pointer = if drag.axis == Axis::Vertical { event.position.y } else { event.position.x };
            self.drag_scrollbar(pointer.into(), cx);
        } else if self.picking_area() && event.pressed_button == Some(MouseButton::Left) {
            self.drag_area(event.position, cx);
        } else if self.is_selecting && event.pressed_button == Some(MouseButton::Left) {
            self.extend_selection(event.position, cx);
        }
        if self.find_hovered_link(event.position) {
            cx.notify();
        }
    }

    /// The left button was let go, wherever the pointer is.
    pub(crate) fn pointer_released(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_area(cx);
        self.end_selection();
        self.release_link(at, window, cx);
        self.finish_sidebar_resize(cx);
        if self.scroll_drag.take().is_some() {
            cx.notify();
        }
    }
}
