//! Loading PDFium and opening documents.
//!
//! PDFium is not thread-safe, so every call into it goes through
//! [`PDFIUM_MUTEX`].

use pdfium_render::prelude::*;
use std::{
    mem::ManuallyDrop,
    ops::Deref,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

static PDFIUM: OnceLock<Result<&'static Pdfium, String>> = OnceLock::new();

/// Serialises every call into PDFium across the UI thread and the render worker.
pub static PDFIUM_MUTEX: Mutex<()> = Mutex::new(());

/// Folders searched for the PDFium library (`pdfium.dll`, `libpdfium.dylib` or
/// `libpdfium.so`), in order. They are based on where the executable is, not
/// on the folder Leaf was started from:
///
/// - `LEAF_PDFIUM_DIR`, if set
/// - next to the executable, and up to three folders above it, which covers a
///   copy in the project folder during `cargo run` (`target/<profile>/leaf`)
/// - `../Frameworks` and `../Resources` inside a macOS `.app` bundle
/// - `../lib` and `../lib/leaf` for a Linux install (`<prefix>/bin/leaf`)
/// - the current folder
fn library_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("LEAF_PDFIUM_DIR") {
        dirs.push(PathBuf::from(dir));
    }
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.canonicalize().ok())
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        dirs.extend(exe_dir.ancestors().take(4).map(Path::to_path_buf));
        dirs.push(exe_dir.join("../Frameworks"));
        dirs.push(exe_dir.join("../Resources"));
        dirs.push(exe_dir.join("../lib"));
        dirs.push(exe_dir.join("../lib/leaf"));
    }
    dirs.push(PathBuf::from("."));
    dirs
}

/// The process-wide PDFium binding, loaded on first use from the first of
/// [`library_dirs`] that has the library, falling back to a system-installed copy.
pub fn get_pdfium() -> anyhow::Result<&'static Pdfium> {
    let res = PDFIUM.get_or_init(|| {
        let bindings = library_dirs()
            .iter()
            .map(|dir| Pdfium::pdfium_platform_library_name_at_path(dir))
            .filter(|path| path.is_file())
            .find_map(|path| Pdfium::bind_to_library(path).ok())
            .map(Ok)
            .unwrap_or_else(Pdfium::bind_to_system_library)
            .map_err(|e| {
                format!(
                    "{} was not found next to Leaf or on the system ({e})",
                    Pdfium::pdfium_platform_library_name().to_string_lossy()
                )
            })?;
        let pdfium = Box::leak(Box::new(Pdfium::new(bindings)));
        Ok(pdfium)
    });

    match res {
        Ok(p) => Ok(*p),
        Err(e) => anyhow::bail!("Failed to load PDFium: {e}"),
    }
}

/// Why a document could not be opened, phrased for the user.
#[derive(Debug)]
pub enum OpenError {
    NotFound,
    NeedsPassword,
    WrongPassword,
    Damaged,
    Other(String),
}

impl OpenError {
    pub fn message(&self) -> String {
        match self {
            OpenError::NotFound => {
                "The file could not be found. It may have been moved or deleted.".into()
            }
            OpenError::NeedsPassword => "This PDF is password-protected.".into(),
            OpenError::WrongPassword => "Incorrect password. Try again.".into(),
            OpenError::Damaged => {
                "This file could not be read. It may be damaged or not a PDF.".into()
            }
            OpenError::Other(msg) => msg.clone(),
        }
    }
}

/// An open document, shared by the UI thread and the render worker so PDFium
/// parses each file once. Use it like a [`PdfDocument`] (it derefs to one),
/// holding [`PDFIUM_MUTEX`] as for any PDFium call.
///
/// Closing the document locks [`PDFIUM_MUTEX`] itself, so whichever thread
/// lets go last closes it safely. Never drop the last handle while holding
/// the lock: it isn't reentrant.
pub struct DocHandle(ManuallyDrop<PdfDocument<'static>>);

impl Deref for DocHandle {
    type Target = PdfDocument<'static>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Drop for DocHandle {
    fn drop(&mut self) {
        let _guard = PDFIUM_MUTEX.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: dropped once, here, and never used again.
        unsafe { ManuallyDrop::drop(&mut self.0) };
    }
}

pub fn open_document(path: &Path, password: Option<&str>) -> Result<Arc<DocHandle>, OpenError> {
    if !path.exists() {
        return Err(OpenError::NotFound);
    }
    let pdfium = get_pdfium().map_err(|e| OpenError::Other(e.to_string()))?;
    let _guard = PDFIUM_MUTEX.lock().unwrap();
    pdfium
        .load_pdf_from_file(path, password)
        .map(|doc| Arc::new(DocHandle(ManuallyDrop::new(doc))))
        .map_err(|err| match err {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                if password.is_some() {
                    OpenError::WrongPassword
                } else {
                    OpenError::NeedsPassword
                }
            }
            PdfiumError::PdfiumLibraryInternalError(
                PdfiumInternalError::FormatError | PdfiumInternalError::FileError,
            ) => OpenError::Damaged,
            other => OpenError::Other(format!("Could not open the PDF: {other}")),
        })
}

/// Size of one page in PDF points (1/72 inch).
#[derive(Clone, Copy, Debug)]
pub struct PageSize {
    pub width_pts: f32,
    pub height_pts: f32,
}

pub fn collect_page_sizes(doc: &PdfDocument) -> Vec<PageSize> {
    let _guard = PDFIUM_MUTEX.lock().unwrap();
    doc.pages()
        .iter()
        .map(|page| PageSize {
            width_pts: page.width().value.max(1.0),
            height_pts: page.height().value.max(1.0),
        })
        .collect()
}

/// Title, author and similar metadata for the properties dialog.
pub fn document_properties(doc: &PdfDocument) -> Vec<(&'static str, String)> {
    let _guard = PDFIUM_MUTEX.lock().unwrap();
    let meta = doc.metadata();
    let tags = [
        ("Title", PdfDocumentMetadataTagType::Title),
        ("Author", PdfDocumentMetadataTagType::Author),
        ("Subject", PdfDocumentMetadataTagType::Subject),
        ("Keywords", PdfDocumentMetadataTagType::Keywords),
        ("Creator", PdfDocumentMetadataTagType::Creator),
        ("Producer", PdfDocumentMetadataTagType::Producer),
        ("Created", PdfDocumentMetadataTagType::CreationDate),
        ("Modified", PdfDocumentMetadataTagType::ModificationDate),
    ];
    tags.into_iter()
        .filter_map(|(label, tag)| {
            let value = meta.get(tag)?.value().trim().to_string();
            (!value.is_empty()).then_some((label, value))
        })
        .collect()
}
