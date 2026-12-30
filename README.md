<p align="center"><img src="assets/brand/logo.svg" width="96" alt="Leaf logo"></p>

# Leaf

A calm, fast PDF reader for the desktop, written in Rust with GPUI and PDFium.
Runs on Windows, macOS and Linux.

<p align="center">
  <img src="docs/screenshots/reading.png" alt="Leaf with a booklet about gardening open: page thumbnails in the sidebar, the current one on a card with its number in gold, and the controls on small islands over the page" width="900">
</p>

## Features

| Feature | Details |
| --- | --- |
| Open | Native file picker, drag and drop, `leaf file.pdf` |
| Pick up again | With nothing open, your last eight files by their covers, each with the page you were on. A right click shows one in its folder or takes it off the list |
| Tabs | Each file opens in a tab, as in a browser: opening a PDF while Leaf runs adds a tab to its front window (Ctrl T opens an empty one with the recent files, Ctrl Tab switches, Ctrl W closes). Drag a tab along the row to reorder it, onto another Leaf window to move it there, or out of the window to give it its own. Ctrl N opens a new window |
| Navigation | Page box (Ctrl G), previous/next, Home/End, and a sidebar with thumbnails or the outline, which follows where you are. The scroll bar says the page while you drag it. Back and forward after any jump (Alt Left / Alt Right, or the mouse's side buttons) |
| Links | Links in the document and web addresses in its text; the corner shows where one leads. Web and mail links open in your browser and mail app; links that would start a program or open a file do nothing |
| Zoom | Ctrl = / Ctrl - to zoom, fit page (Ctrl 0), actual size (Ctrl 1), fit width (Ctrl 2), presets, Ctrl + wheel at the pointer |
| Find | Ctrl F find bar with result count, match case, highlights, per-page counts beside the thumbnails, and marks on the scroll bar where the results are (can be turned off in Settings) |
| Text | Drag, double-click and triple-click selection; copy selection or page text |
| Copy as image | `Ctrl Shift C`, then drag a box around a diagram, a table or an equation: it is copied as a sharp image, in the document's own colors, to paste anywhere |
| Right click | Copy the selection, the page's text, an area as an image or a link; back and forward; zoom; print |
| Print | Ctrl P, with the system's own dialog: printer, pages and copies, and on Windows and macOS a preview. On Linux desktops without one, Leaf shows a small one of its own and prints through CUPS |
| Reading | Continuous, single-page and two-page views; light, dark and sepia page tones, chosen by picture; full screen with `F` or `F11` (`Esc` leaves it) |
| Properties | The file, its page size, and what the document says about itself |
| Shortcuts | Press `?` in the app for the full list |
| Look | Dark or light, the accent, the fonts, the text size, the corners, and the controls as floating islands or one bar (`Ctrl ,`). One [theme file](src/family/README.md#the-theme-file) holds it all, with any other color |
| Updates | Looks for a new release when it starts and every six hours, downloads it in the background, and installs it when you click **Update** in the title bar. Can be turned off in Settings |

On macOS, Ctrl is Cmd throughout. First/last page is
Cmd Up / Cmd Down, back and forward are Cmd [ and Cmd ], and Cmd Q quits.

| Find, outline and dark pages | Welcome page |
| --- | --- |
| <img src="docs/screenshots/find-dark.png" alt="The find bar over dark pages, with matches highlighted and marked on the scroll bar, and the document outline in the sidebar, the current section marked" width="440"> | <img src="docs/screenshots/welcome.png" alt="The welcome page: recent files as cards with their covers and the page each was left at, and the Open file button" width="440"> |

| Page layout and reading tone | Light |
| --- | --- |
| <img src="docs/screenshots/view-sepia.png" alt="The view menu over sepia pages: three page layouts and three reading tones, each as a small picture" width="440"> | <img src="docs/screenshots/light.png" alt="Leaf with a light theme: a two-page spread and its thumbnails" width="440"> |

Soft panels without lines, controls on small islands over the pages, and gold
only for what is on and where you are. The pages keep their reading tone,
whatever the window's colors. See [docs/DESIGN.md](docs/DESIGN.md).

Leaf belongs to a small family of apps with one look:
[Still](https://github.com/vyeos/still) for images and
[Reel](https://github.com/vyeos/reel) for video.

## Install

Download the installer for your system from the
[latest release](https://github.com/vyeos/leaf/releases/latest):

| System | Download | |
| --- | --- | --- |
| Windows (x64) | [leaf-windows-x64-setup.exe](https://github.com/vyeos/leaf/releases/latest/download/leaf-windows-x64-setup.exe) | Run it. No admin rights needed. |
| macOS (Apple Silicon and Intel) | [leaf-macos.dmg](https://github.com/vyeos/leaf/releases/latest/download/leaf-macos.dmg) | Open it and drag Leaf to Applications. |
| Ubuntu, Debian, Mint, Pop!_OS | [leaf-linux-x64.deb](https://github.com/vyeos/leaf/releases/latest/download/leaf-linux-x64.deb) | `sudo apt install ./leaf-linux-x64.deb` |
| Fedora, openSUSE | [leaf-linux-x64.rpm](https://github.com/vyeos/leaf/releases/latest/download/leaf-linux-x64.rpm) | `sudo dnf install ./leaf-linux-x64.rpm` |

Leaf then shows up in the Start menu, Launchpad or your app menu and in
**Open with** for PDFs; on Windows and Linux, `leaf file.pdf` (or several
files, one tab each) also works in a new terminal. Uninstall it like any other app (on Windows, Settings → Apps).

The macOS app isn't notarized by Apple, so the first time, macOS refuses to
open it: open **System Settings → Privacy & Security** and click **Open
Anyway** next to Leaf.

**Or install from a terminal.** These download the latest release and install
it for your user, and on macOS also skip the Gatekeeper prompt and put `leaf`
on your PATH. Run the same command again to update.

```powershell
irm https://raw.githubusercontent.com/vyeos/leaf/main/scripts/install.ps1 | iex
```

```sh
curl -fsSL https://raw.githubusercontent.com/vyeos/leaf/main/scripts/install.sh | sh
```

To uninstall from a terminal, add `-Uninstall` (Windows) or `--uninstall`:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/vyeos/leaf/main/scripts/install.ps1))) -Uninstall
```

```sh
curl -fsSL https://raw.githubusercontent.com/vyeos/leaf/main/scripts/install.sh | sh -s -- --uninstall
```

On ARM Windows or Linux, or any other distribution, there's also a portable
build on the release page, or you can [build from source](BUILDING.md).

## Where settings are kept

Recent files, each document's page and zoom, the sidebar and your reading
preferences (page layout and tone) are kept in a small text file,
`state.txt`:

| System | Folder |
| --- | --- |
| Windows | `%APPDATA%\Leaf` |
| macOS | `~/Library/Application Support/Leaf` |
| Linux | `$XDG_CONFIG_HOME/leaf`, usually `~/.config/leaf` |

## Code layout

```
src/
  main.rs       app start-up: window, fonts, key bindings, "Open with"
  platform.rs   app id, macOS menu bar and Dock icon, Quit
  pdf/          PDFium, on a thread of its own: opening, drawing, text
  viewer/       viewer state and behaviour, one file per concern
                (keys.rs: actions, key bindings, the shortcut list)
  ui/           drawing, one file per window region
  family/       the look, the widgets, the icons, Settings, updates: a folder
                shared with the other apps (see its README)
  theme.rs      the shared look, plus the tints over the pages
  settings.rs   state remembered between runs
  prefs.rs      Leaf's own page in Settings
  assets.rs     icons and fonts compiled into the binary
assets/fonts/   JetBrains Mono, and Barlow Semi Condensed for macOS and Linux (on
                Windows Leaf uses Segoe UI Variable), with their licenses
assets/brand/   logo.svg (full) and logo-small.svg (16–32 px); build.rs turns
                them into the app icon (an .ico embedded on Windows, a PNG
                used on macOS). icon-512.png is the same icon as a PNG, for
                the Linux packages and the macOS app bundle
assets/linux/   leaf.desktop launcher entry
docs/           DESIGN.md, ARCHITECTURE.md, RELEASE.md, and the screenshots
patches/        changes to GPUI's Windows renderer, and why (see its README)
scripts/        install.ps1 and install.sh, the terminal installers;
                macos-bundle.sh, which builds Leaf.app
installer/      the Windows installer (Inno Setup) and Linux packages (nfpm)
.github/        ci.yml, which builds and tests every push on all three systems;
                release.yml, which builds, tests and publishes the installers
```

How Leaf looks is in [docs/DESIGN.md](docs/DESIGN.md), how it's built in
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), and how releases are made in
[docs/RELEASE.md](docs/RELEASE.md). To build Leaf yourself, see
[BUILDING.md](BUILDING.md).

## Licenses

Leaf uses [PDFium](https://pdfium.googlesource.com/pdfium/), which is
licensed under the BSD 3-Clause license, with some bundled third-party code
under their own permissive licenses. The full text ships with Leaf as
`PDFium-LICENSE`, next to the PDFium library. If you share a copy of Leaf
with PDFium alongside it, include that file.
