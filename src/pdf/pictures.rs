//! How much memory a page's pictures take once it has been drawn: PDFium keeps
//! them decoded for as long as the page is loaded.

use super::{document::PageHandle, library::Library};
use std::ffi::{c_int, c_ulong, c_void};

/// `FPDF_PAGEOBJ_*`.
const IMAGE: c_int = 3;
const FORM: c_int = 5;
/// PDFium decodes a picture of more bytes than this anew each time, a few rows
/// at a time, and keeps none of it.
const TOO_LARGE_TO_KEEP: usize = 60_000_000;
/// Pictures smaller than this aren't looked at closely.
const SMALL: usize = 4 << 20;

/// About what the pictures on a loaded page take decoded, in bytes, from their
/// sizes alone: nothing is decoded for it.
pub(super) fn decoded_bytes(lib: Library, page: PageHandle) -> usize {
    // SAFETY: a loaded page, and indices below its count.
    unsafe {
        let count = lib.FPDFPage_CountObjects(page.cast());
        (0..count).map(|i| object_bytes(lib, page, lib.FPDFPage_GetObject(page.cast(), i).cast())).sum()
    }
}

/// # Safety
/// `object` is on `page`, which is loaded, or null.
unsafe fn object_bytes(lib: Library, page: PageHandle, object: *mut c_void) -> usize {
    if object.is_null() {
        return 0;
    }
    // SAFETY: as the caller promises, and room for what is written.
    unsafe {
        match lib.FPDFPageObj_GetType(object.cast()) {
            IMAGE => {
                let (mut w, mut h) = (0, 0);
                lib.FPDFImageObj_GetImagePixelSize(object.cast(), &mut w, &mut h);
                let pixels = w as usize * h as usize;
                if pixels * 3 < SMALL {
                    return pixels * 3;
                }
                let (bits, whole) = match last_filter(lib, object).as_str() {
                    "CCITTFaxDecode" | "JBIG2Decode" => (1, true),
                    "JPXDecode" => (24, true),
                    _ => (bits_per_pixel(lib, page, object), false),
                };
                let bytes = pixels * bits / 8;
                if whole || bytes <= TOO_LARGE_TO_KEEP { bytes } else { 0 }
            }
            // Pictures and more, used as one.
            FORM => {
                let count = lib.FPDFFormObj_CountObjects(object.cast()).max(0) as c_ulong;
                (0..count).map(|i| object_bytes(lib, page, lib.FPDFFormObj_GetObject(object.cast(), i).cast())).sum()
            }
            _ => 0,
        }
    }
}

/// How a picture is compressed: the last of its filters is the picture's own.
///
/// # Safety
/// `image` is a picture on a loaded page.
unsafe fn last_filter(lib: Library, image: *mut c_void) -> String {
    let mut name = [0u8; 32];
    // SAFETY: as the caller promises, and a buffer with its true length.
    let len = unsafe {
        let last = lib.FPDFImageObj_GetImageFilterCount(image.cast()) - 1;
        lib.FPDFImageObj_GetImageFilter(image.cast(), last, name.as_mut_ptr().cast(), name.len() as c_ulong)
    };
    // The length counts the ending zero.
    let name = name.get(..(len as usize).saturating_sub(1)).unwrap_or_default();
    String::from_utf8_lossy(name).into_owned()
}

/// # Safety
/// `image` is a picture on `page`, which is loaded.
unsafe fn bits_per_pixel(lib: Library, page: PageHandle, image: *mut c_void) -> usize {
    // `FPDF_IMAGEOBJ_METADATA`: seven fields of four bytes, this one the fifth.
    let mut about = [0u32; 7];
    // SAFETY: as the caller promises, and room for the struct.
    unsafe { lib.FPDFImageObj_GetImageMetadata(image.cast(), page.cast(), about.as_mut_ptr().cast()) };
    match about[4] {
        0 => 24,
        bits => bits as usize,
    }
}
