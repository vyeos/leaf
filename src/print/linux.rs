//! Printing on Linux: the desktop's print portal shows its dialog, then takes
//! a PDF. The pages chosen are the app's to pick out, so the PDF holds only
//! those; copies and the rest are the portal's.
//!
//! Desktops without the portal get Leaf's own small dialog (see
//! `ui::print_dialog`), and CUPS's own commands do the printing.

use super::NO_PRINTER;
use ashpd::{
    WindowIdentifier,
    desktop::{
        ResponseError,
        print::{PageSetup, PreparePrintOptions, PrintOptions, PrintPages, PrintProxy, Settings},
    },
};
use std::{fs::File, io::ErrorKind, path::Path, process::Command};

/// How the portal's dialog ended.
pub enum Asked {
    Print(Ticket),
    Cancelled,
    /// There is no such portal, or it doesn't work.
    NoPortal,
}

/// The portal's word that a file may be printed, as was chosen.
pub struct Ticket {
    portal: PrintProxy,
    token: u32,
    /// The pages chosen, from 0; `None` for all.
    pub pages: Option<Vec<usize>>,
}

/// Shows the portal's dialog over `parent`. `current`: the page on screen, of
/// `count`.
pub async fn ask(parent: Option<&WindowIdentifier>, title: &str, current: usize, count: usize) -> Asked {
    let Ok(portal) = PrintProxy::new().await else { return Asked::NoPortal };
    let options = PreparePrintOptions::default().set_modal(true).set_has_current_page(true);
    let asked = portal.prepare_print(parent, title, Settings::default(), PageSetup::default(), options).await;
    match asked.and_then(|request| request.response()) {
        Ok(chosen) => {
            let pages = chosen_pages(&chosen.settings, current, count);
            Asked::Print(Ticket { portal, token: chosen.token, pages })
        }
        Err(ashpd::Error::Response(ResponseError::Cancelled)) => Asked::Cancelled,
        Err(_) => Asked::NoPortal,
    }
}

fn chosen_pages(settings: &Settings, current: usize, count: usize) -> Option<Vec<usize>> {
    match settings.print_pages {
        Some(PrintPages::Current) => Some(vec![current]),
        // Counted from 0 here, unlike anywhere people see them.
        Some(PrintPages::Ranges) => page_ranges(settings.page_ranges.as_deref()?, 0, count).filter(|p| !p.is_empty()),
        _ => None,
    }
}

impl Ticket {
    /// Hands over the PDF.
    pub async fn print(self, parent: Option<&WindowIdentifier>, title: &str, pdf: &File) -> Result<(), String> {
        let options = PrintOptions::default().set_token(self.token);
        let sent = self.portal.print(parent, title, pdf, options).await;
        match sent.and_then(|request| request.response()) {
            Ok(()) => Ok(()),
            // KDE's portal takes the exit code of `lpr` for its answer, and
            // that is 0, "failed", when all went well.
            Err(ashpd::Error::Response(ResponseError::Other)) if on_kde() => Ok(()),
            Err(ashpd::Error::Response(_)) => Err("The printer didn't take the document.".into()),
            Err(err) => Err(format!("The document could not be sent to the printer: {err}")),
        }
    }
}

fn on_kde() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| desktop.split(':').any(|d| d.eq_ignore_ascii_case("kde")))
}

/// Reads "1-3, 5" as pages from 0, `first` being what the first page is
/// called. `None` if it says anything else, or a page that isn't there.
fn page_ranges(text: &str, first: usize, count: usize) -> Option<Vec<usize>> {
    let page = |text: &str| {
        let page = text.trim().parse::<usize>().ok()?.checked_sub(first)?;
        (page < count).then_some(page)
    };
    let mut pages = Vec::new();
    for range in text.split([',', ';']).filter(|range| !range.trim().is_empty()) {
        let (from, to) = range.split_once(['-', '–']).unwrap_or((range, range));
        let (from, to) = (page(from)?, page(to)?);
        if from > to {
            return None;
        }
        pages.extend(from..=to);
    }
    Some(pages)
}

