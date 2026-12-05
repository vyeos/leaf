//! Text selection on a page and copying text to the clipboard.
//!
//! Click-drag selects a range, double-click a word, triple-click a line.
//! A plain click only places an anchor; nothing counts as selected until the
//! pointer moves to another character.

use super::PdfViewer;
use crate::pdf::{NormRect, PageChar, extract_page_chars, page_text};
use gpui::*;

/// Pages whose character boxes are kept for selecting text. A dense page has
/// a few thousand characters at 40-odd bytes each.
const MAX_CHAR_PAGES: usize = 8;

#[derive(Clone, Copy, Debug)]
pub struct TextSelection {
    pub page_index: usize,
    pub anchor_char: usize,
    pub focus_char: usize,
    /// A click without a drag: an anchor, not a selection.
    pub collapsed: bool,
}

impl TextSelection {
    pub fn range(&self) -> (usize, usize) {
        if self.anchor_char <= self.focus_char {
            (self.anchor_char, self.focus_char)
        } else {
            (self.focus_char, self.anchor_char)
        }
    }
}

impl PdfViewer {
    pub(crate) fn has_selection(&self) -> bool {
        self.selection.is_some_and(|s| !s.collapsed)
    }

    fn ensure_page_chars(&mut self, page_index: usize) -> Option<&Vec<PageChar>> {
        if !self.page_chars_cache.contains_key(&page_index) {
            // Make room: drop the page farthest from this one, never the
            // page holding the selection.
            let selected = self.selection.map(|s| s.page_index);
            while self.page_chars_cache.len() >= MAX_CHAR_PAGES {
                let far = self
                    .page_chars_cache
                    .keys()
                    .copied()
                    .filter(|&k| Some(k) != selected)
                    .max_by_key(|&k| k.abs_diff(page_index));
                let Some(far) = far else { break };
                self.page_chars_cache.remove(&far);
            }
            let doc = self.doc.as_ref()?;
            if let Ok(chars) = extract_page_chars(&doc.handle, page_index) {
                self.page_chars_cache.insert(page_index, chars);
            }
        }
        self.page_chars_cache.get(&page_index)
    }

    /// Converts a window position to a page-relative point (0..1, clamped).
    fn point_on_page(&self, page_index: usize, position: Point<Pixels>) -> Option<(f32, f32)> {
        let slot = self.layout().slot(page_index).copied()?;
        let bounds = self.scroll_handle.bounds();
        let (sx, sy) = self.scroll_position();
        let x = f32::from(position.x - bounds.origin.x) + sx;
        let y = f32::from(position.y - bounds.origin.y) + sy;
        Some((
            ((x - slot.x) / slot.w).clamp(0.0, 1.0),
            ((y - slot.y) / slot.h).clamp(0.0, 1.0),
        ))
    }

    fn nearest_char(chars: &[PageChar], nx: f32, ny: f32) -> Option<usize> {
        chars
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.ch.is_control())
            .map(|(i, c)| {
                let (cx, cy) = c.rect.center();
                // Weight vertical distance more so we stay on the line under
                // the pointer.
                let dx = cx - nx;
                let dy = (cy - ny) * 2.5;
                (i, dx * dx + dy * dy)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    pub(crate) fn begin_selection(
        &mut self,
        page_index: usize,
        position: Point<Pixels>,
        click_count: usize,
        cx: &mut Context<Self>,
    ) {
        let Some((nx, ny)) = self.point_on_page(page_index, position) else {
            return;
        };
        let Some(chars) = self.ensure_page_chars(page_index) else {
            return;
        };
        let Some(idx) = Self::nearest_char(chars, nx, ny) else {
            self.selection = None;
            cx.notify();
            return;
        };

        let (start, end, collapsed) = match click_count {
            2 => {
                let (s, e) = word_bounds(chars, idx);
                (s, e, false)
            }
            n if n >= 3 => {
                let (s, e) = line_bounds(chars, idx);
                (s, e, false)
            }
            _ => (idx, idx, true),
        };
        self.selection = Some(TextSelection {
            page_index,
            anchor_char: start,
            focus_char: end,
            collapsed,
        });
        self.is_selecting = click_count <= 1;
        cx.notify();
    }

    /// Extends the selection while dragging. Works even when the pointer
    /// leaves the page (the point is clamped to the page edge).
    pub(crate) fn extend_selection(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(sel) = self.selection else {
            return;
        };
        let Some((nx, ny)) = self.point_on_page(sel.page_index, position) else {
            return;
        };
        let Some(chars) = self.page_chars_cache.get(&sel.page_index) else {
            return;
        };
        if let Some(idx) = Self::nearest_char(chars, nx, ny) {
            if idx != sel.focus_char {
                self.selection = Some(TextSelection {
                    focus_char: idx,
                    collapsed: false,
                    ..sel
                });
                cx.notify();
            }
        }
    }

    pub(crate) fn end_selection(&mut self) {
        self.is_selecting = false;
    }

    pub(crate) fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if self.selection.take().is_some() {
            cx.notify();
        }
    }

    /// Highlight rectangles for the selection on `page_index`, one per line.
    pub(crate) fn selection_rects(&self, page_index: usize) -> Vec<NormRect> {
        let Some(sel) = self.selection.filter(|s| !s.collapsed && s.page_index == page_index)
        else {
            return Vec::new();
        };
        let Some(chars) = self.page_chars_cache.get(&page_index) else {
            return Vec::new();
        };
        let (start, end) = sel.range();
        let end = end.min(chars.len().saturating_sub(1));
        merge_into_lines(chars.get(start..=end).unwrap_or_default())
    }

    pub(crate) fn selected_text(&self) -> Option<String> {
        let sel = self.selection.filter(|s| !s.collapsed)?;
        let chars = self.page_chars_cache.get(&sel.page_index)?;
        let (start, end) = sel.range();
        let text: String = chars.get(start..=end.min(chars.len().checked_sub(1)?))?
            .iter()
            .map(|c| c.ch)
            .collect();
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        (!text.trim().is_empty()).then_some(text)
    }

    pub(crate) fn copy_selection(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.selected_text() else {
            return;
        };
        let count = text.chars().count();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.show_osd(format!("Copied {count} characters"), cx);
    }

    pub(crate) fn copy_page_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            return;
        };
        match page_text(&doc.handle, self.current_page) {
            Ok(text) if !text.trim().is_empty() => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.show_osd(format!("Copied the text of page {}", self.current_page + 1), cx);
            }
            _ => self.show_osd("This page has no selectable text.", cx),
        }
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\'' || c == '-'
}

