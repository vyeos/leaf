//! The engine: one thread that owns PDFium and every open document.
//!
//! PDFium isn't thread-safe, so nothing else calls it. Windows never wait for
//! the engine either. They use it in three ways:
//!
//! - [`Engine::ask`] runs a short piece of work on a document ahead of
//!   everything else, even in the middle of drawing a page, and gives a
//!   [`Reply`] to await.
//! - A [`Plan`] says what a window wants to show. Each frame replaces the last
//!   plan, so nothing queues up: what was scrolled past is forgotten, and a
//!   drawing nobody wants any more is stopped halfway.
//! - [`Engine::read_text`] fills a [`TextIndex`] for searching, in between.
//!
//! What it does first is decided in [`super::schedule`].
//!
//! What a plan asked for comes back through [`WindowEngine::collect`], after a
//! [`WakeSignal`].

use super::{
    document::{Document, OpenError, PageSize},
    render::{Drawing, PageTone, Progress},
    schedule::{DocId, Docs, Done, Job, Plan, Reading, State, Subject, Task, WindowState},
    search::TextIndex,
    tiles::Raster,
    wake::WakeSignal,
};
use gpui::RenderImage;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// With nothing to do for this long, the engine lets go of loaded pages and
/// its drawing buffer.
const IDLE_AFTER: Duration = Duration::from_secs(2);
/// What PDFium may read of a file, and so keep in memory, before the document
/// is opened afresh: while going through the text, and when idle.
const SHED_READING: usize = 32 << 20;
const SHED_IDLE: usize = 8 << 20;
/// Pages that take longer than this to draw are slow: a small preview comes
/// first, and tiles one at a time, so there is something to see.
const SLOW: Duration = Duration::from_millis(40);
/// While text is read, windows hear about it this often.
const TELL_EVERY: Duration = Duration::from_millis(15);

/// Keeps a document open; dropping it closes the document.
#[derive(Debug)]
pub struct DocRef(DocId);

impl DocRef {
    /// Tells documents apart.
    pub fn id(&self) -> u64 {
        self.0
    }
}

impl Drop for DocRef {
    fn drop(&mut self) {
        let shared = engine().shared;
        let mut state = shared.lock();
        state.reading.retain(|r| r.doc != self.0);
        state.closing.push(self.0);
        drop(state);
        shared.work.notify_one();
    }
}

/// A document just opened.
pub struct Opened {
    pub doc: DocRef,
    pub page_sizes: Vec<PageSize>,
    /// The file's size in bytes.
    pub bytes: u64,
}

pub type OpenResult = Result<Opened, OpenError>;

/// The first page of a file that isn't open, for the welcome page.
pub struct Cover {
    pub image: Arc<RenderImage>,
    pub pages: usize,
}

/// How [`Engine::cover`] ended without one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoCover {
    /// It gave way to something urgent: ask again.
    Interrupted,
    /// Locked, damaged or gone.
    Never,
}

/// The answer to come from the engine.
pub struct Reply<T>(flume::Receiver<T>);

impl<T> Reply<T> {
    /// `None` if the document was closed first.
    pub async fn get(self) -> Option<T> {
        self.0.into_recv_async().await.ok()
    }

    /// Waits here, which the UI thread must not.
    #[cfg(any(windows, test))]
    pub fn wait(self) -> Option<T> {
        self.0.recv().ok()
    }
}

struct Shared {
    state: Mutex<State>,
    work: Condvar,
    /// Set to have a drawing stop and look at what else there is.
    poke: AtomicBool,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

/// The way to the engine thread. One for the whole app: [`engine`].
pub struct Engine {
    shared: &'static Shared,
}

/// The engine, started on first use.
pub fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let shared: &'static Shared = Box::leak(Box::new(Shared {
            state: Mutex::new(State::default()),
            work: Condvar::new(),
            poke: AtomicBool::new(false),
        }));
        std::thread::Builder::new()
            .name("leaf-engine".into())
            .spawn(move || Worker { shared, docs: Docs::new(), buffer: Vec::new(), draw_time: Duration::ZERO }.run())
            .expect("start the engine thread");
        Engine { shared }
    })
}

