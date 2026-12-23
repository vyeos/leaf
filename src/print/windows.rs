//! The Windows print dialog, and pages drawn through GDI.
//!
//! All of it runs on a thread of its own, as the dialog and printer drivers
//! can take as long as they like. The pages come as pixels, a strip at a time:
//! PDFium can draw on a printer itself, but would keep the engine's thread
//! busy with the driver meanwhile, and drivers differ in what they make of it.

use super::{Event, Job, NO_PRINTER, paper::Paper};
use crate::pdf::{PrintSize, Strip};
use std::{ffi::c_void, ops::Range};
use windows::{
    Win32::{
        Foundation::{GlobalFree, HGLOBAL, HWND},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteDC, GetDeviceCaps, HALFTONE, HDC, HORZRES,
            LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH, RGBQUAD, SRCCOPY,
            SetStretchBltMode, StretchDIBits, VERTRES,
        },
        Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::Controls::Dialogs::{
            CommDlgExtendedError, PD_ALLPAGES, PD_COLLATE, PD_CURRENTPAGE, PD_NOSELECTION, PD_PAGENUMS, PD_RESULT_PRINT,
            PD_RETURNDC, PDERR_NODEFAULTPRN, PRINTDLGEXW, PRINTPAGERANGE, PrintDlgExW, START_PAGE_GENERAL,
        },
    },
    core::{HSTRING, PCWSTR},
};

/// Rows drawn at a time. All of a page at a printer's resolution would take
/// over a hundred megabytes.
const STRIP: i32 = 512;
/// Ranges of pages that can be given in the dialog.
const RANGES: usize = 32;

/// Draws rows of a page: its index, its size on the paper, and which rows.
pub trait Draw: FnMut(usize, PrintSize, Range<i32>) -> Result<Strip, String> {}

impl<F: FnMut(usize, PrintSize, Range<i32>) -> Result<Strip, String>> Draw for F {}

/// Shows the dialog over the window `owner` and prints, telling `tell` how it
/// goes, and last how it ended.
pub fn start(job: Job, owner: isize, mut draw: impl Draw + Send + 'static, tell: impl Fn(Event) + Send + 'static) {
    std::thread::spawn(move || {
        // SAFETY: undone at the end of this thread, if it was done.
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let end = match ask(&job, HWND(owner as *mut c_void)) {
            Ok(Some(chosen)) => match print(&job.title, &job.pages, &chosen, None, &mut draw, &tell) {
                Ok(()) => Event::Sent,
                Err(why) => Event::Failed(why),
            },
            Ok(None) => Event::Cancelled,
            Err(why) => Event::Failed(why),
        };
        tell(end);
        if com.is_ok() {
            // SAFETY: as above.
            unsafe { CoUninitialize() };
        }
    });
}

/// What was chosen in the dialog.
struct Chosen {
    dc: PrinterDc,
    /// Every page to print in order, the copies too.
    pages: Vec<usize>,
}

struct PrinterDc(HDC);

impl Drop for PrinterDc {
    fn drop(&mut self) {
        // SAFETY: a DC of our own, let go once.
        _ = unsafe { DeleteDC(self.0) };
    }
}

