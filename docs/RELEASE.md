# Releasing

How Leaf is built, packaged and published. Leaf uses the same release
setup as [Still](https://github.com/vyeos/still/blob/main/docs/RELEASE.md)
and [Reel](https://github.com/vyeos/reel/blob/main/docs/RELEASE.md), plus
one thing they don't need: PDFium, a native library that ships with the
binary (see [Shipping PDFium](#shipping-pdfium)). For building from source,
see [BUILDING.md](../BUILDING.md).

## The idea

- **One tag, one release.** Pushing a tag like `v0.2.0` builds every platform
  in CI, tests each installer, and publishes a GitHub release. Nothing is
  built or uploaded by hand.
- **Fixed file names.** Every release has the same asset names, so
  `releases/latest/download/<name>` always points at the newest build. The
  README, the install scripts and the workflow all rely on these names.
- **No admin rights.** Every installer works for the current user, and every
  one uninstalls cleanly.
- **Tested before it ships.** Each job installs what it just built on the
  runner, checks the result (PDFium included), uninstalls it, and checks that
  nothing is left.
- **Self-contained.** The binary carries its icons, fonts and app icon; PDFium
  ships beside it. Everything else comes from the system.

## Release files

| File | Platform | What it is |
| --- | --- | --- |
| `leaf-windows-x64-setup.exe` | Windows | Inno Setup installer: Start menu, Open with for PDFs, `PATH`, Settings > Apps entry |
| `leaf-windows-x64.zip` | Windows | Portable: `leaf.exe`, `pdfium.dll` and the licenses; unzip and run |
| `leaf-linux-x64.deb` | Debian, Ubuntu | nfpm package installing to `/usr` |
| `leaf-linux-x64.rpm` | Fedora, openSUSE | Same contents as the `.deb` |
| `leaf-linux-x64.tar.gz` | Any Linux | Binary, `libpdfium.so`, `.desktop` file and icon, used by `install.sh` |
| `leaf-macos.dmg` | macOS | Universal `Leaf.app` (Apple Silicon and Intel) with PDFium inside, ad-hoc signed |

Keep this table, the header comment in `release.yml`, the install scripts
and the README's download links in step whenever a name changes.

## Repository layout

```text
.github/workflows/ci.yml        build and test on all three systems, every push and PR
.github/workflows/release.yml   build, package and test; publish on a version tag
installer/windows/leaf.iss     Inno Setup script
installer/linux/nfpm.yaml       .deb and .rpm definition
assets/linux/leaf.desktop      Linux launcher entry, with MimeType=application/pdf
assets/brand/logo.svg           source of every icon
assets/brand/logo-small.svg     simplified mark for 16–32 px
assets/brand/icon-512.png       the icon as a PNG, for the Linux packages
build.rs                        renders the SVGs into icon-512.png and a multi-size .ico
scripts/install.ps1             Windows one-line install, update and uninstall
scripts/install.sh              Linux and macOS one-line install, update and uninstall
scripts/macos-bundle.sh         builds Leaf.app from a binary and a PDFium folder
.gitattributes                  binary files, and LF for shell and YAML
BUILDING.md                     building from source, step by step, per system
```

## Versioning

- The version lives in one place: `version` in `Cargo.toml`. The workflow
  reads it from there for the installers.
- Tags are `v` plus that version: `v0.2.0`.
- Builds use `--locked`, so `Cargo.lock` is committed.

## Cutting a release

1. Bump `version` in `Cargo.toml` and run `cargo build` so `Cargo.lock`
   follows.
2. Commit, push to `main`, and wait for CI and the Release workflow to pass on
   all three systems. That Release run publishes nothing. It keeps the
   installers under **Artifacts** on its page, to try before the release.
3. Try the app by hand (see the checklist below).
4. Tag and push the tag:

   ```sh
   git tag v0.2.0
   git push origin v0.2.0
   ```

5. The Release workflow publishes the installers from step 2, with notes
   generated from the commits since the last tag. If there are none for the
   tagged commit (it isn't the one that was built, that run isn't done, or its
   files have expired), it first builds and tests them itself.

To try the packaging without publishing, run the Release workflow by hand
from the Actions tab (`workflow_dispatch`). It builds and tests everything
and keeps the files as workflow artifacts. The publish job only runs for
tags.

### Before tagging, by hand

What the tests can't cover. On at least Windows and one of macOS or Linux:

- Open a PDF from the dialog, by dropping it on the window, and from Open
  with; reopen it and check the page and zoom were remembered.
- Thumbnails and outline: click both, resize the sidebar, hide and show it.
- Find: results, Enter and Shift Enter, match case, the thumbnail badges.
- Select text by dragging, double- and triple-clicking; copy it; copy page
  text.
- Copy an area as an image, by the key and from both menus, on a dark page too;
  paste it into another program. Esc before and during the drag.
- Light, dark and sepia pages; continuous, single and two-page views; every
  zoom mode, Ctrl + wheel, and the menus.
- Links: one to another page and one to the web, the pointer and the note in
  the corner over each; back and forward after a link, the outline, a find
  result and the page box.
- Print: all pages, a range, two copies, and Cancel; a landscape page; a
  document that doesn't allow printing. On Linux, on GNOME or KDE and on a
  desktop without a print portal.
- A password-protected PDF (wrong password, then the right one) and a
  damaged file.
- The keyboard: `?`, the arrows, Space, Home / End, Ctrl G, Ctrl = / Ctrl -,
  Ctrl 0 / 1 / 2, F / F11, Esc (also leaving full screen), and typing
  in the find and page boxes.
- Tabs: open several files (opening one already open switches to it),
  Ctrl T, Ctrl Tab / Ctrl Shift Tab, Ctrl W, middle click; drag a tab to reorder it,
  onto another Leaf window and out of the window; Ctrl N; `leaf a.pdf b.pdf`.
- The title bar: drag, double-click to maximize, the caption buttons (and on
  Windows, Snap layouts on hover over maximize); full screen.

## What each job does

**Windows** (`windows-latest`)
- `cargo build --release --locked`, then downloads PDFium.
- Portable zip of `leaf.exe`, `pdfium.dll`, `PDFium-LICENSE` and `JetBrainsMono-LICENSE`.
- Downloads a pinned Inno Setup and compiles `leaf.iss` with the version, the
  exe folder and the `.ico` that `build.rs` made.
- Installs with `scripts/install.ps1 -Installer <file>`, checks the exe,
  `pdfium.dll`, the Start menu shortcut, the Open with registry entries and
  `PATH`, launches the app (only warning if it exits, since runners may have
  no GPU), uninstalls, and checks that all of it is gone.

**Linux** (`ubuntu-22.04`, for an older glibc, so the binary runs on more
distributions)
- Installs GPUI's X11 and Wayland build dependencies and a pinned nfpm.
- Builds, downloads PDFium, then packages the `.deb`, the `.rpm` and the
  `.tar.gz`.
- Installs the `.deb` with apt, checks the binary, `libpdfium.so`, the
  desktop entry, and that `ldd` finds every library of both. Removes it and
  checks.
- Runs `install.sh --archive` on the tarball, checks, uninstalls.

**macOS** (`macos-latest`)
- Builds for `aarch64-apple-darwin` and `x86_64-apple-darwin` and joins them
  with `lipo`; downloads the universal PDFium.
- `scripts/macos-bundle.sh` makes `Leaf.app` (Info.plist with PDF as a
  document type, `.icns` from the 512 px icon, `libpdfium.dylib` in
  `Contents/Frameworks`, ad-hoc `codesign`), then `hdiutil` makes the `.dmg`
  with an Applications link.
- Runs `install.sh --archive` on the `.dmg`, checks the app and PDFium,
  uninstalls.

**Find** (`ubuntu-latest`)
- For a tag, looks for a Release run on `main` that passed for the same commit
  and still has its files. With one, the three jobs above are skipped.

**Release** (`ubuntu-latest`, tags only)
- Downloads the artifacts of that run, or of this one, and runs
  `gh release create <tag> dist/* --generate-notes`.

## Shipping PDFium

- **One pinned build.** Leaf is tested with `bblanchon/pdfium-binaries`
  `chromium/8125`, set once as `PDFIUM_VERSION` at the top of `release.yml`
  and `ci.yml`. `pdfium-render`'s version targets that build: bump the two
  together, and the links in BUILDING.md with them. A much newer PDFium may
  not work.
- **Beside the binary, with its license** (`PDFium-LICENSE`, BSD 3-Clause):
  - Windows: `pdfium.dll` next to `leaf.exe`, in the zip and the installer.
  - Linux: `/usr/lib/leaf/` in the packages (license in
    `/usr/share/doc/leaf/`), `~/.local/lib/leaf/` from the install script.
  - macOS: `Contents/Frameworks/` inside the `.app`.
- **Found relative to the executable**, never the working folder (see
  ARCHITECTURE.md): `LEAF_PDFIUM_DIR`, the exe's folder and up to three
  above, `../Frameworks` and `../Resources`, `../lib` and `../lib/leaf`, the
  current folder, then the system.
- **Checked in CI**: every release job checks the installed library is
  there, Linux also with `ldd`. The CI workflow downloads the same build for
  the tests and points `LEAF_PDFIUM_DIR` at it.

## Installers

**Windows (Inno Setup).**
- Per-user by default (`PrivilegesRequired=lowest`) into
  `%LOCALAPPDATA%\Programs\Leaf`, with an all-users option in the dialog.
- The `AppId` GUID in `leaf.iss` **never changes**: Windows uses it to find
  the installed app and upgrade it in place.
- Registers Leaf under Open with and Default apps for PDFs, adds the
  install folder to the user's `PATH`, and an uninstall entry.
- `CloseApplications=yes`, so an update can replace a running exe.

**Linux (nfpm).** Installs to `/usr/bin`, `/usr/lib/leaf`,
`/usr/share/applications` and `/usr/share/icons/hicolor` (SVG plus 512 px
PNG). The `.desktop` file's `MimeType=` line puts Leaf under Open With.
GPUI's runtime libraries are declared under `depends`, separately for deb and
rpm (the package names differ).

**macOS.** Not notarized (that needs a paid developer account), so it's
ad-hoc signed and the README tells users to click Open Anyway in Privacy &
Security once. The install script avoids this, because files it copies
aren't quarantined.

## Install scripts

Both are piped from the `main` branch, and running one again updates Leaf:

```powershell
irm https://raw.githubusercontent.com/vyeos/leaf/main/scripts/install.ps1 | iex
```

```sh
curl -fsSL https://raw.githubusercontent.com/vyeos/leaf/main/scripts/install.sh | sh
```

- They download the fixed-name asset from `releases/latest/download/`.
- Windows: run the setup silently for the current user. `-Uninstall` finds
  the uninstall entry by `AppId` and waits for it to finish.
- Linux: binary to `~/.local/bin`, PDFium to `~/.local/lib/leaf`,
  `.desktop` and icon to `~/.local/share`.
- macOS: `Leaf.app` to `~/Applications`, registered with Launch Services,
  and symlinked into `~/.local/bin`.
- They accept `--archive FILE` / `-Installer FILE`, so CI can test the files
  it just built, and `--uninstall` / `-Uninstall`. They never use `sudo`.

## Updates

The apps update themselves from these releases (`src/family/update.rs`):

1. A few seconds after starting, then every six hours, the app asks where
   `github.com/<repo>/releases/latest` redirects and reads the version from
   the tag. The request goes through the system's `curl`, so the apps carry
   no TLS library.
2. If the release is newer, the app downloads the file matching how it was
   installed (the setup exe, the Windows zip, the dmg or the Linux
   tar.gz) and checks it against the release's `SHA256SUMS`, which the
   release job writes. A release without that file can't be installed by
   the app. The download is in a folder only this user can get into.
3. The title bar then shows **Update to x.y.z**. Clicking it checks the
   download once more and asks every window whether the app may leave
   (unsaved edits, an export still running). Then it hands over: on Windows,
   the setup exe runs silently with `/RELAUNCH=1` (the installer's `[Run]`
   section starts the app again); the zip, the `.app` bundle and
   install.sh's copy are swapped in place, all or nothing, and restarted.
   PDFium is replaced along with Leaf when the release has another one.

The checksums come from the same release as the files. They catch a broken
or changed download, not a release someone else published: that takes a
signature, made with a key only the owner has.

Copies a package manager installed (.deb, .rpm) and development builds only
announce a release, with a link to its page. Settings has a switch to turn
the checks off for all three apps.

## App icon

`build.rs` renders `assets/brand/logo.svg` with `resvg` at build time:

- `icon-512.png` in `OUT_DIR`, for the macOS Dock icon when running a bare
  binary (`platform.rs`).
- On Windows, a multi-size `.ico` (16–256 px) embedded as resource 1, which
  GPUI uses for the window, title bar and taskbar. Sizes up to 32 px use
  `logo-small.svg`. The installer reuses the same `.ico`.

## CI

`ci.yml` runs on every push to `main` and every pull request:
`cargo build --locked` and `cargo test --locked --bins` on Windows, Ubuntu
22.04 and macOS, with `fail-fast: false` so one broken platform doesn't hide
the others. Each job downloads PDFium first, because the render test opens
it.

## Things that bit us

- Binary files are marked in `.gitattributes`, and shell and YAML files are
  `eol=lf`, or Windows checkouts break the scripts.
- Release builds on Windows set `windows_subsystem = "windows"` so no console
  opens. That also hides `eprintln!`, so debug with a dev build.
- GitHub runners may have no GPU. The launch test only warns if the app
  exits; the files, registry entries and libraries are checked instead.
