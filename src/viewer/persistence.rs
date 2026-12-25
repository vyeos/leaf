//! Writing remembered state to disk, debounced so scrolling doesn't hit the
//! file system on every frame. The state is one [`Settings`] global shared by
//! every window, so windows don't overwrite each other's recent files.

use super::{PdfViewer, ZoomMode};
use crate::settings::{DocState, SavedZoom, Settings};
use gpui::*;
use std::time::Duration;

/// Saves what [`PdfViewer::save_soon`] was still waiting to when a window
/// closes, and at the end.
pub fn save_when_closing(cx: &mut App) {
    cx.on_window_closed(|cx, _| save_now(cx)).detach();
    cx.on_app_quit(|cx| {
        cx.global::<Settings>().save();
        async {}
    })
    .detach();
}

/// Writes the settings, off the UI thread.
fn save_now(cx: &App) {
    let settings = cx.global::<Settings>().clone();
    cx.background_executor().spawn(async move { settings.save() }).detach();
}

impl PdfViewer {
    /// Copies the open document's page and zoom into the settings.
    pub(crate) fn remember_doc_state(&self, cx: &mut App) {
        let Some(doc) = &self.doc else {
            return;
        };
        let zoom = match self.zoom_mode {
            ZoomMode::FitWidth => SavedZoom::FitWidth,
            ZoomMode::FitPage => SavedZoom::FitPage,
            ZoomMode::Custom(z) => SavedZoom::Percent(z),
        };
        cx.global_mut::<Settings>().docs.insert(
            doc.path.clone(),
            DocState {
                page: self.current_page,
                zoom,
            },
        );
    }

    /// Saves the settings shortly, coalescing bursts of changes into one write.
    pub(crate) fn save_soon(&mut self, cx: &mut Context<Self>) {
        self.remember_doc_state(cx);
        let settings = cx.global_mut::<Settings>();
        settings.sidebar_open = self.sidebar_open;
        settings.sidebar_width = self.sidebar_width;
        self._save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(700))
                .await;
            _ = this.update(cx, |_, cx| save_now(cx));
        }));
    }
}
