//! A background thread that renders pages and thumbnails off the UI thread.
//!
//! The UI tells the worker which pages it wants right now
//! ([`RenderWorker::update_requests`]); the worker renders them in order and
//! wakes the UI through a [`WakeSignal`], which then collects the results with
//! [`RenderWorker::drain_completed`]. Stale requests are simply replaced.

use super::{
    engine::{PDFIUM_MUTEX, get_pdfium},
    render::{PageTone, render_page_image},
};
use gpui_kit::RenderImage;
use pdfium_render::prelude::PdfDocument;
use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context as TaskContext, Poll, Waker},
};

/// A one-shot async wake-up the worker thread can fire at the UI.
pub struct WakeSignal {
    notified: AtomicBool,
    waker: Mutex<Option<Waker>>,
}

impl WakeSignal {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            notified: AtomicBool::new(false),
            waker: Mutex::new(None),
        })
    }

    fn notify(&self) {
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
        generation: u64,
        page_index: usize,
        zoom_bucket: u32,
        image: Arc<RenderImage>,
    },
    Thumb {
        generation: u64,
        page_index: usize,
        image: Arc<RenderImage>,
    },
}

/// A page render request: page index, zoom bucket, target width in pixels.
pub type PageRequest = (usize, u32, i32);
/// A thumbnail render request: page index, target width in pixels.
pub type ThumbRequest = (usize, i32);

struct WorkerState {
    generation: u64,
    active_zoom_bucket: u32,
    pdf_path: Option<PathBuf>,
    password: Option<String>,
    tone: PageTone,
    wanted_pages: Vec<PageRequest>,
    wanted_thumbs: Vec<ThumbRequest>,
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
                generation: 0,
                active_zoom_bucket: 100,
                pdf_path: None,
                password: None,
                tone: PageTone::Light,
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
            .spawn(move || worker_loop(worker_shared, worker_signal))
            .expect("Failed to spawn PDFium render worker");

        (Self { shared }, signal)
    }

    /// Points the worker at a document. `generation` must change whenever
    /// previously rendered images become stale (a new file or a new tone);
    /// results from older generations are dropped.
    pub fn set_document(
        &self,
        generation: u64,
        path: PathBuf,
        password: Option<String>,
        tone: PageTone,
    ) {
        let (lock, cvar) = &*self.shared;
        let mut state = lock.lock().unwrap();
        state.generation = generation;
        state.active_zoom_bucket = 100;
        state.pdf_path = Some(path);
        state.password = password;
        state.tone = tone;
        state.wanted_pages.clear();
        state.wanted_thumbs.clear();
        state.completed.clear();
        cvar.notify_one();
    }

    /// Replaces the queue with what the UI currently needs, nearest first.
    pub fn update_requests(
        &self,
        generation: u64,
        active_zoom_bucket: u32,
        pages: Vec<PageRequest>,
        thumbs: Vec<ThumbRequest>,
    ) {
        let (lock, cvar) = &*self.shared;
        let mut state = lock.lock().unwrap();
        if state.generation != generation {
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
        std::mem::take(&mut lock.lock().unwrap().completed)
    }
}

enum Job {
    Page(PageRequest),
    Thumb(ThumbRequest),
}

fn worker_loop(shared: Arc<(Mutex<WorkerState>, Condvar)>, signal: Arc<WakeSignal>) {
    // The worker keeps its own handle to the document so it never contends
    // with the UI thread's handle for anything but the PDFium mutex.
    let mut cached_key: Option<(PathBuf, Option<String>)> = None;
    let mut cached_doc: Option<PdfDocument<'static>> = None;

    loop {
        let (generation, path, password, tone, job) = {
            let (lock, cvar) = &*shared;
            let mut state = lock.lock().unwrap();
            let job = loop {
                if !state.wanted_pages.is_empty() {
                    break Job::Page(state.wanted_pages.remove(0));
                }
                if !state.wanted_thumbs.is_empty() {
                    break Job::Thumb(state.wanted_thumbs.remove(0));
                }
                state = cvar.wait(state).unwrap();
            };
            (
                state.generation,
                state.pdf_path.clone(),
                state.password.clone(),
                state.tone,
                job,
            )
        };

        let Some(path) = path else {
            continue;
        };

        let result = {
            let _pdfium_guard = PDFIUM_MUTEX.lock().unwrap();

            let key = (path.clone(), password.clone());
            if cached_key.as_ref() != Some(&key) {
                cached_doc = None;
                cached_key = None;
                if let Ok(pdfium) = get_pdfium() {
                    if let Ok(doc) = pdfium.load_pdf_from_file(&path, password.as_deref()) {
                        cached_doc = Some(doc);
                        cached_key = Some(key);
                    }
                }
            }

            let Some(doc) = cached_doc.as_ref() else {
                continue;
            };

            match job {
                Job::Page((page_index, zoom_bucket, width)) => {
                    render_page_image(doc, page_index, width, tone)
                        .ok()
                        .map(|image| RenderResult::Page {
                            generation,
                            page_index,
                            zoom_bucket,
                            image,
                        })
                }
                Job::Thumb((page_index, width)) => render_page_image(doc, page_index, width, tone)
                    .ok()
                    .map(|image| RenderResult::Thumb {
                        generation,
                        page_index,
                        image,
                    }),
            }
        };

        if let Some(rendered) = result {
            let (lock, _) = &*shared;
            let mut state = lock.lock().unwrap();
            let still_relevant = match &rendered {
                RenderResult::Page {
                    generation,
                    zoom_bucket,
                    ..
                } => *generation == state.generation && *zoom_bucket == state.active_zoom_bucket,
                RenderResult::Thumb { generation, .. } => *generation == state.generation,
            };
            if still_relevant {
                state.completed.push(rendered);
                signal.notify();
            }
        }
    }
}
