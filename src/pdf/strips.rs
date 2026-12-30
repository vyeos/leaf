//! Pages in strips of pixels, for a printer that is handed pictures.

use super::{document::Document, render::LIMITED_IMAGE_CACHE};
use std::{ffi::c_int, ops::Range};

/// Draw for paper, and annotations and form fields as well.
const FLAGS: c_int = 0x800 | 1 | LIMITED_IMAGE_CACHE;
/// The page's bitmap: blue, green, red and an unused byte.
const BGRX: c_int = 3;

/// Some rows of a page as a printer takes them: from the top down, each row
/// filled up to a multiple of four bytes.
#[derive(Clone, Debug, PartialEq)]
pub enum Strip {
    /// Nothing but paper, which needs no printing.
    Blank,
    /// One byte a pixel, from black to white.
    Gray(Vec<u8>),
    /// Blue, green and red.
    Color(Vec<u8>),
}

/// A page at the size it is printed at, in the printer's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintSize {
    pub width: i32,
    pub height: i32,
    /// Turned a quarter clockwise, to lie on the paper the long way.
    pub turned: bool,
}

impl Document {
    /// Draws `rows` of a page for the printer.
    pub fn print_strip(&mut self, index: usize, size: PrintSize, rows: Range<i32>) -> anyhow::Result<Strip> {
        // Kept loaded for the next strip, and first to go after that. What was
        // read of the pages before goes now and then, too.
        let page = self.page(index, true)?;
        let (w, h) = (size.width, rows.len() as i32);
        let lib = self.library;
        let mut pixels = vec![0u8; w as usize * 4 * h as usize];
        // SAFETY: a loaded page, and a buffer of exactly this size and stride,
        // which outlives the bitmap.
        unsafe {
            let bitmap = lib.FPDFBitmap_CreateEx(w, h, BGRX, pixels.as_mut_ptr().cast(), w * 4);
            anyhow::ensure!(!bitmap.is_null(), "No bitmap of {w}x{h}");
            lib.FPDFBitmap_FillRect(bitmap, 0, 0, w, h, 0xFFFF_FFFF);
            let (top, turns) = (-rows.start, size.turned.into());
            lib.FPDF_RenderPageBitmap(bitmap, page.cast(), 0, top, w, size.height, turns, FLAGS);
            if !self.form.is_null() {
                lib.FPDF_FFLDraw(self.form.cast(), bitmap, page.cast(), 0, top, w, size.height, turns, FLAGS);
            }
            lib.FPDFBitmap_Destroy(bitmap);
        }
        Ok(pack(&pixels, w as usize))
    }
}

/// Bytes in a row of `width` pixels, filled up as [`Strip`] says.
pub fn stride(width: usize, bytes_per_pixel: usize) -> usize {
    (width * bytes_per_pixel).next_multiple_of(4)
}

/// The least that says the same: a page of text at a printer's resolution is
/// mostly paper, and the rest of it gray.
fn pack(pixels: &[u8], width: usize) -> Strip {
    let (mut blank, mut gray) = (true, true);
    for p in pixels.chunks_exact(4) {
        blank &= p[0] == 255 && p[1] == 255 && p[2] == 255;
        gray &= p[0] == p[1] && p[1] == p[2];
        if !blank && !gray {
            break;
        }
    }
    let rows = pixels.chunks_exact(width * 4);
    let mut out = Vec::new();
    if blank {
        Strip::Blank
    } else if gray {
        for row in rows {
            let end = out.len() + stride(width, 1);
            out.extend(row.iter().step_by(4));
            out.resize(end, 0);
        }
        Strip::Gray(out)
    } else {
        for row in rows {
            let end = out.len() + stride(width, 3);
            row.chunks_exact(4).for_each(|p| out.extend(&p[..3]));
            out.resize(end, 0);
        }
        Strip::Color(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::fixtures::{self, TestPdf};

    /// A long print lets go of the pages printed.
    #[test]
    fn printing_keeps_few_pages() {
        let pdf = (0..6).fold(TestPdf::new(), |pdf, _| pdf.picture(2480, 3508));
        fixtures::with(pdf, |doc| {
            for page in 0..6 {
                let size = PrintSize { width: 100, height: 130, turned: false };
                for rows in [0..65, 65..130] {
                    assert!(matches!(doc.print_strip(page, size, rows).unwrap(), Strip::Gray(_)));
                }
                assert!(doc.loaded.iter().map(|p| p.bytes).sum::<usize>() < 80 << 20);
            }
        });
    }

    #[test]
    fn strips_make_up_the_page() {
        // Red at the top left, gray at the bottom, nothing between.
        let page = "1 0 0 rg 0 692 306 100 re f 0.5 g 0 0 612 100 re f";
        fixtures::with(TestPdf::new().page(page), |doc| {
            let upright = PrintSize { width: 306, height: 396, turned: false };
            let [top, middle, bottom] = [0..50, 100..150, 346..396].map(|rows| doc.print_strip(0, upright, rows).unwrap());
            let Strip::Color(top) = top else { panic!("{top:?}") };
            assert_eq!(top.len(), stride(306, 3) * 50);
            assert_eq!((&top[..3], &top[305 * 3..306 * 3]), (&[0, 0, 255][..], &[255, 255, 255][..]));
            assert_eq!(middle, Strip::Blank);
            let Strip::Gray(bottom) = bottom else { panic!("{bottom:?}") };
            assert_eq!(bottom.len(), stride(306, 1) * 50);
            assert!(bottom[0].abs_diff(128) < 3 && bottom[stride(306, 1) * 49].abs_diff(128) < 3);

            // A quarter clockwise, the top of the page is at the right.
            let turned = PrintSize { width: 396, height: 306, turned: true };
            let Strip::Color(row) = doc.print_strip(0, turned, 0..1).unwrap() else { panic!() };
            assert_eq!((&row[..3], &row[395 * 3..396 * 3]), (&[128, 128, 128][..], &[0, 0, 255][..]));
        });
    }
}
