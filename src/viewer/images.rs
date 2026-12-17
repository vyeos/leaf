//! Images of pages on the GPU.

use gpui::{Bounds, Corners, Pixels, RenderImage, Window};
use image::{Frame, RgbaImage};
use std::{cell::RefCell, sync::Arc};

/// An image that is only kept on the GPU once it has been painted.
///
/// GPUI copies an image's pixels into a texture the first time it is painted
/// and finds that texture by the image's id from then on, but keeps the pixels
/// in memory too for as long as the image exists. So after the first paint this
/// swaps the image for an empty one with the same id, and the memory is free.
///
/// The texture is freed by [`gpui::App::drop_image`] with [`GpuImage::image`],
/// not by dropping this: see [`super::PdfViewer::free_images`].
pub struct GpuImage {
    image: RefCell<Arc<RenderImage>>,
    /// What the texture takes.
    pub bytes: usize,
}

/// The texture is gone: the GPU was reset, and everything needs drawing again.
pub struct Lost;

impl GpuImage {
    pub fn new(image: Arc<RenderImage>) -> Self {
        let bytes = image.as_bytes(0).map_or(0, <[u8]>::len);
        Self { image: RefCell::new(image), bytes }
    }

    pub fn image(&self) -> Arc<RenderImage> {
        self.image.borrow().clone()
    }

    /// Paints it. Only while its window draws.
    pub fn paint(&self, bounds: Bounds<Pixels>, corners: Corners<Pixels>, window: &mut Window) -> Result<(), Lost> {
        let image = self.image();
        let in_memory = image.as_bytes(0).is_some_and(|b| !b.is_empty());
        // Without its texture an empty image can't be painted: there is no room
        // for nothing in a texture, which GPUI reports. (Its Linux renderer
        // would panic, but never loses a texture.)
        window.paint_image(bounds, corners, image.clone(), 0, false).map_err(|_| Lost)?;
        if in_memory {
            let mut empty = RenderImage::new(vec![Frame::new(RgbaImage::new(0, 0))]);
            empty.id = image.id;
            *self.image.borrow_mut() = Arc::new(empty);
        }
        Ok(())
    }
}
