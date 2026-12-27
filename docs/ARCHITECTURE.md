# Architecture

How Leaf is built, and what keeps it fast. Leaf follows the same house
architecture as [Still](https://github.com/vyeos/still/blob/main/docs/ARCHITECTURE.md)
and [Reel](https://github.com/vyeos/reel/blob/main/docs/ARCHITECTURE.md);
this copy describes it as Leaf uses it, with what is specific to a PDF
reader: PDFium, the engine thread around it, and drawing pages in tiles.

| | Leaf |
| --- | --- |
| Engine | PDFium, a C++ library loaded at run time through `pdfium-render` |
| Engine runs on | One thread for everything PDFium does (it isn't thread-safe); searching the text on GPUI's background threads |
| Work per file | Draw what is in view, in tiles, plus thumbnails; read the text once, when the find bar opens |
| What reaches the GPU | BGRA tiles of about 1,024 to 2,047 px a side, at the exact size shown, and one small image per thumbnail |
| UI library | Plain GPUI, the shared widgets |
| Code layout | `pdf/` engine, `viewer/` by concern, `ui/` by region |

## Stack

- **Rust 2024 edition, GPUI `0.3.0`** from crates.io, with `gpui_platform` to
  open windows on each system, and no component
  library. The pieces a kit would give are the house's own: buttons, menus,
  dialogs, the text input and the rest in `src/family/`, shared with Still and
  Reel; the scroll bars, which only Leaf needs, in `src/ui/`.
- **Small, chosen dependencies:** `anyhow` for errors, `flume` for the
  "Open with" channel, `image` for the frames GPUI uploads, `pdfium-render`
  for finding PDFium and its raw functions, `same-file` so that Save a copy never
  writes over the open file, `rfd` for the native open and save dialogs (with
  `raw-window-handle` to parent them to the window, and to tell Windows whether
  its frame is dark or light), and
  `unicode-segmentation` for the text input's cursor movement. Printing uses
  `windows`, `objc2-pdf-kit` or `ashpd`, each on its own system: bindings only,
  nothing to install for a build.
- **PDFium sits behind one module** (`src/pdf/`) with a small API: open a
  document, say what a window wants to show (a `Plan`), ask for something else
  (text, outline, properties). No raw PDFium handle leaves it.

## Code layout

```text
Cargo.toml        version, dependencies, the release profile
build.rs          renders the logo SVGs into the app icon (see RELEASE.md)
src/
  main.rs         opening windows, fonts, key bindings, "Open with" events
  pdf/            the engine: no UI, everything that talks to PDFium
    engine.rs       the thread that owns PDFium and the open documents
    schedule.rs     what it does next: plans, priorities, nothing twice
    library.rs      finding and loading PDFium
    document.rs     opening a file, page sizes, loaded pages, properties
    render.rs       part of a page to BGRA images, with the reading tones applied
    tiles.rs        how pages are cut into tiles
    links.rs        links on a page, and which are safe to follow
    copy_pages.rs   a PDF of some pages (what Linux prints)
    strips.rs       pages in strips of pixels (what Windows prints)
    text.rs         characters and where they are, page text, the outline
    search.rs       the text read so far, and finding words in it
    wake.rs         the engine's wake-up signal
    fixtures.rs     small PDFs made for the tests
  clipboard.rs    copying a picture (text goes through GPUI's clipboard)
  print/          printing, by each system's own way; knows neither PDFium nor the viewer
    mod.rs          what to print and how it goes
    paper.rs        where a page goes on the paper (Windows)
    windows.rs, macos.rs, linux.rs
  viewer/         state and behaviour, each file adding methods to the view
    mod.rs          the state struct and its types
    chrome.rs       full screen: the controls fading, pointer moves and releases
    keys.rs         actions, key bindings, the shortcut list for Settings, the page field
    document.rs     opening, passwords, errors, properties
    save_copy.rs    save a copy
    printing.rs     from Print to the system's dialog and back
    rendering.rs    the plan for each frame: what to draw, what to keep
    images.rs       images that are only kept on the GPU
    layout.rs       where every page and thumbnail sits; what surrounds the pages (`Frame`)
    navigation.rs   pages, scrolling, the sidebar
    context_menu.rs the menu a right click on the pages opens
    history.rs      back and forward after a jump
    links.rs        the link under the pointer, and following it
    zoom.rs         zoom modes and steps, zooming at the pointer
    search.rs       the find bar's behaviour
    selection.rs    text selection and copying
    area.rs         copying part of a page as a picture
    persistence.rs  saving remembered state, debounced, and at the end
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
    print_dialog.rs Leaf's own print dialog, for Linux desktops without one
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
- **Split before a file passes about 600 lines.** `family/input.rs` (700 lines)
  is the exception: it is GPUI's own example in one piece, kept close to the
  original so fixes upstream are easy to bring over.
- **Key bindings use GPUI actions and key contexts** (`viewer/keys.rs`),
  not raw key handlers. Four contexts:
  - `Viewer` on the window root: Ctrl / Cmd shortcuts and function keys.
  - `Reader` on the focused reading area (the pages, or the empty state):
    plain keys such as the arrows, Space and `?`. The text boxes are outside
    it, so typing in them is never taken for a shortcut.
  - `Dialog` replaces `Viewer` while a dialog is open, with only Esc bound.
  - `Settings` does while Settings is open, with Esc, `?` and `Ctrl ,`: the
    document behind it doesn't move.

  The text input has its own `TextInput` context (`family/input.rs`), which sits
  deeper and so wins for keys it binds, such as Ctrl C.

## PDFium and the engine thread

**Loading.** PDFium is a shared library shipped next to the binary, loaded
once on first use (`pdf/library.rs`). It is looked for relative to the
executable, never the working folder:

1. `LEAF_PDFIUM_DIR`, if set (CI uses this);
2. the executable's folder and up to three above it (covers `cargo run`, where
   the library sits in the project folder);
3. `../Frameworks` and `../Resources` inside a macOS `.app`;
4. `../lib` and `../lib/leaf` for a Linux install;
5. the current folder, then a system-wide copy.

**One thread, no lock.** PDFium isn't thread-safe, so one thread
(`leaf-engine`, shared by all windows) owns it and every open `Document`. The
UI never waits for it. A `DocRef` stands for an open document elsewhere;
dropping it closes the document.

**A plan instead of a queue.** Each frame, `plan_images`
(`viewer/rendering.rs`) makes a `Plan` of what the window wants: tiles on
screen, small previews, characters, thumbnails, tiles ahead. It *replaces* the
last plan, so a fast scroll leaves nothing stale behind. What is being drawn or
waits to be collected is left out, so nothing is drawn twice.

**Order of work** (`State::next` in `pdf/schedule.rs`): `ask` (opening, copying
text, properties), closing, tiles on screen, characters and previews, the
outline, then reading text for search in turns with thumbnails and tiles ahead.
When pages have been taking over 40 ms, a page's preview goes before its tiles
and tiles are drawn one at a time, so there is something to see sooner. Previews
of the pages to come go before tiles only while the reader is scrolling
(`Plan::scrolling`): they keep a fast scroll from showing blank pages, but after
a jump each would keep the page on screen waiting.

**Drawing can stop.** Pages are drawn with PDFium's progressive functions. The
engine is poked through an `AtomicBool` when something urgent comes or the
drawing is no longer wanted; PDFium looks at it every few hundred objects. The
urgent work runs in the pause, and the drawing goes on or is dropped. So code
run in a pause must not disturb the page being drawn (`Document::drawing`).

**Results** belong to the plan's `epoch`, which goes up with another document or
tone; older ones are dropped. The window is woken through its `WakeSignal` and
collects all that is ready at once.

**Memory.** PDFium keeps every object it has read until the document closes, so
going through a file of scans once kept all of it in memory. `Document::shed`
opens the document afresh over the same open file and closes the old one: while
reading text, each time 32 MB were read, and when idle, after 8 MB. It takes a few
milliseconds. A file written over since it was opened keeps the old one.

**Opening** starts in `main.rs` before GPUI does, as setting up the GPU takes a
few hundred milliseconds (`Opening::start`). Page sizes come from the page tree
(`FPDF_GetPageSizeByIndexF`), which doesn't load the pages.

## Performance rules

The house rules, as Leaf keeps them:

1. **Nothing slow on the UI thread.** No PDFium call, no search, no file
   access beyond the theme and settings at the start.
2. **Hand GPUI what it uploads.** PDFium draws BGRA into a buffer that is
   reused, and the tiles are cut from it with the reading tone applied as they
   are copied.
3. **Never draw or upload much more than is on screen.** Tiles are drawn at
   exactly the size shown, so one image pixel is one screen pixel at any zoom,
   and at 400% only the part in view exists.
4. **Show something at once.** A page shows its tiles from before a zoom,
   scaled, over its thumbnail, until the sharp ones are there. Previews of the
   next `PREVIEWS_AHEAD` (3) pages are drawn early, for pages too slow to keep up
   with scrolling. During Ctrl + wheel zoom nothing new is asked for until it has
   been still for 150 ms.
5. **Drop stale work instead of waiting for it**: plans, epochs, and tasks
   (search, zoom settle, saving, on-screen messages) stored in fields and
   replaced, which cancels the old one.
6. **What is wanted is kept.** The same plan decides what is drawn and what may
   go (`evict_tiles`), so nothing is drawn, evicted and drawn again.
7. **Free images through `free_images`, nowhere else.** GPUI frees a texture
   only in `cx.drop_image`, and while a window is being updated that skips the
   window itself unless it is passed in. So images go to `trash`, which `render`
   empties with the window at hand.
8. **Keep pixels once, and hold the textures.** GPUI keeps an image's pixels in
   memory after uploading them. `GpuImage` swaps the image for an empty one with
   the same id after the first paint. GPUI also frees the texture of an image a
   frame does without, so every frame holds all the images there are, shown or
   not, the parked tabs' too (`hold_images`). An image kept anywhere new has to
   be in `images_to_hold`. If a texture is gone, as when the GPU is reset,
   `paint` says so and `images_lost` draws everything again.
9. **Tiles are at least 1,024 px a side** where the page is. GPUI packs images
   of up to 512 px together in textures it only frees whole; larger ones each
   have their own, freed at once.
10. **Coalesce wake-ups**: the engine's one-shot signal, and settings writes
    debounced by 700 ms (and written at once when a window closes or Leaf quits).
11. **Bound memory, and write the bound down:**
    - Tiles: `TILE_BYTES` (96 MB), or what is on screen if that is more. Looking
      ahead, 1.5 views the way the reader goes and 0.5 back, stays within it.
    - Thumbnails: those wanted and `SPARE_THUMBS` (4) more.
    - Characters: the pages wanted and `SPARE_CHARS` (6) more.
    - The text for search: about 5 KB a page, from when the find bar opens until
      the tab closes.
    - PDFium: `LOADED_PAGES` (4) a document, and none after 2 s of rest. A page
      drawn for the sidebar is the first to go. What it keeps of the file is
      let go as above.
    - Tabs in the background: `PARKED_THUMBS` (6) thumbnails either side, and for
      the last `PARKED_SHARP` (2) the tiles they had on screen.
    - On Windows, tiles without color take a byte a pixel on the graphics card
      instead of the four they are counted as (`patches/README.md`).
    - Sending images to the graphics card, on Windows: 32 MB, and nothing once
      no frame was drawn for a second (`patches/README.md`).
12. **Only build what is visible.** The page area places just the pages near
    the viewport, from a layout kept until something it depends on changes
    (`viewer/layout.rs`). The thumbnails and the outline do the same.

## Search

Opening the find bar has the engine read the text of every page into a
`TextIndex`, from the current page on. Each key press searches what is there on a
background thread, then the rest as it comes ("3 of 120+"). Results are ranges of
characters. Where they are on the page is worked out from the characters of the
pages on screen, so `page_text` and `page_words` must keep one entry for each of
PDFium's characters. Tests compare the results with PDFium's own search.

## Copying an area

Ctrl Shift C arms `AreaPick` (`viewer/area.rs`), and the next drag on a page draws
a box instead of selecting text. The box is kept in parts of the page, like a
selection, so zooming or scrolling meanwhile doesn't move it. `area_pixels` in
`pdf/render.rs` draws what is in it afresh: 216 pixels to the inch, or as many as
the screen shows when zoomed in past that, 24 million at most, and in the light
tone whatever the reading tone. It goes through `ask_later`, since PDFium can't
draw a page twice at once, and only that area is ever in memory.

## Links and history

A page's links come with its characters (`Done::Chars`). They are the document's
own link annotations, and web addresses PDFium finds in the text where there is
no annotation. `web_address` in `pdf/links.rs` lets only `http`, `https` and
`mailto` through; actions that start a program, open another file or run a
script are not links to Leaf. The pointer's link is looked for when the pointer
or the pages move, and followed when the button is let go where it was pressed.

A jump is anything that skips pages: a link, the outline, a thumbnail, the page
box, Home and End, a find result. `jumping` in `viewer/history.rs` remembers
the place left, as a page and how far down it, so it holds at any zoom. New
ways to jump go through it, or `go_to_page`. Going from one find result to the
next is one jump.

## Printing

`viewer/printing.rs` opens the file a second time, checks that the document allows
printing, and hands over to `print/`. The window can close meanwhile; Leaf stays
until the pages are handed over.

- **Windows:** `PrintDlgExW` and the drawing are on a thread of their own. The
  engine draws a page in strips of 512 rows at up to 600 dpi, between drawing for
  the screen (`ask_later`), and `StretchDIBits` puts them on the paper. Strips
  without ink are skipped, and gray ones take a byte a pixel. PDFium can draw on
  a printer itself, but the engine would then wait for the driver.
- **macOS:** PDFKit's print operation on the file, as a sheet. It must start on
  the main thread and outside of any update of the view, as AppKit calls back.
- **Linux:** the print portal shows the desktop's dialog and takes a PDF. The
  pages chosen are the app's to pick out: PDFium writes a PDF of just those, in
  a file only the reader can read. Without the portal, `ui/print_dialog.rs` asks
  the same and `lp` prints.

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
| Page images, thumbnails, characters | A `Plan` to the engine thread, made anew each frame |
| Those results back | The one-shot `WakeSignal`, awaited in `cx.spawn_in`, then `WindowEngine::collect` |
| Anything else from PDFium | `engine().ask(...)` or `ask_later`, and await the `Reply` |
| Printing | A thread of its own (Windows), AppKit's (macOS) or the portal's process (Linux); how it goes comes back over a `flume` channel |
| Searching text, copying files, writing settings | `cx.background_executor().spawn(...)` |
| Timers and debouncing | `cx.background_executor().timer(...)` in a task stored on the view |
| "Open with" before the window exists (macOS) | An unbounded `flume` channel drained by `cx.spawn` |
| A tab dragged to another window | The source window keeps the mouse while the button is down; its root's `on_mouse_up_out` finds the Leaf window under the pointer (or opens one) and reopens the file there |
| Reordering tabs while dragging | Each tab's `on_drag_move` moves the dragged tab into its place once the pointer passes its middle |
| One Leaf at a time | `family/instance.rs`: a lock file in the settings folder; a later launch sends its paths to the first Leaf over localhost and exits |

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
- `look.rs`: every color, the corners, the fonts and the text size, worked out
  from that file. Drawing code reads them from a thread-local on every call (through `theme.rs`), so a change is a `set` plus
  a redraw.
- `kit.rs`: the widgets: title bar, dock, buttons, menus, dialogs, tooltips,
  messages, the empty and error screens.
- `focus.rs`: which part of the window has the keys: Tab between the controls,
  dialogs that keep them (`focus::keep`), and the content getting them back.
  GPUI 0.2 has no support for screen readers; 0.3, which Leaf uses, does.
- `menu.rs`: the right-click menu. An app passes rows to `menu::show`;
  `kit::window_root` draws it, and it swallows every key while it is open.
- `icons/` and `icons.rs`: the icons, and the list that puts them in the binary.
- `input.rs`: the text input (GPUI's example, ported).
- `fonts.rs`: the list of installed fonts behind Settings' font rows.
- `panel.rs`: the Settings window (Look, Shortcuts, Updates) and the title
  bar's update button. It owns the theme and looks at the file's timestamp on
  a timer, so a change made by hand or in another app shows within two seconds.
- `update.rs`: release checks, downloads and installs (see RELEASE.md).
  Downloads go to a folder only the user can get into (`~/.cache/vyeos`,
  `~/Library/Caches/vyeos`, `%LOCALAPPDATA%\vyeos`), are checked again as
  they are installed, and are replaced all together or not at all.
- `quit.rs`: asks every window before the app quits or restarts into an
  update. A window with something to lose registers `quit::guard`.
- `instance.rs`: one running app. The first takes `instance.lock` and listens
  on a localhost port named in `instance.txt` (with a token); a later launch
  forwards its files there and exits. The version an update starts comes with
  `--after-update` and waits for the old one to be gone.

There is one `Settings` entity for the whole app (`Settings::shared`) and every
window subscribes to it, so a second window doesn't start its own update checks.

## Platform pieces

- `#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]`
  in `main.rs`: release builds open no console. That also hides `eprintln!`,
  so debug with a dev build.
- `platform.rs`: the app id `leaf` (it must match the Linux `.desktop`
  file), the macOS menu with Quit, the Dock icon from `build.rs`'s PNG for a
  bare binary, and `file_url_to_path` for "Open with" events.
- `main.rs`: open the files passed as arguments, one tab each, in the first
  window; queue macOS `on_open_urls` events and forwarded launches until a window exists, then open
  them as a tab in the frontmost Leaf window (a new window if none is open);
  quit when the last window closes. `open_window` is also what Ctrl N and a
  tab dragged out of the window use. GPUI opens windows a moment after they are
  asked for, so `WindowsToCome` keeps Leaf running when the last tab of the last
  window is dragged out.
- `assets.rs`: icons and fonts with `include_bytes!` behind GPUI's
  `AssetSource`.
- `settings.rs`: a small line-based `state.txt` in the per-user settings
  folder, with no extra dependencies. It is loaded once in `main.rs` into a
  GPUI global that every window reads and writes, so two windows never save
  over each other's recent files.
- **File dialogs** (Open in `viewer/document.rs`, Save a copy in
  `viewer/save_copy.rs`) use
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

The same as Still and Reel. With `panic = "abort"`, a panic on the engine
thread ends the app rather than leaving it without pages.

## Testing

- **Unit tests for everything without a window:** what the engine does first,
  and drawing, text, search and opening through PDFium, with PDFs made by
  `pdf/fixtures.rs` (these need the library, see `LEAF_PDFIUM_DIR`),
  the page layout, back and forward, saving a copy, the pages typed for printing, what the islands and the bar cover, how tabs shrink,
  settings round trips, file URLs,
  the scroll bar geometry, the password mask's offsets, and the icon rules.
- Printing is tested up to the printer: strips drawn into a bitmap and a
  document through "Microsoft Print to PDF" where there is one (Windows), a
  document printed to a file (macOS, `tests/print_macos.rs`, a program of its
  own because AppKit prints on the main thread only), and the PDF of the
  chosen pages (all).
- CI runs `cargo build --locked` and `cargo test --locked` on Windows,
  Linux and macOS for every push and pull request, with PDFium downloaded
  for the tests (see [RELEASE.md](RELEASE.md)).
- What the tests can't cover (selection, find, zooming, the sidebar, full
  screen, dialogs) gets tried in the app before a release.
