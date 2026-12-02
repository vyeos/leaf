//! Quire: a calm, fast PDF reader.
//!
//! - [`pdf`]: PDFium access (opening, rendering, text, background worker)
//! - [`viewer`]: viewer state and behaviour
//! - [`ui`]: drawing the window, plus design tokens
//! - [`settings`]: state remembered between runs
//! - [`assets`]: embedded icons
//! - [`platform`]: app icon, macOS menu bar and Quit

mod assets;
mod pdf;
mod platform;
mod settings;
mod ui;
mod viewer;

use gpui_kit::*;
use viewer::PdfViewer;

fn main() {
    application()
        .with_assets(assets::AppAssets)
        // Quire has one window, so closing it quits on macOS too.
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx| {
            init(cx);
            ui::theme::apply(cx);
            platform::init(cx);

            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Quire".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1200.0), px(720.0)),
                    cx,
                ))),
                window_min_size: Some(size(px(640.0), px(420.0))),
                app_id: Some(platform::APP_ID.into()),
                icon: platform::window_icon(),
                ..Default::default()
            };

            open_window(options, cx, |window, cx| cx.new(|cx| PdfViewer::new(window, cx)))
                .expect("Failed to open the main window");
        });
}
