//! Links on a page: to a place in the document, or to the web. Those the
//! document says are links, and web addresses written out in its text.
//!
//! Only `http`, `https` and `mailto` addresses count. A PDF can also ask to
//! start a program or open another file, and Leaf doesn't.

use super::{
    document::{Document, PageHandle},
    text::NormRect,
};
use std::{
    ffi::{c_double, c_int, c_ulong, c_void},
    ptr::null_mut,
};

#[derive(Clone, Debug, PartialEq)]
pub enum LinkTarget {
    Page {
        index: usize,
        /// A point in the page's own coordinates: see [`Document::down_page`].
        at: Option<(f32, f32)>,
    },
    Web(String),
}

/// Part of a page that leads somewhere. A link over two lines is two of them.
#[derive(Clone, Debug, PartialEq)]
pub struct PageLink {
    pub rect: NormRect,
    pub target: LinkTarget,
}

/// The most links read from one page.
const LINKS_MAX: usize = 2000;
/// Longer addresses are no use to anyone, and slow to show.
const ADDRESS_MAX: usize = 4096;

// What kind of thing an action does.
const GO_TO: c_ulong = 1;
const URI: c_ulong = 3;

/// An address safe to hand to the system, tidied up; `None` for any other.
fn web_address(raw: &str) -> Option<String> {
    let raw = raw.trim();
    // Invisible characters could make it read as another address.
    let hidden = |c: char| {
        c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
    };
    if raw.len() > ADDRESS_MAX || raw.contains(hidden) {
        return None;
    }
    let starts = |with: &str| raw.get(..with.len()).is_some_and(|start| start.eq_ignore_ascii_case(with));
    let address = match raw {
        _ if starts("http://") || starts("https://") || starts("mailto:") => raw.to_string(),
        _ if starts("www.") => format!("https://{raw}"),
        _ => return None,
    };
    let (scheme, rest) = address.split_once(':')?;
    // More than just "https://".
    let whole = !rest.trim_start_matches('/').is_empty();
    whole.then(|| format!("{}:{}", scheme.to_ascii_lowercase(), rest.replace(' ', "%20")))
}

impl Document {
    /// The links on a page, `text` being its text handle. Earlier ones win
    /// where they overlap.
    pub(super) fn links_on(&self, page: PageHandle, text: *mut c_void) -> Vec<PageLink> {
        let mut links = self.link_annotations(page);
        let marked = links.len();
        for link in self.written_links(page, text) {
            // Mostly the text under a link the document marks itself.
            let (x, y) = link.rect.center();
            if !links[..marked].iter().any(|l| l.rect.contains(x, y)) {
                links.push(link);
            }
        }
        links
    }

    fn link_annotations(&self, page: PageHandle) -> Vec<PageLink> {
        let mut links = Vec::new();
        let (mut from, mut link) = (0, null_mut());
        // SAFETY (all below): a loaded page, links it gave out, and room for
        // what is written.
        while links.len() < LINKS_MAX && unsafe { self.library.FPDFLink_Enumerate(page.cast(), &mut from, &mut link) } != 0 {
            // `FS_RECTF`: left, top, right, bottom.
            let mut rect = [0f32; 4];
            if unsafe { self.library.FPDFLink_GetAnnotRect(link, rect.as_mut_ptr().cast()) } == 0 {
                continue;
            }
            if let Some(target) = self.link_target(link.cast()) {
                links.push(PageLink { rect: self.rect_on_page(page, rect), target });
            }
        }
        links
    }

