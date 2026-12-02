//! Zoom: presets, fit width / fit page, and zooming around a point (the cursor
//! for Ctrl+wheel and pinch) so the content under it stays put.

use super::{
    PdfViewer, ViewMode,
    layout::{PAGE_GAP, PAGE_PADDING, PX_PER_PT},
};
use gpui_kit::*;
use std::time::Duration;

pub const MIN_ZOOM: f32 = 0.25;
pub const MAX_ZOOM: f32 = 4.0;

/// Choices offered in the zoom menu.
pub const ZOOM_PRESETS: [f32; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0];

/// Stops used by the zoom in/out buttons and Ctrl +/−.
const ZOOM_STEPS: [f32; 15] = [
    0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0,
];

/// Room kept free for the vertical scrollbar when fitting.
const SCROLLBAR_ALLOWANCE: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ZoomMode {
    /// Page width fills the view; follows window resizes.
    FitWidth,
    /// Whole page visible; follows window resizes.
    FitPage,
    /// A fixed zoom factor (1.0 = actual size).
    Custom(f32),
}

impl ZoomMode {
    pub fn label(self) -> &'static str {
        match self {
            ZoomMode::FitWidth => "Fit width",
            ZoomMode::FitPage => "Fit page",
            ZoomMode::Custom(_) => "Custom",
        }
    }
}

impl PdfViewer {
    /// The zoom a fit mode needs for the current window, if the view has been
    /// laid out at least once.
    fn fit_zoom(&self, mode: ZoomMode) -> Option<f32> {
        let doc = self.doc.as_ref()?;
        let bounds = self.scroll_handle.bounds();
        let vw: f32 = bounds.size.width.into();
        let vh: f32 = bounds.size.height.into();
        if vw < 50.0 || vh < 50.0 {
            return None;
        }

        let (pages_across, gaps) = if self.view_mode == ViewMode::TwoPage && doc.page_count() > 1 {
            (2.0, PAGE_GAP)
        } else {
            (1.0, 0.0)
        };
        let avail_w = vw - PAGE_PADDING * 2.0 - SCROLLBAR_ALLOWANCE - gaps;
        let by_width = avail_w / (doc.max_width_pts * pages_across * PX_PER_PT);

        let zoom = match mode {
            ZoomMode::FitWidth => by_width,
            ZoomMode::FitPage => {
                // Use the tallest page so the zoom stays put while scrolling
                // through documents with mixed page sizes.
                let by_height = (vh - PAGE_PADDING * 2.0) / (doc.max_height_pts * PX_PER_PT);
                by_width.min(by_height)
            }
            ZoomMode::Custom(z) => z,
        };
        Some(zoom.clamp(MIN_ZOOM, MAX_ZOOM))
    }

    /// Re-applies a fit mode after layout changes (window resize, view mode,
    /// sidebar). Called every frame; cheap when nothing changed.
    pub(crate) fn refresh_fit_zoom(&mut self, cx: &mut Context<Self>) {
        if matches!(self.zoom_mode, ZoomMode::Custom(_)) {
            return;
        }
        if let Some(z) = self.fit_zoom(self.zoom_mode) {
            if (z - self.zoom).abs() > 0.002 {
                self.apply_zoom(z, None, cx);
            }
        }
    }

    pub(crate) fn set_zoom_mode(&mut self, mode: ZoomMode, cx: &mut Context<Self>) {
        if self.doc.is_none() {
            return;
        }
        self.zoom_mode = mode;
        match mode {
            ZoomMode::Custom(z) => self.apply_zoom(z, None, cx),
            _ => {
                if let Some(z) = self.fit_zoom(mode) {
                    self.apply_zoom(z, None, cx);
                }
            }
        }
        self.save_soon(cx);
        cx.notify();
    }

    /// Next/previous stop on the zoom ladder (toolbar buttons, Ctrl +/−).
    pub(crate) fn zoom_step(&mut self, direction: i32, cx: &mut Context<Self>) {
        let current = self.zoom;
        let next = if direction > 0 {
            ZOOM_STEPS.into_iter().find(|&z| z > current + 0.005)
        } else {
            ZOOM_STEPS.into_iter().rev().find(|&z| z < current - 0.005)
        };
        if let Some(z) = next {
            self.set_zoom_mode(ZoomMode::Custom(z), cx);
        }
    }

    /// Smooth zoom by a factor around a window position (Ctrl+wheel, pinch).
    pub(crate) fn zoom_at(&mut self, factor: f32, anchor: Point<Pixels>, cx: &mut Context<Self>) {
        if self.doc.is_none() {
            return;
        }
        let z = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom_mode = ZoomMode::Custom(z);
        self.apply_zoom(z, Some(anchor), cx);
        self.save_soon(cx);
    }

    /// Changes the zoom, keeping the content under `anchor` (a window
    /// position; the view centre if `None`) in the same place on screen.
    fn apply_zoom(&mut self, new_zoom: f32, anchor: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let new_zoom = new_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        if (new_zoom - self.zoom).abs() < 0.0005 {
            return;
        }

        let bounds = self.scroll_handle.bounds();
        let (vw, vh) = self.viewport_size();
        let (ax, ay) = match anchor {
            Some(p) => (
                f32::from(p.x - bounds.origin.x).clamp(0.0, vw),
                f32::from(p.y - bounds.origin.y).clamp(0.0, vh),
            ),
            None => (vw * 0.5, vh * 0.3),
        };

        // Remember where the anchor sits as a fraction of the page under it.
        let (sx, sy) = self.scroll_position();
        let old_layout = self.layout();
        let (px_, py_) = (sx + ax, sy + ay);
        let reference = old_layout
            .page_at(py_)
            .and_then(|i| old_layout.slot(i).copied());

        self.zoom = new_zoom;

        if let Some(slot) = reference {
            let fx = (px_ - slot.x) / slot.w;
            let fy = (py_ - slot.y) / slot.h;
            if let Some(new_slot) = self.layout().slot(slot.index).copied() {
                let nx = new_slot.x + fx * new_slot.w;
                let ny = new_slot.y + fy * new_slot.h;
                self.set_scroll_position(nx - ax, ny - ay);
            }
        }

        // Hold off re-rendering until the zoom settles, showing scaled images.
        self.zoom_generation += 1;
        let generation = self.zoom_generation;
        self.is_zooming = true;
        self._zoom_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            _ = this.update(cx, |viewer, cx| {
                if viewer.zoom_generation == generation {
                    viewer.is_zooming = false;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }
}
