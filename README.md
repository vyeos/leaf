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

Download the installer for your system from the
[latest release](https://github.com/vyeos/quire/releases/latest):

| System | Download | |
| --- | --- | --- |
| Windows (x64) | [quire-windows-x64-setup.exe](https://github.com/vyeos/quire/releases/latest/download/quire-windows-x64-setup.exe) | Run it. No admin rights needed. |
| macOS (Apple Silicon and Intel) | [quire-macos.dmg](https://github.com/vyeos/quire/releases/latest/download/quire-macos.dmg) | Open it and drag Quire to Applications. |
| Ubuntu, Debian, Mint, Pop!_OS | [quire-linux-x64.deb](https://github.com/vyeos/quire/releases/latest/download/quire-linux-x64.deb) | `sudo apt install ./quire-linux-x64.deb` |
| Fedora, openSUSE | [quire-linux-x64.rpm](https://github.com/vyeos/quire/releases/latest/download/quire-linux-x64.rpm) | `sudo dnf install ./quire-linux-x64.rpm` |

Quire then shows up in the Start menu, Launchpad or your app menu and in
**Open with** for PDFs; on Windows and Linux, `quire file.pdf` also works in a
new terminal. Uninstall it like any other app (on Windows, Settings → Apps).

The macOS app isn't notarized by Apple, so the first time, macOS refuses to
open it: open **System Settings → Privacy & Security** and click **Open
Anyway** next to Quire.

**Or install from a terminal.** These download the latest release and install
it for your user, and on macOS also skip the Gatekeeper prompt and put `quire`
on your PATH. Run the same command again to update.

```powershell
irm https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.ps1 | iex
```

```sh
curl -fsSL https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.sh | sh
```

To uninstall from a terminal, add `-Uninstall` (Windows) or `--uninstall`:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.ps1))) -Uninstall
```

```sh
curl -fsSL https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.sh | sh -s -- --uninstall
```

On ARM Windows or Linux, or any other distribution, there's also a portable
build on the release page, or you can [build from source](BUILDING.md).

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
scripts/        install.ps1 and install.sh, the terminal installers;
                macos-bundle.sh, which builds Quire.app
installer/      the Windows installer (Inno Setup) and Linux packages (nfpm)
.github/        release.yml, which builds, tests and publishes the installers
```

To build Quire yourself, or to publish a release, see [BUILDING.md](BUILDING.md).

## Licenses

Quire uses [PDFium](https://pdfium.googlesource.com/pdfium/), which is
licensed under the BSD 3-Clause license, with some bundled third-party code
under their own permissive licenses. The full text ships with Quire as
`PDFium-LICENSE`, next to the PDFium library. If you share a copy of Quire
with PDFium alongside it, include that file.
