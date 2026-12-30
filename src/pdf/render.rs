//! Drawing parts of pages into GPU-ready images.

use super::{
    document::{Document, PageHandle},
    library::Library,
    tiles::{PixelRect, Raster},
};
use gpui::RenderImage;
use image::{Frame, RgbaImage};
use std::{
    ffi::{c_int, c_void},
    ptr::null_mut,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// How page pixels are tinted for reading comfort.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PageTone {
    #[default]
    Light,
    Dark,
    Sepia,
}

impl PageTone {
    pub const ALL: [PageTone; 3] = [PageTone::Light, PageTone::Dark, PageTone::Sepia];

    pub fn label(self) -> &'static str {
        match self {
            PageTone::Light => "Light",
            PageTone::Dark => "Dark",
            PageTone::Sepia => "Sepia",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            PageTone::Light => "light",
            PageTone::Dark => "dark",
            PageTone::Sepia => "sepia",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }

    /// Colour of an unrendered page in this tone (0xRRGGBB).
    pub fn paper_rgb(self) -> u32 {
        match self {
            PageTone::Light => 0xFFFFFF,
            PageTone::Dark => 0x1F1F22,
            PageTone::Sepia => 0xF4ECD8,
        }
    }

    /// Colour black text takes in this tone.
    pub fn ink_rgb(self) -> u32 {
        let [b, g, r, _] = self.pixel([0, 0, 0, 0xFF]);
        u32::from_be_bytes([0, r, g, b])
    }

    /// One BGRA pixel in this tone.
    fn pixel(self, [b, g, r, a]: [u8; 4]) -> [u8; 4] {
        match self {
            PageTone::Light => [b, g, r, a],
            PageTone::Dark => {
                // Invert brightness but keep hue (a blue diagram stays blue),
                // then squeeze into a soft range: white paper becomes dark grey
                // and black text light grey, which cuts glare.
                const LO: i32 = 0x1F;
                const HI: i32 = 0xDC;
                let luma = (r as i32 * 299 + g as i32 * 587 + b as i32 * 114) / 1000;
                let shift = 255 - 2 * luma;
                let tint = |c: u8| (LO + (c as i32 + shift).clamp(0, 255) * (HI - LO) / 255) as u8;
                [tint(b), tint(g), tint(r), a]
            }
            PageTone::Sepia => {
                let tint = |c: u8, paper: u32| (c as u32 * paper / 255) as u8;
                [tint(b, 0xD8), tint(g, 0xEC), tint(r, 0xF4), a]
            }
        }
    }

    /// Appends a row of BGRA pixels to `out` in this tone.
    fn copy_row(self, row: &[u8], out: &mut Vec<u8>) {
        if self == PageTone::Light {
            return out.extend_from_slice(row);
        }
        // Pages are long runs of one colour, the paper above all: work each
        // colour out once for as long as it lasts.
        let mut last = [0xFF; 4];
        let mut toned = self.pixel(last);
        out.extend(row.chunks_exact(4).flat_map(|px| {
            if px != last {
                last = [px[0], px[1], px[2], px[3]];
                toned = self.pixel(last);
            }
            toned
        }));
    }
}

/// `IFSDK_PAUSE`: PDFium asks it, every hundred objects or so, whether to stop
/// for now. It says yes once `poke` is set.
#[repr(C)]
struct Pause {
    version: c_int,
    need_to_pause: unsafe extern "C" fn(*mut Pause) -> c_int,
    poke: *const c_void,
}

unsafe extern "C" fn need_to_pause(this: *mut Pause) -> c_int {
    // SAFETY: the `Pause` a `Drawing` owns, pointing at the flag it was given.
    unsafe { (*(*this).poke.cast::<AtomicBool>()).load(Ordering::Relaxed) }.into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Stopped because of the poke; [`Drawing::resume`] goes on.
    Paused,
    Done,
}

const FPDF_ANNOT: c_int = 1;
/// `FPDF_RENDER_LIMITEDIMAGECACHE`: a page full of large pictures keeps 100 MB
/// of them decoded at most, rather than all.
pub(super) const LIMITED_IMAGE_CACHE: c_int = 0x200;
const BGRA: c_int = 4;

/// Part of a page being drawn, in steps that a poke ends early. Dropping it
/// gives up. The document has to outlive it, with [`Document::drawing`] set to
/// the page: the engine sees to both.
pub struct Drawing {
    library: Library,
    page: PageHandle,
    form: *mut c_void,
    bitmap: *mut c_void,
    pause: Box<Pause>,
    /// The page's place and size in the bitmap.
    place: [c_int; 4],
    area: PixelRect,
    pixels: Vec<u8>,
    started: bool,
}

