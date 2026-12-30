//! Pages as pictures in an XPS document, which is how the Windows print window
//! takes them ([`super::preview`]).
//!
//! Each page is one picture, written a strip at a time: strips of their own would
//! show fine lines between them where a page is not printed dot for dot.

use super::{Draw, paper::Paper};
use crate::pdf::{PrintSize, Strip, stride};
use windows::{
    Win32::{
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_WICPixelFormat8bppGray,
            GUID_WICPixelFormat24bppBGR, IWICBitmapEncoder, IWICBitmapFrameEncode, IWICImagingFactory,
            WICBitmapEncoderNoCache,
        },
        Storage::Xps::{
            IXpsDocumentPackageTarget, IXpsOMObjectFactory, IXpsOMPackageWriter,
            Printing::{ID_DOCUMENTPACKAGETARGET_MSXPS, IPrintDocumentPackageTarget},
            XPS_IMAGE_TYPE_JPEG, XPS_IMAGE_TYPE_PNG, XPS_POINT, XPS_RECT, XPS_SEGMENT_TYPE_LINE, XPS_SIZE,
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IStream, STREAM_SEEK_SET, StructuredStorage::PROPBAG2},
            Variant::VARIANT,
        },
        UI::Shell::SHCreateMemStream,
    },
    core::{BOOL, HSTRING, PWSTR, Result, w},
};

/// Rows drawn at a time. All of a page at a printer's resolution would take
/// over a hundred megabytes.
const STRIP: i32 = 512;
/// Of pages in color. At a printer's resolution nothing of it can be seen, and
/// without loss they would take ten times as much.
const JPEG_QUALITY: f32 = 0.95;
/// XPS counts in these to the inch.
const UNITS: f32 = 96.;

pub enum Failed {
    /// Drawing a page did, and says why.
    Page(String),
    Windows(windows::core::Error),
}

impl From<windows::core::Error> for Failed {
    fn from(err: windows::core::Error) -> Self {
        Self::Windows(err)
    }
}

pub struct Writer {
    xps: IXpsOMObjectFactory,
    out: IXpsOMPackageWriter,
    imaging: IWICImagingFactory,
    pages: usize,
}

impl Writer {
    pub fn new(target: &IPrintDocumentPackageTarget) -> Result<Self> {
        // SAFETY (all below): interfaces that Windows handed over or made here,
        // and strings that outlive the calls.
        unsafe {
            let target: IXpsDocumentPackageTarget = target.GetPackageTarget(&ID_DOCUMENTPACKAGETARGET_MSXPS)?;
            let xps = target.GetXpsOMFactory()?;
            let sequence = xps.CreatePartUri(w!("/FixedDocumentSequence.fdseq"))?;
            let discard = xps.CreatePartUri(w!("/DiscardControl.xml"))?;
            let out = target.GetXpsOMPackageWriter(&sequence, &discard)?;
            out.StartNewDocument(&xps.CreatePartUri(w!("/Documents/1/FixedDocument.fdoc"))?, None, None, None, None)?;
            let imaging = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            Ok(Self { xps, out, imaging, pages: 0 })
        }
    }

    /// Adds a sheet with the page `index` of `size` points on it.
    pub fn add(&mut self, paper: &Paper, index: usize, size: (f32, f32), draw: &Draw) -> std::result::Result<(), Failed> {
        self.pages += 1;
        let at = paper.place(size);
        let picture = picture(&self.imaging, at.draw, |rows| {
            draw(index, PrintSize { width: at.draw.0, height: at.draw.1, turned: at.turned }, rows).map_err(Failed::Page)
        })?;
        let units = |x: f32, y: f32| (x / paper.dpi.0 * UNITS, y / paper.dpi.1 * UNITS);
        let (width, height) = units(paper.size.0, paper.size.1);
        let sheet = XPS_SIZE { width, height };
        // SAFETY: as above, and the lengths given are those of the arrays.
        unsafe {
            let uri = self.xps.CreatePartUri(&HSTRING::from(format!("/Documents/1/Pages/{}.fpage", self.pages)))?;
            let page = self.xps.CreatePage(&sheet, w!("und"), &uri)?;
            if let Some(Picture { stream, color }) = picture {
                let (kind, name) = if color { (XPS_IMAGE_TYPE_JPEG, "jpg") } else { (XPS_IMAGE_TYPE_PNG, "png") };
                let uri = self.xps.CreatePartUri(&HSTRING::from(format!("/Resources/Images/{}.{name}", self.pages)))?;
                let image = self.xps.CreateImageResource(&stream, kind, &uri)?;
                let (x, y) = units(at.x as f32 + paper.margin.0, at.y as f32 + paper.margin.1);
                let (width, height) = units(at.width as f32, at.height as f32);
                let whole = XPS_RECT { x: 0., y: 0., width: at.draw.0 as f32, height: at.draw.1 as f32 };
                let brush = self.xps.CreateImageBrush(&image, &whole, &XPS_RECT { x, y, width, height })?;
                let corners = [x + width, y, x + width, y + height, x, y + height];
                let figure = self.xps.CreateGeometryFigure(&XPS_POINT { x, y })?;
                let (kinds, strokes) = ([XPS_SEGMENT_TYPE_LINE; 3], [BOOL(0); 3]);
                figure.SetSegments(3, 6, kinds.as_ptr(), corners.as_ptr(), strokes.as_ptr())?;
                figure.SetIsClosed(true)?;
                let shape = self.xps.CreateGeometry()?;
                shape.GetFigures()?.Append(&figure)?;
                let path = self.xps.CreatePath()?;
                path.SetGeometryLocal(&shape)?;
                path.SetFillBrushLocal(&brush)?;
                page.GetVisuals()?.Append(&path)?;
            }
            self.out.AddPage(&page, &sheet, None, None, None, None)?;
        }
        Ok(())
    }