    fn link_target(&self, link: *mut c_void) -> Option<LinkTarget> {
        let (lib, doc) = (self.library, self.handle);
        // SAFETY: a valid document and a link of it; each handle is checked
        // before it is used.
        unsafe {
            // The action first: for one that opens another file,
            // `FPDFLink_GetDest` gives the place in that file as if in this one.
            let action = lib.FPDFLink_GetAction(link.cast());
            if action.is_null() {
                return self.place(lib.FPDFLink_GetDest(doc.cast(), link.cast()).cast());
            }
            #[allow(clippy::unnecessary_cast)] // Not the same type on every system.
            match lib.FPDFAction_GetType(action) as c_ulong {
                GO_TO => self.place(lib.FPDFAction_GetDest(doc.cast(), action).cast()),
                URI => {
                    let len = lib.FPDFAction_GetURIPath(doc.cast(), action, null_mut(), 0) as usize;
                    let mut bytes = vec![0u8; len.min(ADDRESS_MAX * 2)];
                    lib.FPDFAction_GetURIPath(doc.cast(), action, bytes.as_mut_ptr().cast(), bytes.len() as c_ulong);
                    let end = bytes.iter().position(|&b| b == 0).unwrap_or(0);
                    web_address(std::str::from_utf8(&bytes[..end]).ok()?).map(LinkTarget::Web)
                }
                _ => None,
            }
        }
    }

    /// Where in this document a destination is.
    fn place(&self, dest: *mut c_void) -> Option<LinkTarget> {
        // The ways to show a page that say how far down it to go.
        const XYZ: c_ulong = 1;
        const FIT_WIDTH: c_ulong = 3;
        const FIT_BOX_WIDTH: c_ulong = 7;
        if dest.is_null() {
            return None;
        }
        // SAFETY: a valid document and a destination in it, and room for what
        // is written: a view has at most four numbers.
        unsafe {
            let index = usize::try_from(self.library.FPDFDest_GetDestPageIndex(self.handle.cast(), dest.cast())).ok()?;
            let (mut count, mut view) = (0, [0f32; 4]);
            #[allow(clippy::unnecessary_cast)] // As above.
            let kind = self.library.FPDFDest_GetView(dest.cast(), &mut count, view.as_mut_ptr()) as c_ulong;
            let at = match kind {
                XYZ => {
                    let (mut has_x, mut has_y, mut has_zoom) = (0, 0, 0);
                    let (mut x, mut y, mut zoom) = (0., 0., 0.);
                    let has = (&mut has_x, &mut has_y, &mut has_zoom);
                    self.library.FPDFDest_GetLocationInPage(dest.cast(), has.0, has.1, has.2, &mut x, &mut y, &mut zoom);
                    (has_y != 0).then_some((x, y))
                }
                FIT_WIDTH | FIT_BOX_WIDTH if count > 0 => Some((0., view[0])),
                _ => None,
            };
            Some(LinkTarget::Page { index, at })
        }
    }

    /// Web and e-mail addresses in the page's text.
    fn written_links(&self, page: PageHandle, text: *mut c_void) -> Vec<PageLink> {
        let lib = self.library;
        let mut links = Vec::new();
        // SAFETY: an open text handle; the list is closed before it, indexes
        // are below their counts, and buffers as long as they are said to be.
        unsafe {
            let list = lib.FPDFLink_LoadWebLinks(text.cast());
            if list.is_null() {
                return links;
            }
            for i in 0..lib.FPDFLink_CountWebLinks(list) {
                let len = lib.FPDFLink_GetURL(list, i, null_mut(), 0).clamp(0, ADDRESS_MAX as c_int);
                let mut units = vec![0u16; len as usize];
                lib.FPDFLink_GetURL(list, i, units.as_mut_ptr(), len);
                let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
                let Some(address) = web_address(&String::from_utf16_lossy(&units[..end])) else { continue };
                for k in 0..lib.FPDFLink_CountRects(list, i) {
                    let [mut left, mut top, mut right, mut bottom]: [c_double; 4] = [0.; 4];
                    if links.len() < LINKS_MAX
                        && lib.FPDFLink_GetRect(list, i, k, &mut left, &mut top, &mut right, &mut bottom) != 0
                    {
                        let rect = self.rect_on_page(page, [left, top, right, bottom].map(|v| v as f32));
                        links.push(PageLink { rect, target: LinkTarget::Web(address.clone()) });
                    }
                }
            }
            lib.FPDFLink_CloseWebLinks(list);
        }
        links
    }

