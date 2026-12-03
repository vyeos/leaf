#!/bin/sh
# Installs (or updates) Quire for the current user on Linux, from the latest
# GitHub release.
#
#   curl -fsSL https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.sh | sh
#
# To uninstall:
#
#   curl -fsSL https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.sh | sh -s -- --uninstall
#
# Puts Quire in ~/.local/bin and PDFium in ~/.local/lib/quire, adds a launcher
# entry with the Quire icon (which also adds Quire to "Open With" for PDFs) and
# makes sure ~/.local/bin is on your PATH. Nothing here needs sudo.
#
# Pass --archive FILE to install from a downloaded quire-linux-x64.tar.gz.

set -eu

repo="vyeos/quire"
bin="$HOME/.local/bin/quire"
lib="$HOME/.local/lib/quire"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
desktop="$data/applications/quire.desktop"
icon="$data/icons/hicolor/scalable/apps/quire.svg"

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

if [ "$uninstall" = 1 ]; then
  rm -rf "$bin" "$lib" "$desktop" "$icon"
  update-desktop-database "$data/applications" 2>/dev/null || true
  echo "Quire is uninstalled. Your settings are still in ${XDG_CONFIG_HOME:-$HOME/.config}/quire; delete that folder to remove them too."
  exit 0
fi

if [ "$(uname -s)" != "Linux" ]; then
  echo "This script installs Quire on Linux. On macOS, build it from source: https://github.com/$repo/blob/main/BUILDING.md" >&2
  exit 1
fi
case "$(uname -m)" in
  x86_64 | amd64) ;;
  *) echo "Quire's Linux download is for x86-64 only. On this machine, build it from source: https://github.com/$repo/blob/main/BUILDING.md" >&2; exit 1 ;;
esac

temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT

if [ -z "$archive" ]; then
  archive="$temp/quire-linux-x64.tar.gz"
  echo "Downloading Quire..."
  curl -fsSL -o "$archive" "https://github.com/$repo/releases/latest/download/quire-linux-x64.tar.gz"
fi
tar -xzf "$archive" -C "$temp"
src="$temp/quire"

install -Dm755 "$src/quire" "$bin"
install -Dm644 "$src/libpdfium.so" "$lib/libpdfium.so"
install -Dm644 "$src/PDFium-LICENSE" "$lib/PDFium-LICENSE"
install -Dm644 "$src/quire.svg" "$icon"
mkdir -p "$(dirname "$desktop")"
sed "s|^Exec=quire|Exec=$bin|" "$src/quire.desktop" > "$desktop"
update-desktop-database "$data/applications" 2>/dev/null || true

echo
echo "Quire is installed. Open it from your app menu, or run 'quire' in a terminal."
case ":$PATH:" in
  *":$HOME/.local/bin:"*) ;;
  *)
    echo 'export PATH="$HOME/.local/bin:$PATH"' >> "$HOME/.profile"
    echo "Added ~/.local/bin to your PATH in ~/.profile; log out and back in for 'quire' to work in a terminal."
    ;;
esac
echo "To make it the default for PDFs: xdg-mime default quire.desktop application/pdf"
