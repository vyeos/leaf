//! Remembered state between runs: recent files, per-document page and zoom, sidebar layout and reading preferences.
//!
//! Stored as a small line-based text file, `state.txt`, in the per-user
//! settings folder (see [`Settings::config_dir`]), so no extra dependencies are
//! needed and the file stays human-readable. State saved under the old
//! `rust-pdf` folder is picked up once and then saved in the new place.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

const MAX_RECENT: usize = 10;

/// Zoom as remembered for a document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SavedZoom {
    FitWidth,
    FitPage,
    Percent(f32),
}

impl SavedZoom {
    fn encode(self) -> String {
        match self {
            SavedZoom::FitWidth => "fit_width".into(),
            SavedZoom::FitPage => "fit_page".into(),
            SavedZoom::Percent(z) => format!("{z:.3}"),
        }
    }

    fn decode(s: &str) -> Option<Self> {
        match s {
            "fit_width" => Some(SavedZoom::FitWidth),
            "fit_page" => Some(SavedZoom::FitPage),
            other => other.parse().ok().map(SavedZoom::Percent),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DocState {
    pub page: usize,
    pub zoom: SavedZoom,
}

/// One copy for the whole app (a GPUI global), shared by every window.
#[derive(Clone, Debug)]
pub struct Settings {
    pub recent: Vec<PathBuf>,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub tone: String,
    pub view_mode: String,
    pub docs: HashMap<PathBuf, DocState>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            recent: Vec::new(),
            sidebar_open: true,
            sidebar_width: crate::theme::size::SIDEBAR_DEFAULT_W,
            tone: "light".into(),
            view_mode: "continuous".into(),
            docs: HashMap::new(),
        }
    }
}

impl gpui::Global for Settings {}

impl Settings {
    /// The per-user settings folder for this system:
    ///
    /// - Windows: `%APPDATA%\Leaf`
    /// - macOS: `~/Library/Application Support/Leaf`
    /// - Linux and others: `$XDG_CONFIG_HOME/leaf`, or `~/.config/leaf`
    pub fn config_dir() -> Option<PathBuf> {
        Self::config_dir_named("Leaf", "leaf")
    }

    /// The settings folder an app with this name uses on this system:
    /// `title` on Windows and macOS, `lower` on Linux.
    fn config_dir_named(title: &str, lower: &str) -> Option<PathBuf> {
        let home = || std::env::var_os("HOME").map(PathBuf::from);
        if cfg!(target_os = "windows") {
            std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(title))
        } else if cfg!(target_os = "macos") {
            home().map(|h| h.join("Library/Application Support").join(title))
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|d| d.is_absolute())
                .or_else(|| home().map(|h| h.join(".config")))
                .map(|d| d.join(lower))
        }
    }

    fn file_path() -> Option<PathBuf> {
        Some(Self::config_dir()?.join("state.txt"))
    }

    /// Where earlier builds kept their state, newest name first: Quire, then
    /// rust-pdf. Read only until Leaf saves its own file.
    fn legacy_file_paths() -> [Option<PathBuf>; 2] {
        let quire = Self::config_dir_named("Quire", "quire").map(|d| d.join("state.txt"));
        let rust_pdf = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|base| base.join("rust-pdf").join("state.txt"));
        [quire, rust_pdf]
    }

    pub fn load() -> Self {
        std::iter::once(Self::file_path())
            .chain(Self::legacy_file_paths())
            .flatten()
            .find_map(|p| fs::read_to_string(p).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        // Quitting saves while a save from a moment ago may still be writing.
        static SAVING: Mutex<()> = Mutex::new(());
        let _one_at_a_time = SAVING.lock();
        let Some(path) = Self::file_path() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        // Written whole, then renamed, so it is never left half written.
        let tmp = path.with_extension("txt.tmp");
        if fs::write(&tmp, self.serialize()).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }

    pub fn remember_recent(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }

    fn parse(text: &str) -> Self {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key {
                "recent" => s.recent.push(PathBuf::from(value)),
                "sidebar_open" => s.sidebar_open = value == "1",
                "sidebar_width" => {
                    if let Ok(w) = value.parse() {
                        s.sidebar_width = w;
                    }
                }
                "tone" => s.tone = value.to_string(),
                "view" => s.view_mode = value.to_string(),
                "doc" => {
                    // doc=<page>\t<zoom>\t<path>
                    let mut parts = value.splitn(3, '\t');
                    let (Some(page), Some(zoom), Some(path)) =
                        (parts.next(), parts.next(), parts.next())
                    else {
                        continue;
                    };
                    if let (Ok(page), Some(zoom)) = (page.parse(), SavedZoom::decode(zoom)) {
                        s.docs.insert(PathBuf::from(path), DocState { page, zoom });
                    }
                }
                _ => {}
            }
        }
        s.recent.truncate(MAX_RECENT);
        s
    }

    fn serialize(&self) -> String {
        let mut out = String::new();
        for path in &self.recent {
            out.push_str(&format!("recent={}\n", path.display()));
        }
        out.push_str(&format!("sidebar_open={}\n", u8::from(self.sidebar_open)));
        out.push_str(&format!("sidebar_width={:.0}\n", self.sidebar_width));
        out.push_str(&format!("tone={}\n", self.tone));
        out.push_str(&format!("view={}\n", self.view_mode));
        // Only keep per-document state for recent files so the file stays small.
        for path in &self.recent {
            if let Some(doc) = self.docs.get(path) {
                out.push_str(&format!(
                    "doc={}\t{}\t{}\n",
                    doc.page,
                    doc.zoom.encode(),
                    path.display()
                ));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let mut s = Settings::default();
        let p = PathBuf::from(r"C:\docs\a b.pdf");
        s.remember_recent(&p);
        s.sidebar_open = false;
        s.tone = "sepia".into();
        s.docs.insert(
            p.clone(),
            DocState {
                page: 18,
                zoom: SavedZoom::FitPage,
            },
        );
        let back = Settings::parse(&s.serialize());
        assert_eq!(back.recent, vec![p.clone()]);
        assert!(!back.sidebar_open);
        assert_eq!(back.tone, "sepia");
        assert_eq!(back.docs[&p].page, 18);
        assert_eq!(back.docs[&p].zoom, SavedZoom::FitPage);
    }
}
