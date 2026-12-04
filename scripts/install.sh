#!/bin/sh
# Installs (or updates) Leaf for the current user on Linux or macOS, from the
# latest GitHub release.
#
#   curl -fsSL https://raw.githubusercontent.com/vyeos/leaf/main/scripts/install.sh | sh
#
# To uninstall:
#
#   curl -fsSL https://raw.githubusercontent.com/vyeos/leaf/main/scripts/install.sh | sh -s -- --uninstall
#
# Linux: puts Leaf in ~/.local/bin and PDFium in ~/.local/lib/leaf, and adds
# a launcher entry with the Leaf icon (which also adds Leaf to "Open With"
# for PDFs).
# macOS: puts Leaf.app (with PDFium inside) in ~/Applications, registers it
# for "Open With" on PDFs and links it into ~/.local/bin.
# Both make sure ~/.local/bin is on your PATH. Nothing here needs sudo.
#
# Pass --archive FILE to install from a downloaded release archive
# (leaf-linux-x64.tar.gz or leaf-macos.dmg).

set -eu

repo="vyeos/leaf"
building="https://github.com/$repo/blob/main/BUILDING.md"
bin="$HOME/.local/bin/leaf"

archive=""
uninstall=0
while [ $# -gt 0 ]; do
  case "$1" in
    --uninstall) uninstall=1 ;;
    --archive) archive="$2"; shift ;;
    *) echo "Unknown option: $1" >&2; exit 1 ;;
  esac
  shift
done

case "$(uname -s)" in
  Linux)
    case "$(uname -m)" in
      x86_64 | amd64) ;;
      *) echo "Leaf's Linux download is for x86-64 only. On this machine, build it from source: $building" >&2; exit 1 ;;
    esac
    os=linux
    asset=leaf-linux-x64.tar.gz
    lib="$HOME/.local/lib/leaf"
    data="${XDG_DATA_HOME:-$HOME/.local/share}"
    desktop="$data/applications/leaf.desktop"
    icon="$data/icons/hicolor/scalable/apps/leaf.svg"
    settings="${XDG_CONFIG_HOME:-$HOME/.config}/leaf"
    profile="$HOME/.profile"
    ;;
  Darwin)
    os=macos
    asset=leaf-macos.dmg
    app="$HOME/Applications/Leaf.app"
    lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
    settings="$HOME/Library/Application Support/Leaf"
    profile="$HOME/.zprofile"
    ;;
  *)
    echo "This script installs Leaf on Linux and macOS. On Windows, use install.ps1 (see the README)." >&2
    exit 1
    ;;
esac

if [ "$uninstall" = 1 ]; then
  rm -f "$bin"
  if [ "$os" = linux ]; then
    rm -rf "$lib" "$desktop" "$icon"
    update-desktop-database "$data/applications" 2>/dev/null || true
  else
    pkill -x leaf 2>/dev/null || true
    [ -d "$app" ] && "$lsregister" -u "$app" 2>/dev/null || true
    rm -rf "$app"
  fi
  echo "Leaf is uninstalled. Your settings are still in $settings; delete that folder to remove them too."
  exit 0
fi

temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT

if [ -z "$archive" ]; then
  archive="$temp/$asset"
  echo "Downloading Leaf..."
  curl -fsSL -o "$archive" "https://github.com/$repo/releases/latest/download/$asset"
fi

mkdir -p "$(dirname "$bin")"
if [ "$os" = linux ]; then
  tar -xzf "$archive" -C "$temp"
  src="$temp/leaf"
  install -Dm755 "$src/leaf" "$bin"
  install -Dm644 "$src/libpdfium.so" "$lib/libpdfium.so"
  install -Dm644 "$src/PDFium-LICENSE" "$lib/PDFium-LICENSE"
  install -Dm644 "$src/leaf.svg" "$icon"
  mkdir -p "$(dirname "$desktop")"
  sed "s|^Exec=leaf|Exec=$bin|" "$src/leaf.desktop" > "$desktop"
  update-desktop-database "$data/applications" 2>/dev/null || true
  where="your app menu"
  default="xdg-mime default leaf.desktop application/pdf"
else
  hdiutil attach "$archive" -nobrowse -readonly -quiet -mountpoint "$temp/dmg"
  pkill -x leaf 2>/dev/null || true
  mkdir -p "$(dirname "$app")"
  rm -rf "$app"
  ditto "$temp/dmg/Leaf.app" "$app"
  hdiutil detach "$temp/dmg" -quiet
  # A browser download carries a quarantine flag that makes Gatekeeper refuse
  # the unsigned app; curl doesn't set it, but --archive may be such a file.
  xattr -dr com.apple.quarantine "$app" 2>/dev/null || true
  "$lsregister" -f "$app"
  ln -sf "$app/Contents/MacOS/leaf" "$bin"
  where="Spotlight, Launchpad or ~/Applications"
  default="select a PDF in Finder, press Cmd+I, choose Leaf under Open with, click Change All"
fi

echo
echo "Leaf is installed. Open it from $where, or run 'leaf' in a terminal."
case ":$PATH:" in
  *":$HOME/.local/bin:"*) ;;
  *)
    grep -qs 'HOME/.local/bin' "$profile" || echo 'export PATH="$HOME/.local/bin:$PATH"' >> "$profile"
    echo "Added ~/.local/bin to your PATH in $profile; open a new terminal (on Linux, log out and back in) for 'leaf' to work there."
    ;;
esac
echo "To make it the default for PDFs: $default"