    pub fn finish(self) -> Result<()> {
        // SAFETY: as above.
        unsafe { self.out.Close() }
    }
}

struct Picture {
    stream: IStream,
    color: bool,
}

/// Draws a page into a compressed picture; `None` for one without ink.
fn picture(
    imaging: &IWICImagingFactory,
    (width, height): (i32, i32),
    mut draw: impl FnMut(std::ops::Range<i32>) -> std::result::Result<Strip, Failed>,
) -> std::result::Result<Option<Picture>, Failed> {
    // Most pages have no color, and take a third as much then. One that turns out
    // to have some is begun again.
    'color: for color in [false, true] {
        let mut encoder: Option<Encoder> = None;
        // Rows without ink that nothing was made of yet.
        let mut blank = 0;
        for from in (0..height).step_by(STRIP as usize) {
            let rows = from..(from + STRIP).min(height);
            let count = rows.len();
            let strip = draw(rows)?;
            if matches!(strip, Strip::Color(_)) && !color {
                continue 'color;
            }
            if strip == Strip::Blank && encoder.is_none() {
                blank += count;
                continue;
            }
            let encoder = match &mut encoder {
                Some(encoder) => encoder,
                None => {
                    let new = encoder.insert(Encoder::new(imaging, color, (width, height))?);
                    new.write(Strip::Blank, blank)?;
                    new
                }
            };
            encoder.write(strip, count)?;
        }
        return Ok(encoder.map(|encoder| encoder.finish(color)).transpose()?);
    }
    unreachable!("the second round takes color")
}

struct Encoder {
    stream: IStream,
    whole: IWICBitmapEncoder,
    frame: IWICBitmapFrameEncode,
    /// Bytes a row, and a pixel.
    row: usize,
    bytes: usize,
}

impl Encoder {
    fn new(imaging: &IWICImagingFactory, color: bool, (width, height): (i32, i32)) -> Result<Self> {
        let (container, format, bytes) = if color {
            (&GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR, 3)
        } else {
            (&GUID_ContainerFormatPng, GUID_WICPixelFormat8bppGray, 1)
        };
        // SAFETY: interfaces made here, and arguments that outlive the calls.
        unsafe {
            let stream = SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
            let whole = imaging.CreateEncoder(container, std::ptr::null())?;
            whole.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let (mut frame, mut options) = (None, None);
            whole.CreateNewFrame(&mut frame, &mut options)?;
            let frame = frame.ok_or_else(windows::core::Error::empty)?;
            if color && let Some(options) = &options {
                let mut name: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
                let quality = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
                options.Write(1, &quality, &VARIANT::from(JPEG_QUALITY))?;
            }
            frame.Initialize(options.as_ref())?;
            frame.SetSize(width as u32, height as u32)?;
            // A pixel is then one of XPS's units.
            frame.SetResolution(UNITS.into(), UNITS.into())?;
            let mut taken = format;
            frame.SetPixelFormat(&mut taken)?;
            if taken != format {
                return Err(windows::Win32::Foundation::E_UNEXPECTED.into());
            }
            Ok(Self { stream, whole, frame, row: stride(width as usize, bytes), bytes })
        }
    }

