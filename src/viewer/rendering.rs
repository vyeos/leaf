//! What to ask the engine to draw, and the images kept.
//!
//! Pages are drawn at exactly the size they are shown, in tiles, and only the
//! tiles in and near the view. While one is on its way, the same part of the
//! page from before a zoom (scaled) or the page's thumbnail stands in, so pages
//! never flash blank.
//!
//! One plan, made each frame, decides both what is drawn and what is kept:
//! whatever it asks for stays, so nothing is drawn only to be thrown away and
//! asked for again. Once the reader has been still for a while the plan asks for
//! less, and the rest goes until they move on ([`Resting`]).

use super::{
    PdfViewer, ViewMode,
    images::GpuImage,
    layout::{Layout, PageSlot},
};
use crate::pdf::{Done, PageChar, PageLink, PixelRect, Plan, Raster, TileKey};
use gpui::*;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

/// Bytes of tiles kept at most (four a pixel, on the GPU only): see
/// [`tile_room`]. What is on screen is kept whatever it takes: 33 MB for a 4K
/// screen, and up to twice that with the rest of its tiles.
const TILE_BYTES: usize = 96 << 20;
/// Views of tiles kept beside what is on screen, as far as there is room.
const VIEWS_BESIDE: f32 = 1.5;
/// How far past the view to draw, in views: the way the reader is going, and
/// the other way.
const AHEAD: f32 = 1.5;
const BEHIND: f32 = 0.5;
/// How long after the view last changed only what is on screen and the next
/// view are kept.
const RESTS_AFTER: Duration = Duration::from_secs(10);
/// How far that goes, in views the way the reader was going.
const AHEAD_RESTING: f32 = 1.;
/// How long after moving the view still counts as scrolling.
const SCROLLING_FOR: Duration = Duration::from_millis(200);
/// Pages past the view with a small image to stand in for them.
const PREVIEWS_AHEAD: usize = 3;
/// Thumbnails kept beyond those wanted now: a Letter page 360 px wide is about
/// 0.7 MB, and quick to draw again.
const SPARE_THUMBS: usize = 4;
/// Pages whose characters are kept beyond those wanted now, at 20 bytes each
/// for a few thousand characters.
const SPARE_CHARS: usize = 6;
/// Pages on screen whose characters are fetched before anyone selects.
const CHARS_AHEAD: usize = 4;

/// The images and characters of one document.
#[derive(Default)]
pub struct PageCache {
    pub tiles: HashMap<TileKey, Rc<GpuImage>>,
    /// By page, with the width each was drawn at.
    pub thumbs: HashMap<usize, (i32, Rc<GpuImage>)>,
    pub chars: HashMap<usize, Arc<[PageChar]>>,
    /// The links on the pages in `chars`.
    pub links: HashMap<usize, Arc<[PageLink]>>,
    /// Pages that can't be drawn.
    pub failed: HashSet<usize>,
}

impl PageCache {
    /// Takes out every image.
    pub fn take_images(&mut self) -> Vec<Rc<GpuImage>> {
        let thumbs = std::mem::take(&mut self.thumbs).into_values().map(|(_, image)| image);
        std::mem::take(&mut self.tiles).into_values().chain(thumbs).collect()
    }

    fn images(&self) -> impl Iterator<Item = &Rc<GpuImage>> {
        self.tiles.values().chain(self.thumbs.values().map(|(_, image)| image))
    }

    fn has_page(&self, page: usize) -> bool {
        self.tiles.keys().any(|k| k.raster.page == page)
    }
}

