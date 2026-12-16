# Architecture

How Leaf is built, and what keeps it fast. Leaf follows the same house
architecture as [Still](https://github.com/vyeos/still/blob/main/docs/ARCHITECTURE.md)
and [Reel](https://github.com/vyeos/reel/blob/main/docs/ARCHITECTURE.md);
this copy describes it as Leaf uses it, with what is specific to a PDF
reader: PDFium, its render worker, and rendering at fixed zoom levels.

| | Leaf |
| --- | --- |
| Engine | PDFium, a C++ library loaded at run time through `pdfium-render` |
| Engine runs on | One worker thread for page images (PDFium isn't thread-safe); text and search on the UI thread, under the same lock |
| Work per file | Render pages on demand, per zoom level, plus thumbnails |
| What reaches the GPU | One BGRA image per visible page and zoom level, and one per thumbnail |
| UI library | Plain GPUI, the shared widgets |
| Code layout | `pdf/` engine, `viewer/` by concern, `ui/` by region |

## Stack

- **Rust 2024 edition, GPUI `0.2.2`** from crates.io, and no component
  library. The pieces a kit would give are the house's own: buttons, menus,
  dialogs and the rest in `src/family/kit.rs`, shared with Still and Reel; the
  text input and the scroll bars, which only Leaf needs, in `src/ui/`.
- **Small, chosen dependencies:** `anyhow` for errors, `flume` for the
  "Open with" channel, `image` for the frames GPUI uploads, `pdfium-render`
  for PDFium, `rfd` for the native open and save dialogs (with
  `raw-window-handle` to parent them to the window, and to ask Windows for the
  window's material), and
  `unicode-segmentation` for the text input's cursor movement.
- **PDFium sits behind one module** (`src/pdf/`) with a small API: open a
  document, render a page to an image, extract characters and text, search,
  read the outline and properties.

## Code layout

```text
Cargo.toml        version, dependencies, the release profile, patches
build.rs          renders the logo SVGs into the app icon (see RELEASE.md)
src/
  main.rs         opening windows, fonts, key bindings, "Open with" events
  pdf/            the engine: no UI, everything that talks to PDFium
    engine.rs       finding and loading PDFium, opening documents, page sizes, properties
    render.rs       a page to a BGRA image, with the reading tones applied
    text.rs         character boxes, search, page text, the outline
    worker.rs       the render thread, its request list and wake-up signal
  viewer/         state and behaviour, each file adding methods to the view
    mod.rs          the state struct and its types
    chrome.rs       full screen: the controls fading, pointer moves and releases
    keys.rs         actions, key bindings, the shortcut list for Settings, the page field
    document.rs     opening, passwords, errors, save a copy, properties
    rendering.rs    zoom levels, the image caches, what to ask the worker for
    layout.rs       where every page and thumbnail sits; what surrounds the pages (`Frame`)
    navigation.rs   pages, scrolling, the sidebar
    zoom.rs         zoom modes and steps, zooming at the pointer
    search.rs       the find bar's behaviour
    selection.rs    text selection and copying
    persistence.rs  saving remembered state, debounced
    tabs.rs         tabs: switching (parking the others' state), closing, reordering, moving between windows
  ui/             drawing, one file per window region
    mod.rs          `impl Render`, per-frame bookkeeping
    titlebar.rs     the title bar, and what it holds over the pages in full screen
    tabs.rs         the tabs (always shown), live reordering while dragging, the dragged tab
    bars.rs         the controls (pages, zoom, view) and their menus
    sidebar.rs      thumbnails and the outline
    document_view.rs the pages, their highlights and scroll bars
    find_bar.rs     the find bar
    stage.rs        the empty and error states
    overlays.rs     dialogs: properties, password; Settings
    input.rs        the text input (GPUI's example, ported)
    scrollbar.rs    the scroll bars
    text.rs         measuring a line of text and cutting it short
  family/         shared with Still and Reel: the look, the widgets, Settings, updates
  theme.rs        the shared look, plus the tints over the pages and Leaf's sizes
  platform.rs     app id, macOS menu and Dock icon, file URLs to paths
  settings.rs     remembered state: recent files, per-document page and zoom (one global for all windows)
  assets.rs       icons and fonts compiled into the binary
docs/             DESIGN.md, ARCHITECTURE.md, RELEASE.md
```

Rules that keep it navigable:

- **The engine knows nothing about the UI.** `pdf/` takes documents and
  parameters and returns plain data (images, rectangles, strings).
- **Behaviour in `viewer/`, drawing in `ui/`.** Fields are `pub(crate)` so
  `ui/` can read them; only `viewer/` changes them. To add a feature: state on
  the view in `viewer/mod.rs`, behaviour in the `viewer/` file for its
  concern, drawing in the `ui/` file for its region.
- **Split before a file passes about 600 lines.** `ui/input.rs` (700 lines)
  is the exception: it is GPUI's own example in one piece, kept close to the
  original so fixes upstream are easy to bring over.
- **Key bindings use GPUI actions and key contexts** (`viewer/keys.rs`),
  not raw key handlers. Three contexts:
  - `Viewer` on the window root: Ctrl / Cmd shortcuts and function keys.
  - `Reader` on the focused reading area (the pages, or the empty state):
    plain keys such as the arrows, Space and `?`. The text boxes are outside
    it, so typing in them is never taken for a shortcut.
  - `Dialog` replaces `Viewer` while a dialog is open, with only Esc bound.

  The text input has its own `TextInput` context (`ui/input.rs`), which sits
  deeper and so wins for keys it binds, such as Ctrl C.

## PDFium and the render worker

**Loading.** PDFium is a shared library shipped next to the binary, loaded
once on first use (`pdf/engine.rs`). It is looked for relative to the
executable, never the working folder:

1. `LEAF_PDFIUM_DIR`, if set (CI uses this);
2. the executable's folder and up to three above it (covers `cargo run`, where
   the library sits in the project folder);
3. `../Frameworks` and `../Resources` inside a macOS `.app`;
4. `../lib` and `../lib/leaf` for a Linux install;
5. the current folder, then a system-wide copy.

**One lock.** PDFium isn't thread-safe, so every call goes through
`PDFIUM_MUTEX`. The render worker holds it while rendering one page; the UI
thread takes it briefly for text, search and properties.

**One handle per document.** `open_document` returns an `Arc<DocHandle>`,
shared by the tab's `OpenDocument` and the render worker
(`set_document`), so PDFium parses each file once. A `DocHandle` derefs to
the `PdfDocument` and closes it under `PDFIUM_MUTEX` when the last holder
lets go, from whichever thread that is. So never let go of the last handle
while holding the lock (it isn't reentrant): the worker takes its clone
before locking, so it is dropped after the lock is released. When the last
tab closes, `clear_document` has the worker let go of its handle too.

**The worker** (`pdf/worker.rs`) is a named thread with a request list under
a `Mutex` and `Condvar`:

- Each frame, the view works out what it needs (the visible pages at the
  current zoom level, nearest first, and the thumbnails in view) and
  *replaces* the request list with it (`update_requests`). A scroll or a quick
  series of key presses never leaves a queue of stale jobs.
- Every request carries `render_generation`. Opening another document or
  changing the page tone bumps it, and results from an older generation are
  thrown away.
- Finished images wake the UI through a one-shot `WakeSignal`; the view
  collects everything that is ready in one go (`drain_completed`), so a burst
  of pages costs one render.

## Performance rules

The house rules, as Leaf keeps them:

1. **Nothing slow on the UI thread.** Page rendering, the slow part, runs on
   the worker. Text extraction and search run on the UI thread under the
   PDFium lock: they are fast for normal documents, search is debounced by
   160 ms while typing, and characters are extracted once per page and kept
   for the last few pages.
   Moving search onto the worker is the next step if long documents need it.
2. **Hand GPUI what it uploads.** `pdf/render.rs` has PDFium render BGRA
   straight into the buffer the `RenderImage` keeps (`PdfBitmap::from_bytes`),
   with no bitmap of PDFium's own to copy out of, then applies the reading
   tone to those bytes in place, in one pass. A test checks the result
   matches PDFium's own bitmap byte for byte.
3. **Never upload much more than is on screen.** Pages are rendered at a
   fixed set of zoom levels, `ZOOM_BUCKETS` (50% to 400%), choosing the
   smallest one at or above the current zoom, at the window's scale factor,
   and never wider than 3,000 px. Thumbnails are rendered at the sidebar's
   width in device pixels, rounded up to 40 px (`thumb_render_width`), and
   again only when the sidebar grows past that.
4. **Reuse instead of re-rendering.** Small zoom changes show the cached
   image of the nearest level, scaled, while a sharper one is rendered; during
   Ctrl + wheel zoom nothing new is requested until it has been still for
   150 ms.
5. **Drop stale work instead of waiting for it**: the generation number above,
   and tasks (search, zoom settle, saving, on-screen messages) stored in
   fields and replaced, which cancels the old one.
6. **Free replaced images explicitly** with `cx.drop_image` whenever a cache
   entry is replaced or evicted, so the GPU atlas doesn't only grow.
7. **Coalesce wake-ups**: the worker's one-shot signal, and settings writes
   debounced by 700 ms.
8. **Bound memory, and write the bound down.** GPUI keeps every image's
   pixels in memory as well as in the GPU atlas, so each bound counts:
   - Rendered pages: `PAGE_CACHE_BYTES` (192 MB) of them, always keeping the
     current page and `KEEP_NEAR` (2) either side at the current zoom. A page
     at another zoom goes as soon as the sharp one arrives; after that, other
     zoom levels go first, then the pages farthest from the current one.
     Counting bytes, not pages, matters: one page at the 3,000 px cap is
     about 47 MB.
   - Thumbnails: `MAX_CACHED_THUMBS` (80), the nearest the sidebar's scroll
     position and the page being read.
   - Character boxes for selecting text: `MAX_CHAR_PAGES` (8) pages, never
     dropping the one holding the selection.
   - Tabs in the background keep only the page they were left on (and the
     next) and `PARKED_THUMBS` (6) thumbnails either side, and no character
     boxes (`TabState::trim_for_background`). Coming back shows that page at
     once; the rest render again behind the thumbnail.
9. **Look ahead along the reader's path**: two pages either side of the
   visible ones are requested, nearest first. Prefer a lower-quality image to
   a blank: a page shows the nearest cached zoom level, then its thumbnail,
   then skeleton lines, while a sharper render is on its way.
10. **Only build what is visible.** The page area places just the pages near
    the viewport absolutely, from a layout computed once per zoom and view
    mode (`viewer/layout.rs`); the thumbnail list does the same with spacers.

## What surrounds the pages

`Frame` (`viewer/layout.rs`) is everything the page area depends on: the window,
the sidebar, islands or one bar, full screen, the find bar, and whether the
controls wrap. It is made anew for every frame, before the pages are laid out,
from the window and the state rather than from the last frame's layout. So
toggling the sidebar or changing `bars` in the theme file re-fits the pages in
the same frame, around what is at the top of the view.

Everything that floats is a sibling of the reading area, in a box as wide as
the pages, so it stays clear of the sidebar, and typing in the page field or the
find bar never reaches the reading area's keys.

Only layout knows when the controls wrap onto another row. The controls report
their height as they are laid out (`measure_controls` in `ui/bars.rs`), and a
change asks for one more frame.

Pointer moves and releases are watched on the window (`watch_pointer` in
`ui/mod.rs`), not on an element: the islands take the pointer, and a selection
or a scroll bar dragged across one must keep going.

## Threads and messages

| Need | Use |
| --- | --- |
| PDFium, which must stay on one thread at a time | The render worker, plus `PDFIUM_MUTEX` for the UI thread's short calls |
| Results back from the worker | The one-shot `WakeSignal`, awaited in `cx.spawn` |
| Timers and debouncing | `cx.background_executor().timer(...)` in a task stored on the view |
| "Open with" before the window exists (macOS) | An unbounded `flume` channel drained by `cx.spawn` |
| A tab dragged to another window | The source window keeps the mouse while the button is down; its root's `on_mouse_up_out` finds the Leaf window under the pointer (or opens one) and reopens the file there |
| Reordering tabs while dragging | Each tab's `on_drag_move` moves the dragged tab into its place once the pointer passes its middle |
| One Leaf at a time | `instance.rs`: a lock file in the settings folder; a later launch sends its paths to the first Leaf over localhost and exits |

## Shared code: `src/family`

The look, the widgets, Settings and updates are the same in Still, Reel and Leaf.
They live in `src/family/`, a folder copied, not linked, between the three
repositories so each one still builds on its own. Change it in one app and
copy the folder to the other two; nothing in it names the app, which passes
itself in as `family::AppInfo` (`main.rs`).

- `file.rs`: `theme.toml` in the shared folder (`%APPDATA%\vyeos`,
  `~/Library/Application Support/vyeos`, `~/.config/vyeos`): a `[look]`
  section for every app and one per app on top. Settings changes single lines
  and keeps the rest of the file, comments too.
- `look.rs`: every color, the corners, the fonts, the text size and the
  window's material, worked out from that file. Drawing code reads them from a
  thread-local on every call (through `theme.rs`), so a change is a `set` plus
  a redraw.
- `kit.rs`: the widgets: title bar, dock, buttons, menus, dialogs, tooltips,
  messages, the empty and error screens.
- `panel.rs`: the Settings window (Look, Shortcuts, Updates) and the title
  bar's update button. It owns the theme and looks at the file's timestamp on
  a timer, so a change made by hand or in another app shows within two seconds.
- `update.rs`: release checks, downloads and installs (see RELEASE.md).

Leaf makes one `Settings` entity for the whole app (the `SharedFamily` global in
`viewer/mod.rs`) and every window subscribes to it, so a second window doesn't
start its own update checks.

## Platform pieces

- `#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]`
  in `main.rs`: release builds open no console. That also hides `eprintln!`,
  so debug with a dev build.
- `platform.rs`: the app id `leaf` (it must match the Linux `.desktop`
  file), the macOS menu with Quit, the Dock icon from `build.rs`'s PNG for a
  bare binary, and `file_url_to_path` for "Open with" events.
- `instance.rs`: the one running Leaf. The first takes `instance.lock` and
  listens on a localhost port named in `instance.txt` (with a token); a later
  launch forwards its files there and exits, so double-clicking PDFs adds tabs
  instead of windows.
- `main.rs`: open the files passed as arguments, one tab each, in the first
  window; queue macOS `on_open_urls` events and forwarded launches until a window exists, then open
  them as a tab in the frontmost Leaf window (a new window if none is open);
  quit when the last window closes. `open_window` is also what Ctrl N and a
  tab dragged out of the window use.
- `assets.rs`: icons and fonts with `include_bytes!` behind GPUI's
  `AssetSource`.
- `patches/xattr`: `xattr` 0.2.3, pulled in by GPUI, patched for libc's
  removed `ENOATTR` on Linux (see `patches/README.md` for when to drop it).
- `settings.rs`: a small line-based `state.txt` in the per-user settings
  folder, with no extra dependencies. It is loaded once in `main.rs` into a
  GPUI global that every window reads and writes, so two windows never save
  over each other's recent files.
- **File dialogs** (Open and Save a copy, in `viewer/document.rs`) use
  `rfd::AsyncFileDialog` awaited in `cx.spawn_in`, never the blocking
  `rfd::FileDialog`: a blocking dialog spins a nested message loop that
  re-enters the window while the view is mid-update, which aborted the app.
  The dialog is parented to Leaf's window so it can't open behind it. gpui
  0.2 panics when asked for a Windows display handle, which rfd's
  `set_parent` always does, so `DialogParent` answers that one itself and
  passes the window handle through.

## Build profile

```toml
[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
strip = true
panic = "abort"

[profile.dev.package."*"]
opt-level = 2
```

The same as Still and Reel. With `panic = "abort"`, a panic on the render
worker ends the app rather than leaving it without page images.

## Testing

- **Unit tests for everything without a window:** rendering a page through
  PDFium (`pdf/render.rs`, which needs the library, see `LEAF_PDFIUM_DIR`),
  the page layout, what the islands and the bar cover, how tabs shrink,
  settings round trips, file URLs,
  the scroll bar geometry, the password mask's offsets, and the icon rules.
- CI runs `cargo build --locked` and `cargo test --locked --bins` on Windows,
  Linux and macOS for every push and pull request, with PDFium downloaded
  for the tests (see [RELEASE.md](RELEASE.md)).
- What the tests can't cover (selection, find, zooming, the sidebar, full
  screen, dialogs) gets tried in the app before a release.
