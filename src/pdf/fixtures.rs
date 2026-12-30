//! Small PDFs made for the tests.

use super::{document::Document, engine::on_engine};
use std::{
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

/// Writes a PDF of Letter pages with a Times font called F1.
#[derive(Default)]
pub struct TestPdf {
    pages: Vec<String>,
    /// More entries for every page's dictionary.
    page_extra: String,
    bookmarks: Vec<(String, usize)>,
    /// Each on a page, as its dictionary.
    links: Vec<(usize, String)>,
    /// Each filling a page, with its size in pixels.
    pictures: Vec<(usize, [usize; 2])>,
}

impl TestPdf {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a page with this content stream.
    pub fn page(mut self, content: &str) -> Self {
        self.pages.push(content.into());
        self
    }

    /// Adds a page with these lines of text, 14 points apart from y = 720.
    pub fn text(self, lines: &[&str]) -> Self {
        let lines: String = lines.iter().map(|l| format!("({l}) Tj T* ")).collect();
        self.page(&format!("BT /F1 12 Tf 14 TL 72 720 Td {lines} ET"))
    }

    /// Adds a page filled by a black picture in color.
    pub fn picture(mut self, width: usize, height: usize) -> Self {
        self.pictures.push((self.pages.len(), [width, height]));
        self.page("612 0 0 792 0 0 cm /Im0 Do")
    }

    /// Turns every page by `degrees`, and shows only `crop` of it.
    pub fn turned(mut self, degrees: u32, crop: [u32; 4]) -> Self {
        let [a, b, c, d] = crop;
        self.page_extra = format!("/Rotate {degrees} /CropBox [{a} {b} {c} {d}]");
        self
    }

    pub fn bookmark(mut self, title: &str, page: usize) -> Self {
        self.bookmarks.push((title.into(), page));
        self
    }

    /// Makes part of a page a link. `leads` are the entries that say where to,
    /// with `PAGE1` for the second page.
    pub fn link(mut self, page: usize, rect: [u32; 4], leads: &str) -> Self {
        let [a, b, c, d] = rect;
        self.links.push((page, format!("<< /Type /Annot /Subtype /Link /Rect [{a} {b} {c} {d}] {leads} >>")));
        self
    }

    fn bytes(&self) -> Vec<u8> {
        // Objects 1 to 4, then two for each page, then the bookmarks and the
        // pictures.
        let n = self.pages.len();
        let page_id = |i: usize| 5 + i * 2;
        let mark_id = |i: usize| 5 + n * 2 + i;
        let picture_id = |i: usize| mark_id(self.bookmarks.len()) + i;
        let kids: String = (0..n).map(|i| format!("{} 0 R ", page_id(i))).collect();
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R /Outlines 4 0 R >>".to_string(),
            format!("<< /Type /Pages /Count {n} /Kids [{kids}] >>"),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>".to_string(),
            match self.bookmarks.len() {
                0 => "<< /Type /Outlines >>".to_string(),
                m => format!("<< /Type /Outlines /First {} 0 R /Last {} 0 R >>", mark_id(0), mark_id(m - 1)),
            },
        ];
        for (i, content) in self.pages.iter().enumerate() {
            let links: String = self.links.iter().filter(|(page, _)| *page == i).map(|(_, link)| link.as_str()).collect();
            let links = (0..n).rev().fold(links, |links, k| links.replace(&format!("PAGE{k}"), &format!("{} 0 R", page_id(k))));
            let picture = self.pictures.iter().position(|(page, _)| *page == i);
            let picture = picture.map_or(String::new(), |k| format!("/XObject << /Im0 {} 0 R >>", picture_id(k)));
            objects.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R \
                 /Resources << /Font << /F1 3 0 R >> {picture} >> /Annots [{links}] {} >>",
                page_id(i) + 1,
                self.page_extra
            ));
            objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
        }
        for (i, (title, page)) in self.bookmarks.iter().enumerate() {
            let next = if i + 1 < self.bookmarks.len() { format!("/Next {} 0 R", mark_id(i + 1)) } else { String::new() };
            objects.push(format!("<< /Title ({title}) /Parent 4 0 R /Dest [{} 0 R /Fit] {next} >>", page_id(*page)));
        }
        for (_, [w, h]) in &self.pictures {
            // Runs of 128 zeros.
            let data = "8100".repeat((w * h * 3).div_ceil(128));
            objects.push(format!(
                "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 \
                 /Filter [/ASCIIHexDecode /RunLengthDecode] /Length {} >>\nstream\n{data}\nendstream",
                data.len()
            ));
        }

        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
        offsets.iter().for_each(|at| out.extend(format!("{at:010} 00000 n \n").bytes()));
        let size = objects.len() + 1;
        out.extend(format!("trailer << /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF").bytes());
        out
    }

    /// Writes it to a file of its own.
    pub fn write(&self) -> TempPdf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("leaf-test-{}-{}.pdf", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, self.bytes()).unwrap();
        TempPdf(path)
    }
}

/// A file deleted when dropped.
pub struct TempPdf(pub PathBuf);

impl Drop for TempPdf {
    fn drop(&mut self) {
        _ = std::fs::remove_file(&self.0);
    }
}

/// Runs `test` with the PDF open, on the engine's thread like all of PDFium.
pub fn with(pdf: TestPdf, test: impl FnOnce(&mut Document) + Send + 'static) {
    let file = pdf.write();
    let path = file.0.clone();
    let (tx, rx) = flume::bounded(1);
    on_engine(move || {
        let result = catch_unwind(AssertUnwindSafe(|| test(&mut Document::open(&path, None).unwrap())));
        _ = tx.send(result);
    });
    if let Err(panic) = rx.recv().unwrap() {
        resume_unwind(panic);
    }
}

/// Lines and curves all over, some thousand of them.
pub fn busy_page() -> String {
    let mut out = String::from("0.5 w\n");
    for i in 0..3000u32 {
        let at = |k: u32, max: u32| (i.wrapping_mul(7919).wrapping_add(k * 104_729)) % max;
        let shade = (i % 10) as f32 / 10.0;
        out += &format!("{shade} 0.3 {} RG {} {} m {} {} l S\n", 1.0 - shade, at(1, 612), at(2, 792), at(3, 612), at(4, 792));
    }
    out
}
