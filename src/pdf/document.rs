//! An open PDF and its pages, over PDFium's C functions.
//!
//! Everything here belongs to the engine thread ([`super::engine`]): the raw
//! handles make [`Document`] neither `Send` nor `Sync`, so the compiler keeps
//! it there.

use super::{
    library::{Library, library},
    pictures::decoded_bytes,
};
use std::{
    ffi::{c_int, c_uchar, c_ulong, c_void},
    fs::File,
    io::{ErrorKind, Read, Seek, SeekFrom},
    path::Path,
    ptr::null_mut,
    time::SystemTime,
};

/// Pages kept loaded. Loading one parses its content, and a loaded page also
/// keeps its decoded pictures, which is most of the work of showing a scan
/// again at another place or size. The engine lets them go when idle. One more
/// than the previews ahead, so that they don't push out the page on screen.
const LOADED_PAGES: usize = 4;
/// What the pictures on them may take together: two pages scanned in color at
/// 300 dpi, or one with more than that.
const LOADED_BYTES: usize = 64 << 20;
/// What PDFium may read of a file, and so keep in memory, before the next page
/// it loads to draw has the document opened afresh: see [`Document::shed`].
const SHED_DRAWING: usize = 64 << 20;
/// The same for a document nobody is drawing: [`Document::rest`].
const SHED_RESTING: usize = 8 << 20;

/// Why a document could not be opened, phrased for the user.
#[derive(Debug)]
pub enum OpenError {
    NotFound,
    NeedsPassword,
    WrongPassword,
    Damaged,
    Other(String),
}

impl OpenError {
    pub fn message(&self) -> String {
        match self {
            OpenError::NotFound => "The file could not be found. It may have been moved or deleted.".into(),
            OpenError::NeedsPassword => "This PDF is password-protected.".into(),
            OpenError::WrongPassword => "Incorrect password. Try again.".into(),
            OpenError::Damaged => "This file could not be read. It may be damaged or not a PDF.".into(),
            OpenError::Other(msg) => msg.clone(),
        }
    }
}

/// Size of one page in PDF points (1/72 inch).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSize {
    pub width_pts: f32,
    pub height_pts: f32,
}

/// How PDFium reads the file: as `FPDF_FILEACCESS`, with the file behind it.
/// Read on demand rather than mapped, so other programs can still replace it.
#[repr(C)]
struct FileAccess {
    len: c_ulong,
    get_block: unsafe extern "C" fn(*mut c_void, c_ulong, *mut c_uchar, c_ulong) -> c_int,
    param: *mut c_void,
    file: File,
    /// When the file was last changed, as of opening it.
    modified: Option<SystemTime>,
    /// PDFium asks for a few hundred bytes at a time: read ahead.
    ahead: Vec<u8>,
    ahead_at: u64,
    /// Bytes handed to PDFium since the document was last opened afresh.
    taken: usize,
}

const READ_AHEAD: usize = 64 << 10;

impl FileAccess {
    /// Another program wrote over the file since it was opened.
    fn changed(&self) -> bool {
        self.file.metadata().is_ok_and(|now| now.len() != self.len as u64 || now.modified().ok() != self.modified)
    }

    fn read(&mut self, at: u64, out: &mut [u8]) -> std::io::Result<()> {
        self.taken += out.len();
        if out.len() >= READ_AHEAD {
            self.file.seek(SeekFrom::Start(at))?;
            return self.file.read_exact(out);
        }
        let end = at + out.len() as u64;
        if at < self.ahead_at || end > self.ahead_at + self.ahead.len() as u64 {
            self.file.seek(SeekFrom::Start(at))?;
            self.ahead.clear();
            (&mut self.file).take(READ_AHEAD as u64).read_to_end(&mut self.ahead)?;
            self.ahead_at = at;
        }
        let from = (at - self.ahead_at) as usize;
        let block = self.ahead.get(from..from + out.len()).ok_or(ErrorKind::UnexpectedEof)?;
        out.copy_from_slice(block);
        Ok(())
    }
}

