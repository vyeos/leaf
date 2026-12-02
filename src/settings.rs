//! Remembered state between runs: recent files, the last open document,
//! per-document page and zoom, sidebar layout and reading preferences.
//!
//! Stored as a small line-based text file, `state.txt`, in the per-user
//! settings folder (see [`Settings::config_dir`]), so no extra dependencies are
//! needed and the file stays human-readable. State saved under the old
//! `rust-pdf` folder is picked up once and then saved in the new place.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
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

#[derive(Clone, Debug)]
pub struct Settings {
    pub last_file: Option<PathBuf>,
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
            last_file: None,
            recent: Vec::new(),
            sidebar_open: true,
            sidebar_width: crate::ui::theme::size::SIDEBAR_DEFAULT_W,
            tone: "light".into(),
            view_mode: "continuous".into(),
            docs: HashMap::new(),
        }
    }
}

impl Settings {
    /// The per-user settings folder for this system:
    ///
    /// - Windows: `%APPDATA%\Quire`
    /// - macOS: `~/Library/Application Support/Quire`
    /// - Linux and others: `$XDG_CONFIG_HOME/quire`, or `~/.config/quire`
    fn config_dir() -> Option<PathBuf> {
        let home = || std::env::var_os("HOME").map(PathBuf::from);
        if cfg!(target_os = "windows") {
            std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Quire"))
        } else if cfg!(target_os = "macos") {
            home().map(|h| h.join("Library/Application Support/Quire"))
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|d| d.is_absolute())
                .or_else(|| home().map(|h| h.join(".config")))
                .map(|d| d.join("quire"))
        }
    }

    fn file_path() -> Option<PathBuf> {
        Some(Self::config_dir()?.join("state.txt"))
    }

    /// Where builds from before the rename to Quire kept their state.
    fn legacy_file_path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("rust-pdf").join("state.txt"))
    }

    pub fn load() -> Self {
        [Self::file_path(), Self::legacy_file_path()]
            .into_iter()
            .flatten()
            .find_map(|p| fs::read_to_string(p).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::file_path() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(path, self.serialize());
    }

    pub fn remember_recent(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(MAX_RECENT);
        self.last_file = Some(path.to_path_buf());
    }

    fn parse(text: &str) -> Self {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key {
                "last" => s.last_file = Some(PathBuf::from(value)),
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
        if let Some(last) = &self.last_file {
            out.push_str(&format!("last={}\n", last.display()));
        }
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
        assert_eq!(back.last_file.as_deref(), Some(p.as_path()));
        assert_eq!(back.recent, vec![p.clone()]);
        assert!(!back.sidebar_open);
        assert_eq!(back.tone, "sepia");
        assert_eq!(back.docs[&p].page, 18);
        assert_eq!(back.docs[&p].zoom, SavedZoom::FitPage);
    }
}
