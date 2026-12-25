//! What a page says: its characters and where they are, and the outline.
//!
//! All positions are [`NormRect`]s, fractions of the page size with the origin
//! at the top-left, so the UI can scale them to any zoom.

use super::{
    document::{Document, PageHandle, utf16},
    links::PageLink,
};
use std::ffi::{c_double, c_int, c_void};

/// A rectangle in page-relative units (0..1), origin top-left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NormRect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl NormRect {
    /// Between two opposite corners, whichever they are, kept on the page.
    pub fn from_corners((ax, ay): (f32, f32), (bx, by): (f32, f32)) -> Self {
        let clamp = |v: f32| v.clamp(0.0, 1.0);
        let (left, right) = (clamp(ax.min(bx)), clamp(ax.max(bx)));
        let (top, bottom) = (clamp(ay.min(by)), clamp(ay.max(by)));
        Self { left, top, width: right - left, height: bottom - top }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        (self.left..=self.left + self.width).contains(&x) && (self.top..=self.top + self.height).contains(&y)
    }

    pub fn center(&self) -> (f32, f32) {
        (self.left + self.width * 0.5, self.top + self.height * 0.5)
    }
}

/// A character on a page. Its place in the page's list is its place in
/// [`Document::page_text`] and in search results too; one PDFium can't name is
/// kept as NUL, so the places agree.
#[derive(Clone, Copy, Debug)]
pub struct PageChar {
    pub ch: char,
    pub rect: NormRect,
}

/// One entry of the document outline (bookmarks), flattened depth-first.
#[derive(Clone, Debug)]
pub struct OutlineItem {
    pub title: String,
    pub depth: usize,
    pub page_index: Option<usize>,
}

/// The most outline entries read, and the deepest.
const OUTLINE_MAX: usize = 5000;
const OUTLINE_DEPTH: usize = 16;

impl Document {
    /// Runs `f` on a page's text handle and its number of characters.
    fn with_text<T>(&self, page: PageHandle, f: impl FnOnce(*mut c_void, c_int) -> T) -> anyhow::Result<T> {
        // SAFETY: a loaded page; the text handle is closed before it.
        unsafe {
            let text = self.library.FPDFText_LoadPage(page.cast());
            anyhow::ensure!(!text.is_null(), "The page's text could not be read");
            let out = f(text.cast(), self.library.FPDFText_CountChars(text).max(0));
            self.library.FPDFText_ClosePage(text);
            Ok(out)
        }
    }

    fn char_at(&self, text: *mut c_void, i: c_int) -> char {
        // SAFETY: an open text handle and an index below its count.
        let code = unsafe { self.library.FPDFText_GetUnicode(text.cast(), i) };
        char::from_u32(code).unwrap_or('\0')
    }

    /// All text on one page, one `char` for each of PDFium's characters.
    pub fn page_text(&mut self, index: usize) -> anyhow::Result<String> {
        self.with_page(index, |doc, page| {
            doc.with_text(page, |text, count| (0..count).map(|i| doc.char_at(text, i)).collect())
        })?
    }

    /// Every character on a page and where it is, for selecting and
    /// highlighting, and the page's links.
    pub fn page_words(&mut self, index: usize) -> anyhow::Result<(Vec<PageChar>, Vec<PageLink>)> {
        self.with_page(index, |doc, page| {
            doc.with_text(page, |text, count| {
                let char = |i| PageChar {
                    ch: doc.char_at(text, i),
                    rect: doc.char_box(text, i).map(|rect| doc.rect_on_page(page, rect)).unwrap_or_default(),
                };
                ((0..count).map(char).collect(), doc.links_on(page, text))
            })
        })?
    }

    /// A left, top, right and bottom of the page's content, as shown.
    pub(super) fn rect_on_page(&self, page: PageHandle, [left, top, right, bottom]: [f32; 4]) -> NormRect {
        NormRect::from_corners(self.on_page(page, left, top), self.on_page(page, right, bottom))
    }

