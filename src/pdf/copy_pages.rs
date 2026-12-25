//! A PDF of some of a document's pages, for a printing system that takes
//! those.

use super::document::Document;
use std::{
    ffi::{c_int, c_ulong, c_void},
    io::Write,
};

/// `FPDF_FILEWRITE`, with where to write behind it.
#[repr(C)]
struct FileWrite<'a> {
    version: c_int,
    write_block: unsafe extern "C" fn(*mut FileWrite, *const c_void, c_ulong) -> c_int,
    out: &'a mut dyn Write,
    error: Option<std::io::Error>,
}

unsafe extern "C" fn write_block(this: *mut FileWrite, data: *const c_void, len: c_ulong) -> c_int {
    // SAFETY: the `FileWrite` PDFium was given, and `len` bytes of data.
    let (this, data) = unsafe { (&mut *this, std::slice::from_raw_parts(data.cast::<u8>(), len as usize)) };
    match this.out.write_all(data) {
        Ok(()) => 1,
        Err(err) => {
            this.error = Some(err);
            0
        }
    }
}

impl Document {
    /// Writes a PDF of these pages, or of the whole document. It has no
    /// password, as nobody could type one in on the way to the printer.
    pub fn write_pages(&mut self, pages: Option<&[usize]>, out: &mut dyn Write) -> anyhow::Result<()> {
        const REMOVE_SECURITY: c_ulong = 3;
        let lib = self.library;
        let mut file = FileWrite { version: 1, write_block, out, error: None };
        // SAFETY: valid documents, the new one closed before returning, a list
        // as long as is said, and a `FileWrite` that outlives the call.
        let done = unsafe {
            let doc = match pages {
                None => self.handle,
                Some(pages) => {
                    let new = lib.FPDF_CreateNewDocument();
                    anyhow::ensure!(!new.is_null(), "The pages could not be put together");
                    let list: Vec<c_int> = pages.iter().map(|&p| p as c_int).collect();
                    let list_len = list.len() as c_ulong;
                    if lib.FPDF_ImportPagesByIndex(new, self.handle.cast(), list.as_ptr(), list_len, 0) == 0 {
                        lib.FPDF_CloseDocument(new);
                        anyhow::bail!("The pages could not be put together");
                    }
                    new.cast()
                }
            };
            let done = lib.FPDF_SaveAsCopy(doc.cast(), (&raw mut file).cast(), REMOVE_SECURITY as _) != 0;
            if pages.is_some() {
                lib.FPDF_CloseDocument(doc.cast());
            }
            done
        };
        match file.error {
            Some(err) => Err(err.into()),
            None if !done => anyhow::bail!("The pages could not be written"),
            None => Ok(()),
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::fixtures::{self, TestPdf};

    #[test]
    fn a_pdf_of_some_pages() {
        let pdf = TestPdf::new().text(&["One"]).text(&["Two"]).text(&["Three"]).text(&["Four"]);
        fixtures::with(pdf, |doc| {
            let read = |doc: &mut Document, pages: Option<&[usize]>| {
                let file = TestPdf::new().write();
                doc.write_pages(pages, &mut std::fs::File::create(&file.0).unwrap()).unwrap();
                let mut copy = Document::open(&file.0, None).unwrap();
                (0..copy.page_count()).map(|i| copy.page_text(i).unwrap()).collect::<Vec<_>>()
            };
            assert_eq!(read(doc, Some(&[3, 1])), ["Four", "Two"]);
            assert_eq!(read(doc, None), ["One", "Two", "Three", "Four"]);
            assert!(doc.write_pages(Some(&[9]), &mut Vec::new()).is_err());
            assert!(doc.may_print());
        });
    }

    #[test]
    fn a_full_disk_is_an_error() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        fixtures::with(TestPdf::new().text(&["One"]), |doc| {
            let err = doc.write_pages(None, &mut Full).unwrap_err();
            assert_eq!(err.downcast::<std::io::Error>().unwrap().kind(), std::io::ErrorKind::StorageFull);
        });
    }
}
