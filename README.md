<p align="center"><img src="assets/brand/logo.svg" width="96" alt="Quire logo"></p>

# Quire

A calm, fast PDF reader for the desktop, written in Rust with GPUI and PDFium.
Runs on Windows, macOS and Linux.

## Features

| Feature | Details |
| --- | --- |
| Open | Native file picker, drag and drop, `quire file.pdf`, recent files, reopens where you left off |
| Navigation | Page box (Ctrl+G), previous/next, Home/End, thumbnails and outline sidebar |
| Zoom | Fit width, fit page, actual size, presets, Ctrl+wheel and pinch at the cursor |
| Find | Ctrl+F find bar with result count, match case, highlights and thumbnail markers |
| Text | Drag, double-click and triple-click selection; copy selection or page text |
| Reading | Continuous, single-page and two-page views; light, dark and sepia page modes |
| Shortcuts | Press F1 (or ?) in the app for the full list |

On macOS, Ctrl is ⌘ throughout. Full screen is ⌃⌘F, first/last page is ⌘↑/⌘↓,
and ⌘Q quits.

## Building from source

You need Rust 1.85 or newer (install it from [rustup.rs](https://rustup.rs)),
plus the PDFium library for your system. Quire looks for PDFium next to its
executable, in the folders above it (so a copy in the project folder works
with `cargo run`), and in the folder it was started from. You can also point
it somewhere else with the `QUIRE_PDFIUM_DIR` environment variable.

Prebuilt PDFium comes from
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases).
The commands below download the latest release. If Quire reports that PDFium
failed to load, pick an older release closer to the one `pdfium-render`
(see `Cargo.toml`) was built for.

### Windows

Needs the Visual Studio Build Tools ("Desktop development with C++"). Run in
PowerShell from the project folder:

```powershell
curl.exe -L -o pdfium.tgz https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-win-x64.tgz
mkdir pdfium; tar -xzf pdfium.tgz -C pdfium
copy pdfium\bin\pdfium.dll .
cargo run --release
```

On ARM64 Windows, use `pdfium-win-arm64.tgz`.

### macOS

Needs the Xcode command line tools:

```sh
xcode-select --install
```

Then, from the project folder (use `pdfium-mac-x64.tgz` on an Intel Mac):

```sh
curl -L -o pdfium.tgz https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-mac-arm64.tgz
mkdir -p pdfium && tar -xzf pdfium.tgz -C pdfium
cp pdfium/lib/libpdfium.dylib .
cargo run --release
```

If you downloaded PDFium with a browser instead of `curl`, macOS may block the
library. Clear the quarantine flag with
`xattr -d com.apple.quarantine libpdfium.dylib`.

### Linux

Needs a C toolchain, the X11/Wayland and font development packages, and a
Vulkan driver. On Debian or Ubuntu:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev \
  libvulkan1 mesa-vulkan-drivers
```

On Fedora:

```sh
sudo dnf install gcc pkgconf-pkg-config libxkbcommon-devel libxkbcommon-x11-devel \
  wayland-devel libxcb-devel fontconfig-devel freetype-devel vulkan-loader mesa-vulkan-drivers
```

Then, from the project folder (use `pdfium-linux-arm64.tgz` on ARM):

```sh
curl -L -o pdfium.tgz https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-linux-x64.tgz
mkdir -p pdfium && tar -xzf pdfium.tgz -C pdfium
cp pdfium/lib/libpdfium.so .
cargo run --release
```

Quire runs on both Wayland and X11. To add it to your app launcher, with its
icon and "Open with" for PDFs, install it into your home folder:

```sh
cargo build --release
install -Dm755 target/release/quire ~/.local/bin/quire
install -Dm644 pdfium/lib/libpdfium.so ~/.local/lib/quire/libpdfium.so
install -Dm644 assets/brand/logo.svg ~/.local/share/icons/hicolor/scalable/apps/quire.svg
install -Dm644 assets/linux/quire.desktop ~/.local/share/applications/quire.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

Make sure `~/.local/bin` is on your `PATH`.

## Where settings are kept

Recent files, the last open document and per-document page and zoom are kept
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
  ui/           drawing, one file per window region; theme.rs holds design tokens
  settings.rs   state remembered between runs
  assets.rs     embedded icons and logo
assets/brand/   logo.svg (full) and logo-small.svg (16–32 px); build.rs turns
                them into the app icon (an .ico embedded on Windows, a PNG
                used on macOS and Linux)
assets/linux/   quire.desktop launcher entry
```

## Licenses

Quire uses [PDFium](https://pdfium.googlesource.com/pdfium/), which is
licensed under the BSD 3-Clause license, with some bundled third-party code
under their own permissive licenses. The full text is in the `LICENSE` file
inside the PDFium download (`pdfium/LICENSE` after the steps above). If you
share a copy of Quire with PDFium alongside it, include that file.
