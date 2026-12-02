use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use pdfium_render::prelude::*;
use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context as TaskContext, Poll, Waker},
};

#[derive(Clone, Copy, Debug)]
pub struct NormRect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl NormRect {
    pub fn from_pdf_rect(rect: PdfRect, page_w: f32, page_h: f32) -> Self {
        let w = page_w.max(1.0);
        let h = page_h.max(1.0);
        let left = (rect.left().value / w).clamp(0.0, 1.0);
        let right = (rect.right().value / w).clamp(0.0, 1.0);
        let top = ((h - rect.top().value) / h).clamp(0.0, 1.0);
        let bottom = ((h - rect.bottom().value) / h).clamp(0.0, 1.0);

        Self {
            left,
            top,
            width: (right - left).max(0.0),
            height: (bottom - top).max(0.0),
        }
    }

    pub fn center(&self) -> (f32, f32) {
        (self.left + self.width * 0.5, self.top + self.height * 0.5)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PageSize {
    pub width_pts: f32,
    pub height_pts: f32,
}

#[derive(Clone, Debug)]
pub struct PageChar {
    pub ch: char,
    pub rect: NormRect,
}

#[derive(Clone, Debug)]
pub struct SearchMatch {
    pub page_index: usize,
    pub rects: Vec<NormRect>,
}

static PDFIUM: OnceLock<Result<&'static Pdfium, String>> = OnceLock::new();
pub static PDFIUM_MUTEX: Mutex<()> = Mutex::new(());

pub fn get_pdfium() -> anyhow::Result<&'static Pdfium> {
    let res = PDFIUM.get_or_init(|| {
        let bindings = Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./"))
            .or_else(|_| Pdfium::bind_to_system_library())
            .map_err(|e| e.to_string())?;
        let pdfium = Box::leak(Box::new(Pdfium::new(bindings)));
        Ok(pdfium)
    });

    match res {
        Ok(p) => Ok(*p),
        Err(e) => anyhow::bail!("Failed to load PDFium: {e}"),
    }
}

pub fn collect_page_sizes(doc: &PdfDocument) -> Vec<PageSize> {
    let _guard = PDFIUM_MUTEX.lock().unwrap();
    doc.pages()
        .iter()
        .map(|page| PageSize {
            width_pts: page.width().value.max(1.0),
            height_pts: page.height().value.max(1.0),
        })
        .collect()
}

const MAX_RENDER_WIDTH_PX: i32 = 2200;

pub fn render_page_image(
    doc: &PdfDocument,
    page_index: usize,
    target_width_px: i32,
) -> anyhow::Result<Arc<RenderImage>> {
    let page = doc
        .pages()
        .get(page_index as i32)
        .map_err(|e| anyhow::anyhow!("Page {page_index} not found: {e}"))?;

    let config = PdfRenderConfig::new()
        .set_target_width(target_width_px.clamp(16, MAX_RENDER_WIDTH_PX))
        .set_format(PdfBitmapFormat::BGRA)
        // pdfium-render defaults to FPDF_REVERSE_BYTE_ORDER (RGBA output). gpui's
        // RenderImage expects BGRA, so keep pdfium's native byte order.
        .set_reverse_byte_order(false);

    let bitmap = page.render_with_config(&config)?;
    let width = bitmap.width().max(1) as u32;
    let height = bitmap.height().max(1) as u32;
    let raw = bitmap.as_raw_bytes();

    let expected_len = (width as usize) * (height as usize) * 4;
    let bgra_bytes = if raw.len() == expected_len {
        raw
    } else {
        let stride = raw.len() / (height as usize).max(1);
        let row_bytes = (width as usize) * 4;
        let mut tightly_packed = Vec::with_capacity(expected_len);
        for y in 0..(height as usize) {
            let start = y * stride;
            tightly_packed.extend_from_slice(&raw[start..start + row_bytes]);
        }
        tightly_packed
    };

    let buffer = RgbaImage::from_raw(width, height, bgra_bytes)
        .ok_or_else(|| anyhow::anyhow!("Invalid bitmap dimensions {width}x{height}"))?;
    let frame = Frame::new(buffer);
    Ok(Arc::new(RenderImage::new(vec![frame])))
}

pub fn extract_page_chars(doc: &PdfDocument, page_index: usize) -> anyhow::Result<Vec<PageChar>> {
    let _guard = PDFIUM_MUTEX.lock().unwrap();
    let page = doc
        .pages()
        .get(page_index as i32)
        .map_err(|e| anyhow::anyhow!("Page {page_index} not found: {e}"))?;
    let page_w = page.width().value.max(1.0);
    let page_h = page.height().value.max(1.0);
    let text = page.text()?;

    let mut chars = Vec::new();
    for ch in text.chars().iter() {
        let Some(unicode) = ch.unicode_char() else {
            continue;
        };
        let bounds = ch.loose_bounds().or_else(|_| ch.tight_bounds());
        let Ok(rect) = bounds else {
            continue;
        };
        chars.push(PageChar {
            ch: unicode,
            rect: NormRect::from_pdf_rect(rect, page_w, page_h),
        });
    }

    Ok(chars)
}

pub fn search_document(doc: &PdfDocument, query: &str) -> Vec<SearchMatch> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let _guard = PDFIUM_MUTEX.lock().unwrap();
    let options = PdfSearchOptions::new();
    let mut matches = Vec::new();

