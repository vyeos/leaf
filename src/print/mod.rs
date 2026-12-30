//! Printing, by the most direct way each system has. All three show the
//! system's own dialog, with the printer, the pages and the copies:
//!
//! - `preview`: the Windows print window with its preview; `xps` writes the pages
//!   for it, and `windows` prints with the dialog of before where it can't be had
//! - `macos`: PDFKit's print operation, on the file itself
//! - `linux`: the desktop's print portal, given a PDF of the pages; without
//!   one, Leaf's own small dialog and CUPS's `lp`
//!
//! Nothing in here knows about the viewer or PDFium: `viewer::printing` puts
//! them together.

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(any(windows, test))]
mod paper;
#[cfg(windows)]
pub mod preview;
#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
mod xps;

use std::path::PathBuf;

/// Draws rows of a page: its index, its size on the paper, and which rows.
#[cfg(windows)]
pub type Draw = std::sync::Arc<
    dyn Fn(usize, crate::pdf::PrintSize, std::ops::Range<i32>) -> Result<crate::pdf::Strip, String> + Send + Sync,
>;

/// What to print.
#[derive(Clone, Debug)]
#[cfg_attr(target_os = "linux", allow(dead_code))] // Leaf makes the PDF itself there.
pub struct Job {
    /// What the printer's queue calls it.
    pub title: String,
    pub file: PathBuf,
    pub password: Option<String>,
    /// Every page's width and height in points.
    pub pages: Vec<(f32, f32)>,
    /// The page on screen, from 0.
    pub current: usize,
}

/// How it goes, for the reader to see.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))] // Elsewhere the system counts the pages.
pub enum Event {
    /// The page being printed, from 1, and how many there are in all.
    Page(usize, usize),
    /// On its way to the printer.
    Sent,
    /// The reader closed the dialog.
    Cancelled,
    Failed(String),
}

/// Checked before any dialog shows.
pub const NOT_ALLOWED: &str = "This document doesn't allow printing.";
#[cfg_attr(target_os = "macos", allow(dead_code))] // The Mac's sheet says so itself.
pub const NO_PRINTER: &str = "There is no printer set up on this computer.";

/// The pages, from 0, in ranges counted from 1.
#[cfg(windows)]
fn pages_in(ranges: impl Iterator<Item = (usize, usize)>, count: usize) -> Vec<usize> {
    ranges.flat_map(|(a, b)| a.min(b).max(1)..=a.max(b).min(count)).map(|page| page - 1).collect()
}
