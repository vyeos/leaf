//! Image caches and what to ask the render worker for.
//!
//! Pages are rendered at a handful of fixed zoom "buckets" so small zoom
//! changes reuse existing images (scaled) instead of re-rendering. While a
//! sharper image is on its way, the nearest cached one (or the thumbnail) is
//! shown, so pages never flash blank.

use super::{
    PdfViewer,
    layout::PX_PER_PT,
};
use crate::pdf::RenderResult;
use gpui::*;
use std::{collections::HashSet, sync::Arc};

/// Render resolutions, as zoom factors. The smallest one at or above the
/// current zoom is used.
const ZOOM_BUCKETS: [f32; 9] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 4.0];
/// Bytes of rendered pages kept (BGRA, 4 bytes a pixel; GPUI holds each in
/// memory as well as in the GPU atlas). That is about 25 Letter pages at 100%
/// on a 150% display, or 4 at the 3000 px render cap.
const PAGE_CACHE_BYTES: usize = 192 << 20;
/// Pages this close to the current one, at the current zoom, are kept even
/// past [`PAGE_CACHE_BYTES`]: they are on screen or next.
const KEEP_NEAR: usize = 2;
/// Thumbnails kept: those around the sidebar's scroll position and around the
/// page being read. A Letter page 300 px wide is about 0.5 MB.
const MAX_CACHED_THUMBS: usize = 80;

impl PdfViewer {
    pub(crate) fn render_zoom(&self) -> f32 {
        ZOOM_BUCKETS
            .into_iter()
            .find(|&b| b >= self.zoom - 0.01)
            .unwrap_or(ZOOM_BUCKETS[ZOOM_BUCKETS.len() - 1])
    }

    pub(crate) fn zoom_bucket(&self) -> u32 {
        (self.render_zoom() * 100.0).round() as u32
    }

    pub(crate) fn clear_image_caches(&mut self, cx: &mut Context<Self>) {
        for (_, img) in self.page_cache.drain() {
            cx.drop_image(img, None);
        }
        for (_, img) in self.thumb_cache.drain() {
            cx.drop_image(img, None);
        }
    }

    /// Takes finished images from the worker into the caches.
    pub(crate) fn collect_rendered_images(&mut self, cx: &mut Context<Self>) {
        let results = self.worker.drain_completed();
        if results.is_empty() {
            return;
        }

        let generation = self.render_generation;
        let target_bucket = self.zoom_bucket();
        let mut changed = false;
        for item in results {
            match item {
                RenderResult::Page {
                    generation: g,
                    page_index,
                    zoom_bucket,
                    image,
                } if g == generation && zoom_bucket == target_bucket => {
                    if let Some(old) = self.page_cache.insert((page_index, zoom_bucket), image) {
                        cx.drop_image(old, None);
                    }
                    changed = true;
                }
                RenderResult::Thumb {
                    generation: g,
                    page_index,
                    image,
                } if g == generation => {
                    if let Some(old) = self.thumb_cache.insert(page_index, image) {
                        cx.drop_image(old, None);
                    }
                    changed = true;
                }
                RenderResult::Page { image, .. } | RenderResult::Thumb { image, .. } => {
                    cx.drop_image(image, None);
                }
            }
        }

        self.evict_far_pages(target_bucket, cx);
        self.evict_far_thumbs(cx);
        if changed {
            cx.notify();
        }
    }

    /// Keeps the cache within [`PAGE_CACHE_BYTES`]. A page at another zoom is
    /// dropped as soon as the page is there at the current one (it was only a
    /// stand-in); after that, wrong-zoom and far-away pages go first.
    fn evict_far_pages(&mut self, target_bucket: u32, cx: &mut Context<Self>) {
        let cur = self.current_page;
        let sharp: HashSet<usize> = self
            .page_cache
            .keys()
            .filter(|&&(_, b)| b == target_bucket)
            .map(|&(idx, _)| idx)
            .collect();
        let mut keys: Vec<(usize, u32)> = self.page_cache.keys().copied().collect();
        keys.sort_by_key(|&(idx, b)| (b != target_bucket, idx.abs_diff(cur)));
        let mut total = 0usize;
        for key @ (idx, bucket) in keys {
            let bytes = self.page_cache[&key].as_bytes(0).map_or(0, <[u8]>::len);
            let superseded = bucket != target_bucket && sharp.contains(&idx);
            let near = bucket == target_bucket && idx.abs_diff(cur) <= KEEP_NEAR;
            if !superseded && (near || total + bytes <= PAGE_CACHE_BYTES) {
                total += bytes;
            } else if let Some(old) = self.page_cache.remove(&key) {
                cx.drop_image(old, None);
            }
        }
    }