/// PDFium's callback for [`FileAccess`].
unsafe extern "C" fn read_block(param: *mut c_void, at: c_ulong, out: *mut c_uchar, len: c_ulong) -> c_int {
    // SAFETY: `param` is the `FileAccess` PDFium was given, alive as long as
    // the document, and `out` has room for `len` bytes.
    let (access, out) = unsafe { (&mut *param.cast::<FileAccess>(), std::slice::from_raw_parts_mut(out, len as usize)) };
    #[allow(clippy::unnecessary_cast)] // `c_ulong` is 32 bits on Windows.
    let read = access.read(at as u64, out);
    read.is_ok().into()
}

/// A loaded page's handle.
pub(super) type PageHandle = *mut c_void;

/// A page kept loaded.
pub(super) struct LoadedPage {
    pub(super) index: usize,
    handle: PageHandle,
    /// About what its pictures take once drawn.
    pub(super) bytes: usize,
}

pub struct Document {
    pub(super) library: Library,
    pub(super) handle: *mut c_void,
    /// The form's handle, if the document has one; needed to draw its fields.
    pub(super) form: *mut c_void,
    /// `FPDF_FORMFILLINFO`, which PDFium keeps a pointer to. All zero but for
    /// the version: no callbacks.
    form_info: *mut [u64; 128],
    access: *mut FileAccess,
    /// Loaded pages, the first to go at the start.
    pub(super) loaded: Vec<LoadedPage>,
    /// A page being drawn in steps: not to be closed meanwhile.
    pub(super) drawing: Option<usize>,
    /// To open it afresh with: see [`Self::shed`].
    password: Option<String>,
}

impl Document {
    pub fn open(path: &Path, password: Option<&str>) -> Result<Self, OpenError> {
        let failed = |err: std::io::Error| match err.kind() {
            ErrorKind::NotFound => OpenError::NotFound,
            _ => OpenError::Other(format!("Could not open the file: {err}")),
        };
        let file = File::open(path).map_err(failed)?;
        let metadata = file.metadata().map_err(failed)?;
        let len = metadata.len();
        if len == 0 {
            return Err(OpenError::Damaged);
        }
        let len = c_ulong::try_from(len).map_err(|_| OpenError::Other("This file is too large to open.".into()))?;
        let library = library().map_err(OpenError::Other)?;

        let access = Box::into_raw(Box::new(FileAccess {
            len,
            get_block: read_block,
            param: null_mut(),
            file,
            modified: metadata.modified().ok(),
            ahead: Vec::new(),
            ahead_at: 0,
            taken: 0,
        }));
        // SAFETY: `access` outlives the document: freed in `drop`, after it.
        let handle = unsafe {
            (*access).param = access.cast();
            library.FPDF_LoadCustomDocument(access.cast(), password)
        };
        let mut doc = Self {
            library,
            handle: handle.cast(),
            form: null_mut(),
            form_info: null_mut(),
            access,
            loaded: Vec::new(),
            drawing: None,
            password: password.map(Into::into),
        };
        if doc.handle.is_null() {
            // SAFETY: no arguments.
            let code = unsafe { library.FPDF_GetLastError() };
            return Err(match code {
                4 if password.is_some() => OpenError::WrongPassword,
                4 => OpenError::NeedsPassword,
                2 | 3 => OpenError::Damaged,
                5 => OpenError::Other("This PDF uses a kind of protection Leaf can't open.".into()),
                _ => OpenError::Other("Could not open the PDF.".into()),
            });
        }

        // SAFETY: a valid document, and a form info that outlives the form.
        unsafe {
            if library.FPDF_GetFormType(doc.handle.cast()) != 0 {
                let mut info = Box::new([0u64; 128]);
                *info.as_mut_ptr().cast::<c_int>() = 2;
                doc.form_info = Box::into_raw(info);
                doc.open_form();
            }
        }
        Ok(doc)
    }

