//! The Windows print window with a preview.
//!
//! Windows asks for what it shows: how many sheets there are, and then each as
//! the reader gets to it ([`Source`]). It calls on threads of its own, so waiting
//! there for a page to be drawn holds up nothing else. Where this can't be had,
//! [`super::windows`] prints with the dialog there was before.

use super::{Draw, Event, Job, paper::Paper, xps};
use crate::pdf::{PrintSize, Strip, stride};
use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};
use windows::{
    Foundation::{Metadata::ApiInformation, TypedEventHandler},
    Graphics::Printing::{
        IPrintDocumentSource, IPrintDocumentSource_Impl, PrintManager, PrintOrientation, PrintPageDescription,
        PrintTaskCompletedEventArgs, PrintTaskCompletion, PrintTaskOptions, PrintTaskRequestedEventArgs, PrintTaskSourceRequestedHandler, StandardPrintTaskOptions,
    },
    Win32::{
        Foundation::{E_FAIL, E_INVALIDARG, HMODULE, HWND},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11CreateDevice, ID3D11Device,
            },
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                IDXGISurface,
            },
            Printing::{FinalPageCount, IPrintPreviewDxgiPackageTarget},
        },
        Storage::Xps::Printing::IPrintDocumentPackageTarget,
        System::WinRT::Printing::{
            IPrintDocumentPageSource, IPrintDocumentPageSource_Impl, IPrintManagerInterop, IPrintPreviewPageCollection,
            IPrintPreviewPageCollection_Impl,
        },
        UI::HiDpi::GetDpiForWindow,
    },
    core::{Error, HSTRING, IInspectable, Interface, Ref, Result, factory, h, implement},
};
use windows_core::IUnknownImpl;
use windows_future::IAsyncOperation;

/// Instead of a sheet's number: whichever the app likes to show first.
const ANY_SHEET: u32 = u32::MAX;
/// The most pixels a side of the preview has, however far the reader zooms in.
const PREVIEW_MOST: f32 = 4096.;

/// What comes back while the window is there.
pub enum Told {
    Event(Event),
    /// The window could not be shown.
    Unavailable,
}

type Tell = Arc<dyn Fn(Told) + Send + Sync>;

/// Until dropped, Windows asks this window what to print.
pub struct Shown {
    manager: PrintManager,
    request: i64,
    _showing: IAsyncOperation<bool>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        _ = self.manager.RemovePrintTaskRequested(self.request);
    }
}

/// Shows the print window over the window `owner`, on the thread of that window
/// and outside of any update of it: Windows may have it handle messages meanwhile.
pub fn show(job: Job, owner: isize, draw: Draw, tell: impl Fn(Told) + Send + Sync + 'static) -> Result<Shown> {
    // Windows 10 before 2004 can't ask for some of the pages only.
    let ranges = ApiInformation::IsPropertyPresent(h!("Windows.Graphics.Printing.PrintTaskOptions"), h!("CustomPageRanges"))?;
    if !ranges || !PrintManager::IsSupported()? {
        return Err(E_FAIL.into());
    }
    let owner = HWND(owner as *mut _);
    let tell: Tell = Arc::new(tell);
    let requested = Arc::new(AtomicBool::new(false));
    // SAFETY: a window of this thread.
    let (interop, manager, dpi) = unsafe {
        let interop = factory::<PrintManager, IPrintManagerInterop>()?;
        let manager: PrintManager = interop.GetForWindow(owner)?;
        (interop, manager, GetDpiForWindow(owner) as f32)
    };
    let request = {
        let (job, tell, requested) = (Arc::new(job), tell.clone(), requested.clone());
        manager.PrintTaskRequested(&TypedEventHandler::new(move |_, args: Ref<PrintTaskRequestedEventArgs>| {
            begin(args.ok()?, &job, &draw, &tell, dpi)?;
            requested.store(true, Ordering::Relaxed);
            Ok(())
        }))?
    };
    // SAFETY: as above.
    let showing: IAsyncOperation<bool> = match unsafe { interop.ShowPrintUIForWindowAsync(owner) } {
        Ok(showing) => showing,
        Err(err) => {
            _ = manager.RemovePrintTaskRequested(request);
            return Err(err);
        }
    };
    let shown = Shown { manager, request, _showing: showing.clone() };
    showing.when(move |shown| {
        if !(matches!(shown, Ok(true)) || requested.load(Ordering::Relaxed)) {
            tell(Told::Unavailable);
        }
    })?;
    Ok(shown)
}