    /// Keeps the thumbnail cache bounded, dropping those farthest from both
    /// the sidebar's scroll position and the page being read.
    fn evict_far_thumbs(&mut self, cx: &mut Context<Self>) {
        if self.thumb_cache.len() <= MAX_CACHED_THUMBS {
            return;
        }
        let cur = self.current_page;
        let (first, last) = self.visible_thumb_range();
        let sidebar = (first + last) / 2;
        let mut keys: Vec<usize> = self.thumb_cache.keys().copied().collect();
        keys.sort_by_key(|&i| i.abs_diff(cur).min(i.abs_diff(sidebar)));
        for key in keys.into_iter().skip(MAX_CACHED_THUMBS) {
            if let Some(old) = self.thumb_cache.remove(&key) {
                cx.drop_image(old, None);
            }
        }
    }

    /// Whether a thumbnail at least `width` device pixels wide is cached.
    fn has_thumb(&self, page_index: usize, width: i32) -> bool {
        self.thumb_cache
            .get(&page_index)
            .is_some_and(|img| img.size(0).width.0 >= width)
    }

    /// Tells the worker which pages and thumbnails are needed for this frame.
    pub(crate) fn request_renders(
        &self,
        visible: &[usize],
        thumb_range: Option<(usize, usize)>,
    ) {
        let Some(doc) = &self.doc else {
            return;
        };
        let bucket = self.zoom_bucket();
        let render_scale = PX_PER_PT * self.render_zoom() * self.scale_factor;

        let mut pages: Vec<(usize, u32, i32)> = if self.is_zooming {
            Vec::new()
        } else {
            visible
                .iter()
                .copied()
                .filter(|i| !self.page_cache.contains_key(&(*i, bucket)))
                .map(|i| {
                    let w = doc.page_sizes[i].width_pts * render_scale;
                    (i, bucket, w.round().max(100.0) as i32)
                })
                .collect()
        };
        pages.sort_by_key(|&(i, _, _)| i.abs_diff(self.current_page));

        // Always keep the current page's thumbnail ready as a fallback, even
        // with the sidebar closed.
        let thumb_w = self.thumb_render_width();
        let mut thumbs: Vec<(usize, i32)> = Vec::new();
        if let Some((first, last)) = thumb_range {
            let center = (first + last) / 2;
            thumbs.extend(
                (first..=last)
                    .filter(|&i| !self.has_thumb(i, thumb_w))
                    .map(|i| (i, thumb_w)),
            );
            thumbs.sort_by_key(|&(i, _)| i.abs_diff(center));
        }
        for &i in visible {
            if !self.has_thumb(i, thumb_w) && !thumbs.iter().any(|t| t.0 == i) {
                thumbs.push((i, thumb_w));
            }
        }
        self.worker
            .update_requests(self.render_generation, bucket, pages, thumbs);
    }

    /// The page has an image at the current zoom (not a scaled stand-in).
    pub(crate) fn has_sharp_page(&self, page_index: usize) -> bool {
        self.page_cache.contains_key(&(page_index, self.zoom_bucket()))
    }

    /// The sharpest image we have for a page right now.
    pub(crate) fn best_page_image(&self, page_index: usize) -> Option<Arc<RenderImage>> {
        let bucket = self.zoom_bucket();
        if let Some(exact) = self.page_cache.get(&(page_index, bucket)) {
            return Some(Arc::clone(exact));
        }
        self.page_cache
            .iter()
            .filter(|((idx, _), _)| *idx == page_index)
            .min_by_key(|((_, b), _)| b.abs_diff(bucket))
            .map(|(_, img)| Arc::clone(img))
            .or_else(|| self.thumb_cache.get(&page_index).cloned())
    }
}
