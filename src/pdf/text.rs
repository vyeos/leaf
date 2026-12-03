//! Text extraction: per-character boxes (for selection), search and outline.
//!
//! All positions are returned as [`NormRect`]s, fractions of the page size
//! with the origin at the top-left, so the UI can scale them to any zoom.

use super::engine::PDFIUM_MUTEX;
use pdfium_render::prelude::*;

/// A rectangle in page-relative units (0..1), origin top-left.
#[derive(Clone, Copy, Debug)]
pub struct NormRect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl NormRect {
    pub fn from_pdf_rect(rect: PdfRect, page_w: f32, page_h: f32) -> Self {
        let w = page_w.max(1.0);
        let h = page_h.max(1.0);
        let left = (rect.left().value / w).clamp(0.0, 1.0);
        let right = (rect.right().value / w).clamp(0.0, 1.0);
        let top = ((h - rect.top().value) / h).clamp(0.0, 1.0);
        let bottom = ((h - rect.bottom().value) / h).clamp(0.0, 1.0);

        Self {
            left,
            top,
            width: (right - left).max(0.0),
            height: (bottom - top).max(0.0),
        }
    }

    pub fn center(&self) -> (f32, f32) {
        (self.left + self.width * 0.5, self.top + self.height * 0.5)
    }
}

#[derive(Clone, Debug)]
pub struct PageChar {
    pub ch: char,
    pub rect: NormRect,
}

pub fn extract_page_chars(doc: &PdfDocument, page_index: usize) -> anyhow::Result<Vec<PageChar>> {
    let _guard = PDFIUM_MUTEX.lock().unwrap();
    let page = doc
        .pages()
        .get(page_index as i32)
        .map_err(|e| anyhow::anyhow!("Page {page_index} not found: {e}"))?;
    let page_w = page.width().value.max(1.0);
    let page_h = page.height().value.max(1.0);
    let text = page.text()?;

    let mut chars = Vec::new();
    for ch in text.chars().iter() {
        let Some(unicode) = ch.unicode_char() else {
            continue;
        };
        let Ok(rect) = ch.loose_bounds().or_else(|_| ch.tight_bounds()) else {
            continue;
        };
        chars.push(PageChar {
            ch: unicode,
            rect: NormRect::from_pdf_rect(rect, page_w, page_h),
        });
    }

    Ok(chars)
}

/// All text on one page, in the order PDFium reports it.
pub fn page_text(doc: &PdfDocument, page_index: usize) -> anyhow::Result<String> {
    let _guard = PDFIUM_MUTEX.lock().unwrap();
    let page = doc
        .pages()
        .get(page_index as i32)
        .map_err(|e| anyhow::anyhow!("Page {page_index} not found: {e}"))?;
    Ok(page.text()?.all())
}

#[derive(Clone, Debug)]
pub struct SearchMatch {
    pub page_index: usize,
    pub rects: Vec<NormRect>,
}

pub fn search_document(doc: &PdfDocument, query: &str, match_case: bool) -> Vec<SearchMatch> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let _guard = PDFIUM_MUTEX.lock().unwrap();
    let options = PdfSearchOptions::new().match_case(match_case);
    let mut matches = Vec::new();

    for (page_index, page) in doc.pages().iter().enumerate() {
        let page_w = page.width().value.max(1.0);
        let page_h = page.height().value.max(1.0);
        let Ok(text) = page.text() else {
            continue;
        };
        let Ok(search) = text.search(trimmed, &options) else {
            continue;
        };
        for segments in search.iter(PdfSearchDirection::SearchForward) {
            let rects: Vec<NormRect> = segments
                .iter()
                .map(|seg| NormRect::from_pdf_rect(seg.bounds(), page_w, page_h))
                .collect();
            if !rects.is_empty() {
                matches.push(SearchMatch { page_index, rects });
            }
        }
    }

    matches
}

/// One entry of the document outline (bookmarks), flattened depth-first.
#[derive(Clone, Debug)]
pub struct OutlineItem {
    pub title: String,
    pub depth: usize,
    pub page_index: Option<usize>,
}

pub fn load_outline(doc: &PdfDocument) -> Vec<OutlineItem> {
    fn page_of(bookmark: &PdfBookmark) -> Option<usize> {
        if let Some(dest) = bookmark.destination() {
            if let Ok(idx) = dest.page_index() {
                return Some(idx as usize);
            }
        }
        if let Some(PdfAction::LocalDestination(action)) = bookmark.action() {
            if let Ok(dest) = action.destination() {
                if let Ok(idx) = dest.page_index() {
                    return Some(idx as usize);
                }
            }
        }
        None
    }

    fn walk(bookmark: PdfBookmark, depth: usize, out: &mut Vec<OutlineItem>) {
        if out.len() > 5000 || depth > 16 {
            return;
        }
        let title = bookmark.title().unwrap_or_default().trim().to_string();
        out.push(OutlineItem {
            title: if title.is_empty() {
                "(untitled)".into()
            } else {
                title
            },
            depth,
            page_index: page_of(&bookmark),
        });
        for child in bookmark.iter_direct_children() {
            walk(child, depth + 1, out);
        }
    }

    let _guard = PDFIUM_MUTEX.lock().unwrap();
    let mut out = Vec::new();
    // `root()` is the first top-level bookmark. `iter_siblings()` skips the
    // bookmark it is called on, so walk the root itself first.
    if let Some(root) = doc.bookmarks().root() {
        let rest = root.iter_siblings();
        walk(root, 0, &mut out);
        for top in rest {
            walk(top, 0, &mut out);
        }
    }
    out
}
