//! Text selection on a page and copying text to the clipboard.
//!
//! Click-drag selects a range, double-click a word, triple-click a line.
//! A plain click only places an anchor; nothing counts as selected until the
//! pointer moves to another character.

use super::PdfViewer;
use crate::pdf::{NormRect, PageChar, engine};
use gpui::*;

#[derive(Clone, Copy, Debug)]
pub struct TextSelection {
    pub page_index: usize,
    pub anchor_char: usize,
    pub focus_char: usize,
    /// A click without a drag: an anchor, not a selection.
    pub collapsed: bool,
}

/// A press on a page whose characters aren't here yet. The plan asks for them
/// (see [`super::rendering`]), and the press counts once they are.
#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub page: usize,
    at: (f32, f32),
    clicks: usize,
    /// Where it has been dragged to since.
    dragged: Option<(f32, f32)>,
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

    /// Converts a window position to a page-relative point (0..1, clamped).
    pub(super) fn point_on_page(&self, page_index: usize, position: Point<Pixels>) -> Option<(f32, f32)> {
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

    /// A press on a page: an anchor, a word or a line, by the click count.
    pub(crate) fn begin_selection(
        &mut self,
        page_index: usize,
        position: Point<Pixels>,
        click_count: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = self.point_on_page(page_index, position) else {
            return;
        };
        self.is_selecting = click_count <= 1;
        self.press = None;
        if self.cache.chars.contains_key(&page_index) {
            self.select_at(page_index, at, click_count);
        } else {
            self.selection = None;
            self.press = Some(Press { page: page_index, at, clicks: click_count, dragged: None });
        }
        cx.notify();
    }

    fn select_at(&mut self, page_index: usize, (nx, ny): (f32, f32), click_count: usize) {
        let Some(chars) = self.cache.chars.get(&page_index) else {
            return;
        };
        let Some(idx) = Self::nearest_char(chars, nx, ny) else {
            self.selection = None;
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
    }

    /// A page's characters are here: whoever waited for them goes on.
    pub(crate) fn chars_arrived(&mut self, page: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(press) = self.press.take_if(|p| p.page == page) {
            self.select_at(page, press.at, press.clicks);
            if let Some(to) = press.dragged {
                self.select_to(to);
            }
        }
        self.scroll_to_target(window, cx);
    }

    /// Extends the selection while dragging. Works even when the pointer
    /// leaves the page (the point is clamped to the page edge).
    pub(crate) fn extend_selection(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(page) = self.press.map(|p| p.page).or(self.selection.map(|s| s.page_index)) else {
            return;
        };
        let Some(to) = self.point_on_page(page, position) else {
            return;
        };
        if let Some(press) = &mut self.press {
            press.dragged = Some(to);
        } else if self.select_to(to) {
            cx.notify();
        }
    }

    /// Moves the selection's end; whether that changed it.
    fn select_to(&mut self, (nx, ny): (f32, f32)) -> bool {
        let Some(sel) = &mut self.selection else {
            return false;
        };
        let idx = self.cache.chars.get(&sel.page_index).and_then(|chars| Self::nearest_char(chars, nx, ny));
        match idx {
            Some(idx) if idx != sel.focus_char => {
                (sel.focus_char, sel.collapsed) = (idx, false);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn end_selection(&mut self) {
        self.is_selecting = false;
    }

    pub(crate) fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.press = None;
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
        let Some(chars) = self.cache.chars.get(&page_index) else {
            return Vec::new();
        };
        let (start, end) = sel.range();
        let end = end.min(chars.len().saturating_sub(1));
        merge_into_lines(chars.get(start..=end).unwrap_or_default())
    }

    pub(crate) fn selected_text(&self) -> Option<String> {
        let sel = self.selection.filter(|s| !s.collapsed)?;
        let chars = self.cache.chars.get(&sel.page_index)?;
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
        self.copy_text_of(self.current_page, cx);
    }

    /// Copies all the text of a page.
    pub(crate) fn copy_text_of(&mut self, page: usize, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            return;
        };
        let text = engine().ask(&doc.handle, move |doc| doc.page_text(page).unwrap_or_default());
        cx.spawn(async move |this, cx| {
            let Some(text) = text.get().await else { return };
            _ = this.update(cx, |this, cx| {
                if text.trim().is_empty() {
                    this.show_osd("This page has no selectable text.", cx);
                } else {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    this.show_osd(format!("Copied the text of page {}", page + 1), cx);
                }
            });
        })
        .detach();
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

/// Whether two characters in a row are one above the other, as on a page whose
/// text runs up or down.
fn same_column(a: &NormRect, b: &NormRect) -> bool {
    let ((ax, ay), (bx, by)) = (a.center(), b.center());
    let gap = (ay - by).abs() - (a.height + b.height) * 0.5;
    (ax - bx).abs() < a.width.max(b.width) * 0.3 && gap < a.height.max(b.height)
}

fn line_bounds(chars: &[PageChar], idx: usize) -> (usize, usize) {
    let anchor = chars[idx].rect;
    let on_line = |c: &PageChar, before: &PageChar| {
        let together = same_line(&c.rect, &anchor) || same_column(&c.rect, &before.rect);
        !matches!(c.ch, '\r' | '\n') && together
    };
    let mut start = idx;
    while start > 0 && on_line(&chars[start - 1], &chars[start]) {
        start -= 1;
    }
    let mut end = idx;
    while end + 1 < chars.len() && on_line(&chars[end + 1], &chars[end]) {
        end += 1;
    }
    (start, end)
}

/// Joins per-character boxes into one box per line, so selections render as
/// clean bars instead of a picket fence.
pub(crate) fn merge_into_lines(chars: &[PageChar]) -> Vec<NormRect> {
    merge_rects_into_lines(chars.iter().filter(|c| !c.ch.is_control()).map(|c| c.rect))
}

/// Joins boxes in reading order into one box per line.
fn merge_rects_into_lines(rects: impl IntoIterator<Item = NormRect>) -> Vec<NormRect> {
    let mut lines: Vec<NormRect> = Vec::new();
    // The box before, and whether the line runs up or down the page.
    let (mut last, mut column) = (NormRect::default(), false);
    for r in rects {
        if r.width <= 0.0 {
            continue;
        }
        let below = same_column(&last, &r);
        match lines.last_mut() {
            Some(line) if if column { below } else { same_line(line, &r) || (*line == last && below) } => {
                column = column || !same_line(line, &r);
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
            _ => {
                lines.push(r);
                column = false;
            }
        }
        last = r;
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
    fn text_running_down_the_page_is_one_box_a_line() {
        let letter = |x: f32, k: usize| rect(x, 0.1 + k as f32 * 0.02, 0.03, 0.02);
        let first = (0..20).map(|k| letter(0.50, k));
        let second = (0..5).map(|k| letter(0.46, k));
        let merged = merge_rects_into_lines(first.chain(second));
        assert_eq!(merged.len(), 2);
        assert!((merged[0].height - 0.4).abs() < 1e-5 && (merged[1].height - 0.1).abs() < 1e-5);
    }

    #[test]
    fn a_match_across_two_lines_stays_two_boxes() {
        let merged = merge_rects_into_lines([rect(0.80, 0.100, 0.10, 0.02), rect(0.10, 0.130, 0.05, 0.02)]);
        assert_eq!(merged.len(), 2);
    }
}
