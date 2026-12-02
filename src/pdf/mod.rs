//! Everything that talks to PDFium. Nothing in here knows about the UI.
//!
//! - [`engine`]: loading PDFium, opening documents, page sizes, metadata
//! - [`render`]: turning a page into an image (with reading-mode tints)
//! - [`text`]: character boxes, search, page text and the outline
//! - [`worker`]: the background thread that renders pages on demand

pub mod engine;
pub mod render;
pub mod text;
pub mod worker;

pub use engine::{
    OpenError, PageSize, collect_page_sizes, document_properties, open_document,
};
pub use render::PageTone;
pub use text::{
    NormRect, OutlineItem, PageChar, SearchMatch, extract_page_chars, load_outline, page_text,
    search_document,
};
pub use worker::{RenderResult, RenderWorker};
