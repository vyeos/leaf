//! Rust PDF: a calm, fast PDF reader.
//!
//! - [`pdf`]: PDFium access (opening, rendering, text, background worker)
//! - [`viewer`]: viewer state and behaviour
//! - [`ui`]: drawing the window, plus design tokens
//! - [`settings`]: state remembered between runs
//! - [`assets`]: embedded icons

mod assets;
mod pdf;
mod settings;
mod ui;
mod viewer;

use gpui_kit::*;
use viewer::PdfViewer;

fn main() {
    application()
        .with_assets(assets::AppAssets)
        .run(|cx| {
            init(cx);
            ui::theme::apply(cx);

            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Rust PDF".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1280.0), px(860.0)),
                    cx,
                ))),
                window_min_size: Some(size(px(640.0), px(420.0))),
                ..Default::default()
            };

            open_window(options, cx, |window, cx| cx.new(|cx| PdfViewer::new(window, cx)))
                .expect("Failed to open the main window");
        });
}