    for (page_index, page) in doc.pages().iter().enumerate() {
        let page_w = page.width().value.max(1.0);
        let page_h = page.height().value.max(1.0);
        let Ok(text) = page.text() else {
            continue;
        };
        let Ok(search) = text.search(trimmed, &options) else {
            continue;
        };
        for segments in search.iter(PdfSearchDirection::SearchForward) {
            let rects: Vec<NormRect> = segments
                .iter()
                .map(|seg| NormRect::from_pdf_rect(seg.bounds(), page_w, page_h))
                .collect();
            if !rects.is_empty() {
                matches.push(SearchMatch { page_index, rects });
            }
        }
    }

    matches
}

pub struct WakeSignal {
    notified: AtomicBool,
    waker: Mutex<Option<Waker>>,
}

impl WakeSignal {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            notified: AtomicBool::new(false),
            waker: Mutex::new(None),
        })
    }

    pub fn notify(&self) {
        self.notified.store(true, Ordering::Release);
        if let Some(waker) = self.waker.lock().unwrap().take() {
            waker.wake();
        }
    }

    pub fn wait(self: &Arc<Self>) -> WaitFuture {
        WaitFuture {
            signal: Arc::clone(self),
        }
    }
}

pub struct WaitFuture {
    signal: Arc<WakeSignal>,
}

