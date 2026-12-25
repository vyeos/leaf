//! PDFKit prints the file itself, with the Mac's own print sheet: the
//! printer, the pages, the copies and a preview are all in it.

use super::{Event, Job};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
    sel,
};
use objc2_app_kit::{NSPrintInfo, NSPrintOperation, NSPrintPanelOptions, NSView, NSWindow};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_pdf_kit::{PDFDocument, PDFPrintScalingMode};
use std::{ffi::c_void, ptr::NonNull};

/// Tells how it went, once.
type Tell = Box<dyn Fn(Event)>;

define_class!(
    // SAFETY: `NSObject` asks nothing of its subclasses.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LeafPrintDelegate"]
    #[ivars = Tell]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    impl Delegate {
        /// The sheet was closed or the pages are with the printer. `this` is
        /// the hold on this delegate that `start` left for this.
        #[unsafe(method(printOperationDidRun:success:contextInfo:))]
        fn did_run(&self, _operation: &NSPrintOperation, success: Bool, this: *mut c_void) {
            // Cancelling and failing look the same, and the system has already
            // said why it failed.
            (self.ivars())(if success.as_bool() { Event::Sent } else { Event::Cancelled });
            // SAFETY: made by `into_raw` in `start`, and taken back only here.
            // It goes once this method has returned.
            if let Some(this) = unsafe { Retained::from_raw(this.cast::<Delegate>()) } {
                _ = Retained::autorelease_ptr(this);
            }
        }
    }
);

/// Shows the print sheet on the window `view` is in. Call it on the main
/// thread, but not while the window's own state is in use: AppKit can call
/// back into it before this returns.
pub fn start(job: &Job, view: NonNull<c_void>, tell: impl Fn(Event) + 'static) -> Result<(), String> {
    const NO_WINDOW: &str = "The print dialog could not be shown.";
    let mtm = MainThreadMarker::new().ok_or(NO_WINDOW)?;
    // SAFETY: the window's `NSView`, on the main thread.
    let window: Retained<NSWindow> = unsafe { view.cast::<NSView>().as_ref() }.window().ok_or(NO_WINDOW)?;
    let operation = operation(job, &NSPrintInfo::sharedPrintInfo(), mtm)?;
    // Out of the way of reading on.
    operation.setCanSpawnSeparateThread(true);

    let delegate = Delegate::alloc(mtm).set_ivars(Box::new(tell));
    // SAFETY: `NSObject`'s own `init`.
    let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
    let target: &AnyObject = &delegate;
    // SAFETY: the method has the three arguments AppKit calls it with. AppKit
    // doesn't keep the delegate, so a hold on it goes along.
    unsafe {
        operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            &window,
            Some(target),
            Some(sel!(printOperationDidRun:success:contextInfo:)),
            Retained::into_raw(delegate.retain()).cast(),
        );
    }
    Ok(())
}

/// What prints the file. It reads the file afresh, so one that has gone or
/// changed since it was opened is found out here.
fn operation(job: &Job, info: &NSPrintInfo, mtm: MainThreadMarker) -> Result<Retained<NSPrintOperation>, String> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&job.file.to_string_lossy()));
    // SAFETY (all below): objects made here, on the main thread.
    let pdf = unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &url) }
        .ok_or("The file could not be read. It may have been moved or deleted.")?;
    if let Some(password) = &job.password {
        unsafe { pdf.unlockWithPassword(&NSString::from_str(password)) };
    }
    if unsafe { !pdf.allowsPrinting() } {
        return Err(super::NOT_ALLOWED.into());
    }
    let scale = PDFPrintScalingMode::PageScaleDownToFit;
    let operation = unsafe { pdf.printOperationForPrintInfo_scalingMode_autoRotate(Some(info), scale, true, mtm) }
        .ok_or("The file could not be prepared for printing.")?;
    operation.setJobTitle(Some(&NSString::from_str(&job.title)));
    let panel = operation.printPanel();
    panel.setOptions(
        panel.options()
            | NSPrintPanelOptions::ShowsCopies
            | NSPrintPanelOptions::ShowsPageRange
            | NSPrintPanelOptions::ShowsPaperSize
            | NSPrintPanelOptions::ShowsOrientation
            | NSPrintPanelOptions::ShowsScaling
            | NSPrintPanelOptions::ShowsPreview,
    );
    Ok(operation)
}

/// The number of pages in a PDF, for the test in tests/print_macos.rs.
#[allow(dead_code)]
pub fn page_count(file: &std::path::Path) -> Option<usize> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
    // SAFETY: an object made here.
    unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &url).map(|pdf| pdf.pageCount()) }
}

/// Prints to a file without asking, for the same test.
#[allow(dead_code)]
pub fn print_to_file(job: &Job, to: &std::path::Path) -> Result<bool, String> {
    use objc2_app_kit::{NSPrintJobSavingURL, NSPrintSaveJob};
    let mtm = MainThreadMarker::new().ok_or("Not on the main thread")?;
    let info = NSPrintInfo::new();
    // SAFETY: the key takes a URL.
    unsafe {
        info.setJobDisposition(NSPrintSaveJob);
        let url = NSURL::fileURLWithPath(&NSString::from_str(&to.to_string_lossy()));
        info.dictionary().insert(NSPrintJobSavingURL, &url);
    }
    let operation = operation(job, &info, mtm)?;
    operation.setShowsPrintPanel(false);
    operation.setShowsProgressPanel(false);
    Ok(operation.runOperation())
}
