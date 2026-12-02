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

Follow the steps for your system, top to bottom, and copy each block as it is.
The first time takes a few minutes while Rust compiles everything; later runs
start in seconds.

### Windows

Use **PowerShell** (press Start, type `PowerShell`, press Enter).

**1. Install the tools.** Only needed once. This installs Git, Rust and the
Microsoft C++ build tools. Accept any prompts that appear.

```powershell
winget install --id Git.Git -e
winget install --id Rustlang.Rustup -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

Then **close PowerShell and open it again**, so it picks up the new tools.

**2. Get Quire and PDFium.** This puts Quire in a `quire` folder in your
user folder.

```powershell
cd ~
git clone https://github.com/vyeos/quire.git
cd quire
$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
curl.exe -L -o pdfium.tgz "https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-win-$arch.tgz"
New-Item -ItemType Directory -Force pdfium | Out-Null
tar -xzf pdfium.tgz -C pdfium
Copy-Item pdfium\bin\pdfium.dll .
```

**3. Run it.**

```powershell
cargo run --release
```

**4. Optional: add Quire to the Start menu.**

```powershell
cargo build --release
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Quire.lnk")
$shortcut.TargetPath = "$HOME\quire\target\release\quire.exe"
$shortcut.Save()
```

### macOS

Use **Terminal** (press ⌘Space, type `Terminal`, press Enter).

**1. Install the tools.** Only needed once. The first command opens a window
asking to install Apple's command line tools (which include Git): click
Install and wait for it to finish before running the rest.

```sh
xcode-select --install
```

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
```

**2. Get Quire and PDFium.** This puts Quire in a `quire` folder in your home
folder, and picks the right PDFium for Apple Silicon or Intel.

```sh
cd ~
git clone https://github.com/vyeos/quire.git
cd quire
arch=$([ "$(uname -m)" = "arm64" ] && echo arm64 || echo x64)
curl -L -o pdfium.tgz "https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-mac-$arch.tgz"
mkdir -p pdfium && tar -xzf pdfium.tgz -C pdfium
cp pdfium/lib/libpdfium.dylib .
```

**3. Run it.**

```sh
cargo run --release
```

### Linux

Use a terminal.

**1. Install the tools.** Only needed once. Run the line for your
distribution, then install Rust.

Debian, Ubuntu, Linux Mint, Pop!_OS:

```sh
sudo apt update && sudo apt install -y git curl build-essential pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev libvulkan1 mesa-vulkan-drivers
```

Fedora:

```sh
sudo dnf install -y git curl gcc pkgconf-pkg-config libxkbcommon-devel libxkbcommon-x11-devel wayland-devel libxcb-devel fontconfig-devel freetype-devel vulkan-loader mesa-vulkan-drivers
```

Arch, Manjaro, EndeavourOS:

```sh
sudo pacman -S --needed --noconfirm git curl base-devel libxkbcommon libxkbcommon-x11 wayland libxcb fontconfig freetype2 vulkan-icd-loader
```

Then install Rust (any distribution):

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
```

**2. Get Quire and PDFium.** This puts Quire in a `quire` folder in your home
folder, and picks the right PDFium for x86-64 or ARM.

```sh
cd ~
git clone https://github.com/vyeos/quire.git
cd quire
arch=$([ "$(uname -m)" = "aarch64" ] && echo arm64 || echo x64)
curl -L -o pdfium.tgz "https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-linux-$arch.tgz"
mkdir -p pdfium && tar -xzf pdfium.tgz -C pdfium
cp pdfium/lib/libpdfium.so .
```

**3. Run it.**

```sh
cargo run --release
```

**4. Optional: add Quire to your app launcher**, with its icon, a `quire`
command, and "Open with Quire" for PDFs.

```sh
cargo build --release
install -Dm755 target/release/quire ~/.local/bin/quire
install -Dm644 pdfium/lib/libpdfium.so ~/.local/lib/quire/libpdfium.so
install -Dm644 assets/brand/logo.svg ~/.local/share/icons/hicolor/scalable/apps/quire.svg
install -Dm644 assets/linux/quire.desktop ~/.local/share/applications/quire.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

If the `quire` command isn't found afterwards, log out and back in (some
distributions only add `~/.local/bin` to `PATH` once it exists).

### Updating

To get the latest version later, on any system:

```sh
cd ~/quire
git pull
cargo run --release
```

On Linux, if you did step 4, run its block again after `git pull` to update
the installed copy.

### If something goes wrong

- **`cargo`, `git` or `winget` is not recognised**: close the terminal and
  open a new one, so it picks up newly installed tools.
- **"could not find `Cargo.toml`"**: you're not in the Quire folder. Run
  `cd ~/quire` first.
- **Quire says PDFium could not be loaded**: the PDFium library isn't in the
  Quire folder. Redo step 2 from the `cd ~/quire` line. If it still fails, the
  latest PDFium may be too new for this version of Quire: download an older
  release from
  [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases)
  instead.
- **macOS blocks `libpdfium.dylib`** (only if you downloaded it with a
  browser): run `xattr -d com.apple.quarantine ~/quire/libpdfium.dylib`.

Quire looks for PDFium next to its executable, in the folders above it, and in
the folder it was started from. To keep it somewhere else, set the
`QUIRE_PDFIUM_DIR` environment variable to that folder.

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
