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
| Open | Native file picker, drag and drop, `quire file.pdf`, recent files, reopens where you left off |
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
cd ~/quire
cargo run --release
```

**4. Install it.** This copies Quire and PDFium into
`%LOCALAPPDATA%\Programs\Quire` and adds a Start menu entry, so Windows Search
finds Quire. It adds Quire to the **Open with** menu for PDFs (right-click a
PDF → Open with). It also puts that folder on your `PATH`, so `quire` and
`quire file.pdf` work in any terminal you open afterwards. Nothing here needs
administrator rights.

```powershell
cd ~/quire
cargo build --release
$dir = "$env:LOCALAPPDATA\Programs\Quire"
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item target\release\quire.exe, pdfium.dll, pdfium\LICENSE $dir -Force
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Quire.lnk")
$shortcut.TargetPath = "$dir\quire.exe"
$shortcut.Save()
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (($userPath -split ";") -notcontains $dir) {
    [Environment]::SetEnvironmentVariable("Path", ((@($userPath -split ";") + $dir | Where-Object { $_ }) -join ";"), "User")
}
$exe = "$dir\quire.exe"
$open = "`"$exe`" `"%1`""
$classes = "HKCU:\Software\Classes"
foreach ($key in "Quire.PDF\DefaultIcon", "Quire.PDF\shell\open\command", ".pdf\OpenWithProgids",
                 "Applications\quire.exe\SupportedTypes", "Applications\quire.exe\shell\open\command") {
    if (-not (Test-Path "$classes\$key")) { New-Item -Path "$classes\$key" -Force | Out-Null }
}
Set-Item "$classes\Quire.PDF" -Value "PDF Document"
Set-Item "$classes\Quire.PDF\DefaultIcon" -Value "`"$exe`",0"
Set-Item "$classes\Quire.PDF\shell\open\command" -Value $open
Set-Item "$classes\Applications\quire.exe\shell\open\command" -Value $open
New-ItemProperty "$classes\Applications\quire.exe" -Name FriendlyAppName -Value "Quire" -Force | Out-Null
New-ItemProperty "$classes\Applications\quire.exe\SupportedTypes" -Name ".pdf" -Value "" -Force | Out-Null
New-ItemProperty "$classes\.pdf\OpenWithProgids" -Name "Quire.PDF" -PropertyType None -Value ([byte[]]@()) -Force | Out-Null
```

To make Quire the default for PDFs, right-click any PDF → **Open with** →
**Choose another app**, pick Quire and tick **Always**.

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
cd ~/quire
cargo run --release
```

**4. Install it.** This builds `Quire.app` in your Applications folder (with
PDFium inside it and the Quire icon), so Spotlight and Launchpad find Quire,
and adds Quire to the **Open With** menu for PDFs (right-click a PDF in Finder).
It also links it into `~/.local/bin` and puts that folder on your `PATH`, so
`quire` and `quire file.pdf` work in any terminal you open afterwards.

```sh
cd ~/quire
cargo build --release
app=~/Applications/Quire.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Frameworks" "$app/Contents/Resources"
cp target/release/quire "$app/Contents/MacOS/quire"
cp pdfium/lib/libpdfium.dylib "$app/Contents/Frameworks/"
cp pdfium/LICENSE "$app/Contents/Resources/PDFium-LICENSE"
iconset=$(mktemp -d)/Quire.iconset && mkdir -p "$iconset"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/brand/icon-512.png --out "$iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) assets/brand/icon-512.png --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Quire.icns"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Quire</string>
  <key>CFBundleDisplayName</key><string>Quire</string>
  <key>CFBundleIdentifier</key><string>io.github.vyeos.quire</string>
  <key>CFBundleExecutable</key><string>quire</string>
  <key>CFBundleIconFile</key><string>Quire</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>PDF Document</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>com.adobe.pdf</string></array>
    </dict>
  </array>
</dict>
</plist>
PLIST
codesign --force --deep --sign - "$app"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$app"
mkdir -p ~/.local/bin
ln -sf "$app/Contents/MacOS/quire" ~/.local/bin/quire
grep -qs 'HOME/.local/bin' ~/.zprofile || echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zprofile
```

To make Quire the default for PDFs, select any PDF in Finder, press ⌘I, choose
Quire under **Open with**, and click **Change All…**.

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
cd ~/quire
cargo run --release
```

**4. Install it.** This copies Quire into `~/.local/bin` and PDFium into
`~/.local/lib/quire`, and adds a launcher entry with the Quire icon, so your
app menu and desktop search find Quire. It adds Quire to the **Open With**
menu for PDFs (right-click a PDF in your file manager). It also
makes sure `~/.local/bin` is on your `PATH`, so `quire` and `quire file.pdf`
work in any terminal you open afterwards.

```sh
cd ~/quire
cargo build --release
install -Dm755 target/release/quire ~/.local/bin/quire
install -Dm644 pdfium/lib/libpdfium.so ~/.local/lib/quire/libpdfium.so
install -Dm644 pdfium/LICENSE ~/.local/lib/quire/PDFium-LICENSE
install -Dm644 assets/brand/logo.svg ~/.local/share/icons/hicolor/scalable/apps/quire.svg
mkdir -p ~/.local/share/applications
sed "s|^Exec=quire|Exec=$HOME/.local/bin/quire|" assets/linux/quire.desktop > ~/.local/share/applications/quire.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true
case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.profile ;; esac
```

If Quire doesn't show up in the app menu straight away, log out and back in.

To make Quire the default for PDFs:

```sh
xdg-mime default quire.desktop application/pdf
```

### Updating

To get the latest version later, go to the Quire folder and pull the changes:

```sh
cd ~/quire
git pull
```

Then run step 4 for your system again. It replaces the installed copy.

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
  ui/           drawing, one file per window region; theme.rs holds the design
                tokens (Zed's One Dark, with an orange accent)
  settings.rs   state remembered between runs
  assets.rs     embedded icons and logo
assets/brand/   logo.svg (full) and logo-small.svg (16–32 px); build.rs turns
                them into the app icon (an .ico embedded on Windows, a PNG
                used on macOS and Linux). icon-512.png is the same icon as a
                PNG, for the macOS app bundle the README builds
assets/linux/   quire.desktop launcher entry
docs/           screenshots used in this README
```

## Licenses

Quire uses [PDFium](https://pdfium.googlesource.com/pdfium/), which is
licensed under the BSD 3-Clause license, with some bundled third-party code
under their own permissive licenses. The full text is in the `LICENSE` file
inside the PDFium download (`pdfium/LICENSE` after the steps above). If you
share a copy of Quire with PDFium alongside it, include that file.