    /// How far down a page, as it is shown, a point of [`LinkTarget::Page`] is.
    pub fn down_page(&mut self, index: usize, (x, y): (f32, f32)) -> Option<f32> {
        self.with_page(index, |doc, page| doc.on_page(page, x, y).1.clamp(0., 1.)).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::fixtures::{self, TestPdf};

    #[test]
    fn only_web_and_mail_addresses() {
        let ok = |raw: &str| web_address(raw).unwrap();
        assert_eq!(ok("https://example.com/a?b=c#d"), "https://example.com/a?b=c#d");
        assert_eq!(ok(" HTTP://Example.com/A b "), "http://Example.com/A%20b");
        assert_eq!(ok("mailto:someone@example.com"), "mailto:someone@example.com");
        assert_eq!(ok("www.example.com"), "https://www.example.com");
        let bad = [
            "", "https://", "mailto:", "file:///etc/passwd", "javascript:alert(1)", "C:\\Windows\\notepad.exe", "smb://host/x",
            "https", "httpsx://a", "https://a\nb", "https://a.com/\u{202E}moc.b", "ftp://example.com", "\\\\host\\share",
        ];
        for raw in bad {
            assert_eq!(web_address(raw), None, "{raw:?}");
        }
        assert_eq!(web_address(&format!("https://a.com/{}", "x".repeat(ADDRESS_MAX))), None);
    }

    fn links(doc: &mut Document, page: usize) -> Vec<PageLink> {
        doc.page_words(page).unwrap().1
    }

    #[test]
    fn links_within_the_document() {
        let pdf = TestPdf::new()
            .text(&["One"])
            .text(&["Two"])
            .link(0, [72, 700, 172, 730], "/Dest [PAGE1 /XYZ 0 396 0]")
            .link(0, [72, 600, 172, 630], "/A << /S /GoTo /D [PAGE1 /FitH 198] >>")
            .link(0, [72, 500, 172, 530], "/Dest [PAGE1 /Fit]");
        fixtures::with(pdf, |doc| {
            let found = links(doc, 0);
            let at: Vec<_> = found
                .iter()
                .map(|l| match l.target {
                    LinkTarget::Page { index: 1, at } => at.and_then(|at| doc.down_page(1, at)),
                    _ => panic!("{l:?}"),
                })
                .collect();
            assert_eq!(at.len(), 3);
            assert!((at[0].unwrap() - 0.5).abs() < 0.01 && (at[1].unwrap() - 0.75).abs() < 0.01, "{at:?}");
            assert_eq!(at[2], None);
            let rect = found[0].rect;
            assert!((rect.left - 72. / 612.).abs() < 0.01 && (rect.top - 62. / 792.).abs() < 0.01, "{rect:?}");
            assert!((rect.width - 100. / 612.).abs() < 0.01 && (rect.height - 30. / 792.).abs() < 0.01, "{rect:?}");
            assert!(links(doc, 1).is_empty());
        });
    }

    #[test]
    fn links_to_the_web_marked_and_written() {
        let pdf = TestPdf::new()
            .text(&["See https://written.example/page for more", "https://covered.example/"])
            .link(0, [72, 700, 300, 716], "/A << /S /URI /URI (https://marked.example/) >>")
            .link(0, [72, 600, 172, 630], "/A << /S /URI /URI (file:///etc/passwd) >>")
            .link(0, [72, 500, 172, 530], "/A << /S /Launch /F (calc.exe) >>")
            .link(0, [72, 400, 172, 430], "/A << /S /GoToR /F (other.pdf) /D [0 /Fit] >>")
            .link(0, [72, 300, 172, 330], "/A << /S /JavaScript /JS (app.alert\\(1\\)) >>");
        fixtures::with(pdf, |doc| {
            let targets: Vec<_> = links(doc, 0).into_iter().map(|l| l.target).collect();
            let web = |address: &str| LinkTarget::Web(address.into());
            assert_eq!(targets, [web("https://marked.example/"), web("https://written.example/page")]);
        });
    }
}
