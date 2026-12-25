//! What the engine does next, out of everything the windows want from it:
//! whatever someone is waiting for first, and nothing twice.

use super::{
    document::Document,
    render::PageTone,
    search::TextIndex,
    links::PageLink,
    text::PageChar,
    tiles::{PixelRect, Raster, TileKey},
    wake::WakeSignal,
};
use gpui::RenderImage;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Weak},
    time::Instant,
};

/// Tiles of a page drawn in one go, at most: going through a page's content
/// once for several is quicker than once for each.
const DRAW_BYTES: usize = 32 << 20;

pub(super) type DocId = u64;

/// What a window wants to show, the most wanted first in each list.
#[derive(Default)]
pub struct Plan {
    /// Goes up when images drawn before are of no use any more (another
    /// document or tone).
    pub epoch: u64,
    /// [`DocRef::id`].
    pub doc: u64,
    pub tone: PageTone,
    /// The reader is scrolling on, rather than resting or having jumped.
    pub scrolling: bool,
    /// The parts of pages on screen.
    pub visible: Vec<TileKey>,
    /// Small images of the pages on screen and the next few, to stand in for
    /// what is missing.
    pub previews: Vec<Raster>,
    /// Pages whose characters are needed.
    pub chars: Vec<usize>,
    /// The sidebar's thumbnails.
    pub thumbs: Vec<Raster>,
    /// What scrolling on will show.
    pub ahead: Vec<TileKey>,
}

/// What came of a plan.
pub enum Done {
    Tile(TileKey, Arc<RenderImage>),
    /// A preview or a thumbnail.
    Thumb(Raster, Arc<RenderImage>),
    Chars(usize, Arc<[PageChar]>, Arc<[PageLink]>),
    /// The page can't be drawn or read: asking again won't help.
    Failed(usize),
}

pub(super) type Docs = HashMap<DocId, Document>;
pub(super) type Job = Box<dyn FnOnce(&mut Docs) + Send>;

/// Tiles or a small image of one page, drawn together.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Subject {
    Tiles(Vec<TileKey>),
    Thumb(Raster),
}

pub(super) struct InFlight {
    pub(super) subject: Subject,
    /// Not for what is on screen: gives way to what is.
    pub(super) background: bool,
    /// Nobody wants it any more.
    pub(super) cancel: bool,
}

pub(super) struct WindowState {
    pub(super) id: u64,
    pub(super) plan: Plan,
    pub(super) in_flight: Option<InFlight>,
    pub(super) ready: Vec<Done>,
    pub(super) signal: Arc<WakeSignal>,
}

/// A document whose text is being read.
pub(super) struct Reading {
    pub(super) doc: DocId,
    pub(super) from: usize,
    pub(super) index: Weak<TextIndex>,
    pub(super) signal: Arc<WakeSignal>,
    pub(super) told: Instant,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) urgent: VecDeque<Job>,
    pub(super) later: VecDeque<Job>,
    pub(super) closing: Vec<DocId>,
    pub(super) windows: Vec<WindowState>,
    pub(super) reading: Vec<Reading>,
    /// Reading takes turns with the thumbnails and what is ahead.
    pub(super) read_last: bool,
}

/// What the engine does next.
pub(super) enum Task {
    Job(Job),
    Close(Vec<DocId>),
    /// `passing`: for the sidebar, so the page needn't stay loaded.
    Draw { window: u64, epoch: u64, doc: DocId, tone: PageTone, subject: Subject, passing: bool },
    Chars { window: u64, epoch: u64, doc: DocId, page: usize },
    Read { doc: DocId, page: usize, index: Arc<TextIndex> },
}

impl Subject {
    pub(super) fn raster(&self) -> Raster {
        match self {
            Subject::Tiles(keys) => keys[0].raster,
            Subject::Thumb(raster) => *raster,
        }
    }

    pub(super) fn area(&self) -> PixelRect {
        match self {
            Subject::Tiles(keys) => {
                keys.iter().map(TileKey::rect).reduce(|a, b| a.union(&b)).expect("at least one tile")
            }
            Subject::Thumb(raster) => raster.rect(),
        }
    }

    /// Takes the first tile and those that can be drawn along with it: of the
    /// same page, near enough that little else is drawn between them.
    pub(super) fn take_tiles(list: &mut Vec<TileKey>, one: bool) -> Self {
        let first = list.remove(0);
        let mut keys = vec![first];
        if !one {
            let (mut area, mut wanted) = (first.rect(), first.rect().bytes());
            list.retain(|key| {
                let rect = key.rect();
                let union = area.union(&rect);
                let fits = key.raster == first.raster
                    && union.bytes() <= DRAW_BYTES
                    && union.bytes() <= (wanted + rect.bytes()) * 3 / 2;
                if fits {
                    (area, wanted) = (union, wanted + rect.bytes());
                    keys.push(*key);
                }
                !fits
            });
        }
        Subject::Tiles(keys)
    }
}