/// Where a layer of a page goes: its place in device pixels at the page's
/// current size, or in fractions of the page when it is scaled to fit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Exact(PixelRect),
    Scaled(Fraction),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fraction {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Fraction {
    pub const PAGE: Self = Self { x0: 0., y0: 0., x1: 1., y1: 1. };

    fn of(rect: PixelRect, raster: Raster) -> Self {
        let (w, h) = (raster.w as f32, raster.h as f32);
        Self { x0: rect.x0 as f32 / w, y0: rect.y0 as f32 / h, x1: rect.x1 as f32 / w, y1: rect.y1 as f32 / h }
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.x0 < other.x1 && other.x0 < self.x1 && self.y0 < other.y1 && other.y0 < self.y1
    }
}

/// The part of the content in view, in logical pixels.
#[derive(Clone, Copy)]
struct View {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl View {
    /// The part of a page it shows, in the page's device pixels, with `above`
    /// and `below` added to the view. `None` if it doesn't touch the page.
    fn on(&self, slot: &PageSlot, raster: Raster, above: f32, below: f32) -> Option<PixelRect> {
        let scale = raster.w as f32 / slot.w;
        let clip =
            |from: f32, to: f32, len: i32| (((from * scale).floor() as i32).max(0), ((to * scale).ceil() as i32).min(len));
        let (x0, x1) = clip(self.x - slot.x, self.x + self.w - slot.x, raster.w);
        let (y0, y1) = clip(self.y - above - slot.y, self.y + self.h + below - slot.y, raster.h);
        (x0 < x1 && y0 < y1).then_some(PixelRect { x0, y0, x1, y1 })
    }
}

/// Bytes of tiles to keep, given what those on screen take and the size of the
/// view in device pixels: about 2.5 views in all, as tiles stick out of the
/// view. Counted at four a pixel for pages without color as well, though they
/// take one on Windows: that would only keep four times as many of them.
fn tile_room(on_screen: usize, view: (f32, f32)) -> usize {
    let beside = (view.0 * view.1 * 4. * VIEWS_BESIDE) as usize;
    (on_screen + beside).min(TILE_BYTES).max(on_screen)
}

/// What the reader is looking at, to tell when they last moved on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    epoch: u64,
    page: usize,
    zoom: f32,
    view: [f32; 4],
}

/// Whether the reader has been still for [`RESTS_AFTER`]. Any change of the
/// view ends it, and pages are drawn ahead again.
#[derive(Default)]
pub struct Resting {
    look: Option<Look>,
    now: bool,
    timer: Option<Task<()>>,
}

impl Resting {
    /// Whether this is something else than what was looked at last.
    fn moved_on(&mut self, look: Look) -> bool {
        let moved = self.look != Some(look);
        self.look = Some(look);
        self.now &= !moved;
        moved
    }
}

/// A page on screen, and the part of it that is.
struct OnScreen {
    raster: Raster,
    area: PixelRect,
}

impl OnScreen {
    fn tiles(&self) -> impl Iterator<Item = TileKey> {
        self.raster.tiles_in(self.area)
    }
}

impl PdfViewer {
    /// A page as drawn at the current zoom.
    fn raster(&self, slot: &PageSlot) -> Raster {
        Raster::new(slot.index, slot.w * self.scale_factor, slot.h * self.scale_factor)
    }

    fn view(&self) -> View {
        let (x, y) = self.scroll_position();
        let (w, h) = self.viewport_size();
        View { x, y, w, h }
    }

    /// The tiles there are of what is on screen.
    pub(crate) fn tiles_on_screen(&self) -> HashSet<TileKey> {
        let view = self.view();
        let layout = self.layout();
        let pages = layout.visible(view.y, view.y + view.h, 0).iter();
        pages
            .filter_map(|slot| {
                let raster = self.raster(slot);
                Some(raster.tiles_in(view.on(slot, raster, 0., 0.)?))
            })
            .flatten()
            .filter(|key| self.cache.tiles.contains_key(key))
            .collect()
    }

    /// Hands images back to GPUI so their textures are freed, when this window
    /// next draws. Nothing else may let go of a [`GpuImage`]: a texture is only
    /// freed by [`App::drop_image`], which can't reach the window being updated
    /// (where most code here runs) unless it is given it.
    pub(crate) fn free_images(&mut self, images: impl IntoIterator<Item = Rc<GpuImage>>) {
        self.trash.extend(images.into_iter().map(|i| i.image()));
    }

    pub(crate) fn empty_trash(&mut self, window: &mut Window, cx: &mut App) {
        for image in self.trash.drain(..) {
            cx.drop_image(image, Some(window));
        }
    }

    /// Every image there is, of the tabs in the background and the welcome page
    /// too. Each frame has to hold them all, or GPUI frees their textures: see
    /// [`GpuImage::hold`].
    pub(crate) fn images_to_hold(&self) -> Vec<Rc<GpuImage>> {
        let parked = self.tabs.iter().filter_map(|t| t.parked.as_ref()).map(|t| &t.cache);
        parked.chain([&self.cache]).flat_map(PageCache::images).chain(self.covers.images()).cloned().collect()
    }

    /// Forgets every image of the document on screen.
    pub(crate) fn clear_images(&mut self) {
        let images = self.cache.take_images();
        self.free_images(images);
    }

    /// The GPU lost its textures: draw everything again.
    pub(crate) fn images_lost(&mut self, cx: &mut Context<Self>) {
        self.clear_images();
        let parked: Vec<_> = self.tabs.iter_mut().filter_map(|t| t.parked.as_mut()).flat_map(|t| t.cache.take_images()).collect();
        self.free_images(parked);
        self.drop_covers();
        if self.doc.is_none() {
            self.check_recent(cx);
        }
        self.epoch += 1;
        cx.notify();
    }

    /// Takes what the engine has ready.
    pub(crate) fn collect_done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let done = self.engine.collect();
        let changed = !done.is_empty();
        for item in done {
            match item {
                Done::Tile(key, image) => {
                    let old = self.cache.tiles.insert(key, Rc::new(GpuImage::new(image)));
                    self.free_images(old);
                }
                Done::Thumb(raster, image) => {
                    let old = self.cache.thumbs.insert(raster.page, (raster.w, Rc::new(GpuImage::new(image))));
                    self.free_images(old.map(|(_, t)| t));
                }
                Done::Chars(page, chars, links) => {
                    self.cache.chars.insert(page, chars);
                    self.cache.links.insert(page, links);
                    self.chars_arrived(page, window, cx);
                }
                Done::Failed(page) => {
                    self.cache.failed.insert(page);
                }
            }
        }
        self.search_more(window, cx);
        if changed {
            cx.notify();
        }
    }

    /// Plans this frame: what the engine should draw, nearest first, and what
    /// can go. `thumbs`: the first and last thumbnail the sidebar shows.
    pub(crate) fn plan_images(&mut self, layout: &Layout, thumbs: Option<(usize, usize)>, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let view = self.view();
        let look =
            Look { epoch: self.epoch, page: self.current_page, zoom: self.zoom, view: [view.x, view.y, view.w, view.h] };
        if self.resting.moved_on(look) {
            self.resting.timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(RESTS_AFTER).await;
                _ = this.update(cx, |this, cx| {
                    this.resting.now = true;
                    cx.notify();
                });
            }));
        }
        if view.y != self.last_scroll_y {
            self.going_up = view.y < self.last_scroll_y;
            // Further than that is a jump.
            let near = (view.y - self.last_scroll_y).abs() < view.h * 2.;
            self.scrolled_at = near.then(Instant::now);
            self.last_scroll_y = view.y;
        }

        // What is on screen.
        let reading = view.y + view.h * 0.3;
        let distance = |slot: &PageSlot| (slot.y - reading).max(reading - slot.y - slot.h).max(0.);
        let mut slots: Vec<&PageSlot> = layout.visible(view.y, view.y + view.h, 0).iter().collect();
        slots.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        let on_screen: Vec<OnScreen> = slots
            .into_iter()
            .filter_map(|slot| {
                let raster = self.raster(slot);
                view.on(slot, raster, 0., 0.).map(|area| OnScreen { raster, area })
            })
            .collect();
        let visible: Vec<TileKey> = on_screen.iter().flat_map(OnScreen::tiles).collect();
        if self.is_zooming && !on_screen.iter().any(|p| self.cache.has_page(p.raster.page)) {
            // Nothing to stretch meanwhile, so don't wait for the zoom to settle.
            self.is_zooming = false;
        }

        // What comes next, as far as there is room for it.
        let mut wanted: HashSet<TileKey> = visible.iter().copied().collect();
        let bytes = visible.iter().map(|k| k.rect().bytes()).sum();
        let most = tile_room(bytes, (view.w * self.scale_factor, view.h * self.scale_factor));
        let mut room = most - bytes;
        let mut ahead: Vec<TileKey> = Vec::new();
        if !self.is_zooming {
            for key in self.next_tiles(layout, view, on_screen.first().map(|p| p.raster.page)) {
                if wanted.contains(&key) {
                    continue;
                }
                match room.checked_sub(key.rect().bytes()) {
                    Some(left) => room = left,
                    None => break,
                }
                wanted.insert(key);
                ahead.push(key);
            }
        }

        // Small images: the sidebar's, and stand-ins for the pages on screen and
        // the next to come, as slow pages aren't ready before they are reached.
        let thumb_w = self.thumb_render_width() as f32;
        let thumb = |page: usize| {
            let size = doc.page_sizes[page];
            Raster::new(page, thumb_w, thumb_w * size.height_pts / size.width_pts)
        };
        let mut previews: Vec<Raster> = on_screen.iter().map(|p| thumb(p.raster.page)).collect();
        let (first, last) = previews.iter().fold((usize::MAX, 0), |(a, b), t| (a.min(t.page), b.max(t.page)));
        if !previews.is_empty() {
            let next = (1..=PREVIEWS_AHEAD).filter_map(|d| match self.going_up {
                true => first.checked_sub(d),
                false => Some(last + d).filter(|&page| page < doc.page_count()),
            });
            previews.extend(next.map(thumb));
        }
        let mut side: Vec<Raster> = Vec::new();
        if let Some((first, last)) = thumbs {
            side.extend((first..=last).map(thumb));
            side.sort_by_key(|t| t.page.abs_diff((first + last) / 2));
        }

        // Characters: where someone is waiting first.
        let pages = || on_screen.iter().map(|p| p.raster.page);
        let mut chars: Vec<usize> = Vec::new();
        chars.extend(self.press.as_ref().map(|p| p.page));
        chars.extend(self.selection.map(|s| s.page_index));
        chars.extend(self.search.target.map(|(page, _)| page));
        chars.extend(pages().filter(|&i| self.search_open && self.search.count_on(i) > 0));
        chars.extend(pages().take(CHARS_AHEAD));
        let mut seen = HashSet::new();
        chars.retain(|page| seen.insert(*page));

        // Ask for what is missing.
        let cache = &self.cache;
        let drawable = |page: usize| !cache.failed.contains(&page);
        let missing = |k: &TileKey| drawable(k.raster.page) && !cache.tiles.contains_key(k);
        let no_thumb = |t: &Raster| drawable(t.page) && cache.thumbs.get(&t.page).is_none_or(|(w, _)| *w < t.w);
        let missing_now: Vec<TileKey> = visible.iter().copied().filter(missing).collect();
        let blank = missing_now
            .iter()
            .any(|k| !cache.thumbs.contains_key(&k.raster.page) && !cache.has_page(k.raster.page));
        let since = |now: bool, before: Option<Instant>| now.then(|| before.unwrap_or_else(Instant::now));
        self.blank_since = since(blank, self.blank_since);
        self.drawing_since = since(!missing_now.is_empty(), self.drawing_since);
        self.engine.set_plan(Plan {
            epoch: self.epoch,
            doc: doc.handle.id(),
            tone: self.tone,
            scrolling: self.scrolled_at.is_some_and(|at| at.elapsed() < SCROLLING_FOR),
            visible: if self.is_zooming { Vec::new() } else { missing_now },
            ahead: ahead.into_iter().filter(missing).collect(),
            chars: chars.iter().copied().filter(|p| !cache.chars.contains_key(p)).collect(),
            thumbs: side.iter().copied().filter(no_thumb).collect(),
            previews: previews.iter().copied().filter(no_thumb).collect(),
        });

        let thumbs: HashSet<usize> = previews.iter().chain(&side).map(|t| t.page).collect();
        // At rest, nothing is kept in case the reader comes back.
        self.evict_tiles(&wanted, &on_screen, if self.resting.now { 0 } else { most });
        self.evict_small(&thumbs, &chars, on_screen.first().map_or(0, |p| p.raster.page));
    }

    /// Tiles past the view, nearest first, with more in the direction of
    /// reading, and at rest only there. With one page at a time (`current`), also
    /// the top of the next and previous pages, and at rest of the next.
    fn next_tiles(&self, layout: &Layout, view: View, current: Option<usize>) -> Vec<TileKey> {
        let (ahead, behind) = if self.resting.now { (AHEAD_RESTING, 0.) } else { (AHEAD, BEHIND) };
        let (above, below) = if self.going_up { (ahead, behind) } else { (behind, ahead) };
        let (above, below) = (view.h * above, view.h * below);
        let mut next: Vec<(f32, TileKey)> = Vec::new();
        let mut add = |slot: &PageSlot, view: View, above: f32, below: f32, further: f32| {
            let raster = self.raster(slot);
            let Some(area) = view.on(slot, raster, above, below) else { return };
            let scale = slot.w / raster.w as f32;
            next.extend(raster.tiles_in(area).map(|key| {
                let rect = key.rect();
                let before = view.y - (slot.y + rect.y1 as f32 * scale);
                let after = slot.y + rect.y0 as f32 * scale - (view.y + view.h);
                // The way the reader is going counts for more.
                let off = if self.going_up { before.max(after * 2.) } else { after.max(before * 2.) };
                (off.max(0.) + further, key)
            }));
        };
        for slot in layout.visible(view.y - above, view.y + view.h + below, 0) {
            add(slot, view, above, below, 0.);
        }
        if self.view_mode == ViewMode::SinglePage
            && let Some(current) = current
        {
            let around = [(current + 1, 0.), (current.wrapping_sub(1), view.h)];
            for &(index, further) in &around[..if self.resting.now { 1 } else { 2 }] {
                if index < self.page_count()
                    && let Some(slot) = self.layout_for(index).slot(index)
                {
                    add(slot, View { y: 0., ..view }, 0., 0., further);
                }
            }
        }
        next.sort_by(|a, b| a.0.total_cmp(&b.0));
        next.into_iter().map(|(_, key)| key).collect()
    }

    /// Lets go of the tiles that don't fit in `room` bytes, never of one the plan
    /// wants.
    fn evict_tiles(&mut self, wanted: &HashSet<TileKey>, on_screen: &[OnScreen], room: usize) {
        /// In the order they go.
        #[derive(PartialEq, Eq, PartialOrd, Ord)]
        enum Use {
            /// Of another size, with the page all there at this one.
            None,
            /// In case the reader comes back.
            Spare,
            /// Stands in for what is missing on screen.
            StandIn,
        }
        let tiles = &mut self.cache.tiles;
        let complete: Vec<bool> = on_screen.iter().map(|p| p.tiles().all(|k| tiles.contains_key(&k))).collect();
        let usefulness = |key: &TileKey| {
            let Some(at) = on_screen.iter().position(|p| p.raster.page == key.raster.page) else { return Use::Spare };
            let page = &on_screen[at];
            if key.raster == page.raster {
                return Use::Spare;
            }
            let in_view = Fraction::of(key.rect(), key.raster).overlaps(&Fraction::of(page.area, page.raster));
            if complete[at] || !in_view { Use::None } else { Use::StandIn }
        };
        let page = on_screen.first().map_or(0, |p| p.raster.page);
        let mut others: Vec<_> = tiles
            .keys()
            .filter(|k| !wanted.contains(k))
            .map(|k| (usefulness(k), Reverse(k.raster.page.abs_diff(page)), *k))
            .collect();
        others.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));

        let to_come: usize = wanted.iter().filter(|k| !tiles.contains_key(k)).map(|k| k.rect().bytes()).sum();
        let mut total = tiles.values().map(|t| t.bytes).sum::<usize>() + to_come;
        let mut gone = Vec::new();
        for (usefulness, _, key) in others {
            let keep = match usefulness {
                Use::None => false,
                Use::Spare => total <= room,
                Use::StandIn => true,
            };
            if !keep && let Some(tile) = tiles.remove(&key) {
                total -= tile.bytes;
                gone.push(tile);
            }
        }
        self.free_images(gone);
    }

    /// Lets go of thumbnails and characters far from `page` beyond a few spare.
    fn evict_small(&mut self, thumbs: &HashSet<usize>, chars: &[usize], page: usize) {
        fn far(kept: impl Iterator<Item = usize>, page: usize, spare: usize) -> Vec<usize> {
            let mut kept: Vec<usize> = kept.collect();
            kept.sort_by_key(|p| p.abs_diff(page));
            kept.split_off(spare.min(kept.len()))
        }
        let cache = &mut self.cache;
        let gone = far(cache.thumbs.keys().copied().filter(|p| !thumbs.contains(p)), page, SPARE_THUMBS);
        let gone: Vec<_> = gone.iter().filter_map(|p| cache.thumbs.remove(p)).map(|(_, image)| image).collect();
        for p in far(cache.chars.keys().copied().filter(|p| !chars.contains(p)), page, SPARE_CHARS) {
            cache.chars.remove(&p);
            cache.links.remove(&p);
        }
        self.free_images(gone);
    }

    /// What to paint for a page, from the bottom up: until every tile in view
    /// is there, whatever can stand in goes under the tiles.
    pub(crate) fn page_layers(&self, slot: &PageSlot) -> Vec<(Rc<GpuImage>, Place)> {
        let raster = self.raster(slot);
        let tiles = &self.cache.tiles;
        let area = self.view().on(slot, raster, 0., 0.);
        let complete = area.is_none_or(|a| raster.tiles_in(a).all(|k| tiles.contains_key(&k)));

        let mut layers = Vec::new();
        if !complete {
            let thumb = self.cache.thumbs.get(&slot.index);
            layers.extend(thumb.map(|(_, t)| (t.clone(), Place::Scaled(Fraction::PAGE))));
            let mut others: Vec<_> =
                tiles.iter().filter(|(k, _)| k.raster.page == slot.index && k.raster != raster).collect();
            // The sharpest on top.
            others.sort_by_key(|(k, _)| k.raster.w);
            layers.extend(others.iter().map(|(k, t)| (Rc::clone(t), Place::Scaled(Fraction::of(k.rect(), k.raster)))));
        }
        let exact = tiles.iter().filter(|(k, _)| k.raster == raster);
        layers.extend(exact.map(|(k, t)| (t.clone(), Place::Exact(k.rect()))));
        layers
    }
}

