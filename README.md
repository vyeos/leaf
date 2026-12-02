<p align="center"><img src="assets/brand/logo.svg" width="96" alt="Quire logo"></p>

# Quire

A calm, fast PDF reader for the desktop, written in Rust with GPUI and PDFium.

## Features

| Feature | Details |
| --- | --- |
| Open | Native file picker, drag and drop, recent files, reopens where you left off |
| Navigation | Page box (Ctrl+G), previous/next, Home/End, thumbnails and outline sidebar |
| Zoom | Fit width, fit page, actual size, presets, Ctrl+wheel and pinch at the cursor |
| Find | Ctrl+F find bar with result count, match case, highlights and thumbnail markers |
| Text | Drag, double-click and triple-click selection; copy selection or page text |
| Reading | Continuous, single-page and two-page views; light, dark and sepia page modes |
| Shortcuts | Press F1 in the app for the full list |

## Running

Put `pdfium.dll` (or your platform's PDFium library) next to the project, then:

```
cargo run
```

## Code layout

```
src/
  main.rs       app start-up
  pdf/          PDFium: opening, rendering, text, background render worker
  viewer/       viewer state and behaviour, one file per feature
  ui/           drawing, one file per window region; theme.rs holds design tokens
  settings.rs   state remembered between runs
  assets.rs     embedded icons and logo
assets/brand/   logo.svg (full) and logo-small.svg (16–32 px); build.rs turns
                them into the Windows app icon
```