/// The dialog; `None` if it was cancelled.
fn ask(job: &Job, owner: HWND) -> Result<Option<Chosen>, String> {
    let count = job.pages.len();
    let mut ranges = [PRINTPAGERANGE::default(); RANGES];
    let mut dialog = PRINTDLGEXW {
        lStructSize: size_of::<PRINTDLGEXW>() as u32,
        hwndOwner: owner,
        // Not `PD_USEDEVMODECOPIESANDCOLLATE`: some printers make no copies
        // themselves, and then the dialog would offer none.
        Flags: PD_ALLPAGES | PD_RETURNDC | PD_NOSELECTION | PD_COLLATE,
        nMaxPageRanges: RANGES as u32,
        lpPageRanges: ranges.as_mut_ptr(),
        nMinPage: 1,
        nMaxPage: count as u32,
        nCopies: 1,
        nStartPage: START_PAGE_GENERAL,
        ..Default::default()
    };
    // SAFETY: filled in as documented, and `ranges` outlives the call.
    let shown = unsafe { PrintDlgExW(&mut dialog) };
    let dc = (!dialog.hDC.is_invalid()).then(|| PrinterDc(dialog.hDC));
    // SAFETY: memory the dialog made for us.
    unsafe {
        for memory in [dialog.hDevMode, dialog.hDevNames] {
            if memory != HGLOBAL::default() {
                _ = GlobalFree(Some(memory));
            }
        }
    }
    if let Err(err) = shown {
        // SAFETY: no arguments.
        let none = unsafe { CommDlgExtendedError() } == PDERR_NODEFAULTPRN;
        return Err(if none { NO_PRINTER.into() } else { format!("The print dialog could not be shown: {}", err.message()) });
    }
    if dialog.dwResultAction != PD_RESULT_PRINT {
        return Ok(None);
    }
    let dc = dc.ok_or("The printer could not be reached.")?;
    let chosen: Vec<usize> = if dialog.Flags.contains(PD_CURRENTPAGE) {
        vec![job.current]
    } else if dialog.Flags.contains(PD_PAGENUMS) {
        let ranges = &ranges[..(dialog.nPageRanges as usize).min(RANGES)];
        pages_in(ranges.iter().map(|r| (r.nFromPage as usize, r.nToPage as usize)), count)
    } else {
        (0..count).collect()
    };
    Ok(Some(Chosen { dc, pages: copies(&chosen, dialog.nCopies as usize, dialog.Flags.contains(PD_COLLATE)) }))
}

/// The pages, from 0, in ranges counted from 1.
fn pages_in(ranges: impl Iterator<Item = (usize, usize)>, count: usize) -> Vec<usize> {
    ranges.flat_map(|(a, b)| a.min(b).max(1)..=a.max(b).min(count)).map(|page| page - 1).collect()
}

/// `pages` as often as wanted: all of them again each time, or each in a row.
fn copies(pages: &[usize], copies: usize, collate: bool) -> Vec<usize> {
    let copies = copies.max(1);
    if collate { pages.repeat(copies) } else { pages.iter().flat_map(|&p| std::iter::repeat_n(p, copies)).collect() }
}

/// Prints to the chosen printer, or with `to` to a file, for printers that ask
/// for one.
fn print(
    title: &str,
    sizes: &[(f32, f32)],
    chosen: &Chosen,
    to: Option<&HSTRING>,
    draw: &mut impl Draw,
    tell: &impl Fn(Event),
) -> Result<(), String> {
    const STOPPED: &str = "The printer stopped taking pages.";
    let dc = chosen.dc.0;
    let title = HSTRING::from(title);
    let info = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: PCWSTR(title.as_ptr()),
        lpszOutput: to.map_or(PCWSTR::null(), |to| PCWSTR(to.as_ptr())),
        ..Default::default()
    };
    // SAFETY (all below): a printer DC that is only used here, and strings
    // that outlive the call.
    if unsafe { StartDocW(dc, &info) } <= 0 {
        return Err("The printer didn't take the document.".into());
    }
    let paper = paper(dc);
    let result = chosen.pages.iter().enumerate().try_for_each(|(i, &page)| {
        tell(Event::Page(i + 1, chosen.pages.len()));
        if unsafe { StartPage(dc) } <= 0 {
            return Err(STOPPED.to_string());
        }
        print_page(dc, &paper, sizes[page], |size, rows| draw(page, size, rows))?;
        if unsafe { EndPage(dc) } > 0 { Ok(()) } else { Err(STOPPED.into()) }
    });
    match result {
        Ok(()) if unsafe { EndDoc(dc) } > 0 => Ok(()),
        Ok(()) => Err(STOPPED.into()),
        Err(why) => {
            unsafe { AbortDoc(dc) };
            Err(why)
        }
    }
}

