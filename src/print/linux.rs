//! Printing on Linux: the desktop's print portal shows its dialog, then takes
//! a PDF. The pages chosen are the app's to pick out, so the PDF holds only
//! those; copies and the rest are the portal's.
//!
//! Desktops without the portal get Leaf's own small dialog (see
//! `ui::print_dialog`), and CUPS's own commands do the printing.

use super::NO_PRINTER;
use ashpd::{
    WindowIdentifier,
    zbus::{
        self, Connection, Proxy,
        export::{futures_core::Stream, serde::Serialize},
        zvariant::{DynamicType, Fd, OwnedValue, Value},
    },
};
use std::{
    collections::HashMap, fs::File, future::poll_fn, io::ErrorKind, path::Path, pin::pin, process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

/// How the portal's dialog ended.
pub enum Asked {
    Print(Ticket),
    Cancelled,
    /// There is no such portal, or it doesn't work.
    NoPortal,
}

/// The portal's word that a file may be printed, as was chosen.
pub struct Ticket {
    bus: Connection,
    token: u32,
    /// The pages chosen, from 0; `None` for all.
    pub pages: Option<Vec<usize>>,
}

type Options = HashMap<&'static str, Value<'static>>;
type Answers = HashMap<String, OwnedValue>;

/// What a request to the portal ends with when all went well.
const DONE: u32 = 0;

/// Shows the portal's dialog over `parent`. `current`: the page on screen, of
/// `count`.
pub async fn ask(parent: Option<&WindowIdentifier>, title: &str, current: usize, count: usize) -> Asked {
    let Ok(bus) = Connection::session().await else { return Asked::NoPortal };
    let options = Options::from([("modal", true.into()), ("has_current_page", true.into())]);
    let parent = parent.map(ToString::to_string).unwrap_or_default();
    let asked = request(&bus, "PreparePrint", options, |options| {
        (parent, title, Options::new(), Options::new(), options)
    });
    let Ok((ended, answers)) = asked.await else { return Asked::NoPortal };
    match (ended, answers.get("token").and_then(|token| u32::try_from(token).ok())) {
        (DONE, Some(token)) => {
            let settings = answers.get("settings").and_then(|s| s.try_clone().ok()?.try_into().ok()).unwrap_or_default();
            Asked::Print(Ticket { bus, token, pages: chosen_pages(&settings, current, count) })
        }
        // GNOME's says "other" rather than "cancelled" when Esc closes it.
        _ => Asked::Cancelled,
    }
}

/// Calls one of the print portal's two methods, and waits for how it ended.
///
/// `ashpd` has both, but can't read the settings GNOME's portal answers with.
async fn request<B: Serialize + DynamicType>(
    bus: &Connection,
    method: &str,
    mut options: Options,
    body: impl FnOnce(Options) -> B,
) -> zbus::Result<(u32, Answers)> {
    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    // The answer is a signal from an object whose name is known beforehand, so
    // as not to miss it.
    let token = format!("leaf{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let me = bus.unique_name().map_or("", |name| name.as_str()).trim_start_matches(':').replace('.', "_");
    let path = format!("/org/freedesktop/portal/desktop/request/{me}/{token}");
    let request = Proxy::new(bus, PORTAL, path, "org.freedesktop.portal.Request").await?;
    let mut answers = pin!(request.receive_signal("Response").await?);

    options.insert("handle_token", token.into());
    let print = Some("org.freedesktop.portal.Print");
    bus.call_method(Some(PORTAL), "/org/freedesktop/portal/desktop", print, method, &body(options)).await?;
    let answer = poll_fn(|cx| answers.as_mut().poll_next(cx)).await;
    answer.ok_or(zbus::Error::InvalidReply)?.body().deserialize()
}

fn chosen_pages(settings: &Answers, current: usize, count: usize) -> Option<Vec<usize>> {
    let setting = |name: &str| settings.get(name).and_then(|value| <&str>::try_from(value).ok());
    match setting("print-pages") {
        Some("current") => Some(vec![current]),
        // Counted from 0 here, unlike anywhere people see them.
        Some("ranges") => page_ranges(setting("page-ranges")?, 0, count).filter(|pages| !pages.is_empty()),
        _ => None,
    }
}

impl Ticket {
    /// Hands over the PDF.
    pub async fn print(self, parent: Option<&WindowIdentifier>, title: &str, pdf: &File) -> Result<(), String> {
        let parent = parent.map(ToString::to_string).unwrap_or_default();
        let options = Options::from([("token", self.token.into())]);
        match request(&self.bus, "Print", options, |options| (parent, title, Fd::from(pdf), options)).await {
            Ok((DONE, _)) => Ok(()),
            // KDE's portal takes the exit code of `lpr` for its answer, and
            // that is 0, "failed", when all went well.
            Ok(_) if on_kde() => Ok(()),
            Ok(_) => Err("The printer didn't take the document.".into()),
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
        let settings = |pages: &str, ranges: &str| {
            let settings = [("print-pages", pages), ("page-ranges", ranges), ("n-copies", "2")];
            let owned = |text: &str| Value::from(text).try_to_owned().unwrap();
            settings.into_iter().map(|(name, value)| (name.to_string(), owned(value))).collect::<Answers>()
        };
        assert_eq!(chosen_pages(&Answers::new(), 4, 9), None);
        assert_eq!(chosen_pages(&settings("all", "0-1"), 4, 9), None);
        assert_eq!(chosen_pages(&settings("current", ""), 4, 9), Some(vec![4]));
        assert_eq!(chosen_pages(&settings("ranges", "0-2,4,8"), 4, 9), Some(vec![0, 1, 2, 4, 8]));
    }

    #[test]
    fn printers_cups_lists() {
        let two = read_printers("Office\nHome_Laser\n", "system default destination: Home_Laser\n").unwrap();
        assert_eq!((two.names.len(), two.usual), (2, 1));
        assert_eq!(read_printers("Office\n", "no system default destination\n").unwrap().usual, 0);
        assert_eq!(read_printers("\n", ""), None);
    }
}
