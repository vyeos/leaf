//! Images of pages on the GPU.

use gpui::{Bounds, Corners, Pixels, RenderImage, Window, point, px, size};
use image::{Frame, RgbaImage};
use std::{cell::RefCell, sync::Arc};

/// An image that is only kept on the GPU once it has been painted.
///
/// GPUI copies an image's pixels into a texture the first time it is painted
/// and finds that texture by the image's id from then on, but keeps the pixels
/// in memory too for as long as the image exists. So after the first paint this
/// swaps the image for an empty one with the same id, and the memory is free.
///
/// GPUI lets go of textures a frame did without: at once, as it takes the
/// image to be gone, its pixels being so. So every frame has to [`hold`] the
/// images it doesn't paint and that are to stay.
///
/// The texture is freed by [`gpui::App::drop_image`] with [`GpuImage::image`],
/// not by dropping this: see [`super::PdfViewer::free_images`].
///
/// [`hold`]: GpuImage::hold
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
        window.paint_image(bounds, bounds, corners, image.clone(), 0, false).map_err(|_| Lost)?;
        if in_memory {
            let mut empty = RenderImage::new(vec![Frame::new(RgbaImage::new(0, 0))]);
            empty.id = image.id;
            *self.image.borrow_mut() = Arc::new(empty);
        }
        Ok(())
    }

    /// Keeps the texture for another frame without showing it. Nothing to do
    /// for an image not painted yet: it still has its pixels.
    pub fn hold(&self, window: &mut Window) -> Result<(), Lost> {
        let image = self.image();
        if image.as_bytes(0).is_some_and(|b| !b.is_empty()) {
            return Ok(());
        }
        // Far outside the window: GPUI counts it as painted, then clips it away.
        let nowhere = Bounds::new(point(px(-9999.), px(-9999.)), size(px(1.), px(1.)));
        window.paint_image(nowhere, nowhere, Corners::default(), image, 0, false).map_err(|_| Lost)
    }
}