fn paper(dc: HDC) -> Paper {
    // SAFETY: a valid DC.
    let get = |what| unsafe { GetDeviceCaps(Some(dc), what) } as f32;
    let area = (get(HORZRES), get(VERTRES));
    Paper {
        dpi: (get(LOGPIXELSX).max(1.), get(LOGPIXELSY).max(1.)),
        // Zero for anything but a printer.
        size: (get(PHYSICALWIDTH).max(area.0), get(PHYSICALHEIGHT).max(area.1)),
        area,
        margin: (get(PHYSICALOFFSETX), get(PHYSICALOFFSETY)),
    }
}

/// Puts a page on the sheet, a strip at a time.
fn print_page(
    dc: HDC,
    paper: &Paper,
    size: (f32, f32),
    mut draw: impl FnMut(PrintSize, Range<i32>) -> Result<Strip, String>,
) -> Result<(), String> {
    let at = paper.place(size);
    let (width, height) = at.draw;
    let size = PrintSize { width, height, turned: at.turned };
    // Rows of the drawing, in the printer's.
    let row = |y: i32| at.y + (i64::from(y) * i64::from(at.height) / i64::from(height)) as i32;
    for from in (0..height).step_by(STRIP as usize) {
        let to = (from + STRIP).min(height);
        let (bits, bytes) = match draw(size, from..to)? {
            Strip::Blank => continue,
            Strip::Gray(bytes) => (8, bytes),
            Strip::Color(bytes) => (24, bytes),
        };
        let info = bitmap_info(width, to - from, bits);
        // SAFETY: a valid DC, and as many bytes as `info` says: `Strip` fills
        // rows up as GDI wants them.
        let done = unsafe {
            SetStretchBltMode(dc, HALFTONE);
            StretchDIBits(
                dc,
                at.x,
                row(from),
                at.width,
                row(to) - row(from),
                0,
                0,
                width,
                to - from,
                Some(bytes.as_ptr().cast()),
                (&raw const info).cast(),
                DIB_RGB_COLORS,
                SRCCOPY,
            )
        };
        if done == 0 {
            return Err("The printer didn't take the page.".into());
        }
    }
    Ok(())
}

/// `BITMAPINFO` with room for the shades of gray.
#[repr(C)]
struct GrayBitmapInfo {
    header: BITMAPINFOHEADER,
    shades: [RGBQUAD; 256],
}