/// The pages typed into Leaf's own dialog; `Ok(None)` for all.
pub fn typed_pages(text: &str, count: usize) -> Result<Option<Vec<usize>>, String> {
    match page_ranges(text, 1, count) {
        Some(pages) => Ok((!pages.is_empty()).then_some(pages)),
        None if count == 1 => Err("There is only page 1.".into()),
        None => Err(format!("Type pages like 1-3, 5. This document has {count}.")),
    }
}

/// CUPS's printers, and which is the one normally used.
#[derive(Clone, Debug, PartialEq)]
pub struct Printers {
    pub names: Vec<String>,
    pub usual: usize,
}

/// Asks CUPS for its printers, or says why there are none. Can take a while.
pub fn printers() -> Result<Printers, String> {
    let ask = |option: &str| {
        let out = Command::new("lpstat").arg(option).env("LC_ALL", "C").output()?;
        std::io::Result::Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    match (ask("-e"), ask("-d")) {
        (Ok(names), usual) => read_printers(&names, &usual.unwrap_or_default()).ok_or(NO_PRINTER.into()),
        (Err(err), _) if err.kind() == ErrorKind::NotFound => {
            Err("Printing needs CUPS or a desktop's print dialog, and this computer has neither.".into())
        }
        (Err(err), _) => Err(format!("The printers could not be listed: {err}")),
    }
}

/// From what `lpstat -e` and `lpstat -d` print.
fn read_printers(names: &str, usual: &str) -> Option<Printers> {
    let names: Vec<String> = names.lines().map(str::trim).filter(|name| !name.is_empty()).map(Into::into).collect();
    let usual = usual.trim().strip_prefix("system default destination:").map(str::trim);
    let usual = names.iter().position(|name| Some(name.as_str()) == usual).unwrap_or(0);
    (!names.is_empty()).then_some(Printers { names, usual })
}

/// Has CUPS print a PDF, which it copies.
pub fn print_with_cups(printer: &str, copies: usize, title: &str, pdf: &Path) -> Result<(), String> {
    let copies = copies.to_string();
    match Command::new("lp").args(["-d", printer, "-n", &copies, "-t", title, "--"]).arg(pdf).output() {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => {
            let why = String::from_utf8_lossy(&out.stderr);
            let why = why.trim().trim_start_matches("lp: ");
            Err(if why.is_empty() { "The printer didn't take the document.".into() } else { format!("The printer said: {why}") })
        }
        Err(err) => Err(format!("The document could not be sent to the printer: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_as_people_type_them() {
        assert_eq!(typed_pages("", 9), Ok(None));
        assert_eq!(typed_pages(" , ", 9), Ok(None));
        assert_eq!(typed_pages("2", 9), Ok(Some(vec![1])));
        assert_eq!(typed_pages("1-3, 5 ,9", 9), Ok(Some(vec![0, 1, 2, 4, 8])));
        assert_eq!(typed_pages("5,1–2", 9), Ok(Some(vec![4, 0, 1])));
        for wrong in ["0", "10", "8-10", "3-1", "-", "a", "1-2-3", "1 2"] {
            assert!(typed_pages(wrong, 9).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn pages_as_the_portal_says_them() {
        let settings = |pages, ranges: &str| Settings::default().set_print_pages(pages).set_page_ranges(ranges);
        assert_eq!(chosen_pages(&Settings::default(), 4, 9), None);
        assert_eq!(chosen_pages(&settings(PrintPages::All, "0-1"), 4, 9), None);
        assert_eq!(chosen_pages(&settings(PrintPages::Current, ""), 4, 9), Some(vec![4]));
        assert_eq!(chosen_pages(&settings(PrintPages::Ranges, "0-2,4,8"), 4, 9), Some(vec![0, 1, 2, 4, 8]));
    }

    #[test]
    fn printers_cups_lists() {
        let two = read_printers("Office\nHome_Laser\n", "system default destination: Home_Laser\n").unwrap();
        assert_eq!((two.names.len(), two.usual), (2, 1));
        assert_eq!(read_printers("Office\n", "no system default destination\n").unwrap().usual, 0);
        assert_eq!(read_printers("\n", ""), None);
    }
}
