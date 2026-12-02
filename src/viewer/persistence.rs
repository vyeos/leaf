//! Writing remembered state to disk, debounced so scrolling doesn't hit the
//! file system on every frame.

use super::{PdfViewer, ZoomMode};
use crate::settings::{DocState, SavedZoom};
use gpui_kit::*;
use std::time::Duration;

impl PdfViewer {
    /// Copies the open document's page and zoom into the settings.
    pub(crate) fn remember_doc_state(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let zoom = match self.zoom_mode {
            ZoomMode::FitWidth => SavedZoom::FitWidth,
            ZoomMode::FitPage => SavedZoom::FitPage,
            ZoomMode::Custom(z) => SavedZoom::Percent(z),
        };
        self.settings.docs.insert(
            doc.path.clone(),
            DocState {
                page: self.current_page,
                zoom,
            },
        );
    }

    /// Saves the settings shortly, coalescing bursts of changes into one write.
    pub(crate) fn save_soon(&mut self, cx: &mut Context<Self>) {
        self.remember_doc_state();
        self.settings.sidebar_open = self.sidebar_open;
        self.settings.sidebar_width = self.sidebar_width;
        self._save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(700))
                .await;
            _ = this.update(cx, |viewer, _| viewer.settings.save());
        }));
    }
}
