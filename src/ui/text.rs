//! Cutting a line of text short with "…".
//!
//! GPUI 0.2.2 keeps a no-wrap text's first measurement, so in a flex row that
//! shrinks it, `truncate()` clips it in the middle of a letter instead.

use crate::family::kit::UI_SIZE;
use crate::theme;
use gpui::*;

/// The face a line is measured in, as it will be drawn.
pub struct Face {
    pub family: SharedString,
    pub size: f32,
    pub weight: FontWeight,
}

impl Face {
    /// Interface text.
    pub fn ui(weight: FontWeight) -> Self {
        Self { family: theme::ui_font(), size: theme::fs(UI_SIZE).into(), weight }
    }

    pub fn mono(size: f32) -> Self {
        Self { family: theme::mono_font(), size: theme::fs(size).into(), weight: FontWeight::NORMAL }
    }
}

/// Width of one line of text.
pub fn text_width(window: &Window, text: &str, face: &Face) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: Font { weight: face.weight, ..font(face.family.clone()) },
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().layout_line(text, px(face.size), &[run], None).width)
}

/// `text` as it is if it fits in `width`, otherwise its longest beginning
/// that fits with "…" after it.
pub fn cut_to_width(window: &Window, text: &str, face: &Face, width: f32) -> String {
    if text_width(window, text, face) <= width {
        return text.to_string();
    }
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).skip(1).collect();
    // Binary search for the most characters that still fit with the ellipsis.
    let (mut lo, mut hi) = (0, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate = format!("{}…", text[..ends[mid - 1]].trim_end());
        if text_width(window, &candidate, face) <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    match lo {
        0 => "…".to_string(),
        n => format!("{}…", text[..ends[n - 1]].trim_end()),
    }
}