impl Drawing {
    /// Sets up to draw `area` of a page. `pixels` is a buffer to reuse;
    /// `passing` is for [`Document::page`].
    pub fn new(
        doc: &mut Document,
        raster: Raster,
        area: PixelRect,
        poke: &'static AtomicBool,
        mut pixels: Vec<u8>,
        passing: bool,
    ) -> anyhow::Result<Self> {
        let page = doc.page(raster.page, passing)?;
        pixels.resize(area.bytes(), 0);
        let (w, h) = (area.width(), area.height());
        // SAFETY: a buffer of exactly this size and stride, which outlives
        // the bitmap (`drop`) and isn't touched or moved while it exists:
        // moving the `Vec` leaves its heap block in place.
        let bitmap = unsafe {
            let bitmap = doc.library.FPDFBitmap_CreateEx(w, h, BGRA, pixels.as_mut_ptr().cast(), w * 4);
            anyhow::ensure!(!bitmap.is_null(), "No bitmap of {w}x{h}");
            doc.library.FPDFBitmap_FillRect(bitmap, 0, 0, w, h, 0xFFFF_FFFF);
            bitmap.cast()
        };
        Ok(Self {
            library: doc.library,
            page,
            form: doc.form,
            bitmap,
            pause: Box::new(Pause { version: 1, need_to_pause, poke: (poke as *const AtomicBool).cast() }),
            place: [-area.x0, -area.y0, raster.w, raster.h],
            area,
            pixels,
            started: false,
        })
    }

    /// Draws until done or poked.
    pub fn resume(&mut self) -> anyhow::Result<Progress> {
        const READY: c_int = 0;
        const TO_BE_CONTINUED: c_int = 1;
        const DONE: c_int = 2;
        let [x, y, w, h] = self.place;
        let pause: *mut Pause = &mut *self.pause;
        // SAFETY: handles made in `new` and alive until `drop`.
        let status = unsafe {
            if self.started {
                self.library.FPDF_RenderPage_Continue(self.page.cast(), pause.cast())
            } else {
                self.started = true;
                self.library.FPDF_RenderPageBitmap_Start(
                    self.bitmap.cast(),
                    self.page.cast(),
                    x,
                    y,
                    w,
                    h,
                    0,
                    FPDF_ANNOT | LIMITED_IMAGE_CACHE,
                    pause.cast(),
                )
            }
        };
        match status {
            DONE => {
                if !self.form.is_null() {
                    // SAFETY: as above. Form fields go on top.
                    unsafe {
                        self.library.FPDF_FFLDraw(
                            self.form.cast(),
                            self.bitmap.cast(),
                            self.page.cast(),
                            x,
                            y,
                            w,
                            h,
                            0,
                            FPDF_ANNOT,
                        )
                    };
                }
                Ok(Progress::Done)
            }
            READY | TO_BE_CONTINUED => Ok(Progress::Paused),
            _ => anyhow::bail!("The page could not be drawn"),
        }
    }

    /// Cuts `rect` (in the page's pixels, inside the area drawn) out as an
    /// image in `tone`.
    pub fn cut(&self, rect: PixelRect, tone: PageTone) -> Arc<RenderImage> {
        let stride = self.area.width() as usize * 4;
        let left = (rect.x0 - self.area.x0) as usize * 4;
        let top = (rect.y0 - self.area.y0) as usize;
        let mut bytes = Vec::with_capacity(rect.bytes());
        for row in self.pixels.chunks_exact(stride).skip(top).take(rect.height() as usize) {
            tone.copy_row(&row[left..left + rect.width() as usize * 4], &mut bytes);
        }
        // GPUI takes BGRA in an image it calls RGBA.
        let image = RgbaImage::from_raw(rect.width() as u32, rect.height() as u32, bytes);
        Arc::new(RenderImage::new(vec![Frame::new(image.expect("as many bytes as pixels"))]))
    }

    /// Ends it and hands the buffer back.
    pub fn into_buffer(mut self) -> Vec<u8> {
        self.close();
        std::mem::take(&mut self.pixels)
    }

    fn close(&mut self) {
        if self.bitmap.is_null() {
            return;
        }
        // SAFETY: handles made in `new`, let go once.
        unsafe {
            if self.started {
                self.library.FPDF_RenderPage_Close(self.page.cast());
            }
            self.library.FPDFBitmap_Destroy(self.bitmap.cast());
        }
        self.bitmap = null_mut();
    }
}