    /// Where a point of the page's content is on the page as it is shown, which
    /// may be turned or show only part of it.
    pub(super) fn on_page(&self, page: PageHandle, x: f32, y: f32) -> (f32, f32) {
        // PDFium answers in whole pixels, so of a page drawn very large.
        const SIZE: c_int = 1 << 20;
        let (mut px, mut py) = (0, 0);
        // SAFETY: a loaded page, and room for what is written.
        unsafe {
            let (x, y) = (x as c_double, y as c_double);
            self.library.FPDF_PageToDevice(page.cast(), 0, 0, SIZE, SIZE, 0, x, y, &mut px, &mut py);
        }
        (px as f32 / SIZE as f32, py as f32 / SIZE as f32)
    }

    /// A character's left, top, right and bottom in points: as high as its
    /// line where PDFium knows that, or else as its shape.
    fn char_box(&self, text: *mut c_void, i: c_int) -> Option<[f32; 4]> {
        // `FS_RECTF` has the same order.
        let mut loose = [0f32; 4];
        let [mut left, mut right, mut bottom, mut top] = [0f64; 4];
        // SAFETY: an open text handle, an index below its count, and room for
        // what is written.
        unsafe {
            if self.library.FPDFText_GetLooseCharBox(text.cast(), i, loose.as_mut_ptr().cast()) != 0 {
                return Some(loose);
            }
            let found = self.library.FPDFText_GetCharBox(text.cast(), i, &mut left, &mut right, &mut bottom, &mut top);
            (found != 0).then_some([left as f32, top as f32, right as f32, bottom as f32])
        }
    }

    pub fn outline(&self) -> Vec<OutlineItem> {
        let mut out = Vec::new();
        self.add_bookmarks(std::ptr::null_mut(), 0, &mut out);
        out
    }

    /// The bookmarks under `parent` (null for the top level) and theirs.
    fn add_bookmarks(&self, parent: *mut c_void, depth: usize, out: &mut Vec<OutlineItem>) {
        // SAFETY (all below): a valid document, and bookmarks it gave out.
        let mut bookmark = unsafe { self.library.FPDFBookmark_GetFirstChild(self.handle.cast(), parent.cast()) };
        // The bound also ends a broken file's endless ring of siblings.
        while !bookmark.is_null() && out.len() < OUTLINE_MAX {
            let title = utf16(|buf, len| unsafe { self.library.FPDFBookmark_GetTitle(bookmark, buf, len) });
            let title = title.trim();
            out.push(OutlineItem {
                title: if title.is_empty() { "(untitled)".into() } else { title.into() },
                depth,
                page_index: self.bookmark_page(bookmark.cast()),
            });
            if depth < OUTLINE_DEPTH {
                self.add_bookmarks(bookmark.cast(), depth + 1, out);
            }
            bookmark = unsafe { self.library.FPDFBookmark_GetNextSibling(self.handle.cast(), bookmark) };
        }
    }

    fn bookmark_page(&self, bookmark: *mut c_void) -> Option<usize> {
        const GO_TO: u32 = 1;
        let (lib, doc) = (self.library, self.handle);
        // SAFETY: a valid document and a bookmark of it; each handle is
        // checked before it is used.
        unsafe {
            let mut dest = lib.FPDFBookmark_GetDest(doc.cast(), bookmark.cast());
            if dest.is_null() {
                let action = lib.FPDFBookmark_GetAction(bookmark.cast());
                if action.is_null() || lib.FPDFAction_GetType(action) as u32 != GO_TO {
                    return None;
                }
                dest = lib.FPDFAction_GetDest(doc.cast(), action);
            }
            if dest.is_null() {
                return None;
            }
            usize::try_from(lib.FPDFDest_GetDestPageIndex(doc.cast(), dest)).ok()
        }
    }
}