fn word_bounds(chars: &[PageChar], idx: usize) -> (usize, usize) {
    if !is_word_char(chars[idx].ch) {
        return (idx, idx);
    }
    let mut start = idx;
    while start > 0 && is_word_char(chars[start - 1].ch) {
        start -= 1;
    }
    let mut end = idx;
    while end + 1 < chars.len() && is_word_char(chars[end + 1].ch) {
        end += 1;
    }
    (start, end)
}

fn same_line(a: &NormRect, b: &NormRect) -> bool {
    let (_, ay) = a.center();
    let (_, by) = b.center();
    (ay - by).abs() < a.height.max(b.height).max(0.002) * 0.6
}

fn line_bounds(chars: &[PageChar], idx: usize) -> (usize, usize) {
    let anchor = chars[idx].rect;
    let on_line = |c: &PageChar| !matches!(c.ch, '\r' | '\n') && same_line(&c.rect, &anchor);
    let mut start = idx;
    while start > 0 && on_line(&chars[start - 1]) {
        start -= 1;
    }
    let mut end = idx;
    while end + 1 < chars.len() && on_line(&chars[end + 1]) {
        end += 1;
    }
    (start, end)
}

/// Joins per-character boxes into one box per line, so selections render as
/// clean bars instead of a picket fence.
fn merge_into_lines(chars: &[PageChar]) -> Vec<NormRect> {
    merge_rects_into_lines(chars.iter().filter(|c| !c.ch.is_control()).map(|c| c.rect))
}

/// Joins boxes in reading order into one box per line. Search uses it too:
/// PDFium gives a match as several boxes of different heights (a capital,
/// then lower-case letters), which would draw as a ragged highlight.
pub(crate) fn merge_rects_into_lines(rects: impl IntoIterator<Item = NormRect>) -> Vec<NormRect> {
    let mut lines: Vec<NormRect> = Vec::new();
    for r in rects {
        if r.width <= 0.0 {
            continue;
        }
        match lines.last_mut() {
            Some(line) if same_line(line, &r) => {
                let left = line.left.min(r.left);
                let top = line.top.min(r.top);
                let right = (line.left + line.width).max(r.left + r.width);
                let bottom = (line.top + line.height).max(r.top + r.height);
                *line = NormRect {
                    left,
                    top,
                    width: right - left,
                    height: bottom - top,
                };
            }
            _ => lines.push(r),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::merge_rects_into_lines;
    use crate::pdf::NormRect;

    fn rect(left: f32, top: f32, width: f32, height: f32) -> NormRect {
        NormRect { left, top, width, height }
    }

    #[test]
    fn boxes_on_one_line_become_one() {
        // A tall capital, then shorter lower-case letters on the same baseline.
        let merged = merge_rects_into_lines([rect(0.10, 0.100, 0.02, 0.030), rect(0.12, 0.108, 0.06, 0.022)]);
        assert_eq!(merged.len(), 1);
        let m = merged[0];
        assert!((m.left - 0.10).abs() < 1e-6 && (m.top - 0.100).abs() < 1e-6);
        assert!((m.width - 0.08).abs() < 1e-6 && (m.height - 0.030).abs() < 1e-6);
    }

    #[test]
    fn a_match_across_two_lines_stays_two_boxes() {
        let merged = merge_rects_into_lines([rect(0.80, 0.100, 0.10, 0.02), rect(0.10, 0.130, 0.05, 0.02)]);
        assert_eq!(merged.len(), 2);
    }
}
