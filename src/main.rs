//! Quire: a calm, fast PDF reader.
//!
//! - [`pdf`]: PDFium access (opening, rendering, text, background worker)
//! - [`viewer`]: viewer state and behaviour
//! - [`ui`]: drawing the window, plus design tokens
//! - [`settings`]: state remembered between runs
//! - [`assets`]: embedded icons
//! - [`platform`]: app icon, macOS menu bar, Quit and "Open with"

// Release builds on Windows are GUI apps, so opening Quire (or a PDF with it)
// doesn't also open a terminal window. Debug builds keep the console for logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod assets;
mod pdf;
mod platform;
mod settings;
mod ui;
mod viewer;

use futures::StreamExt;
use gpui_kit::*;
use viewer::PdfViewer;

fn main() {
    let app = application()
        .with_assets(assets::AppAssets)
        // Quire has one window, so closing it quits on macOS too.
        .with_quit_mode(QuitMode::LastWindowClosed);

    // On macOS, "Open with Quire" and double-clicking a PDF arrive as an
    // event rather than as a command-line argument. Queue the files until the
    // window is there to open them.
    let (open_tx, mut open_rx) = futures::channel::mpsc::unbounded::<Vec<String>>();
    app.on_open_urls(move |urls| {
        let _ = open_tx.unbounded_send(urls);
    });

    app.run(move |cx| {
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

        let (window, viewer) =
            open_window(options, cx, |window, cx| cx.new(|cx| PdfViewer::new(window, cx)))
                .expect("Failed to open the main window");

        cx.spawn(async move |cx| {
            while let Some(urls) = open_rx.next().await {
                let Some(path) = urls.iter().find_map(|url| platform::file_url_to_path(url)) else {
                    continue;
                };
                let _ = window.update(cx, |_, window, cx| {
                    viewer.update(cx, |viewer, cx| viewer.open_path(path, None, window, cx))
                });
            }
        })
        .detach();
    });
}