/// Answers Windows asking what there is to print.
fn begin(
    args: &PrintTaskRequestedEventArgs,
    job: &Arc<Job>,
    draw: &Draw,
    tell: &Tell,
    dpi: f32,
) -> Result<()> {
    let failure = Arc::new(Mutex::new(None));
    let source = {
        let (job, draw, tell, failure) = (job.clone(), draw.clone(), tell.clone(), failure.clone());
        PrintTaskSourceRequestedHandler::new(move |args| {
            let source = Source {
                job: job.clone(),
                draw: draw.clone(),
                tell: tell.clone(),
                failure: failure.clone(),
                dpi,
                preview: Mutex::default(),
            };
            args.ok()?.SetSource(&IPrintDocumentSource::from(source))
        })
    };
    let task = args.Request()?.CreatePrintTask(&HSTRING::from(&job.title), &source)?;
    let tell = tell.clone();
    task.Completed(&TypedEventHandler::new(move |_, args: Ref<PrintTaskCompletedEventArgs>| {
        // Windows calls it cancelled as well when it was Leaf that stopped.
        let why = lock(&failure).take();
        tell(Told::Event(match (args.ok()?.Completion()?, why) {
            (PrintTaskCompletion::Submitted, _) => Event::Sent,
            (_, Some(why)) => Event::Failed(why),
            (PrintTaskCompletion::Failed, None) => Event::Failed("The printer didn't take the document.".into()),
            _ => Event::Cancelled,
        }));
        Ok(())
    }))?;

    let options = task.Options()?;
    let shown = options.DisplayedOptions()?;
    shown.Clear()?;
    for option in [
        StandardPrintTaskOptions::Copies()?,
        StandardPrintTaskOptions::CustomPageRanges()?,
        StandardPrintTaskOptions::Orientation()?,
        StandardPrintTaskOptions::MediaSize()?,
        StandardPrintTaskOptions::ColorMode()?,
        StandardPrintTaskOptions::Duplex()?,
    ] {
        shown.Append(&option)?;
    }
    let pages = options.PageRangeOptions()?;
    pages.SetAllowAllPages(true)?;
    pages.SetAllowCurrentPage(true)?;
    pages.SetAllowCustomSetOfPages(true)?;
    // Not every printer lets it be set; the pages lie on the paper the long way anyway.
    if job.pages.iter().filter(|(w, h)| w > h).count() * 2 > job.pages.len() {
        _ = options.SetOrientation(PrintOrientation::Landscape);
    }
    Ok(())
}

/// What Windows gets the sheets from.
#[implement(IPrintDocumentSource, IPrintDocumentPageSource, IPrintPreviewPageCollection)]
struct Source {
    job: Arc<Job>,
    draw: Draw,
    tell: Tell,
    /// Why printing stopped, for when Windows says that it did.
    failure: Arc<Mutex<Option<String>>>,
    /// Of the screen the window is on.
    dpi: f32,
    preview: Mutex<Preview>,
}

#[derive(Default)]
struct Preview {
    target: Option<IPrintPreviewDxgiPackageTarget>,
    device: Option<ID3D11Device>,
    options: Option<PrintTaskOptions>,
}

impl IPrintDocumentSource_Impl for Source_Impl {}

impl IPrintDocumentPageSource_Impl for Source_Impl {
    fn GetPreviewPageCollection(&self, target: Ref<IPrintDocumentPackageTarget>) -> Result<IPrintPreviewPageCollection> {
        // SAFETY: Windows' own object, and this interface's id is what it goes by.
        let target = unsafe { target.ok()?.GetPackageTarget(&IPrintPreviewDxgiPackageTarget::IID)? };
        lock(&self.preview).target = Some(target);
        Ok(self.to_interface())
    }

    fn MakeDocument(&self, options: Ref<IInspectable>, target: Ref<IPrintDocumentPackageTarget>) -> Result<()> {
        // The preview is over.
        *lock(&self.preview) = Preview::default();
        let target = target.ok()?;
        let options: PrintTaskOptions = options.ok()?.cast()?;
        self.print(&options, target).map_err(|failed| {
            // SAFETY: as above.
            _ = unsafe { target.Cancel() };
            let (why, err) = match failed {
                xps::Failed::Page(why) => (why, E_FAIL.into()),
                xps::Failed::Windows(err) => ("The printer stopped taking pages.".into(), err),
            };
            *lock(&self.failure) = Some(why);
            err
        })
    }
}

