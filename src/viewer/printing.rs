//! Printing the document: checks that it may be printed, shows the system's
//! dialog ([`crate::print`]) and says how it goes. The file is opened a second
//! time for it, so the document can be read on, or closed, meanwhile.

use super::PdfViewer;
use crate::{
    pdf::{Opened, engine},
    print::{self, Event, Job},
};
use gpui::*;

impl PdfViewer {
    pub(crate) fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            return;
        };
        if self.printing {
            self.show_osd("Still printing. Try again in a moment.", cx);
            return;
        }
        self.printing = true;
        let (path, password, current) = (doc.path.clone(), doc.password.clone(), self.current_page);
        let title = doc.file_name();
        let opening = engine().open(path.clone(), password.clone());
        let viewer = cx.weak_entity();
        let handle = window.window_handle();
        // Closing the window, or the last one, doesn't stop it.
        crate::window_to_come(cx);
        let mut cx = cx.to_async();
        cx.clone()
            .foreground_executor()
            .spawn(async move {
                let end = match opening.get().await {
                    None => Event::Cancelled,
                    Some(Err(err)) => Event::Failed(err.message()),
                    Some(Ok(opened)) => {
                        let pages = opened.page_sizes.iter().map(|s| (s.width_pts, s.height_pts)).collect::<Vec<_>>();
                        let current = current.min(pages.len().saturating_sub(1));
                        let job = Job { title: title.clone(), file: path, password, pages, current };
                        let allowed = engine().ask(&opened.doc, |doc| doc.may_print()).get().await;
                        if allowed == Some(false) {
                            Event::Failed(print::NOT_ALLOWED.into())
                        } else {
                            run(job, opened, &viewer, handle, &mut cx).await
                        }
                    }
                };
                _ = viewer.update(&mut cx, |viewer, cx| viewer.printed(&title, end, cx));
                cx.update(crate::window_came);
            })
            .detach();
    }

    /// The page being printed, up until the next.
    #[cfg_attr(not(windows), allow(dead_code))] // Elsewhere the system says.
    fn show_print_progress(&mut self, page: usize, of: usize, cx: &mut Context<Self>) {
        if page == 1 {
            self.osd_gen += 1;
        }
        self._osd_task = None;
        self.osd = Some(format!("Printing page {page} of {of}").into());
        cx.notify();
    }

    fn printed(&mut self, title: &str, end: Event, cx: &mut Context<Self>) {
        self.printing = false;
        match end {
            Event::Sent => self.show_osd("Sent to print", cx),
            Event::Failed(why) => self.show_error(format!("Can't print {title}. {why}"), cx),
            Event::Cancelled | Event::Page(..) => {}
        }
    }
}

/// Shows the system's dialog and prints, up to handing the pages over.
#[cfg(windows)]
async fn run(
    job: Job,
    opened: Opened,
    viewer: &WeakEntity<PdfViewer>,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> Event {
    use print::preview::Told;
    use raw_window_handle::HasWindowHandle;
    use std::sync::Arc;

    let owner = window.update(cx, |_, window, _| match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(raw_window_handle::RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    });
    let owner = owner.unwrap_or(0);
    let doc = opened.doc;
    let draw: print::Draw = Arc::new(move |page, size, rows| {
        let strip = engine().ask_later(&doc, move |doc| doc.print_strip(page, size, rows));
        let strip = strip.wait().ok_or("The document was closed.")?;
        strip.map_err(|_| format!("Page {} could not be drawn.", page + 1))
    });
    let (tx, rx) = flume::unbounded();
    let without_preview = {
        let (job, draw, tx) = (job.clone(), draw.clone(), tx.clone());
        move || print::windows::start(job, owner, draw, move |event| _ = tx.send(Told::Event(event)))
    };
    // Outside of any update: Windows may have the window draw before it returns.
    // Until this ends, `shown` answers what Windows asks.
    let shown = print::preview::show(job, owner, draw, {
        let tx = tx.clone();
        move |told| _ = tx.send(told)
    });
    if shown.is_err() {
        _ = tx.send(Told::Unavailable);
    }
    drop(tx);
    let mut without_preview = Some(without_preview);
    while let Ok(told) = rx.recv_async().await {
        match told {
            Told::Event(Event::Page(page, of)) => {
                _ = viewer.update(cx, |viewer, cx| viewer.show_print_progress(page, of, cx));
            }
            Told::Event(end) => return end,
            Told::Unavailable => {
                if let Some(show) = without_preview.take() {
                    show();
                }
            }
        }
    }
    Event::Failed("Printing stopped unexpectedly.".into())
}

/// See above.
#[cfg(target_os = "macos")]
async fn run(job: Job, _: Opened, _: &WeakEntity<PdfViewer>, window: AnyWindowHandle, cx: &mut AsyncApp) -> Event {
    use raw_window_handle::HasWindowHandle;

    let view = window.update(cx, |_, window, _| match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(raw_window_handle::RawWindowHandle::AppKit(handle)) => Some(handle.ns_view),
        _ => None,
    });
    let Ok(Some(view)) = view else { return Event::Cancelled };
    let (tx, rx) = flume::bounded(1);
    // Outside of any update: the sheet has the window draw before it returns.
    if let Err(why) = print::macos::start(&job, view, move |end| _ = tx.try_send(end)) {
        return Event::Failed(why);
    }
    rx.recv_async().await.unwrap_or(Event::Cancelled)
}