impl Future for WaitFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        if self.signal.notified.swap(false, Ordering::AcqRel) {
            return Poll::Ready(());
        }
        *self.signal.waker.lock().unwrap() = Some(cx.waker().clone());
        if self.signal.notified.swap(false, Ordering::AcqRel) {
            *self.signal.waker.lock().unwrap() = None;
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

pub enum RenderResult {
    Page {
        doc_id: u64,
        page_index: usize,
        zoom_bucket: u32,
        image: Arc<RenderImage>,
    },
    Thumb {
        doc_id: u64,
        page_index: usize,
        image: Arc<RenderImage>,
    },
}

struct WorkerState {
    doc_id: u64,
    active_zoom_bucket: u32,
    pdf_path: Option<PathBuf>,
    wanted_pages: Vec<(usize, u32, i32)>,
    wanted_thumbs: Vec<(usize, i32)>,
    completed: Vec<RenderResult>,
}

pub struct RenderWorker {
    shared: Arc<(Mutex<WorkerState>, Condvar)>,
}

impl RenderWorker {
    pub fn spawn() -> (Self, Arc<WakeSignal>) {
        let signal = WakeSignal::new();
        let shared = Arc::new((
            Mutex::new(WorkerState {
                doc_id: 0,
                active_zoom_bucket: 100,
                pdf_path: None,
                wanted_pages: Vec::new(),
                wanted_thumbs: Vec::new(),
                completed: Vec::new(),
            }),
            Condvar::new(),
        ));

        let worker_shared = Arc::clone(&shared);
        let worker_signal = Arc::clone(&signal);

        std::thread::Builder::new()
            .name("pdfium-render-worker".into())
            .spawn(move || Self::worker_loop(worker_shared, worker_signal))
            .expect("Failed to spawn PDFium render worker");

        (Self { shared }, signal)
    }

    pub fn set_document(&self, doc_id: u64, path: PathBuf) {
        let (lock, cvar) = &*self.shared;
        let mut state = lock.lock().unwrap();
        state.doc_id = doc_id;
        state.active_zoom_bucket = 100;
        state.pdf_path = Some(path);
        state.wanted_pages.clear();
        state.wanted_thumbs.clear();
        state.completed.clear();
        cvar.notify_one();
    }

    pub fn update_requests(
        &self,
        doc_id: u64,
        active_zoom_bucket: u32,
        pages: Vec<(usize, u32, i32)>,
        thumbs: Vec<(usize, i32)>,
    ) {
        let (lock, cvar) = &*self.shared;
        let mut state = lock.lock().unwrap();
        if state.doc_id != doc_id {
            return;
        }
        state.active_zoom_bucket = active_zoom_bucket;
        let has_work = !pages.is_empty() || !thumbs.is_empty();
        state.wanted_pages = pages;
        state.wanted_thumbs = thumbs;
        if has_work {
            cvar.notify_one();
        }
    }

    pub fn drain_completed(&self) -> Vec<RenderResult> {
        let (lock, _) = &*self.shared;
        let mut state = lock.lock().unwrap();
        std::mem::take(&mut state.completed)
    }

    fn worker_loop(shared: Arc<(Mutex<WorkerState>, Condvar)>, signal: Arc<WakeSignal>) {
        let mut cached_doc_id: u64 = 0;
        let mut cached_doc: Option<PdfDocument<'static>> = None;

        loop {
            let (job_doc_id, job_path, page_job, thumb_job) = {
                let (lock, cvar) = &*shared;
                let mut state = lock.lock().unwrap();
                loop {
                    if !state.wanted_pages.is_empty() {
                        let job = state.wanted_pages.remove(0);
                        break (state.doc_id, state.pdf_path.clone(), Some(job), None);
                    }
                    if !state.wanted_thumbs.is_empty() {
                        let job = state.wanted_thumbs.remove(0);
                        break (state.doc_id, state.pdf_path.clone(), None, Some(job));
                    }
                    state = cvar.wait(state).unwrap();
                }
            };

            let Some(path) = job_path else {
                continue;
            };

            let result = {
                let _pdfium_guard = PDFIUM_MUTEX.lock().unwrap();

                if cached_doc_id != job_doc_id {
                    cached_doc = None;
                    if let Ok(pdfium) = get_pdfium() {
                        if let Ok(doc) = pdfium.load_pdf_from_file(&path, None) {
                            cached_doc = Some(doc);
                            cached_doc_id = job_doc_id;
                        }
                    }
                }

                let Some(doc) = cached_doc.as_ref() else {
                    continue;
                };

                if let Some((page_index, zoom_bucket, target_w)) = page_job {
                    render_page_image(doc, page_index, target_w)
                        .ok()
                        .map(|image| RenderResult::Page {
                            doc_id: job_doc_id,
                            page_index,
                            zoom_bucket,
                            image,
                        })
                } else if let Some((page_index, thumb_w)) = thumb_job {
                    render_page_image(doc, page_index, thumb_w)
                        .ok()
                        .map(|image| RenderResult::Thumb {
                            doc_id: job_doc_id,
                            page_index,
                            image,
                        })
                } else {
                    None
                }
            };

            if let Some(rendered) = result {
                let (lock, _) = &*shared;
                let mut state = lock.lock().unwrap();
                let still_relevant = match &rendered {
                    RenderResult::Page {
                        doc_id,
                        zoom_bucket,
                        ..
                    } => *doc_id == state.doc_id && *zoom_bucket == state.active_zoom_bucket,
                    RenderResult::Thumb { doc_id, .. } => *doc_id == state.doc_id,
                };
                if still_relevant {
                    state.completed.push(rendered);
                    signal.notify();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rendered_page_bytes_are_bgra() {
        let pdfium = get_pdfium().unwrap();
        let mut doc = pdfium.create_new_pdf().unwrap();
        let mut page = doc.pages_mut().create_page_at_start(PdfPagePaperSize::a4()).unwrap();
        let mut rect = PdfPagePathObject::new_rect(
            &doc,
            PdfRect::new_from_values(0.0, 0.0, 1000.0, 1000.0),
            None,
            None,
            Some(PdfColor::new(255, 40, 10, 255)),
        )
        .unwrap();
        rect.set_fill_and_stroke_mode(PdfPathFillMode::Winding, false)
            .unwrap();
        page.objects_mut().add_path_object(rect).unwrap();

        drop(page);

        let image = render_page_image(&doc, 0, 16).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        // Fill colour is R=255 G=40 B=10; gpui expects BGRA.
        assert_eq!(&bytes[..4], &[10, 40, 255, 255]);
    }
}
