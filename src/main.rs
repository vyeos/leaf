//! Leaf: a calm, fast PDF reader.
//!
//! - [`pdf`]: PDFium access (opening, rendering, text, background worker)
//! - [`viewer`]: viewer state and behaviour
//! - [`ui`]: drawing the window, plus the shared widgets
//! - [`theme`]: colors (from the theme in use), fonts and sizes
//! - [`settings`]: state remembered between runs
//! - [`family`]: what Leaf shares with Still and Reel: themes, updates, the Settings panel
//! - [`assets`]: embedded icons and fonts
//! - [`platform`]: app id, macOS menu bar and Dock icon, "Open with"

// Release builds on Windows are GUI apps, so opening Leaf (or a PDF with it)
// doesn't also open a terminal window. Debug builds keep the console for logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod assets;
mod family;
mod pdf;
mod platform;
mod settings;
mod theme;
mod ui;
mod viewer;

use gpui::{
    App, AppContext, Application, Bounds, Pixels, Point, TitlebarOptions, WindowBounds, WindowDecorations,
    WindowHandle, WindowOptions, point, px, size,
};

use crate::assets::Assets;
use crate::viewer::PdfViewer;

/// Leaf as the shared code ([`family`]) knows it.
pub static APP: family::AppInfo =
    family::AppInfo { name: "Leaf", slug: "leaf", repo: "vyeos/leaf", accent: theme::ACCENT };

fn main() {
    let app = Application::new().with_assets(Assets);

    // On macOS, "Open with Leaf" and double-clicking a PDF arrive as an
    // event rather than as a command-line argument. Queue the files until the
    // window is there to open them.
    let (open_tx, open_rx) = flume::unbounded::<Vec<String>>();
    app.on_open_urls(move |urls| {
        let _ = open_tx.send(urls);
    });

    app.run(move |cx: &mut App| {
        if let Err(err) =
            cx.text_system().add_fonts(assets::FONTS.iter().map(|bytes| std::borrow::Cow::Borrowed(*bytes)).collect())
        {
            eprintln!("leaf: could not load the bundled fonts: {err}");
        }
        cx.set_global(settings::Settings::load());
        ui::input::bind_input_keys(cx);
        viewer::keys::bind_keys(cx);
        platform::init(cx);
        // Closing the last window quits, on macOS too.
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        // Open the files given on the command line (`leaf a.pdf b.pdf`, or a
        // desktop "Open with"), one tab each.
        let mut from_args = std::env::args_os()
            .skip(1)
            .map(|arg| std::path::absolute(&arg).unwrap_or_else(|_| arg.into()));
        let Some(window) = open_window(None, from_args.next().map(|path| (path, None)), cx) else {
            eprintln!("leaf: failed to open the main window");
            cx.quit();
            return;
        };
        for path in from_args {
            _ = window.update(cx, |viewer, window, cx| viewer.open_path(path, None, window, cx));
        }

        cx.spawn(async move |cx| {
            while let Ok(urls) = open_rx.recv_async().await {
                let Some(path) = urls.iter().find_map(|url| platform::file_url_to_path(url)) else {
                    continue;
                };
                // Into the frontmost Leaf window, as a tab; a new window if none is open.
                _ = cx.update(|cx| {
                    let front = cx
                        .window_stack()
                        .unwrap_or_else(|| cx.windows())
                        .into_iter()
                        .find_map(|w| w.downcast::<PdfViewer>());
                    match front {
                        Some(window) => {
                            _ = window.update(cx, |viewer, window, cx| viewer.open_path(path, None, window, cx));
                        }
                        None => {
                            open_window(None, Some((path, None)), cx);
                        }
                    }
                });
            }
        })
        .detach();
    });
}

/// Opens a Leaf window, centered or with its top-left corner at `origin`
/// (in screen coordinates), showing `initial` (a path and its password) or
/// the welcome page.
pub fn open_window(
    origin: Option<Point<Pixels>>,
    initial: Option<(std::path::PathBuf, Option<String>)>,
    cx: &mut App,
) -> Option<WindowHandle<PdfViewer>> {
    let window_size = size(px(1200.), px(720.));
    let bounds = match origin {
        // A torn-out tab: put the window's title bar under the pointer.
        Some(origin) => Bounds::new(origin - point(px(120.), px(16.)), window_size),
        None => Bounds::centered(None, window_size, cx),
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Leaf".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(13.), px(13.))),
        }),
        window_min_size: Some(size(px(640.), px(420.))),
        app_id: Some(platform::APP_ID.into()),
        // Linux: let the window manager draw the frame where it can; the
        // title bar falls back to its own buttons where it can't.
        window_decorations: Some(WindowDecorations::Server),
        ..Default::default()
    };
    let window = cx.open_window(options, |window, cx| cx.new(|cx| PdfViewer::new(initial, window, cx)));
    match window {
        Ok(window) => {
            cx.activate(true);
            Some(window)
        }
        Err(err) => {
            eprintln!("leaf: could not open a window: {err}");
            None
        }
    }
}
