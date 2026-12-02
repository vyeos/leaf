use pdfium_render::prelude::*;
use std::{
    env,
    path::PathBuf,
    sync::OnceLock,
};

#[derive(Clone, Copy, Debug)]
pub struct NormRect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl NormRect {
    pub fn from_pdf_rect(rect: PdfRect, page_w: f32, page_h: f32) -> Self {
        let w = page_w.max(1.0);
        let h = page_h.max(1.0);
        let left = (rect.left().value / w).clamp(0.0, 1.0);
        let right = (rect.right().value / w).clamp(0.0, 1.0);
        let top = ((h - rect.top().value) / h).clamp(0.0, 1.0);
        let bottom = ((h - rect.bottom().value) / h).clamp(0.0, 1.0);

        Self {
            left,
            top,
            width: (right - left).max(0.0),
            height: (bottom - top).max(0.0),
        }
    }

    pub fn center(&self) -> (f32, f32) {
        (self.left + self.width * 0.5, self.top + self.height * 0.5)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PageSize {
    pub width_pts: f32,
    pub height_pts: f32,
}

#[derive(Clone, Debug)]
pub struct PageChar {
    pub ch: char,
    pub rect: NormRect,
}

#[derive(Clone, Debug)]
pub struct SearchMatch {
    pub page_index: usize,
    pub rects: Vec<NormRect>,
}

static PDFIUM: OnceLock<Result<&'static Pdfium, String>> = OnceLock::new();

pub fn get_pdfium() -> anyhow::Result<&'static Pdfium> {
    let res = PDFIUM.get_or_init(|| {
        let bindings = Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./"))
            .or_else(|_| Pdfium::bind_to_system_library())
            .map_err(|e| e.to_string())?;
        let pdfium = Box::leak(Box::new(Pdfium::new(bindings)));
        Ok(pdfium)
    });

    match res {
        Ok(p) => Ok(*p),
        Err(e) => anyhow::bail!("Failed to load PDFium: {e}"),
    }
}

pub fn collect_page_sizes(doc: &PdfDocument) -> Vec<PageSize> {
    doc.pages()
        .iter()
        .map(|page| PageSize {
            width_pts: page.width().value.max(1.0),
            height_pts: page.height().value.max(1.0),
        })
        .collect()
}

pub fn render_page_png(
    doc: &PdfDocument,
    doc_id: u64,
    page_index: usize,
    target_width_px: i32,
    kind: &str,
) -> anyhow::Result<PathBuf> {
    let output = env::temp_dir().join(format!(
        "pdf-rust-{}-{}-{}-{}-{}.png",
        std::process::id(),
        doc_id,
        kind,
        page_index,
        target_width_px
    ));

    if output.exists() {
        return Ok(output);
    }

    let page = doc
        .pages()
        .get(page_index as i32)
        .map_err(|e| anyhow::anyhow!("Page {page_index} not found: {e}"))?;

    let config = PdfRenderConfig::new().set_target_width(target_width_px.max(16));
    let rendered = page.render_with_config(&config)?;
    let image = rendered.as_image()?;
    image.save(&output)?;

    Ok(output)
}

pub fn extract_page_chars(doc: &PdfDocument, page_index: usize) -> anyhow::Result<Vec<PageChar>> {
    let page = doc
        .pages()
        .get(page_index as i32)
        .map_err(|e| anyhow::anyhow!("Page {page_index} not found: {e}"))?;
    let page_w = page.width().value.max(1.0);
    let page_h = page.height().value.max(1.0);
    let text = page.text()?;

    let mut chars = Vec::new();
    for ch in text.chars().iter() {
        let Some(unicode) = ch.unicode_char() else {
            continue;
        };
        let bounds = ch.loose_bounds().or_else(|_| ch.tight_bounds());
        let Ok(rect) = bounds else {
            continue;
        };
        chars.push(PageChar {
            ch: unicode,
            rect: NormRect::from_pdf_rect(rect, page_w, page_h),
        });
    }

    Ok(chars)
}

pub fn search_document(doc: &PdfDocument, query: &str) -> Vec<SearchMatch> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let options = PdfSearchOptions::new();
    let mut matches = Vec::new();

    for (page_index, page) in doc.pages().iter().enumerate() {
        let page_w = page.width().value.max(1.0);
        let page_h = page.height().value.max(1.0);
        let Ok(text) = page.text() else {
            continue;
        };
        let Ok(search) = text.search(trimmed, &options) else {
            continue;
        };
        for segments in search.iter(PdfSearchDirection::SearchForward) {
            let rects: Vec<NormRect> = segments
                .iter()
                .map(|seg| NormRect::from_pdf_rect(seg.bounds(), page_w, page_h))
                .collect();
            if !rects.is_empty() {
                matches.push(SearchMatch { page_index, rects });
            }
        }
    }

    matches
}