    /// # Safety
    /// The document has a form and `form_info`, and no form open.
    unsafe fn open_form(&mut self) {
        // SAFETY: as the caller promises.
        let form = unsafe { self.library.FPDFDOC_InitFormFillEnvironment(self.handle.cast(), self.form_info.cast()) };
        self.form = form.cast();
    }

    /// PDFium keeps every object it has read, a scan's compressed pictures
    /// above all, until the document closes: going through a file once would
    /// keep all of it in memory. So once more than `limit` bytes were read,
    /// this opens the document afresh over the same open file and closes the
    /// old one, which stays if that fails or the file was written over since.
    /// Whether it was done.
    pub(super) fn shed(&mut self, limit: usize) -> bool {
        // SAFETY: `access` is this document's own, and PDFium isn't reading now.
        if self.drawing.is_some() || unsafe { (*self.access).taken } <= limit {
            return false;
        }
        // SAFETY: as in `open` and `drop`; `access` serves both documents.
        unsafe {
            // Done or not, don't try again until as much was read once more.
            let changed = (*self.access).changed();
            let fresh = match changed {
                true => null_mut(),
                false => self.library.FPDF_LoadCustomDocument(self.access.cast(), self.password.as_deref()),
            };
            (*self.access).taken = 0;
            if fresh.is_null() {
                return false;
            }
            if self.library.FPDF_GetPageCount(fresh) != self.library.FPDF_GetPageCount(self.handle.cast()) {
                self.library.FPDF_CloseDocument(fresh);
                return false;
            }
            self.unload_pages();
            if !self.form.is_null() {
                self.library.FPDFDOC_ExitFormFillEnvironment(self.form.cast());
                self.form = null_mut();
            }
            self.library.FPDF_CloseDocument(self.handle.cast());
            self.handle = fresh.cast();
            if !self.form_info.is_null() {
                self.open_form();
            }
        }
        true
    }

    /// Whether the document's author lets it be printed. Always so without a
    /// password, or with the owner's.
    pub fn may_print(&self) -> bool {
        const PRINT: c_ulong = 1 << 2;
        // SAFETY: a valid document.
        unsafe { self.library.FPDF_GetDocPermissions(self.handle.cast()) & PRINT != 0 }
    }

    pub fn page_count(&self) -> usize {
        // SAFETY: a valid document.
        unsafe { self.library.FPDF_GetPageCount(self.handle.cast()) }.max(0) as usize
    }

    /// Every page's size, from the page tree alone: loading the pages to ask
    /// them would parse the whole document.
    pub fn page_sizes(&self) -> Vec<PageSize> {
        (0..self.page_count()).map(|i| self.page_size(i)).collect()
    }

    pub fn page_size(&self, index: usize) -> PageSize {
        // `FS_SIZEF`: width, height.
        let mut size = [0f32; 2];
        // SAFETY: a valid document, and room for the two floats, which a bad index leaves alone.
        unsafe { self.library.FPDF_GetPageSizeByIndexF(self.handle.cast(), index as c_int, size.as_mut_ptr().cast()) };
        PageSize { width_pts: size[0].max(1.0), height_pts: size[1].max(1.0) }
    }

    /// A page, loaded if it isn't, kept for the next use. `passing`: it isn't
    /// likely to be used again, so it is the first to go when there are too many.
    ///
    /// Loading one may open the document afresh, which closes all other pages,
    /// but never while one is being drawn.
    pub(super) fn page(&mut self, index: usize, passing: bool) -> anyhow::Result<PageHandle> {
        if let Some(at) = self.loaded.iter().position(|p| p.index == index) {
            if passing {
                return Ok(self.loaded[at].handle);
            }
            let page = self.loaded.remove(at);
            let handle = page.handle;
            self.loaded.push(page);
            return Ok(handle);
        }
        // Here and not before every drawing: a page that is loaded needs
        // nothing more from the file.
        self.shed(SHED_DRAWING);
        let handle = self.load_page(index)?;
        let bytes = decoded_bytes(self.library, handle);
        // One in passing goes with the next, so it pushes out none that is read.
        let room = LOADED_BYTES.saturating_sub(if passing { 0 } else { bytes });
        while self.loaded.len() >= LOADED_PAGES || self.loaded.iter().map(|p| p.bytes).sum::<usize>() > room {
            let Some(at) = self.loaded.iter().position(|p| Some(p.index) != self.drawing) else { break };
            let page = self.loaded.remove(at);
            self.close_page(page.handle);
        }
        self.loaded.insert(if passing { 0 } else { self.loaded.len() }, LoadedPage { index, handle, bytes });
        Ok(handle)
    }

