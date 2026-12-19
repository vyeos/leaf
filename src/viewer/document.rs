//! Opening documents (including password-protected ones), the reading tone,
//! view mode, save-a-copy and document properties.

use super::{OpenDocument, Overlay, PdfViewer, ViewMode, ZoomMode, tabs::Tab};
use crate::{
    pdf::{DocRef, OpenError, OpenResult, PageTone, Reply, engine},
    settings::{SavedZoom, Settings},
};
use crate::ui::input::{InputEvent, TextInput};
use gpui::*;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use std::{path::PathBuf, time::Duration};

/// Opening a file is only mentioned once it takes this long.
const SLOW_OPENING: Duration = Duration::from_millis(250);

/// Our window, as the parent rfd wants for a dialog. GPUI's Windows window
/// panics when asked for a display handle (`unimplemented!()` in gpui 0.2),
/// which rfd's `set_parent` always does, so on Windows answer that one with
/// the platform's only display handle and pass the rest through.
struct DialogParent<'a>(&'a Window);

impl HasWindowHandle for DialogParent<'_> {
    fn window_handle(&self) -> std::result::Result<WindowHandle<'_>, HandleError> {
        HasWindowHandle::window_handle(self.0)
    }
}

impl HasDisplayHandle for DialogParent<'_> {
    fn display_handle(&self) -> std::result::Result<DisplayHandle<'_>, HandleError> {
        if cfg!(windows) { Ok(DisplayHandle::windows()) } else { HasDisplayHandle::display_handle(self.0) }
    }
}

/// A file the engine is opening. It starts at once, so this can be made before
/// there is a window to show it.
pub struct Opening {
    path: PathBuf,
    password: Option<String>,
    reply: Reply<OpenResult>,
}

impl Opening {
    pub fn start(path: PathBuf, password: Option<String>) -> Self {
        let reply = engine().open(path.clone(), password.clone());
        Self { path, password, reply }
    }
}