impl WindowState {
    /// Replaces the plan, leaving out what is already on its way. Returns
    /// whether the drawing under way should stop.
    pub(super) fn set_plan(&mut self, mut plan: Plan) -> bool {
        if plan.epoch != self.plan.epoch {
            self.ready.clear();
        }
        let (tiles, thumb) = match self.in_flight.as_ref().filter(|f| !f.cancel).map(|f| &f.subject) {
            Some(Subject::Tiles(keys)) => (keys.as_slice(), None),
            Some(Subject::Thumb(raster)) => (&[][..], Some(*raster)),
            None => (&[][..], None),
        };
        let same = plan.epoch == self.plan.epoch;
        let wanted = same
            && (tiles.iter().any(|k| plan.visible.contains(k) || plan.ahead.contains(k))
                || thumb.is_some_and(|t| plan.previews.contains(&t) || plan.thumbs.contains(&t)));
        // Once a tile drawn ahead is on screen, it is no longer in the background.
        let on_screen = tiles.iter().any(|k| plan.visible.contains(k));

        if same {
            let ready = &self.ready;
            let tile = |k: &TileKey| {
                !tiles.contains(k) && !ready.iter().any(|d| matches!(d, Done::Tile(key, _) if key == k))
            };
            let image = |r: &Raster| {
                thumb != Some(*r) && !ready.iter().any(|d| matches!(d, Done::Thumb(raster, _) if raster == r))
            };
            plan.visible.retain(tile);
            plan.ahead.retain(tile);
            plan.previews.retain(image);
            plan.thumbs.retain(image);
            plan.chars.retain(|p| !ready.iter().any(|d| matches!(d, Done::Chars(page, ..) if page == p)));
        }
        let mut stop = false;
        if let Some(flight) = &mut self.in_flight {
            flight.background &= !on_screen;
            flight.cancel |= !wanted || (flight.background && !plan.visible.is_empty());
            stop = flight.cancel;
        }
        self.plan = plan;
        stop
    }

    pub(super) fn has_work(&self) -> bool {
        let p = &self.plan;
        !(p.visible.is_empty()
            && p.previews.is_empty()
            && p.chars.is_empty()
            && p.thumbs.is_empty()
            && p.ahead.is_empty())
    }

    /// Whether slow pages should have their next preview before the tiles on
    /// screen. One for a page on screen stands in for it. Those for the pages
    /// to come keep a fast scroll from showing blank pages, but after a jump
    /// they would only keep the reader waiting.
    fn preview_first(&self) -> bool {
        let on_screen = |t: &Raster| self.plan.visible.iter().any(|k| k.raster.page == t.page);
        self.plan.previews.first().is_some_and(|t| self.plan.scrolling || self.plan.visible.is_empty() || on_screen(t))
    }

    fn draw(&mut self, subject: Subject, background: bool, passing: bool) -> Task {
        self.in_flight = Some(InFlight { subject: subject.clone(), background, cancel: false });
        Task::Draw { window: self.id, epoch: self.plan.epoch, doc: self.plan.doc, tone: self.plan.tone, subject, passing }
    }
}

impl State {
    /// The next task, in order of how much someone is waiting for it. `slow`:
    /// the pages take long to draw.
    pub(super) fn next(&mut self, slow: bool) -> Option<Task> {
        if let Some(job) = self.urgent.pop_front() {
            return Some(Task::Job(job));
        }
        if !self.closing.is_empty() {
            return Some(Task::Close(std::mem::take(&mut self.closing)));
        }
        for w in &mut self.windows {
            if slow && w.preview_first() {
                let subject = Subject::Thumb(w.plan.previews.remove(0));
                return Some(w.draw(subject, false, false));
            }
            if !w.plan.visible.is_empty() {
                let subject = Subject::take_tiles(&mut w.plan.visible, slow);
                return Some(w.draw(subject, false, false));
            }
        }
        for w in &mut self.windows {
            if !w.plan.chars.is_empty() {
                let page = w.plan.chars.remove(0);
                return Some(Task::Chars { window: w.id, epoch: w.plan.epoch, doc: w.plan.doc, page });
            }
            if !w.plan.previews.is_empty() {
                let subject = Subject::Thumb(w.plan.previews.remove(0));
                return Some(w.draw(subject, true, false));
            }
        }
        if let Some(job) = self.later.pop_front() {
            return Some(Task::Job(job));
        }
        self.read_last = !self.read_last;
        if self.read_last {
            self.next_read().or_else(|| self.next_background(slow))
        } else {
            self.next_background(slow).or_else(|| self.next_read())
        }
    }

    fn next_background(&mut self, slow: bool) -> Option<Task> {
        for w in &mut self.windows {
            if !w.plan.thumbs.is_empty() {
                let subject = Subject::Thumb(w.plan.thumbs.remove(0));
                return Some(w.draw(subject, true, true));
            }
            if !w.plan.ahead.is_empty() {
                let subject = Subject::take_tiles(&mut w.plan.ahead, slow);
                return Some(w.draw(subject, true, false));
            }
        }
        None
    }

    fn next_read(&mut self) -> Option<Task> {
        while let Some(reading) = self.reading.first() {
            if let Some(index) = reading.index.upgrade()
                && let Some(page) = index.missing(reading.from)
            {
                return Some(Task::Read { doc: reading.doc, page, index });
            }
            let done = self.reading.remove(0);
            done.signal.notify();
        }
        None
    }

    pub(super) fn window(&mut self, id: u64) -> Option<&mut WindowState> {
        self.windows.iter_mut().find(|w| w.id == id)
    }
}