impl IPrintPreviewPageCollection_Impl for Source_Impl {
    fn Paginate(&self, _current: u32, options: Ref<IInspectable>) -> Result<()> {
        let mut preview = lock(&self.preview);
        preview.options = Some(options.ok()?.cast()?);
        // All of them, whichever are to be printed: Windows counts "Current page"
        // and typed ranges in the sheets it shows.
        let count = self.job.pages.len() as u32;
        // SAFETY: as above.
        unsafe { preview.target.as_ref().ok_or(E_FAIL)?.SetJobPageCount(FinalPageCount, count) }
    }

    fn MakePage(&self, sheet: u32, width: f32, height: f32) -> Result<()> {
        // Drawing is quick, and only the last sheet asked for is of use: no need
        // to do several at once.
        let mut preview = lock(&self.preview);
        let sheet = match sheet {
            // The page being read.
            ANY_SHEET => self.job.current as u32 + 1,
            sheet => sheet,
        };
        let index = (sheet as usize).wrapping_sub(1);
        let size = *self.job.pages.get(index).ok_or(E_INVALIDARG)?;
        let options = preview.options.as_ref().ok_or(E_FAIL)?;
        let scale = (self.dpi / 96.).min(PREVIEW_MOST / width.max(height));
        let (w, h) = ((width * scale).round().max(1.), (height * scale).round().max(1.));
        let paper = paper(&options.GetPageDescription(sheet)?, Some(w));
        let pixels = sheet_pixels(&paper, (w as usize, h as usize), size, |size| {
            (self.draw)(index, size, 0..size.height).map_err(|why| Error::new(E_FAIL, why))
        })?;
        let device = match &preview.device {
            Some(device) => device,
            None => preview.device.insert(device()?),
        };
        let surface = surface(device, &pixels, (w as u32, h as u32))?;
        let target = preview.target.as_ref().ok_or(E_FAIL)?;
        // SAFETY: as above, with a surface that was just made.
        unsafe { target.DrawPage(sheet, &surface, scale * 96., scale * 96.) }
    }
}

impl Source {
    fn print(&self, options: &PrintTaskOptions, target: &IPrintDocumentPackageTarget) -> std::result::Result<(), xps::Failed> {
        let pages = picked(options, self.job.pages.len())?;
        let mut out = xps::Writer::new(target)?;
        for (i, &index) in pages.iter().enumerate() {
            (self.tell)(Told::Event(Event::Page(i + 1, pages.len())));
            let paper = paper(&options.GetPageDescription(i as u32 + 1)?, None);
            out.add(&paper, index, self.job.pages[index], &self.draw)?;
        }
        Ok(out.finish()?)
    }
}

/// The pages picked in order, from 0; all if none were.
fn picked(options: &PrintTaskOptions, count: usize) -> std::result::Result<Vec<usize>, xps::Failed> {
    let ranges = options.CustomPageRanges()?;
    let number = |page: i32| page.max(0) as usize;
    let ranges = ranges.into_iter().map(|range| Ok((number(range.FirstPageNumber()?), number(range.LastPageNumber()?))));
    let ranges = ranges.collect::<Result<Vec<_>>>()?;
    if ranges.is_empty() {
        return Ok((0..count).collect());
    }
    let pages = super::pages_in(ranges.into_iter(), count);
    if pages.is_empty() { Err(xps::Failed::Page("It has no such pages.".into())) } else { Ok(pages) }
}

/// A sheet as Windows describes it, in 96ths of an inch, in the printer's pixels
/// or in ones that make it `width` wide.
fn paper(sheet: &PrintPageDescription, width: Option<f32>) -> Paper {
    let dpi = match width {
        Some(width) => [width / sheet.PageSize.Width.max(1.) * 96.; 2],
        None => [sheet.DpiX, sheet.DpiY].map(|dpi| dpi.max(1) as f32),
    };
    let (x, y) = (dpi[0] / 96., dpi[1] / 96.);
    let area = sheet.ImageableRect;
    Paper {
        dpi: (dpi[0], dpi[1]),
        size: (sheet.PageSize.Width * x, sheet.PageSize.Height * y),
        area: (area.Width * x, area.Height * y),
        margin: (area.X * x, area.Y * y),
    }
}