impl Engine {
    fn urgent(&self, job: Job) {
        self.shared.lock().urgent.push_back(job);
        self.shared.poke.store(true, Ordering::Release);
        self.shared.work.notify_one();
    }

    /// Opens a document and measures its pages.
    pub fn open(&self, path: PathBuf, password: Option<String>) -> Reply<OpenResult> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = flume::bounded(1);
        self.urgent(Box::new(move |docs| {
            let opened = Document::open(&path, password.as_deref()).map(|doc| {
                let page_sizes = doc.page_sizes();
                docs.insert(id, doc);
                let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
                Opened { doc: DocRef(id), page_sizes, bytes }
            });
            // If nobody waits any more, the `DocRef` closes it again.
            _ = tx.send(opened);
        }));
        Reply(rx)
    }

    /// Draws the first page of a file to fit in a square of `room` pixels, once
    /// nothing on screen is missing. The file is closed again.
    pub fn cover(&self, path: PathBuf, room: f32) -> Reply<Result<Cover, NoCover>> {
        let (tx, rx) = flume::bounded(1);
        let shared = self.shared;
        let job: Job = Box::new(move |_| {
            // Nobody waits any more.
            if !tx.is_disconnected() {
                _ = tx.send(draw_cover(shared, &path, room));
            }
        });
        self.shared.lock().later.push_back(job);
        self.shared.work.notify_one();
        Reply(rx)
    }

    /// Runs `f` on a document as soon as possible. Keep it short.
    pub fn ask<T: Send + 'static>(
        &self,
        doc: &DocRef,
        f: impl FnOnce(&mut Document) -> T + Send + 'static,
    ) -> Reply<T> {
        let (job, reply) = Self::job(doc, f);
        self.urgent(job);
        reply
    }

    /// Runs `f` on a document once the pages on screen are drawn.
    pub fn ask_later<T: Send + 'static>(
        &self,
        doc: &DocRef,
        f: impl FnOnce(&mut Document) -> T + Send + 'static,
    ) -> Reply<T> {
        let (job, reply) = Self::job(doc, f);
        self.shared.lock().later.push_back(job);
        self.shared.work.notify_one();
        reply
    }

    fn job<T: Send + 'static>(doc: &DocRef, f: impl FnOnce(&mut Document) -> T + Send + 'static) -> (Job, Reply<T>) {
        let id = doc.0;
        let (tx, rx) = flume::bounded(1);
        let job: Job = Box::new(move |docs| {
            if let Some(doc) = docs.get_mut(&id) {
                _ = tx.send(f(doc));
            }
        });
        (job, Reply(rx))
    }

    /// Reads the document's text into `index`, from page `from` on and around,
    /// telling `signal` as it goes. Ends when `index` is complete or dropped,
    /// or with [`Engine::stop_reading`]; asking again carries on from there.
    pub fn read_text(&self, doc: &DocRef, index: &Arc<TextIndex>, from: usize, signal: &Arc<WakeSignal>) {
        let mut state = self.shared.lock();
        state.reading.retain(|r| r.doc != doc.0);
        let reading = Reading {
            doc: doc.0,
            from,
            index: Arc::downgrade(index),
            signal: Arc::clone(signal),
            told: Instant::now(),
        };
        // The latest to ask has someone waiting.
        state.reading.insert(0, reading);
        drop(state);
        self.shared.work.notify_one();
    }

    pub fn stop_reading(&self, doc: &DocRef) {
        self.shared.lock().reading.retain(|r| r.doc != doc.0);
    }

    /// A window's own line to the engine.
    pub fn window(&self) -> (WindowEngine, Arc<WakeSignal>) {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let signal = WakeSignal::new();
        self.shared.lock().windows.push(WindowState {
            id,
            plan: Plan::default(),
            in_flight: None,
            ready: Vec::new(),
            signal: Arc::clone(&signal),
        });
        (WindowEngine { id, shared: self.shared }, signal)
    }

    #[cfg(test)]
    fn run_test(&self, job: Job) {
        self.urgent(job);
    }
}