impl Document {
    /// Part of a page as RGBA pixels, in the document's own colors. Not while a
    /// page is being drawn (so through [`super::Engine::ask_later`]).
    pub fn area_pixels(&mut self, raster: Raster, area: PixelRect) -> anyhow::Result<Vec<u8>> {
        static CALM: AtomicBool = AtomicBool::new(false);
        let mut drawing = Drawing::new(self, raster, area, &CALM, Vec::new(), true)?;
        while drawing.resume()? == Progress::Paused {}
        let mut pixels = drawing.into_buffer();
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|px| px.swap(0, 2));
        Ok(pixels)
    }
}

impl Drop for Drawing {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::fixtures::{self, TestPdf};

    static CALM: AtomicBool = AtomicBool::new(false);
    static POKED: AtomicBool = AtomicBool::new(true);

    fn draw(doc: &mut Document, raster: Raster, area: PixelRect, poke: &'static AtomicBool) -> (Vec<u8>, usize) {
        let mut drawing = Drawing::new(doc, raster, area, poke, Vec::new(), false).unwrap();
        let mut steps = 1;
        while drawing.resume().unwrap() == Progress::Paused {
            steps += 1;
        }
        (drawing.into_buffer(), steps)
    }

    #[test]
    fn pixels_are_bgra() {
        fixtures::with(TestPdf::new().page("1 0.2 0 rg 0 0 612 792 re f"), |doc| {
            let raster = Raster { page: 0, w: 16, h: 21 };
            let (bytes, _) = draw(doc, raster, raster.rect(), &CALM);
            assert_eq!(&bytes[..4], &[0, 51, 255, 255]);
        });
    }

    #[test]
    fn an_area_is_that_part_of_the_page() {
        // Red on the left half, blue on the right.
        fixtures::with(TestPdf::new().page("1 0 0 rg 0 0 306 792 re f 0 0 1 rg 306 0 306 792 re f"), |doc| {
            let raster = Raster { page: 0, w: 612, h: 792 };
            let pixels = doc.area_pixels(raster, PixelRect { x0: 300, y0: 10, x1: 312, y1: 12 }).unwrap();
            assert_eq!(pixels.len(), 12 * 2 * 4);
            assert_eq!(&pixels[..4], &[255, 0, 0, 255]);
            assert_eq!(&pixels[pixels.len() - 4..], &[0, 0, 255, 255]);
        });
    }

    #[test]
    fn tiles_are_the_page_cut_up() {
        fixtures::with(TestPdf::new().page(&fixtures::busy_page()), |doc| {
            let raster = Raster { page: 0, w: 2448, h: 3168 };
            let mut whole = Drawing::new(doc, raster, raster.rect(), &CALM, Vec::new(), false).unwrap();
            whole.resume().unwrap();
            for key in raster.tiles_in(raster.rect()) {
                let (tile, _) = draw(doc, raster, key.rect(), &CALM);
                let cut = whole.cut(key.rect(), PageTone::Light);
                let cut = cut.as_bytes(0).unwrap();
                assert_eq!(tile.len(), cut.len());
                // Anti-aliasing may round differently where an edge is clipped.
                let off = tile.iter().zip(cut).filter(|(a, b)| a.abs_diff(**b) > 8).count();
                assert!(off * 1000 < tile.len(), "{key:?}: {off} of {} bytes differ", tile.len());
            }
        });
    }

    #[test]
    fn stopping_and_going_on_draws_the_same() {
        fixtures::with(TestPdf::new().page(&fixtures::busy_page()), |doc| {
            let raster = Raster { page: 0, w: 612, h: 792 };
            let (calm, once) = draw(doc, raster, raster.rect(), &CALM);
            let (poked, steps) = draw(doc, raster, raster.rect(), &POKED);
            assert_eq!(once, 1);
            assert!(steps > 5, "only {steps} steps");
            assert!(calm == poked);
        });
    }

    #[test]
    fn dark_tone_turns_white_paper_dark() {
        let mut out = Vec::new();
        PageTone::Dark.copy_row(&[255, 255, 255, 255, 0, 0, 0, 255], &mut out);
        assert_eq!(out, [0x1F, 0x1F, 0x1F, 255, 0xDC, 0xDC, 0xDC, 255]);
    }

    #[test]
    fn dark_tone_keeps_hue() {
        // A mid blue (R=68 G=114 B=196), stored BGRA.
        let [b, _, r, _] = PageTone::Dark.pixel([196, 114, 68, 255]);
        assert!(b > r + 60, "blue should stay blue, got {b} {r}");
    }
}
