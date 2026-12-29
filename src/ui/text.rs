//! How wide a line of text will be, where that decides what is shown.

use crate::family::kit::UI_SIZE;
use crate::theme;
use gpui::*;

/// Width of one line of interface text.
pub fn text_width(window: &Window, text: &str, weight: FontWeight) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: Font { weight, ..font(theme::ui_font()) },
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().layout_line(text, theme::fs(UI_SIZE), &[run], None).width)
}