    /// Runs `f` on a page without keeping it loaded, so reading through the
    /// document doesn't push out the pages on screen.
    pub(super) fn with_page<T>(&mut self, index: usize, f: impl FnOnce(&Self, PageHandle) -> T) -> anyhow::Result<T> {
        // A page being drawn is in the middle of something: load it again.
        let loaded = self.loaded.iter().find(|p| p.index == index && Some(index) != self.drawing);
        if let Some(page) = loaded {
            return Ok(f(self, page.handle));
        }
        let page = self.load_page(index)?;
        let out = f(self, page);
        self.close_page(page);
        Ok(out)
    }

    /// Lets go of the loaded pages and the pictures they keep.
    pub(super) fn unload_pages(&mut self) {
        for page in std::mem::take(&mut self.loaded) {
            self.close_page(page.handle);
        }
    }

    /// Lets go of all that can be read again: the loaded pages, and what
    /// PDFium keeps of the file beyond a little. Not while a page is being
    /// drawn, which needs both.
    pub fn rest(&mut self) {
        if self.drawing.is_none() {
            self.unload_pages();
            self.shed(SHED_RESTING);
        }
    }

    fn load_page(&self, index: usize) -> anyhow::Result<PageHandle> {
        // SAFETY: a valid document; a bad index gives null.
        let page = unsafe { self.library.FPDF_LoadPage(self.handle.cast(), index as c_int) };
        anyhow::ensure!(!page.is_null(), "Page {index} could not be loaded");
        Ok(page.cast())
    }

    fn close_page(&self, page: PageHandle) {
        // SAFETY: a page this document loaded, closed once.
        unsafe { self.library.FPDF_ClosePage(page.cast()) };
    }

    /// Title, author and similar, for the properties dialog.
    pub fn properties(&self) -> Vec<(&'static str, String)> {
        const TAGS: [(&str, &str); 8] = [
            ("Title", "Title"),
            ("Author", "Author"),
            ("Subject", "Subject"),
            ("Keywords", "Keywords"),
            ("Creator", "Creator"),
            ("Producer", "Producer"),
            ("Created", "CreationDate"),
            ("Modified", "ModDate"),
        ];
        TAGS.into_iter()
            .filter_map(|(label, tag)| {
                // SAFETY: `utf16` passes a buffer and its true length.
                let value = utf16(|buf, len| unsafe { self.library.FPDF_GetMetaText(self.handle.cast(), tag, buf, len) });
                let value = value.trim();
                let value = if tag.ends_with("Date") { readable_date(value) } else { value.to_string() };
                (!value.is_empty()).then_some((label, value))
            })
            .collect()
    }
}

/// "D:20261229223619+05'30'" as "29 Dec 2026, 22:36". What isn't written that
/// way stays as it is.
fn readable_date(value: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let digits: &str = value.strip_prefix("D:").unwrap_or(value);
    let digits = &digits[..digits.bytes().take_while(u8::is_ascii_digit).count()];
    let part = |from: usize, len: usize| digits.get(from..from + len).and_then(|s| s.parse::<usize>().ok());
    let month = part(4, 2).and_then(|m| MONTHS.get(m.wrapping_sub(1)));
    let (Some(year), Some(month), Some(day @ 1..=31)) = (part(0, 4), month, part(6, 2)) else {
        return value.to_string();
    };
    match (part(8, 2), part(10, 2)) {
        (Some(hour @ 0..24), Some(minute @ 0..60)) => format!("{day} {month} {year}, {hour:02}:{minute:02}"),
        _ => format!("{day} {month} {year}"),
    }
}