/// A sheet of white paper with a page on it: blue, green, red and an unused byte.
fn sheet_pixels(
    paper: &Paper,
    (width, height): (usize, usize),
    size: (f32, f32),
    draw: impl FnOnce(PrintSize) -> Result<Strip>,
) -> Result<Vec<u8>> {
    let at = paper.place(size);
    let (w, h) = at.draw;
    let strip = draw(PrintSize { width: w, height: h, turned: at.turned })?;
    let mut pixels = vec![255; width * height * 4];
    let (bytes, each) = match &strip {
        Strip::Blank => return Ok(pixels),
        Strip::Gray(bytes) => (bytes, 1),
        Strip::Color(bytes) => (bytes, 3),
    };
    let left = (at.x as f32 + paper.margin.0).round() as usize;
    let top = (at.y as f32 + paper.margin.1).round() as usize;
    let rows = bytes.chunks_exact(stride(w as usize, each));
    for (from, to) in rows.zip(pixels.chunks_exact_mut(width * 4).skip(top)) {
        for (from, to) in from.chunks_exact(each).take(w as usize).zip(to.chunks_exact_mut(4).skip(left)) {
            match from {
                [gray] => to[..3].fill(*gray),
                color => to[..3].copy_from_slice(color),
            }
        }
    }
    Ok(pixels)
}

fn device() -> Result<ID3D11Device> {
    let create = |driver| {
        let mut device = None;
        // SAFETY: a place for the device, and nothing else to hand over.
        unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
        }
        device.ok_or_else(|| Error::from(E_FAIL))
    };
    create(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| create(D3D_DRIVER_TYPE_WARP))
}

fn surface(device: &ID3D11Device, pixels: &[u8], (width, height): (u32, u32)) -> Result<IDXGISurface> {
    let about = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        ..Default::default()
    };
    assert_eq!(pixels.len(), width as usize * height as usize * 4);
    let start = D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr().cast(), SysMemPitch: width * 4, SysMemSlicePitch: 0 };
    let mut texture = None;
    // SAFETY: as many bytes as the description says, copied by the call.
    unsafe { device.CreateTexture2D(&about, Some(&start), Some(&mut texture))? };
    texture.ok_or(E_FAIL)?.cast()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Foundation::{Rect, Size};

    /// Letter with margins of a quarter of an inch.
    fn letter() -> PrintPageDescription {
        PrintPageDescription {
            PageSize: Size { Width: 816., Height: 1056. },
            ImageableRect: Rect { X: 24., Y: 24., Width: 768., Height: 1008. },
            DpiX: 600,
            DpiY: 300,
        }
    }

    #[test]
    fn paper_in_the_printers_pixels_and_the_previews() {
        let printer = paper(&letter(), None);
        assert_eq!((printer.dpi, printer.size), ((600., 300.), (5100., 3300.)));
        assert_eq!((printer.area, printer.margin), ((4800., 3150.), (150., 75.)));
        let preview = paper(&letter(), Some(408.));
        assert_eq!((preview.dpi, preview.size, preview.margin), ((48., 48.), (408., 528.), (12., 12.)));
    }

    #[test]
    fn a_page_lands_on_the_sheet() {
        // One inch by two in the middle, at 48 dots each.
        let paper = paper(&letter(), Some(408.));
        let sheet = |strip: fn(PrintSize) -> Strip| {
            let draw = |size: PrintSize| {
                assert_eq!((size.width, size.height, size.turned), (48, 96, false));
                Ok(strip(size))
            };
            sheet_pixels(&paper, (408, 528), (72., 144.), draw).unwrap()
        };
        let at = |pixels: &[u8], x: usize, y: usize| pixels[(y * 408 + x) * 4..][..3].to_vec();
        let color = sheet(|_| Strip::Color([255, 0, 0].repeat(48 * 96)));
        let (blue, white) = (vec![255, 0, 0], vec![255; 3]);
        assert_eq!([at(&color, 180, 216), at(&color, 227, 311)], [&blue, &blue].map(Clone::clone));
        for (x, y) in [(179, 216), (228, 311), (200, 215), (200, 312)] {
            assert_eq!(at(&color, x, y), white);
        }
        let gray = sheet(|_| Strip::Gray(vec![40; 48 * 96]));
        assert_eq!([at(&gray, 200, 250), at(&gray, 0, 0)], [vec![40; 3], white]);
        assert!(sheet(|_| Strip::Blank).iter().all(|&byte| byte == 255));
    }
}
