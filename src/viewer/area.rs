//! Copying part of a page as a picture: a diagram, a table, an equation.
//!
//! Ctrl Shift C (or the menus) starts it, and the next drag on a page draws a
//! box instead of selecting text. What is in the box is drawn afresh, sharper
//! than the screen shows it and in the document's own colors, whatever the
//! reading tone: it is going somewhere else.

use super::PdfViewer;
use crate::{
    clipboard,
    pdf::{NormRect, PageSize, PixelRect, Raster, engine},
};
use gpui::*;

/// Pixels a point: 216 to the inch, some twice what a screen shows at 100%.
const SHARP: f32 = 3.;
/// The most pixels a picture has, for a large area far zoomed in.
const MOST_PIXELS: f32 = 24e6;
/// A box smaller than this on screen is a click that slipped.
const SMALLEST: f32 = 4.;

/// Choosing an area, from the command to the copy.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AreaPick {
    #[default]
    Off,
    /// The next press on a page starts the box.
    Armed,
    /// From where to where on a page, in parts of it.
    Drawing { page: usize, from: (f32, f32), to: (f32, f32) },
}

impl PdfViewer {
    /// Copy area as image (Ctrl Shift C); again to leave it.
    pub(crate) fn pick_area(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if !self.has_document() {
            return;
        }
        if self.area != AreaPick::Off {
            return self.stop_picking(cx);
        }
        self.clear_selection(cx);
        self.area = AreaPick::Armed;
        self.show_osd("Drag a box around what to copy", cx);
    }

    pub(crate) fn picking_area(&self) -> bool {
        self.area != AreaPick::Off
    }

    pub(crate) fn stop_picking(&mut self, cx: &mut Context<Self>) {
        self.area = AreaPick::Off;
        cx.notify();
    }

    /// A press on a page while an area is being chosen.
    pub(crate) fn begin_area(&mut self, page: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(at) = self.point_on_page(page, position) {
            self.area = AreaPick::Drawing { page, from: at, to: at };
            cx.notify();
        }
    }

    /// Off the page, the box ends at its edge.
    pub(crate) fn drag_area(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let AreaPick::Drawing { page, from, .. } = self.area else { return };
        if let Some(to) = self.point_on_page(page, position) {
            self.area = AreaPick::Drawing { page, from, to };
            cx.notify();
        }
    }

    /// The box on a page, while it is being drawn.
    pub(crate) fn area_on(&self, index: usize) -> Option<NormRect> {
        match self.area {
            AreaPick::Drawing { page, from, to } if page == index => Some(NormRect::from_corners(from, to)),
            _ => None,
        }
    }

    /// The button was let go: copies what is in the box.
    pub(crate) fn finish_area(&mut self, cx: &mut Context<Self>) {
        let AreaPick::Drawing { page, from, to } = self.area else { return };
        let (Some(doc), Some(slot)) = (&self.doc, self.layout().slot(page).copied()) else {
            return self.stop_picking(cx);
        };
        let rect = NormRect::from_corners(from, to);
        if rect.width * slot.w < SMALLEST || rect.height * slot.h < SMALLEST {
            // Still waiting for the box.
            self.area = AreaPick::Armed;
            return cx.notify();
        }
        let Some(size) = doc.page_sizes.get(page) else { return self.stop_picking(cx) };
        let (raster, area) = picture_of(page, size, rect, slot.w * self.scale_factor);
        let pixels = engine().ask_later(&doc.handle, move |doc| doc.area_pixels(raster, area));
        self.stop_picking(cx);
        cx.spawn(async move |this, cx| {
            let result = match pixels.get().await {
                Some(Ok(rgba)) => {
                    let (w, h) = (area.width() as usize, area.height() as usize);
                    cx.background_executor().spawn(async move { clipboard::copy(w, h, rgba) }).await
                }
                Some(Err(err)) => Err(err),
                // The document was closed.
                None => return,
            };
            _ = this.update(cx, |this, cx| match result {
                Ok(()) => this.show_osd("Copied as an image", cx),
                Err(err) => this.show_error(err.to_string(), cx),
            });
        })
        .detach();
    }
}

/// How large to draw the page, and which part of that to copy. `shown_w` is the
/// page's width on screen: zoomed in, the picture is no coarser than that.
fn picture_of(page: usize, size: &PageSize, rect: NormRect, shown_w: f32) -> (Raster, PixelRect) {
    let (w, h) = (size.width_pts, size.height_pts);
    let sharp = SHARP.max(shown_w / w);
    let scale = sharp.min((MOST_PIXELS / (w * h * rect.width * rect.height)).sqrt());
    let raster = Raster::new(page, w * scale, h * scale);
    // Whole pixels, taking in those the box only touches.
    let span = |from: f32, len: f32, all: i32| {
        let start = ((from * all as f32).floor() as i32).clamp(0, all - 1);
        (start, (((from + len) * all as f32).ceil() as i32).clamp(start + 1, all))
    };
    let ((x0, x1), (y0, y1)) = (span(rect.left, rect.width, raster.w), span(rect.top, rect.height, raster.h));
    (raster, PixelRect { x0, y0, x1, y1 })
}

#[cfg(test)]
mod tests {
    // Not everything above: GPUI has a `test` of its own.
    use super::{MOST_PIXELS, picture_of};
    use crate::pdf::{NormRect, PageSize, PixelRect, Raster};

    const LETTER: PageSize = PageSize { width_pts: 600., height_pts: 800. };

    #[test]
    fn a_box_is_drawn_sharper_than_the_screen() {
        let rect = NormRect { left: 0.25, top: 0.5, width: 0.5, height: 0.25 };
        let (raster, area) = picture_of(2, &LETTER, rect, 600.);
        assert_eq!(raster, Raster { page: 2, w: 1800, h: 2400 });
        assert_eq!(area, PixelRect { x0: 450, y0: 1200, x1: 1350, y1: 1800 });
        // Zoomed in past that, as sharp as the screen.
        assert_eq!(picture_of(2, &LETTER, rect, 3000.).0.w, 3000);
    }

    #[test]
    fn a_picture_has_a_size_it_stays_under() {
        let all = NormRect { left: 0., top: 0., width: 1., height: 1. };
        let (raster, area) = picture_of(0, &LETTER, all, 60_000.);
        assert_eq!(area, raster.rect());
        assert!(area.width() as f32 * area.height() as f32 <= MOST_PIXELS * 1.01);
    }

    #[test]
    fn a_box_at_the_edge_stays_on_the_page() {
        let rect = NormRect { left: 0.9999, top: 0.9999, width: 0.0001, height: 0.0001 };
        let (raster, area) = picture_of(0, &LETTER, rect, 600.);
        assert!(area.x0 < area.x1 && area.x1 <= raster.w && area.y0 < area.y1 && area.y1 <= raster.h);
    }
}
