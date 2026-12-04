//! Keyboard shortcuts and the page-number box.
//!
//! The full list is shown in the app with F1 (see `ui::overlays`); keep the
//! two in step via [`SHORTCUTS`].

use super::{Overlay, PdfViewer, ZoomMode};
use crate::ui::input::{InputEvent, TextInput};
use gpui::*;

/// (keys, action) pairs shown in the shortcuts overlay.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+O", "Open a PDF"),
    ("Ctrl+F", "Find in document"),
    ("Enter / Shift+Enter", "Next / previous result"),
    ("Ctrl+C", "Copy selected text"),
    ("Ctrl+= / Ctrl+−", "Zoom in / out"),
    ("Ctrl+0", "Actual size"),
    ("Ctrl+1 / Ctrl+2", "Fit width / fit page"),
    ("Ctrl+wheel", "Zoom at the cursor"),
    ("Ctrl+G", "Go to page"),
    ("← → / PgUp PgDn", "Previous / next page"),
    ("Home / End", "First / last page"),
    ("Space / Shift+Space", "Scroll down / up"),
    ("Ctrl+B", "Show or hide the sidebar"),
    ("F11", "Full screen"),
    ("F1 or ?", "This list"),
    ("Esc", "Close / clear selection"),
];

/// Shortcut text as it should read on this system. Labels are written the
/// Windows/Linux way; on macOS Ctrl becomes ⌘, and keys a Mac keyboard lacks
/// get the Mac equivalent that `on_key_down` also accepts.
pub fn keys(label: &str) -> String {
    if !cfg!(target_os = "macos") {
        return label.to_string();
    }
    label
        .replace("Ctrl+wheel", "⌘ + scroll")
        .replace("Home / End", "⌘↑ / ⌘↓")
        .replace("Ctrl+", "⌘")
        .replace("Shift+", "⇧")
        .replace("F11", "⌃⌘F")
        .replace("Enter", "Return")
}

const ARROW_SCROLL: f32 = 64.0;

impl PdfViewer {
    pub(crate) fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mods = event.keystroke.modifiers;
        let ctrl = mods.control || mods.platform;
        let shift = mods.shift;
        let key = event.keystroke.key.as_str();
        let typing = self.text_input_focused(window, cx);

        // Modal layers swallow everything except closing them.
        if key == "escape" && self.open_menu.is_some() {
            self.close_menu(cx);
            cx.stop_propagation();
            return;
        }

        if self.overlay.is_some() {
            if key == "escape" {
                self.close_overlay(window, cx);
                cx.stop_propagation();
            }
            return;
        }

        if key == "escape" {
            if self.page_input.read(cx).is_focused(window) {
                self.reset_page_input(window, cx);
                self.focus_handle.focus(window);
            } else if self.search_open {
                self.close_find(window, cx);
            } else if self.has_selection() {
                self.clear_selection(cx);
            }
            cx.stop_propagation();
            return;
        }

        // Full screen on macOS is Ctrl+Cmd+F (F11 works everywhere).
        if mods.control && mods.platform && key == "f" {
            window.toggle_fullscreen();
            cx.stop_propagation();
            return;
        }

        if ctrl {
            let handled = match key {
                // Cmd+↑ / Cmd+↓: first / last page (Mac keyboards lack Home/End).
                "up" if !typing && self.has_document() => {
                    self.jump_to_page(0, window, cx);
                    true
                }
                "down" if !typing && self.has_document() => {
                    self.jump_to_page(self.page_count().saturating_sub(1), window, cx);
                    true
                }
                "o" => {
                    self.open_dialog(window, cx);
                    true
                }
                "f" if self.has_document() => {
                    self.open_find(window, cx);
                    true
                }
                "g" if self.has_document() => {
                    self.focus_page_input(window, cx);
                    true
                }
                "b" => {
                    self.toggle_sidebar(cx);
                    true
                }
                // Let text boxes handle their own copy.
                "c" if !typing && self.has_selection() => {
                    self.copy_selection(window, cx);
                    true
                }
                "=" | "+" => {
                    self.zoom_step(1, cx);
                    true
                }
                "-" | "_" => {
                    self.zoom_step(-1, cx);
                    true
                }
                "0" => {
                    self.set_zoom_mode(ZoomMode::Custom(1.0), cx);
                    true
                }
                "1" => {
                    self.set_zoom_mode(ZoomMode::FitWidth, cx);
                    true
                }
                "2" => {
                    self.set_zoom_mode(ZoomMode::FitPage, cx);
                    true
                }
                _ => false,
            };
            if handled {
                cx.stop_propagation();
            }
            return;
        }

        match key {
            "f1" => {
                self.overlay = Some(Overlay::Shortcuts);
                cx.notify();
                return;
            }
            "f11" => {
                window.toggle_fullscreen();
                return;
            }
            "f3" => {
                self.step_search(if shift { -1 } else { 1 }, window, cx);
                return;
            }
            _ => {}
        }

        if typing {
            return;
        }

        let (_, vh) = self.viewport_size();
        match key {
            "/" if shift => {
                self.overlay = Some(Overlay::Shortcuts);
                cx.notify();
            }
            "left" | "pageup" => self.change_page(-1, window, cx),
            "right" | "pagedown" => self.change_page(1, window, cx),
            "up" => self.scroll_by(-ARROW_SCROLL, window, cx),
            "down" => self.scroll_by(ARROW_SCROLL, window, cx),
            "space" => self.scroll_by(if shift { -vh * 0.85 } else { vh * 0.85 }, window, cx),
            "home" => self.jump_to_page(0, window, cx),
            "end" => self.jump_to_page(self.page_count().saturating_sub(1), window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Shows the current page in the page box, unless the user is typing in it.
    pub(crate) fn sync_page_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_input.read(cx).is_focused(window) {
            return;
        }
        self.reset_page_input(window, cx);
    }

    pub(crate) fn reset_page_input(&self, _window: &mut Window, cx: &mut Context<Self>) {
        let text = if self.has_document() { (self.current_page + 1).to_string() } else { String::new() };
        self.page_input.update(cx, |input, cx| input.set_text(text, cx));
    }

    /// Go to page: focus the page box with its number selected.
    pub(crate) fn focus_page_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.page_input.focus_handle(cx);
        handle.focus(window);
        self.page_input.update(cx, |input, cx| input.select_all_text(cx));
    }

    pub(crate) fn on_page_input_event(
        &mut self,
        input: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Focus => input.update(cx, |input, cx| input.select_all_text(cx)),
            InputEvent::Submit { .. } => {
                let raw = input.read(cx).text().trim().to_string();
                let count = self.page_count();
                match raw.parse::<usize>() {
                    Ok(n) if count > 0 => {
                        self.focus_handle.focus(window);
                        self.jump_to_page(n.clamp(1, count) - 1, window, cx);
                        // Show the clamped value even if the page didn't change.
                        self.reset_page_input(window, cx);
                    }
                    _ => {
                        self.reset_page_input(window, cx);
                        input.update(cx, |input, cx| input.select_all_text(cx));
                    }
                }
            }
            InputEvent::Blur => self.reset_page_input(window, cx),
            InputEvent::Changed => {}
        }
    }
}
