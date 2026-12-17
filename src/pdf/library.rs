//! Finding and loading the PDFium library.

use pdfium_render::prelude::{Pdfium, PdfiumLibraryBindings};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// PDFium's C functions. Only the engine thread may call them: PDFium isn't
/// thread-safe, and nothing guards it.
pub type Library = &'static dyn PdfiumLibraryBindings;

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

/// PDFium, loaded on first use from the first of [`library_dirs`] that has it,
/// falling back to a system-installed copy. Engine thread only.
pub(super) fn library() -> Result<Library, String> {
    static LIBRARY: OnceLock<Result<Library, String>> = OnceLock::new();
    LIBRARY
        .get_or_init(|| {
            let bindings = library_dirs()
                .iter()
                .map(|dir| Pdfium::pdfium_platform_library_name_at_path(dir))
                .filter(|path| path.is_file())
                .find_map(|path| Pdfium::bind_to_library(path).ok())
                .map(Ok)
                .unwrap_or_else(Pdfium::bind_to_system_library)
                .map_err(|e| {
                    format!(
                        "Failed to load PDFium: {} was not found next to Leaf or on the system ({e})",
                        Pdfium::pdfium_platform_library_name().to_string_lossy()
                    )
                })?;
            let library: Library = Box::leak(bindings);
            // SAFETY: called once, before any other PDFium function.
            unsafe { library.FPDF_InitLibrary() };
            Ok(library)
        })
        .clone()
}
