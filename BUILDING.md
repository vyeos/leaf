# Building Quire from source

On Windows and Linux (x64) you don't need this: the
[README](README.md#install) installs a ready-made build. Build from source on
macOS, on ARM Windows or Linux, or to work on Quire itself.

The first build takes a few minutes while Rust compiles everything; later
builds take seconds.

Quire is tested with PDFium build `chromium/8125` from
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases).
The steps below download that one; a much newer PDFium may not work.

## macOS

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
curl -L -o pdfium.tgz "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8125/pdfium-mac-$arch.tgz"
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

**Updating.** Pull the changes, then run step 4 again. It replaces the
installed copy.

```sh
cd ~/quire
git pull
```

## Windows and Linux

**1. Install the tools.**

- **Windows**, in PowerShell, then close it and open a new one:

  ```powershell
  winget install --id Git.Git -e
  winget install --id Rustlang.Rustup -e
  winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
  ```

- **Debian, Ubuntu, Linux Mint, Pop!_OS**:

  ```sh
  sudo apt update && sudo apt install -y git curl build-essential pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev libvulkan1 mesa-vulkan-drivers
  ```

- **Fedora**:

  ```sh
  sudo dnf install -y git curl gcc pkgconf-pkg-config libxkbcommon-devel libxkbcommon-x11-devel wayland-devel libxcb-devel fontconfig-devel freetype-devel vulkan-loader mesa-vulkan-drivers
  ```

- **Arch, Manjaro, EndeavourOS**:

  ```sh
  sudo pacman -S --needed --noconfirm git curl base-devel libxkbcommon libxkbcommon-x11 wayland libxcb fontconfig freetype2 vulkan-icd-loader
  ```

  On Linux, then install Rust:

  ```sh
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  source "$HOME/.cargo/env"
  ```

**2. Get Quire and PDFium.** Set `arch` to `x64` or `arm64` to match your
machine.

Windows (PowerShell):

```powershell
git clone https://github.com/vyeos/quire.git
cd quire
$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
curl.exe -L -o pdfium.tgz "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8125/pdfium-win-$arch.tgz"
New-Item -ItemType Directory -Force pdfium | Out-Null
tar -xzf pdfium.tgz -C pdfium
Copy-Item pdfium\bin\pdfium.dll .
```

Linux:

```sh
git clone https://github.com/vyeos/quire.git
cd quire
arch=$([ "$(uname -m)" = "aarch64" ] && echo arm64 || echo x64)
curl -L -o pdfium.tgz "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8125/pdfium-linux-$arch.tgz"
mkdir -p pdfium && tar -xzf pdfium.tgz -C pdfium
cp pdfium/lib/libpdfium.so .
```

**3. Run it** from the `quire` folder:

```sh
cargo run --release
```

To install a build of your own on Linux the way the release installer does,
package it like a release archive and pass it to the installer:

```sh
cargo build --release
mkdir -p dist/quire
cp target/release/quire pdfium/lib/libpdfium.so dist/quire/
cp pdfium/LICENSE dist/quire/PDFium-LICENSE
cp assets/linux/quire.desktop dist/quire/
cp assets/brand/logo.svg dist/quire/quire.svg
tar -czf dist/quire-linux.tar.gz -C dist quire
sh scripts/install.sh --archive dist/quire-linux.tar.gz
```

On Windows the same works with a zip of `quire.exe`, `pdfium.dll` and
`PDFium-LICENSE`:

```powershell
cargo build --release
New-Item -ItemType Directory -Force dist\quire | Out-Null
Copy-Item target\release\quire.exe, pdfium.dll dist\quire\
Copy-Item pdfium\LICENSE dist\quire\PDFium-LICENSE
Compress-Archive -Force dist\quire\* dist\quire-windows.zip
powershell -ExecutionPolicy Bypass -File scripts\install.ps1 -Archive dist\quire-windows.zip
```

## If something goes wrong

- **`cargo`, `git` or `winget` is not recognised**: close the terminal and
  open a new one, so it picks up newly installed tools.
- **"could not find `Cargo.toml`"**: you're not in the Quire folder. Run
  `cd ~/quire` first.
- **Quire says PDFium could not be loaded**: the PDFium library isn't in the
  Quire folder. Redo step 2 from the `cd quire` line.
- **macOS blocks `libpdfium.dylib`** (only if you downloaded it with a
  browser): run `xattr -d com.apple.quarantine ~/quire/libpdfium.dylib`.

Quire looks for PDFium next to its executable, in the folders above it, and in
the folder it was started from. To keep it somewhere else, set the
`QUIRE_PDFIUM_DIR` environment variable to that folder.

## Publishing a release

Pushing a version tag builds the Windows and Linux archives on GitHub Actions
(`.github/workflows/release.yml`) and publishes them as a release, which the
install scripts download:

```sh
git tag v0.1.0
git push origin v0.1.0
```

Bump `version` in `Cargo.toml` first. To change the PDFium build, update
`PDFIUM_VERSION` in the workflow, the links on this page and the
`pdfium-render` version together.