#[cfg(test)]
mod tests {
    use super::{Look, PageSlot, PixelRect, Raster, Resting, TILE_BYTES, View, tile_room};

    #[test]
    fn the_part_of_a_page_in_view() {
        let slot = PageSlot { index: 0, x: 100., y: 1000., w: 800., h: 1200. };
        let raster = Raster::new(0, 1200., 1800.);
        let view = View { x: 0., y: 900., w: 1000., h: 600. };
        // 500 of the page's 1,200 pixels, at 1.5 device pixels each.
        assert_eq!(view.on(&slot, raster, 0., 0.), Some(PixelRect { x0: 0, y0: 0, x1: 1200, y1: 750 }));
        let sideways = View { x: 300., w: 400., ..view };
        assert_eq!(sideways.on(&slot, raster, 0., 0.), Some(PixelRect { x0: 300, y0: 0, x1: 900, y1: 750 }));
        // Below the page, but not by more than is drawn behind.
        let past = View { y: 2250., ..view };
        assert_eq!(past.on(&slot, raster, 0., 0.), None);
        assert_eq!(past.on(&slot, raster, 300., 0.), Some(PixelRect { x0: 0, y0: 1425, x1: 1200, y1: 1800 }));
    }

    #[test]
    fn room_for_tiles_follows_the_screen() {
        let view = (1920., 1080.);
        let screen = 1920 * 1080 * 4;
        assert_eq!(tile_room(screen, view), screen * 5 / 2);
        // Tiles that stick out of the view don't leave less room beside them.
        assert_eq!(tile_room(screen * 2, view), screen * 7 / 2);
        // Never above the most, nor below what is on screen.
        assert_eq!(tile_room(screen * 8, (3840., 2160.)), TILE_BYTES);
        assert_eq!(tile_room(TILE_BYTES * 2, view), TILE_BYTES * 2);
    }

    #[test]
    fn moving_on_ends_the_rest() {
        let look = Look { epoch: 1, page: 0, zoom: 1., view: [0., 0., 800., 600.] };
        let mut resting = Resting::default();
        assert!(resting.moved_on(look));
        assert!(!resting.moved_on(look));
        resting.now = true;
        // Another frame of the same changes nothing: what went isn't drawn again.
        assert!(!resting.moved_on(look) && resting.now);
        for other in [
            Look { view: [0., 1., 800., 600.], ..look },
            Look { zoom: 1.1, ..look },
            Look { page: 1, ..look },
            Look { epoch: 2, ..look },
        ] {
            let mut resting = Resting { look: Some(look), now: true, timer: None };
            assert!(resting.moved_on(other) && !resting.now, "{other:?}");
        }
    }
}