/// See above. The portal takes a PDF, so there is one to make first.
#[cfg(target_os = "linux")]
async fn run(job: Job, opened: Opened, viewer: &WeakEntity<PdfViewer>, window: AnyWindowHandle, cx: &mut AsyncApp) -> Event {
    use print::linux::{self, Asked};
    use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

    let handles = window.update(cx, |_, window, _| {
        let window_handle = HasWindowHandle::window_handle(window).ok()?.as_raw();
        Some((window_handle, HasDisplayHandle::display_handle(window).ok()?.as_raw()))
    });
    let parent = match handles {
        Ok(Some((window, display))) => ashpd::WindowIdentifier::from_raw_handle(&window, Some(&display)).await,
        _ => None,
    };
    let sent = match linux::ask(parent.as_ref(), &job.title, job.current, job.pages.len()).await {
        Asked::Cancelled => return Event::Cancelled,
        Asked::Print(mut ticket) => match write_pdf(&opened, ticket.pages.take()).await {
            Ok((_file, pdf)) => ticket.print(parent.as_ref(), &job.title, &pdf).await,
            Err(why) => Err(why),
        },
        Asked::NoPortal => {
            let printers = match cx.background_executor().spawn(async { linux::printers() }).await {
                Ok(printers) => printers,
                Err(why) => return Event::Failed(why),
            };
            let (tx, rx) = flume::bounded(1);
            let count = job.pages.len();
            let shown = window.update(cx, |_, window, cx| {
                viewer.update(cx, |viewer, cx| viewer.ask_how_to_print(printers, count, tx, window, cx))
            });
            // Closing the dialog drops the other end.
            let (Ok(Ok(())), Ok(chosen)) = (shown, rx.recv_async().await) else { return Event::Cancelled };
            match write_pdf(&opened, chosen.pages).await {
                Ok((file, _)) => {
                    let send = async move { linux::print_with_cups(&chosen.printer, chosen.copies, &job.title, &file.0) };
                    cx.background_executor().spawn(send).await
                }
                Err(why) => Err(why),
            }
        }
    };
    sent.map_or_else(Event::Failed, |()| Event::Sent)
}

/// A file deleted when it is no longer needed.
#[cfg(target_os = "linux")]
struct TempFile(std::path::PathBuf);

#[cfg(target_os = "linux")]
impl Drop for TempFile {
    fn drop(&mut self) {
        _ = std::fs::remove_file(&self.0);
    }
}

/// Writes the pages to a file that only the reader can read, and opens it.
#[cfg(target_os = "linux")]
async fn write_pdf(opened: &Opened, pages: Option<Vec<usize>>) -> Result<(TempFile, std::fs::File), String> {
    use std::{
        fs::{File, OpenOptions},
        io::{BufWriter, Write},
        os::unix::fs::OpenOptionsExt,
        sync::atomic::{AtomicUsize, Ordering},
    };
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let name = format!("leaf-print-{}-{}.pdf", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let path = std::env::temp_dir().join(name);
    let written = engine().ask_later(&opened.doc, move |doc| -> anyhow::Result<TempFile> {
        let out = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
        let file = TempFile(path);
        let mut out = BufWriter::new(out);
        doc.write_pages(pages.as_deref(), &mut out)?;
        out.flush()?;
        Ok(file)
    });
    let written = written.get().await.ok_or("The document was closed.")?;
    let failed = |why: String| format!("The pages could not be prepared: {why}");
    let file = written.map_err(|err| failed(err.to_string()))?;
    let pdf = File::open(&file.0).map_err(|err| failed(err.to_string()))?;
    Ok((file, pdf))
}
