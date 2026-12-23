//! Prints a PDF to a file the way Leaf prints on the Mac, without the sheet.
//!
//! A program of its own rather than a unit test: AppKit prints on the main
//! thread only, and Rust's tests run on others.

#[cfg(target_os = "macos")]
#[allow(dead_code)] // Only what prints is used here.
#[path = "../src/print/mod.rs"]
mod print;

#[cfg(target_os = "macos")]
fn main() {
    let dir = std::env::temp_dir().join(format!("leaf-print-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (from, to) = (dir.join("from.pdf"), dir.join("to.pdf"));
    std::fs::write(&from, three_pages()).unwrap();
    let job = |file: &std::path::Path| print::Job {
        title: "Leaf test".into(),
        file: file.into(),
        password: None,
        pages: vec![(612., 792.); 3],
        current: 0,
    };

    assert_eq!(print::macos::print_to_file(&job(&from), &to), Ok(true));
    let printed = std::fs::read(&to).unwrap();
    assert!(printed.starts_with(b"%PDF"));
    // Its page objects may be compressed: ask PDFKit rather than look for them.
    assert_eq!(print::macos::page_count(&to), Some(3));

    let missing = print::macos::print_to_file(&job(&dir.join("gone.pdf")), &to);
    assert!(missing.unwrap_err().contains("could not be read"));
    std::fs::remove_dir_all(&dir).unwrap();
    println!("print_macos: a document of 3 pages was printed to a file");
}

/// The smallest PDF with something on each of three pages.
#[cfg(target_os = "macos")]
fn three_pages() -> Vec<u8> {
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R /Resources << >> >>";
    let content = "0.5 g 72 72 200 200 re f";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Count 3 /Kids [3 0 R 4 0 R 5 0 R] >>".to_string(),
        page.to_string(),
        page.to_string(),
        page.to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut xref = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, object) in objects.iter().enumerate() {
        xref += &format!("{:010} 00000 n \n", out.len());
        out.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes());
    }
    let at = out.len();
    out.extend(format!("{xref}trailer << /Size {} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF", objects.len() + 1).bytes());
    out
}

#[cfg(not(target_os = "macos"))]
fn main() {}