/// Reads a string from a PDFium function that fills a buffer with UTF-16 and
/// returns the length in bytes it needs, the ending zero included.
pub(super) fn utf16(read: impl Fn(*mut c_void, c_ulong) -> c_ulong) -> String {
    let bytes = read(null_mut(), 0) as usize;
    if bytes <= 2 {
        return String::new();
    }
    let mut units = vec![0u16; bytes.div_ceil(2)];
    read(units.as_mut_ptr().cast(), (units.len() * 2) as c_ulong);
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

impl Drop for Document {
    fn drop(&mut self) {
        self.unload_pages();
        // SAFETY: each made in `open`, let go once, in the reverse order.
        unsafe {
            if !self.form.is_null() {
                self.library.FPDFDOC_ExitFormFillEnvironment(self.form.cast());
            }
            if !self.handle.is_null() {
                self.library.FPDF_CloseDocument(self.handle.cast());
            }
            if !self.form_info.is_null() {
                drop(Box::from_raw(self.form_info));
            }
            drop(Box::from_raw(self.access));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Document, SHED_DRAWING, SHED_RESTING, readable_date};
    use crate::pdf::fixtures::{self, TestPdf};

    fn loaded(doc: &Document) -> Vec<usize> {
        doc.loaded.iter().map(|p| p.index).collect()
    }

    /// As if this much of the file had been read.
    fn read(doc: &mut Document, bytes: usize) {
        // SAFETY: the document's own, and PDFium isn't reading now.
        unsafe { (*doc.access).taken = bytes };
    }

    fn was_read(doc: &Document) -> usize {
        // SAFETY: as above.
        unsafe { (*doc.access).taken }
    }

    #[test]
    fn what_was_read_goes_between_pages() {
        let pdf = (0..4).fold(TestPdf::new(), |pdf, i| pdf.text(&[&format!("Page {i}")]));
        fixtures::with(pdf, |doc| {
            doc.page(0, false).unwrap();
            read(doc, SHED_DRAWING);
            doc.page(1, false).unwrap();
            assert_eq!(loaded(doc), [0, 1]);

            // A page that is there already needs nothing of the file.
            read(doc, SHED_DRAWING + 1);
            doc.page(0, false).unwrap();
            assert_eq!(loaded(doc), [1, 0]);
            // One being drawn has to stay as it is.
            doc.drawing = Some(0);
            doc.page(2, false).unwrap();
            assert_eq!(loaded(doc), [1, 0, 2]);
            doc.drawing = None;
            doc.page(3, false).unwrap();
            assert_eq!(loaded(doc), [3]);
            assert!(was_read(doc) < SHED_DRAWING);
            assert_eq!(doc.page_text(1).unwrap().trim(), "Page 1");
        });
    }

    #[test]
    fn a_document_at_rest_keeps_little() {
        fixtures::with(TestPdf::new().text(&["One"]).text(&["Two"]), |doc| {
            doc.page(0, false).unwrap();
            read(doc, SHED_RESTING + 1);
            doc.drawing = Some(0);
            doc.rest();
            assert_eq!((loaded(doc), was_read(doc)), (vec![0], SHED_RESTING + 1));
            doc.drawing = None;
            doc.rest();
            assert!(loaded(doc).is_empty() && was_read(doc) < SHED_RESTING);
            assert_eq!(doc.page_text(1).unwrap().trim(), "Two");
        });
    }

    #[test]
    fn dates_as_people_write_them() {
        assert_eq!(readable_date("D:20261229223619+05'30'"), "29 Dec 2026, 22:36");
        assert_eq!(readable_date("D:20060102"), "2 Jan 2006");
        assert_eq!(readable_date("20060102150405Z"), "2 Jan 2006, 15:04");
        for odd in ["D:2006", "D:20061399", "Tuesday", "", "D:é2006"] {
            assert_eq!(readable_date(odd), odd);
        }
    }
}
