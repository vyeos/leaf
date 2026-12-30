//! Everything that talks to PDFium. Nothing in here knows about the UI.
//!
//! - [`engine`]: the thread that owns PDFium and does all of the work below
//! - [`schedule`]: what it does next
//! - [`library`]: finding and loading PDFium
//! - [`document`]: opening a file, page sizes, properties
//! - `pictures`: what a page's pictures take in memory
//! - [`render`]: drawing part of a page (with reading-mode tints)
//! - [`tiles`]: which parts pages are cut into
//! - [`links`]: links to pages and to the web
//! - `copy_pages`, `strips`: pages for the printer, as each system takes them
//! - [`text`]: characters and where they are, and the outline
//! - [`search`]: finding text in what was read from the pages
//! - [`wake`]: how the engine tells a window that something is ready

#[cfg(any(target_os = "linux", test))]
mod copy_pages;
mod document;
mod engine;
#[cfg(test)]
mod fixtures;
mod library;
mod links;
mod pictures;
mod render;
mod schedule;
mod search;
#[cfg(any(windows, test))]
mod strips;
mod text;
mod tiles;
mod wake;

pub use document::{OpenError, PageSize};
pub use engine::{NoCover, Opened};
#[cfg(windows)]
pub use strips::stride;
#[cfg(all(windows, test))]
pub use fixtures::TestPdf;
pub use engine::{DocRef, OpenResult, Reply, WindowEngine, engine};
pub use links::{LinkTarget, PageLink};
#[cfg(windows)]
pub use strips::{PrintSize, Strip};
pub use render::PageTone;
pub use schedule::{Done, Plan};
pub use search::{CharRange, Query, TextIndex};
pub use text::{NormRect, OutlineItem, PageChar};
pub use tiles::{PixelRect, Raster, TileKey};
pub use wake::WakeSignal;
