//! Rasterising pages into GPU-ready images.

use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use pdfium_render::prelude::*;
use std::sync::Arc;

const MAX_RENDER_WIDTH_PX: i32 = 3000;

/// How page pixels are tinted for reading comfort.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PageTone {
    #[default]
    Light,
    Dark,
    Sepia,
}

impl PageTone {
    pub const ALL: [PageTone; 3] = [PageTone::Light, PageTone::Dark, PageTone::Sepia];

    pub fn label(self) -> &'static str {
        match self {
            PageTone::Light => "Light page",
            PageTone::Dark => "Dark page",
            PageTone::Sepia => "Sepia page",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            PageTone::Light => "light",
            PageTone::Dark => "dark",
            PageTone::Sepia => "sepia",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }

    /// Colour of an unrendered page in this tone (0xRRGGBB).
    pub fn paper_rgb(self) -> u32 {
        match self {
            PageTone::Light => 0xFFFFFF,
            PageTone::Dark => 0x1F1F22,
            PageTone::Sepia => 0xF4ECD8,
        }
    }

    /// Recolours BGRA pixels in place.
    fn apply(self, bgra: &mut [u8]) {
        match self {
            PageTone::Light => {}
            PageTone::Dark => {
                // Invert brightness but keep hue (a blue diagram stays blue),
                // then squeeze into a soft range: white paper becomes dark grey
                // and black text light grey, which cuts glare.
                const LO: i32 = 0x1F;
                const HI: i32 = 0xDC;
                for px in bgra.chunks_exact_mut(4) {
                    let (b, g, r) = (px[0] as i32, px[1] as i32, px[2] as i32);
                    let luma = (r * 299 + g * 587 + b * 114) / 1000;
                    let shift = 255 - 2 * luma;
                    for c in &mut px[..3] {
                        let inverted = (*c as i32 + shift).clamp(0, 255);
                        *c = (LO + inverted * (HI - LO) / 255) as u8;
                    }
                }
            }
            PageTone::Sepia => {
                for px in bgra.chunks_exact_mut(4) {
                    px[0] = (px[0] as u32 * 0xD8 / 255) as u8; // B
                    px[1] = (px[1] as u32 * 0xEC / 255) as u8; // G
                    px[2] = (px[2] as u32 * 0xF4 / 255) as u8; // R
                }
            }
        }
    }
}

/// Renders one page at the given pixel width. The caller must hold
/// [`super::PDFIUM_MUTEX`] (the render worker does).
pub fn render_page_image(
    doc: &PdfDocument,
    page_index: usize,
    target_width_px: i32,
    tone: PageTone,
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
    let mut bgra_bytes = if raw.len() == expected_len {
        raw
    } else {
        // Rows are padded to a stride; repack them tightly.
        let stride = raw.len() / (height as usize).max(1);
        let row_bytes = (width as usize) * 4;
        let mut tightly_packed = Vec::with_capacity(expected_len);
        for y in 0..(height as usize) {
            let start = y * stride;
            tightly_packed.extend_from_slice(&raw[start..start + row_bytes]);
        }
        tightly_packed
    };
    tone.apply(&mut bgra_bytes);

    let buffer = RgbaImage::from_raw(width, height, bgra_bytes)
        .ok_or_else(|| anyhow::anyhow!("Invalid bitmap dimensions {width}x{height}"))?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::engine::get_pdfium;

    fn red_page_doc() -> PdfDocument<'static> {
        let pdfium = get_pdfium().unwrap();
        let mut doc = pdfium.create_new_pdf().unwrap();
        let mut page = doc
            .pages_mut()
            .create_page_at_start(PdfPagePaperSize::a4())
            .unwrap();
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
        doc
    }

    #[test]
    fn rendered_page_bytes_are_bgra() {
        let doc = red_page_doc();
        let image = render_page_image(&doc, 0, 16, PageTone::Light).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        // Fill colour is R=255 G=40 B=10; gpui expects BGRA.
        assert_eq!(&bytes[..4], &[10, 40, 255, 255]);
    }

    #[test]
    fn dark_tone_turns_white_paper_dark() {
        let mut px = [255u8, 255, 255, 255, 0, 0, 0, 255];
        PageTone::Dark.apply(&mut px);
        assert_eq!(&px[..3], &[0x1F, 0x1F, 0x1F]);
        assert_eq!(&px[4..7], &[0xDC, 0xDC, 0xDC]);
    }

    #[test]
    fn dark_tone_keeps_hue() {
        // A mid blue (R=68 G=114 B=196), stored BGRA.
        let mut px = [196u8, 114, 68, 255];
        PageTone::Dark.apply(&mut px);
        let (b, r) = (px[0], px[2]);
        assert!(b > r + 60, "blue should stay blue, got {px:?}");
    }
}