/// Dropped with its window, which ends whatever it asked for.
pub struct WindowEngine {
    id: u64,
    shared: &'static Shared,
}

impl WindowEngine {
    /// Replaces what this window wants.
    pub fn set_plan(&self, plan: Plan) {
        let mut state = self.shared.lock();
        let Some(window) = state.window(self.id) else { return };
        if window.set_plan(plan) {
            self.shared.poke.store(true, Ordering::Release);
        }
        if window.has_work() {
            self.shared.work.notify_one();
        }
    }

    /// Takes what is ready. It belongs to the last plan's epoch.
    pub fn collect(&self) -> Vec<Done> {
        self.shared.lock().window(self.id).map(|w| std::mem::take(&mut w.ready)).unwrap_or_default()
    }
}

impl Drop for WindowEngine {
    fn drop(&mut self) {
        self.shared.lock().windows.retain(|w| w.id != self.id);
        self.shared.poke.store(true, Ordering::Release);
    }
}

/// The thread's own side.
struct Worker {
    shared: &'static Shared,
    docs: Docs,
    /// Reused from one drawing to the next.
    buffer: Vec<u8>,
    /// How long pages have been taking.
    draw_time: Duration,
}

impl Worker {
    fn run(mut self) {
        loop {
            match self.next() {
                Task::Job(job) => job(&mut self.docs),
                Task::Close(ids) => ids.iter().for_each(|id| _ = self.docs.remove(id)),
                Task::Draw { window, epoch, doc, tone, subject, passing } => {
                    let done = self.draw(window, doc, tone, &subject, passing).unwrap_or_else(|_| {
                        vec![Done::Failed(subject.raster().page)]
                    });
                    self.hand_over(window, epoch, done);
                }
                Task::Chars { window, epoch, doc, page } => {
                    let words = self.docs.get_mut(&doc).map(|doc| doc.page_words(page).unwrap_or_default());
                    let done = words.map(|(chars, links)| Done::Chars(page, chars.into(), links.into()));
                    self.hand_over(window, epoch, done.into_iter().collect());
                }
                Task::Read { doc, page, index } => self.read(doc, page, &index),
            }
        }
    }

    /// Waits for something to do.
    fn next(&mut self) -> Task {
        let slow = self.draw_time > SLOW;
        let mut rested = false;
        let mut state = self.shared.lock();
        loop {
            if let Some(task) = state.next(slow) {
                return task;
            }
            if rested {
                state = self.shared.work.wait(state).unwrap();
                continue;
            }
            let (woken, timeout) = self.shared.work.wait_timeout(state, IDLE_AFTER).unwrap();
            state = woken;
            if timeout.timed_out() {
                drop(state);
                for doc in self.docs.values_mut() {
                    doc.unload_pages();
                    doc.shed(SHED_IDLE);
                }
                self.buffer = Vec::new();
                give_back_memory();
                rested = true;
                state = self.shared.lock();
            }
        }
    }

    /// Draws, stopping when nobody wants it any more: then there is nothing in
    /// the result.
    fn draw(
        &mut self,
        window: u64,
        id: DocId,
        tone: PageTone,
        subject: &Subject,
        passing: bool,
    ) -> anyhow::Result<Vec<Done>> {
        let Some(doc) = self.docs.get_mut(&id) else { return Ok(Vec::new()) };
        let raster = subject.raster();
        let buffer = std::mem::take(&mut self.buffer);
        let started = Instant::now();
        doc.drawing = Some(raster.page);
        let drawn = Drawing::new(doc, raster, subject.area(), &self.shared.poke, buffer, passing)
            .and_then(|drawing| self.finish(window, drawing));
        if let Some(doc) = self.docs.get_mut(&id) {
            doc.drawing = None;
        }

        let (drawing, finished) = drawn?;
        if matches!(subject, Subject::Tiles(_)) {
            // A drawing given up on took at least this long.
            let took = started.elapsed();
            self.draw_time = if finished { (self.draw_time * 3 + took) / 4 } else { self.draw_time.max(took) };
        }
        let done = match subject {
            _ if !finished => Vec::new(),
            Subject::Tiles(keys) => keys.iter().map(|&k| Done::Tile(k, drawing.cut(k.rect(), tone))).collect(),
            Subject::Thumb(raster) => vec![Done::Thumb(*raster, drawing.cut(raster.rect(), tone))],
        };
        self.buffer = drawing.into_buffer();
        Ok(done)
    }

