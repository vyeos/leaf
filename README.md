<p align="center"><img src="assets/brand/logo.svg" width="96" alt="Quire logo"></p>

# Quire

A calm, fast PDF reader for the desktop, written in Rust with GPUI and PDFium.
Runs on Windows, macOS and Linux.

<p align="center">
  <img src="docs/screenshots/reading.png" alt="Quire showing a document, with page thumbnails in the sidebar and the current page outlined in orange" width="900">
</p>

## Features

| Feature | Details |
| --- | --- |
| Open | Native file picker, drag and drop, `quire file.pdf`, recent files on the welcome page |
| Navigation | Page box (Ctrl+G), previous/next, Home/End, thumbnails and outline sidebar |
| Zoom | Fit width, fit page, actual size, presets, Ctrl+wheel and pinch at the cursor |
| Find | Ctrl+F find bar with result count, match case, highlights and thumbnail markers |
| Text | Drag, double-click and triple-click selection; copy selection or page text |
| Reading | Continuous, single-page and two-page views; light, dark and sepia page modes |
| Shortcuts | Press F1 (or ?) in the app for the full list |

On macOS, Ctrl is ⌘ throughout. Full screen is ⌃⌘F, first/last page is ⌘↑/⌘↓,
and ⌘Q quits.

| Find, outline and dark pages | Welcome page |
| --- | --- |
| <img src="docs/screenshots/find-dark.png" alt="The find bar docked above a dark page, with matches highlighted and the document outline in the sidebar" width="440"> | <img src="docs/screenshots/welcome.png" alt="The welcome page with Get Started actions, their shortcuts, and recent files" width="440"> |

The interface follows [Zed](https://zed.dev)'s design system: its One Dark
palette, spacing, type sizes, tab bar and docked search, with Quire's orange
as the accent.

## Install

**Windows** (x64): open PowerShell and run

```powershell
irm https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.ps1 | iex
```

**macOS** (Apple Silicon or Intel) and **Linux** (x86-64): open a terminal and run

```sh
curl -fsSL https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.sh | sh
```

This downloads the latest release and installs it for your user only, with no
admin rights needed. Quire then shows up in the Start menu, Spotlight or your
app menu, and in **Open with** for PDFs, and `quire file.pdf` works in a new
terminal. To update, run the same command again.

You can also download the archive from
[Releases](https://github.com/vyeos/quire/releases) and run Quire straight
from it. The macOS app isn't notarized by Apple, so if you download it with a
browser, macOS refuses to open it at first: right-click Quire.app, choose
**Open**, then **Open** again (on recent macOS: System Settings → Privacy &
Security → **Open Anyway**). The install command above avoids this.

On ARM Windows or Linux, [build from source](BUILDING.md).

To uninstall:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.ps1))) -Uninstall
```

```sh
curl -fsSL https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.sh | sh -s -- --uninstall
```

## Where settings are kept

Recent files and per-document page and zoom are kept
in a small text file, `state.txt`:

| System | Folder |
| --- | --- |
| Windows | `%APPDATA%\Quire` |
| macOS | `~/Library/Application Support/Quire` |
| Linux | `$XDG_CONFIG_HOME/quire`, usually `~/.config/quire` |

## Code layout

```
src/
  main.rs       app start-up
  platform.rs   app icon, macOS menu bar and Quit
  pdf/          PDFium: loading, opening, rendering, text, background render worker
  viewer/       viewer state and behaviour, one file per feature
  ui/           drawing, one file per window region; theme.rs holds the design
                tokens (Zed's One Dark, with an orange accent)
  settings.rs   state remembered between runs
  assets.rs     embedded icons and logo
assets/brand/   logo.svg (full) and logo-small.svg (16–32 px); build.rs turns
                them into the app icon (an .ico embedded on Windows, a PNG
                used on macOS and Linux). icon-512.png is the same icon as a
                PNG, for the macOS app bundle
assets/linux/   quire.desktop launcher entry
docs/           screenshots used in this README
scripts/        install.ps1 and install.sh, which install a release;
                macos-bundle.sh, which builds Quire.app
.github/        release.yml, which builds the Windows, Linux and macOS releases
```

To build Quire yourself, or to publish a release, see [BUILDING.md](BUILDING.md).

## Licenses

Quire uses [PDFium](https://pdfium.googlesource.com/pdfium/), which is
licensed under the BSD 3-Clause license, with some bundled third-party code
under their own permissive licenses. The full text ships with Quire as
`PDFium-LICENSE`, next to the PDFium library. If you share a copy of Quire
with PDFium alongside it, include that file.