fn bitmap_info(width: i32, height: i32, bits: u16) -> GrayBitmapInfo {
    const { assert!(size_of::<BITMAPINFO>() == size_of::<BITMAPINFOHEADER>() + size_of::<RGBQUAD>()) };
    let shade = |i| RGBQUAD { rgbBlue: i, rgbGreen: i, rgbRed: i, rgbReserved: 0 };
    GrayBitmapInfo {
        header: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // From the top down.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: bits,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        shades: std::array::from_fn(|i| shade(i as u8)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::{TestPdf, engine, stride};
    use std::{
        cell::RefCell,
        time::{Duration, Instant},
    };
    use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, CreateDCW, CreateDIBSection, GdiFlush, SelectObject};

    #[test]
    fn ranges_and_copies() {
        let ranges = [(2, 3), (9, 7), (0, 1)];
        assert_eq!(pages_in(ranges.into_iter(), 8), [1, 2, 6, 7, 0]);
        assert_eq!(copies(&[4, 5], 2, true), [4, 5, 4, 5]);
        assert_eq!(copies(&[4, 5], 2, false), [4, 4, 5, 5]);
        assert_eq!(copies(&[4, 5], 0, true), [4, 5]);
    }

    #[test]
    fn strips_land_where_they_belong() {
        const W: usize = 300;
        const H: usize = 1400;
        // A sheet of 100 dpi, and a page of 200 by 1200 of its pixels.
        let sheet = (W as f32, H as f32);
        let paper = Paper { dpi: (100., 100.), size: sheet, area: sheet, margin: (0., 0.) };
        let info = bitmap_info(W as i32, H as i32, 32);
        let mut bits = std::ptr::null_mut();
        // SAFETY: a memory DC and a bitmap of 32 bits a pixel, which stay until
        // the end of the test, and are read only once GDI is done.
        let pixels = unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap = CreateDIBSection(None, (&raw const info).cast(), DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            SelectObject(dc, bitmap.into());
            std::slice::from_raw_parts_mut(bits.cast::<u8>(), W * H * 4).fill(255);
            // Blue, then nothing, then dark gray.
            print_page(dc, &paper, (144., 864.), |size, rows| {
                assert_eq!((size.width, size.height, size.turned), (200, 1200, false));
                let rows_len = rows.len();
                Ok(match rows.start {
                    0 => {
                        let mut bytes = vec![0; stride(200, 3) * rows_len];
                        bytes.chunks_exact_mut(3).for_each(|p| p[0] = 255);
                        Strip::Color(bytes)
                    }
                    512 => Strip::Blank,
                    _ => Strip::Gray(vec![40; stride(200, 1) * rows_len]),
                })
            })
            .unwrap();
            _ = GdiFlush();
            std::slice::from_raw_parts(bits.cast::<u8>(), W * H * 4)
        };
        let at = |x: usize, y: usize| pixels[(y * W + x) * 4..][..3].to_vec();
        let (blue, white, gray) = (vec![255, 0, 0], vec![255; 3], vec![40; 3]);
        assert_eq!([at(49, 200), at(50, 100), at(249, 600), at(250, 300)], [&white, &blue, &blue, &white].map(Clone::clone));
        assert_eq!([at(150, 99), at(150, 700)], [white.clone(), white.clone()]);
        assert_eq!([at(50, 1130), at(249, 1290), at(150, 1301)], [gray.clone(), gray, white]);
    }

    /// Through the spooler to a PDF, where Windows has its printer for that.
    #[test]
    fn a_document_through_the_spooler() {
        let printer = HSTRING::from("Microsoft Print to PDF");
        // SAFETY: strings that outlive the call.
        let dc = unsafe { CreateDCW(PCWSTR::null(), PCWSTR(printer.as_ptr()), None, None) };
        if dc.is_invalid() {
            // CI must not pass without it.
            assert!(std::env::var_os("CI").is_none(), "no \"{printer}\"");
            println!("No \"{printer}\" here: only the drawing was tested.");
            return;
        }
        let source = TestPdf::new().text(&["One"]).text(&["Two"]).text(&["Three"]).write();
        let doc = engine().open(source.0.clone(), None).wait().unwrap().unwrap().doc;
        let out = std::env::temp_dir().join(format!("leaf-printed-{}.pdf", std::process::id()));
        let chosen = Chosen { dc: PrinterDc(dc), pages: vec![2, 0] };
        let mut draw = |page, size, rows| {
            engine().ask(&doc, move |doc| doc.print_strip(page, size, rows)).wait().unwrap().map_err(|err| err.to_string())
        };
        let told = RefCell::new(Vec::new());
        let tell = |event| told.borrow_mut().push(event);
        print("Leaf test", &[(612., 792.); 3], &chosen, Some(&HSTRING::from(out.as_os_str())), &mut draw, &tell).unwrap();
        drop(chosen);
        assert_eq!(told.into_inner(), [Event::Page(1, 2), Event::Page(2, 2)]);

        // The spooler writes it in its own time.
        let started = Instant::now();
        let printed = loop {
            match engine().open(out.clone(), None).wait().unwrap() {
                Ok(printed) => break printed.page_sizes.len(),
                Err(_) if started.elapsed() < Duration::from_secs(60) => std::thread::sleep(Duration::from_millis(200)),
                Err(err) => panic!("nothing was printed: {}", err.message()),
            }
        };
        println!("Printed {printed} pages to {}", out.display());
        assert_eq!(printed, 2);
        _ = std::fs::remove_file(&out);
    }
}
