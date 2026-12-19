#!/bin/sh
# Builds Leaf.app from a compiled Leaf binary and PDFium. Used by the release
# workflow, and by BUILDING.md for a build of your own.
#
#   scripts/macos-bundle.sh LEAF_BINARY PDFIUM_DIR OUTPUT_APP
#
# PDFIUM_DIR is an extracted pdfium-mac-*.tgz (with lib/libpdfium.dylib and
# LICENSE). Run it from the repository root, on macOS (it needs sips, iconutil
# and codesign).

set -eu

if [ $# -ne 3 ]; then
  echo "usage: $0 LEAF_BINARY PDFIUM_DIR OUTPUT_APP" >&2
  exit 1
fi
binary=$1
pdfium=$2
app=$3
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Frameworks" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/leaf"
cp assets/fonts/LICENSE-JETBRAINS-MONO.txt "$app/Contents/Resources/JetBrainsMono-LICENSE"
cp assets/fonts/LICENSE-BARLOW.txt "$app/Contents/Resources/Barlow-LICENSE"
cp "$pdfium/lib/libpdfium.dylib" "$app/Contents/Frameworks/"
cp "$pdfium/LICENSE" "$app/Contents/Resources/PDFium-LICENSE"

iconset=$(mktemp -d)/Leaf.iconset
mkdir -p "$iconset"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/brand/icon-512.png --out "$iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) assets/brand/icon-512.png --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Leaf.icns"
rm -rf "$(dirname "$iconset")"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Leaf</string>
  <key>CFBundleDisplayName</key><string>Leaf</string>
  <key>CFBundleIdentifier</key><string>io.github.vyeos.leaf</string>
  <key>CFBundleExecutable</key><string>leaf</string>
  <key>CFBundleIconFile</key><string>Leaf</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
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

# Ad-hoc signature: Apple Silicon refuses to run unsigned code. This is not a
# Developer ID signature, so a copy downloaded with a browser is still blocked
# by Gatekeeper until it is allowed (see the README).
codesign --force --deep --sign - "$app"
echo "Built $app"