    /// Draws to the end, seeing to what is urgent whenever poked. `false` if
    /// it was given up.
    fn finish(&mut self, window: u64, mut drawing: Drawing) -> anyhow::Result<(Drawing, bool)> {
        while drawing.resume()? == Progress::Paused {
            self.shared.poke.store(false, Ordering::Release);
            let (jobs, stop) = {
                let mut state = self.shared.lock();
                let stop = state.window(window).is_none_or(|w| w.in_flight.as_ref().is_none_or(|f| f.cancel));
                (std::mem::take(&mut state.urgent), stop)
            };
            jobs.into_iter().for_each(|job| job(&mut self.docs));
            if stop {
                return Ok((drawing, false));
            }
        }
        Ok((drawing, true))
    }

    fn hand_over(&self, window: u64, epoch: u64, done: Vec<Done>) {
        let mut state = self.shared.lock();
        let Some(window) = state.window(window) else { return };
        window.in_flight = None;
        if window.plan.epoch == epoch && !done.is_empty() {
            window.ready.extend(done);
            window.signal.notify();
        }
    }

    fn read(&mut self, doc: DocId, page: usize, index: &TextIndex) {
        let text = self.docs.get_mut(&doc).and_then(|doc| {
            doc.shed(SHED_READING);
            doc.page_text(page).ok()
        });
        index.set(page, text.unwrap_or_default());
        let mut state = self.shared.lock();
        if let Some(reading) = state.reading.iter_mut().find(|r| r.doc == doc)
            && reading.told.elapsed() >= TELL_EVERY
        {
            reading.told = Instant::now();
            reading.signal.notify();
        }
    }
}

fn draw_cover(shared: &'static Shared, path: &Path, room: f32) -> Result<Cover, NoCover> {
    let mut doc = Document::open(path, None).map_err(|_| NoCover::Never)?;
    let pages = doc.page_count();
    if pages == 0 {
        return Err(NoCover::Never);
    }
    let size = doc.page_size(0);
    let scale = room / size.width_pts.max(size.height_pts);
    let raster = Raster::new(0, size.width_pts * scale, size.height_pts * scale);
    let mut drawing =
        Drawing::new(&mut doc, raster, raster.rect(), &shared.poke, Vec::new(), true).map_err(|_| NoCover::Never)?;
    loop {
        match drawing.resume().map_err(|_| NoCover::Never)? {
            Progress::Done => break,
            Progress::Paused => {
                shared.poke.store(false, Ordering::Release);
                let state = shared.lock();
                if !state.urgent.is_empty() || state.windows.iter().any(|w| !w.plan.visible.is_empty()) {
                    return Err(NoCover::Interrupted);
                }
            }
        }
    }
    let image = drawing.cut(raster.rect(), PageTone::Light);
    // Before the document it is of.
    drop(drawing);
    Ok(Cover { image, pages })
}

/// glibc keeps freed memory for itself where it is in small pieces, as PDFium
/// leaves it. Other systems' allocators give it back on their own.
fn give_back_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        // SAFETY: takes a plain number, and may be called at any time.
        unsafe { malloc_trim(0) };
    }
}

#[cfg(test)]
pub(super) fn on_engine(job: impl FnOnce() + Send + 'static) {
    engine().run_test(Box::new(move |_| job()));
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