    fn write(&self, strip: Strip, rows: usize) -> Result<()> {
        if rows == 0 {
            return Ok(());
        }
        let bytes = match strip {
            Strip::Blank => vec![255; self.row * rows],
            Strip::Gray(gray) if self.bytes == 3 => {
                let mut out = vec![0; self.row * rows];
                for (from, to) in gray.chunks_exact(gray.len() / rows).zip(out.chunks_exact_mut(self.row)) {
                    to.chunks_exact_mut(3).zip(from).for_each(|(to, &from)| to.fill(from));
                }
                out
            }
            Strip::Gray(bytes) | Strip::Color(bytes) => bytes,
        };
        // SAFETY: a slice with as many rows as said, each as long as said.
        unsafe { self.frame.WritePixels(rows as u32, self.row as u32, &bytes) }
    }

    fn finish(self, color: bool) -> Result<Picture> {
        // SAFETY: all rows have been written; the stream is ours.
        unsafe {
            self.frame.Commit()?;
            self.whole.Commit()?;
            self.stream.Seek(0, STREAM_SEEK_SET, None)?;
        }
        Ok(Picture { stream: self.stream, color })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::{TestPdf, engine};
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };
    use windows::Win32::{
        Storage::Xps::Printing::{IPrintDocumentPackageTargetFactory, PrintDocumentPackageTargetFactory},
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, STGM_CREATE, STGM_WRITE},
        UI::Shell::SHCreateStreamOnFileEx,
    };

    fn com() {
        // SAFETY: the thread is the test's, and ends with it.
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    }

    #[test]
    fn a_picture_takes_color_only_when_there_is_some() {
        com();
        // SAFETY: made on this thread.
        let imaging = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }.unwrap();
        // How many rows were drawn, and whether a picture came of it, in color.
        let made = |strips: [Strip; 3]| {
            let mut drawn = 0;
            let made = picture(&imaging, (5, 1100), |rows| {
                drawn += rows.len();
                Ok(strips[rows.start as usize / 512].clone())
            });
            (drawn, made.ok().unwrap().map(|picture| picture.color))
        };
        let rows = [512, 512, 76];
        let gray = |i: usize| Strip::Gray(vec![40; stride(5, 1) * rows[i]]);
        let color = |i: usize| Strip::Color(vec![40; stride(5, 3) * rows[i]]);
        assert_eq!(made([Strip::Blank, Strip::Blank, Strip::Blank]), (1100, None));
        assert_eq!(made([Strip::Blank, gray(1), Strip::Blank]), (1100, Some(false)));
        assert_eq!(made([gray(0), Strip::Blank, color(2)]), (2200, Some(true)));
    }

    /// Through the print system to a PDF, where Windows has its printer for that.
    #[test]
    fn a_document_through_the_print_system() {
        com();
        let source = TestPdf::new().text(&["One"]).text(&["Two"]).picture(40, 50).write();
        let doc = engine().open(source.0.clone(), None).wait().unwrap().unwrap().doc;
        let out = std::env::temp_dir().join(format!("leaf-printed-xps-{}.pdf", std::process::id()));
        // SAFETY: interfaces made here, and strings that outlive the calls.
        let target = unsafe {
            let factory: IPrintDocumentPackageTargetFactory =
                CoCreateInstance(&PrintDocumentPackageTargetFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let file = SHCreateStreamOnFileEx(&HSTRING::from(out.as_os_str()), (STGM_CREATE | STGM_WRITE).0, 0, true, None);
            let printer = w!("Microsoft Print to PDF");
            factory.CreateDocumentPackageTargetForPrintJob(printer, w!("Leaf test"), &file.unwrap(), None)
        };
        let target = match target {
            Ok(target) => target,
            Err(err) => {
                // CI must not pass without it.
                assert!(std::env::var_os("CI").is_none(), "no printer to PDF: {err}");
                println!("No printer to PDF here: only the pictures were tested.");
                return;
            }
        };
        let draw: Draw = Arc::new(move |page, size, rows| {
            engine().ask(&doc, move |doc| doc.print_strip(page, size, rows)).wait().unwrap().map_err(|err| err.to_string())
        });
        let paper = Paper { dpi: (300., 300.), size: (2550., 3300.), area: (2550., 3300.), margin: (0., 0.) };
        let mut writer = Writer::new(&target).unwrap();
        for page in [2, 0] {
            writer.add(&paper, page, (612., 792.), &draw).ok().unwrap();
        }
        writer.finish().unwrap();
        // The file is only let go of with it.
        drop(target);

        // The spooler writes it in its own time.
        let started = Instant::now();
        let printed = loop {
            match engine().open(out.clone(), None).wait().unwrap() {
                Ok(printed) => break printed.page_sizes.len(),
                Err(_) if started.elapsed() < Duration::from_secs(60) => std::thread::sleep(Duration::from_millis(200)),
                Err(err) => panic!("nothing was printed: {}", err.message()),
            }
        };
        assert_eq!(printed, 2);
        _ = std::fs::remove_file(&out);
    }
}
