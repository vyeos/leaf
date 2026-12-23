//! Leaf: a calm, fast PDF reader.
//!
//! - [`pdf`]: the engine thread, the only one that uses PDFium (opening, drawing, text)
//! - [`print`]: printing, by each system's own way
//! - [`viewer`]: viewer state and behaviour
//! - [`ui`]: drawing the window, plus the shared widgets
//! - [`theme`]: the shared look, the tints over the pages, and sizes
//! - [`settings`]: state remembered between runs
//! - [`family`]: what Leaf shares with Still and Reel: the look, the widgets, Settings, updates
//! - [`assets`]: embedded icons and fonts
//! - [`platform`]: app id, macOS menu bar and Dock icon, "Open with"

// Release builds on Windows are GUI apps, so opening Leaf (or a PDF with it)
// doesn't also open a terminal window. Debug builds keep the console for logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod assets;
#[allow(dead_code)] // The same in every app, and not every app uses all of it.
mod family;
mod instance;
mod pdf;
mod platform;
mod print;
mod settings;
mod theme;
mod ui;
mod viewer;

use gpui::{
    App, AppContext, Bounds, Global, Pixels, Point, QuitMode, Task, TitlebarOptions, WindowBounds,
    WindowDecorations, WindowHandle, WindowOptions, point, px, size,
};

use std::path::PathBuf;

use crate::assets::Assets;
use crate::viewer::{Opening, PdfViewer};

/// Leaf as the shared code ([`family`]) knows it.
pub static APP: family::AppInfo =
    family::AppInfo { name: "Leaf", slug: "leaf", repo: "vyeos/leaf", accent: theme::ACCENT };

fn main() {
    // The files given on the command line (`leaf a.pdf b.pdf`, or a desktop
    // "Open with"), absolute, as the running Leaf may have another folder.
    let from_args: Vec<PathBuf> =
        std::env::args_os().skip(1).map(|arg| std::path::absolute(&arg).unwrap_or_else(|_| arg.into())).collect();

    // If Leaf already runs, it opens them, as tabs in its front window.
    let (open_tx, open_rx) = flume::unbounded::<instance::Request>();
    match instance::claim(&from_args) {
        instance::Instance::Forwarded => return,
        instance::Instance::Primary(requests) => {
            let open_tx = open_tx.clone();
            std::thread::spawn(move || {
                for request in requests.iter() {
                    if open_tx.send(request).is_err() {
                        break;
                    }
                }
            });
        }
        instance::Instance::Alone => {}
    }

    // Starting the GPU takes a while: the engine opens the files meanwhile.
    let mut from_args = from_args.into_iter().map(|path| Opening::start(path, None)).collect::<Vec<_>>().into_iter();

    // Leaf says itself when to quit: see `quit_without_windows`.
    let app = gpui_platform::application().with_assets(Assets).with_quit_mode(QuitMode::Explicit);

    // On macOS, "Open with Leaf" and double-clicking a PDF arrive as an
    // event rather than as a command-line argument. Queue the files until the
    // window is there to open them.
    app.on_open_urls(move |urls| {
        let paths: Vec<PathBuf> = urls.iter().filter_map(|url| platform::file_url_to_path(url)).collect();
        if !paths.is_empty() {
            let _ = open_tx.send(paths);
        }
    });

    app.run(move |cx: &mut App| {
        if let Err(err) =
            cx.text_system().add_fonts(assets::FONTS.iter().map(|bytes| std::borrow::Cow::Borrowed(*bytes)).collect())
        {
            eprintln!("leaf: could not load the bundled fonts: {err}");
        }
        cx.set_global(settings::Settings::load());
        family::bind_keys(cx);
        viewer::keys::bind_keys(cx);
        platform::init(cx);
        viewer::persistence::save_when_closing(cx);
        cx.set_global(WindowsToCome(0));
        cx.on_window_closed(|cx, _| quit_without_windows(cx)).detach();

        cx.spawn(async move |cx| {
            // The command line's files, one tab each.
            let Some(window) = cx.update(|cx| open_window(None, from_args.next(), cx)).await else {
                eprintln!("leaf: failed to open the main window");
                return;
            };
            for opening in from_args {
                _ = window.update(cx, |viewer, window, cx| viewer.wait_for(opening, window, cx));
            }

            // Files from a later launch or the system: tabs in the frontmost
            // Leaf window. A launch with no files, or no window to take them,
            // gets a new window.
            while let Ok(paths) = open_rx.recv_async().await {
                let front = cx.update(|cx| {
                    let windows = cx.window_stack().unwrap_or_else(|| cx.windows());
                    windows.into_iter().find_map(|w| w.downcast::<PdfViewer>())
                });
                let mut paths = paths.into_iter();
                let window = match front {
                    Some(window) if paths.len() > 0 => window,
                    _ => {
                        let first = paths.next().map(|path| Opening::start(path, None));
                        let Some(window) = cx.update(|cx| open_window(None, first, cx)).await else { continue };
                        window
                    }
                };
                _ = window.update(cx, |viewer, window, cx| {
                    for path in paths {
                        viewer.open_path(path, None, window, cx);
                    }
                    window.activate_window();
                });
                cx.update(|cx| cx.activate(true));
            }
        })
        .detach();
    });
}

/// Windows asked for and not there yet: GPUI opens them a moment later. The
/// last tab of the last window, dragged out, closes one before the next opens.
struct WindowsToCome(usize);

impl Global for WindowsToCome {}

/// Keeps Leaf running without a window, until [`window_came`].
pub fn window_to_come(cx: &mut App) {
    cx.global_mut::<WindowsToCome>().0 += 1;
}

/// The window is there, or never will be.
pub fn window_came(cx: &mut App) {
    cx.global_mut::<WindowsToCome>().0 -= 1;
    quit_without_windows(cx);
}

/// Closing the last window quits, on macOS too.
fn quit_without_windows(cx: &mut App) {
    if cx.windows().is_empty() && cx.global::<WindowsToCome>().0 == 0 {
        cx.quit();
    }
}

/// Opens a Leaf window, centered or with its top-left corner at `origin`
/// (in screen coordinates), showing `initial` or the welcome page.
pub fn open_window(
    origin: Option<Point<Pixels>>,
    initial: Option<Opening>,
    cx: &mut App,
) -> Task<Option<WindowHandle<PdfViewer>>> {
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
            traffic_light_position: Some(point(px(14.), px(14.))),
        }),
        window_min_size: Some(size(px(640.), px(420.))),
        app_id: Some(platform::APP_ID.into()),
        // Linux: let the window manager draw the frame where it can; the
        // title bar falls back to its own buttons where it can't.
        window_decorations: Some(WindowDecorations::Server),
        ..Default::default()
    };
    window_to_come(cx);
    let window = cx.open_window(options, |window, cx| cx.new(|cx| PdfViewer::new(initial, window, cx)));
    cx.spawn(async move |cx| {
        let window = window.await;
        cx.update(|cx| {
            window_came(cx);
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
        })
    })
}