impl PdfViewer {
    pub(crate) fn open_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The async dialog runs off the UI thread, parented to our window. A
        // blocking dialog spins a nested message loop that re-enters the window
        // while this view is mid-update, which crashed the app.
        let mut dialog = rfd::AsyncFileDialog::new()
            .add_filter("PDF documents", &["pdf"])
            .set_parent(&DialogParent(window));
        if let Some(dir) = self.doc.as_ref().and_then(|d| d.path.parent()) {
            dialog = dialog.set_directory(dir);
        }
        let picked = dialog.pick_file();
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) = picked.await else {
                return;
            };
            let path = file.path().to_path_buf();
            this.update_in(cx, |this, window, cx| this.open_path(path, None, window, cx))
                .ok();
        })
        .detach();
    }

    /// Opens a file, asking for a password if needed. Errors become on-screen
    /// messages. A file already open in a tab of this window brings that tab
    /// forward; otherwise the file opens in a new tab, or in this one if it
    /// shows nothing yet.
    pub(crate) fn open_path(
        &mut self,
        path: PathBuf,
        password: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self.tab_index_of(&path) {
            self.overlay = None;
            self.switch_tab(index, window, cx);
            return;
        }
        self.wait_for(Opening::start(path, password), window, cx);
    }

    /// Shows a file once the engine has opened it.
    pub(crate) fn wait_for(&mut self, opening: Opening, window: &mut Window, cx: &mut Context<Self>) {
        self.opening += 1;
        cx.spawn_in(window, async move |this, cx| {
            let Opening { path, password, reply } = opening;
            let Some(result) = reply.get().await else { return };
            _ = this.update_in(cx, |this, window, cx| {
                this.opening -= 1;
                this.opening_slow &= this.opening > 0;
                this.show_opened(path, password, result, window, cx);
                cx.notify();
            });
        })
        .detach();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLOW_OPENING).await;
            _ = this.update(cx, |this, cx| {
                if this.opening > 0 {
                    this.opening_slow = true;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn show_opened(
        &mut self,
        path: PathBuf,
        password: Option<String>,
        result: OpenResult,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opened = match result {
            Ok(opened) => opened,
            Err(err @ (OpenError::NeedsPassword | OpenError::WrongPassword)) => {
                let error = matches!(err, OpenError::WrongPassword).then(|| err.message());
                self.overlay = Some(Overlay::Password { path, error });
                self.password_input.update(cx, |input, cx| input.set_text("", cx));
                self.password_input.focus_handle(cx).focus(window, cx);
                return;
            }
            Err(err) => {
                if matches!(err, OpenError::NotFound) {
                    cx.global_mut::<Settings>().recent.retain(|p| p != &path);
                    self.save_soon(cx);
                }
                self.report_open_error(&path, err.message(), cx);
                return;
            }
        };
        // Asked for twice before it was there.
        if let Some(index) = self.tab_index_of(&path) {
            self.switch_tab(index, window, cx);
            return;
        }
        let page_sizes = opened.page_sizes;
        if page_sizes.is_empty() {
            self.report_open_error(&path, "This PDF has no pages.".into(), cx);
            return;
        }
        let max_width_pts = page_sizes.iter().map(|s| s.width_pts).fold(1.0, f32::max);
        let max_height_pts = page_sizes.iter().map(|s| s.height_pts).fold(1.0, f32::max);
        let landscape = page_sizes[0].width_pts > page_sizes[0].height_pts;
        let mut above = 0.0;
        let heights = page_sizes.iter().map(|s| {
            above += f64::from(s.height_pts / s.width_pts);
            above
        });
        let heights_above = std::iter::once(0.0).chain(heights).collect();

        // Keep the document on screen in its tab and open this one beside it.
        if self.has_document() {
            self.park_active_tab(cx);
            self.tabs.insert(self.active_tab + 1, Tab::new());
            self.active_tab += 1;
        }

        self.read_outline(&opened.doc, cx);
        self.doc = Some(OpenDocument {
            path: path.clone(),
            bytes: opened.bytes,
            password,
            handle: opened.doc,
            page_sizes,
            heights_above,
            max_width_pts,
            max_height_pts,
            outline: None,
            text: None,
        });
        self.overlay = None;
        self.open_error = None;
        self.epoch += 1;
        self.selection = None;
        self.press = None;
        self.is_selecting = false;

        // Restore page and zoom, or pick a sensible default: slides fit the
        // whole page, portrait documents fit the width.
        let saved = cx.global::<Settings>().docs.get(&path).copied();
        self.current_page = saved.map_or(0, |s| s.page).min(self.page_count() - 1);
        self.zoom_mode = match saved.map(|s| s.zoom) {
            Some(SavedZoom::FitWidth) => ZoomMode::FitWidth,
            Some(SavedZoom::FitPage) => ZoomMode::FitPage,
            Some(SavedZoom::Percent(z)) => ZoomMode::Custom(z),
            None if landscape => ZoomMode::FitPage,
            None => ZoomMode::FitWidth,
        };
        if let ZoomMode::Custom(z) = self.zoom_mode {
            self.zoom = z;
        }
        self.pending_jump = Some(self.current_page);
        self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
        self.thumb_scroll_handle.set_offset(point(px(0.0), px(0.0)));

        self.search_other_document(window, cx);

        self.update_window_title(window);
        cx.global_mut::<Settings>().remember_recent(&path);
        self.sync_page_input(window, cx);
        self.save_soon(cx);
        self.focus_handle.focus(window, cx);
    }

    /// Has the engine read a document's outline, once its first page is drawn.
    fn read_outline(&self, doc: &DocRef, cx: &mut Context<Self>) {
        let id = doc.id();
        let outline = engine().ask_later(doc, |doc| doc.outline());
        cx.spawn(async move |this, cx| {
            let Some(outline) = outline.get().await else { return };
            _ = this.update(cx, |this, cx| {
                // It may be in a tab in the background by now.
                let parked = this.tabs.iter_mut().filter_map(|t| t.parked.as_mut()).filter_map(|t| t.doc.as_mut());
                if let Some(doc) = parked.chain(this.doc.as_mut()).find(|d| d.handle.id() == id) {
                    doc.outline = Some(outline);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Looks, off the UI thread, which recent files are still there.
    pub(crate) fn check_recent(&self, cx: &mut Context<Self>) {
        let recent = cx.global::<Settings>().recent.clone();
        cx.spawn(async move |this, cx| {
            let missing = async move { recent.into_iter().filter(|p| !p.exists()).collect() };
            let missing = cx.background_executor().spawn(missing).await;
            _ = this.update(cx, |this, cx| {
                this.missing_recent = missing;
                cx.notify();
            });
        })
        .detach();
    }

    /// A file that wouldn't open: over an open document, an on-screen message;
    /// with nothing open, the error state in place of the welcome page.
    fn report_open_error(&mut self, path: &std::path::Path, message: String, cx: &mut Context<Self>) {
        if self.has_document() {
            self.show_error(message, cx);
        } else {
            let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
            self.open_error = Some((name, message));
            cx.notify();
        }
    }

    pub(crate) fn submit_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Password { path, .. }) = self.overlay.clone() else {
            return;
        };
        let password = self.password_input.read(cx).text().to_string();
        self.open_path(path, Some(password), window, cx);
    }

    pub(crate) fn on_password_input_event(
        &mut self,
        _: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Submit { .. }) {
            self.submit_password(window, cx);
        }
    }

    pub(crate) fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn set_tone(&mut self, tone: PageTone, cx: &mut Context<Self>) {
        if self.tone == tone {
            return;
        }
        self.tone = tone;
        self.epoch += 1;
        self.clear_images();
        cx.global_mut::<Settings>().tone = tone.key().into();
        self.save_soon(cx);
        cx.notify();
    }

    pub(crate) fn set_view_mode(
        &mut self,
        mode: ViewMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.view_mode == mode {
            return;
        }
        self.view_mode = mode;
        cx.global_mut::<Settings>().view_mode = mode.key().into();
        self.pending_jump = Some(self.current_page);
        self.sync_page_input(window, cx);
        self.save_soon(cx);
        cx.notify();
    }

    pub(crate) fn save_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            return;
        };
        let source = doc.path.clone();
        // Async for the same reason as `open_dialog`.
        let mut dialog = rfd::AsyncFileDialog::new()
            .add_filter("PDF documents", &["pdf"])
            .set_file_name(doc.file_name())
            .set_parent(&DialogParent(window));
        if let Some(dir) = source.parent() {
            dialog = dialog.set_directory(dir);
        }
        let picked = dialog.save_file();
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) = picked.await else {
                return;
            };
            let target = file.path().to_path_buf();
            if target == source {
                return;
            }
            let to = target.clone();
            let result = cx.background_executor().spawn(async move { std::fs::copy(&source, &to) }).await;
            this.update(cx, |this, cx| match result {
                Ok(_) => this.show_osd(format!("Saved a copy to {}", target.display()), cx),
                Err(err) => this.show_error(format!("Could not save the copy: {err}"), cx),
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn show_properties(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            return;
        };
        let mut rows: Vec<(&'static str, String)> = Vec::new();
        rows.push(("File", doc.file_name()));
        rows.push(("Location", doc.path.parent().map(|p| p.display().to_string()).unwrap_or_default()));
        rows.push(("File size", format_bytes(doc.bytes)));
        rows.push(("Pages", doc.page_count().to_string()));
        let first = doc.page_sizes[0];
        rows.push((
            "Page size",
            format!(
                "{:.0} × {:.0} mm",
                first.width_pts / 72.0 * 25.4,
                first.height_pts / 72.0 * 25.4
            ),
        ));
        let protected = doc.password.is_some();
        let properties = engine().ask(&doc.handle, |doc| doc.properties());
        cx.spawn(async move |this, cx| {
            rows.extend(properties.get().await.unwrap_or_default());
            if protected {
                rows.push(("Security", "Password protected".into()));
            }
            _ = this.update(cx, |this, cx| {
                this.overlay = Some(Overlay::Properties(rows));
                cx.notify();
            });
        })
        .detach();
    }
}

pub(crate) fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= KB * KB {
        format!("{:.1} MB", b / KB / KB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} bytes")
    }
}
