# Design

How Leaf looks and why. Leaf follows the same house design as
[Still](https://github.com/vyeos/still/blob/main/docs/DESIGN.md), the image
viewer, and [Reel](https://github.com/vyeos/reel/blob/main/docs/DESIGN.md),
the video player. It changes only the parts marked as per-app (the accent
and the brand mark) and adds what a document needs: the page tones, the
sidebar and the find bar. This copy describes the rules as Leaf uses them.

## Principles

1. **The pages are the interface.** The window is mostly the document.
   Chrome sits in two thin bars, top and bottom, with an optional sidebar on
   the left, and the title bar disappears in full screen.
2. **Small and quiet.** 16 px icons in 30 px hit areas, 14 px text. Nothing
   competes with the page for attention. One accent color, used sparingly.
3. **Made, not generated.** No stock icon set, no system font, no default
   radius, no component library. The fonts are bundled and the icons are
   drawn for the app.
4. **Hardware, not web.** Think camera menus and broadcast gear: narrow type,
   thin lines, square corners, numbers in a mono with a fixed width. No
   gradients, glows, glass or bouncy motion.
5. **Everything has a key.** Every action has a shortcut. Tooltips and menu
   rows name it, and `?` opens the full list. Keys shared with the sibling
   apps are the same in all of them (see Shared keys).
6. **One self-contained binary**, plus PDFium beside it. Icons and fonts are
   compiled in, so Leaf looks the same on every machine and needs no
   installed fonts.
7. **The page keeps its own look.** Only the chrome follows the house. Pages
   are shown in the reader's chosen tone (light, dark or sepia) and never
   take on the chrome's colors.

## Shared keys

Still, Reel and Leaf answer the same keys for the actions they share, so
moving between them needs no relearning. A new app binds these too, for
whichever of the actions it has. On macOS, Ctrl is Cmd.

| Action | Keys | Apps |
| --- | --- | --- |
| Full screen | `F` or `F11` | All |
| Leave full screen | `Esc`, once nothing else is open to close | All |
| Shortcuts panel | `?` | All |
| Zoom in / out | `Ctrl =` / `Ctrl -` | Still, Leaf |
| Fit (to window, or the page) | `Ctrl 0` | Still, Leaf |
| Actual size | `Ctrl 1` | Still, Leaf |
| Fit width | `Ctrl 2` | Leaf |

Tooltips and the shortcuts panel show these keys. Keep this list short: a
shared action gets one key (two at most), not a key for every habit.

## Type

| Role | Face | Size | Notes |
| --- | --- | --- | --- |
| Interface text | Barlow Semi Condensed | 14 px | Regular. Medium on buttons, SemiBold for headings and dialog titles. |
| Numbers, file details, keys | Azeret Mono | 11–12 px | Page count, file size, zoom, page numbers, result counts, keyboard keys. |
| Small labels | Barlow Semi Condensed | 12 px SemiBold, capitals, tracked | "PAGES", "OUTLINE", "NO DOCUMENT", menu and panel group headings. |
| Headline | Barlow Semi Condensed | 22–28 px SemiBold | At most one per screen (empty and error states). |

- Both fonts are under the SIL Open Font License, bundled in `assets/fonts`
  with their licenses and registered at startup with
  `cx.text_system().add_fonts(...)` (see `src/assets.rs` and `src/main.rs`).
- **Windows quirk:** DirectWrite lists the semi-condensed cut under the
  family "Barlow" with a narrower stretch, and GPUI looks fonts up at normal
  stretch. Leaf asks for `"Barlow"` on Windows and `"Barlow Semi Condensed"`
  elsewhere (see `src/theme.rs`).
- GPUI has no letter spacing, so tracked capitals are built letter by letter
  (`label()` in `src/ui/widgets.rs`: 1.5 px between letters, 6 px between
  words).
- Small mono beside Barlow (the size and page count in the title bar,
  recent-file folders, keys in buttons and menus, outline page numbers)
  would sit about 0.65 px high, from the two fonts' hhea metrics.
  `mono_beside_text()` in `src/ui/widgets.rs` drops it onto the same optical
  center. Mono alone in its own box (key caps, page badges) doesn't need it.
- Sentence case everywhere except small labels. Short, plain copy: "Open a
  PDF to read it". Error messages say what happened and stop.

## Icons

Drawn for the app in a hairline style, in `assets/icons`, and compiled in by
`src/assets.rs` (a test there checks the rules below).

- 24 × 24 view box, shown at 16 px.
- `stroke-width="1.5"`, `stroke-linecap="square"`, `stroke-linejoin="miter"`,
  `fill="none"`. Corners are sharp. Curves only where the object is round
  (the magnifier, the open book of the view menu).
- Colors come from the element (`text_color`), never from the SVG.
- The window caption buttons (minimize, maximize, close) are thinner still
  (1 px) and follow the platform's look.
- The app icon (`assets/brand/logo.svg`) is the one place with gradients and
  depth: the same leaf as a real one, folded along its midrib, with a white
  stem, lit from above on a dark tile. Still and Reel are drawn the same way:
  a glass sun on still water, and a metal film reel. `logo-small.svg` is a
  simpler drawing for 16–32 px. The same icon is the mark
  in the title bar, at 16 px, and fills the empty screen beside the text, at
  240 px. Both are rendered from the SVGs by `build.rs`.

## Color

Cool charcoal surfaces shared with Still and Reel, and Leaf's amber accent.

| Token | Hex | Use |
| --- | --- | --- |
| stage | `#111317` | Behind the pages |
| chrome | `#1d2026` | Title bar, control bar, sidebar, find bar |
| elevated | `#262a32` | Menus, dialogs, the shortcuts panel, tooltips |
| border | `#30353e` | Bar edges, dividers |
| border strong | `#3d434e` | Button, input, menu and key outlines |
| hover | `#2a2e36` | Hover fill |
| active | `#343a44` | Pressed or open fill |
| text | `#dce0e5` | Main text |
| text muted | `#a2a8b5` | Secondary text, idle icons |
| text faint | `#6b7280` | Details, separators, hints |
| scrim | stage at 90% | Behind dialogs and the shortcuts panel; page-number pills |
| **accent** | `#e5a34b` | Current page, selected tab, ticks in menus, focused input, primary button, labels. **Per app.** |
| accent hover | `#edb365` | |
| accent subtle | accent at 14% | Current thumbnail and outline row, drop target fill |
| on accent | `#1a1409` | Text on the accent: a near-black tinted toward it |
| danger | `#c42b1c` | Close button hover only |

**The accent marks state** ("this is the current page", "this is selected",
"you are typing here"). Never decoration.

### On the page

These are drawn over the page image, so they are chosen to read on all three
paper tones rather than on the chrome:

| Token | Value | Use |
| --- | --- | --- |
| Light paper | `#ffffff` | Light tone |
| Dark paper | `#1f1f22` | Dark tone: brightness inverted with hue kept, squeezed between `#1f1f1f` and `#dcdcdc` to cut glare |
| Sepia paper | `#f4ecd8` | Sepia tone: page pixels multiplied by the paper color |
| selection | `#74ade8` at 24% | Selected text |
| match | `#ffd54a` at 35% | Find results: a highlighter yellow, apart from the accent |
| current match | `#ff8a00` at 65%, edge `#d39136` | The result Enter moves to |
| skeleton | text or stage at 8% | Line placeholders on a page that hasn't rendered yet |

### Themes

The values above are **Charcoal**, the default theme. The Settings panel
(`Ctrl ,`, the sliders button in the title bar) offers three more built in
(Midnight, Graphite and the light Paper) and an accent on top of any of
them: the app's own, or one of seven shared ones (Cyan, Blue, Violet, Rose,
Orange, Amber, Green). A theme can apply to all three apps or to this one
only.

- **Saving** a theme puts it in the shared library, so Still, Reel and Leaf
  all list it. An accent picked on top of a theme isn't saved until you
  save it.
- **Export** writes the theme as a plain-text `.theme` file to send to
  someone; **Import** adds one to the library. The format is in
  `src/family/palette.rs`.
- Light themes darken the accent to keep it readable on light surfaces.
  Code never names a color itself: it calls `theme::*`, which reads the
  theme in use, so a new color goes in `Palette` (or is worked out in
  `Look::new`) for every app at once.

## Shape and spacing

- **The main window keeps the system's corner radius.** No outer frame.
- Everything inside is nearly square:

  | Element | Radius |
  | --- | --- |
  | Menus, dialogs, the shortcuts panel | 4 px |
  | Buttons, inputs, tabs, tooltips, on-screen messages | 3 px |
  | Chips, menu rows, thumbnails, page pills, keyboard keys | 2 px |

- Title bar 34 px (38 px on macOS, for the traffic lights). Control bar 44 px.
  The sidebar's tab strip and the find bar share one height, 40 px, so their
  bottom rules line up. Icon buttons 30 × 30 with a 16 px icon. Primary and
  ghost buttons 32 px tall with 12 px side padding. Inputs 26 px in the bars,
  32 px in dialogs.
- Spacing steps: 2, 4, 6, 8, 10, 12, 16 px.
- One shadow, only for things that float (menus, dialogs, the shortcuts
  panel): 24 px blur, 8 px down, dark and soft. Pages have their own paper
  shadow so they sit on the stage.

## The window

```text
+- mark  file name  4 pages . 3 KB ---------- open  ?   _  []  x -+  title bar
| PAGES  OUTLINE | find [query        ] Aa  up down  1 of 4     x |  tabs, find bar
| +---------+    |                                                |
| |  page 1 |    |            the pages, on the stage             |
| +---------+    |                                                |
+----------------+------------------------------------------------+
| side  < [1] / 4 >  find    3 characters selected   - 112% +  view more full |
+-----------------------------------------------------------------+  control bar
```

**Title bar: drawn by Leaf.** The window has a transparent system title bar
and Leaf draws its own in the chrome color (`src/ui/titlebar.rs`):

- Windows: the caption buttons are hit-test areas (`window_control_area`)
  that the system treats as native, so snapping and the maximize flyout work.
- macOS: the system's traffic lights sit over the bar, with 76 px left free.
- Linux: Leaf asks for server-side decorations. Where the compositor refuses
  (GNOME on Wayland), it draws the caption buttons and starts window moves
  itself.
- Contents: the sidebar toggle at the far left (`Ctrl B`, as in every app
  with a sidebar), the brand mark, the tabs, then Open and the shortcuts button.
  The current tab, with a small down chevron, is the file name as a button:
  a click opens the file-info panel under it (full path; page count, size,
  "Locked" for a password-protected file; Copy path, Show in folder). Other
  tabs show their full path as a tooltip.
- Tabs (`src/ui/tabs.rs`): with one document the file name is the tab. With
  two or more, a row of tabs, 26 px tall,
  90 to 200 px wide. The current tab sits on the stage color with a hairline
  border; the others are muted text until hovered. The close button shows
  only on the current tab and on hover, so the row stays quiet; a middle
  click also closes. A dragged tab follows the pointer as an elevated chip
  with the float shadow, and the tab it would replace takes the subtle
  accent fill.
- Focus lives in the reading area, never on the window root: GPUI treats a
  mouse-down inside a focusable element as handled, which on Windows would
  stop the title bar from dragging the window.

**Control bar** (`src/ui/bars.rs`): previous page, the
page box, the page count and next page; find. In the middle, the selection
size in faint mono. On the right: zoom out, the zoom menu (showing the
percentage), zoom in; the view menu (page layout and reading tone); the
more menu (copy, save a copy, properties); full screen.

**Sidebar** (`src/ui/sidebar.rs`): Pages and Outline as tracked-capital
tabs, the current one underlined in the accent. Thumbnails carry their page
number in a mono pill at the bottom right (accent on the current page) and,
while searching, a magnifier and the number of results on that page at the
top right. The current outline entry is in the accent. Drag the right edge to
resize. It only shows while a document is open.

**Find bar** (`src/ui/find_bar.rs`): docked above the pages, not over them:
the query, an "Aa" chip for match case, previous and next, the count ("1 of
4", or "No results" in the accent), and close.

**Menus** (`src/ui/menu.rs`) open above the control that opened them, in an
elevated panel. The current choice has an accent tick; shortcuts sit on the
right in faint mono. One is open at a time; Esc or a click anywhere else
closes it, and the button's tooltip is hidden while its menu is open.

**The shortcuts panel** (`?`, `src/ui/help.rs`) slides over the
content from the right edge with a scrim behind, grouped into Document, Tabs,
Pages and View. **Dialogs** (properties, password) are centered over a scrim, with
a 44 px header and a close button.

**Full screen:** the title bar hides and the pages take its room. (Still and
Reel also float and fade their bars; Leaf keeps its control bar, which
holds the page box.)

**Drag and drop:** dropping a PDF anywhere opens it. While dragging, an
accent ring and the subtle accent fill are drawn over the content area. The
ring is an overlay, so it takes no room when nothing is being dragged.

## Motion

- Short and functional: on-screen messages appear and fade (1.6 s, errors
  4.5 s).
- Hover is instant (color only). No scaling, sliding or bouncing.
- One indeterminate loading line along the top of the pages while pages are
  rendering or a search runs. Whatever is ready stays visible underneath, and
  a page that isn't ready shows its skeleton lines in the page tone.

## States

- **Empty** (nothing open), one column centered in the reading area (at
  most 880 px, the leaf at its right): "NO DOCUMENT" in the
  accent, "Open a PDF to read it", one sentence, a primary "Open file" button
  with its shortcut and a ghost "Shortcuts" button, then up to six recent
  files, one line each: the name, then the folder in faint mono. A line too
  long for the column ends in "…", the folder first, and the full path shows
  on hover. The app icon sits to the right, level with the
  text, and is left out when the window is too narrow for both. The sidebar
  is hidden until a document is open.
- **Loading**: the loading line, with the previous page image or a skeleton
  underneath.
- **Error** (a file that won't open), same placement: an alert icon and
  "CAN'T OPEN THIS FILE" in the accent, the file name as the headline, the
  reason, "Open another file" and "Back". With a document already open, the
  error is an on-screen message instead and the document stays.
- **Working**: the selection size in the control bar, result counts in the
  find bar and on thumbnails, and on-screen messages for copy and save.

## Building blocks

In `src/ui/widgets.rs` unless noted, copied from Still:

| Widget | What it is |
| --- | --- |
| `icon_button` | 30 px square, 16 px icon, muted; accent when on; 35% opacity when disabled |
| `primary_button` | Accent fill, icon, label, shortcut in the on-accent color at 60% |
| `ghost_button` | Strong-border outline, label, shortcut in faint mono |
| `chip` | Mono label; accent text on the subtle fill when on ("Aa") |
| `kbd` | A key: mono 11 px on chrome, strong border, 2 px radius |
| `label` | Tracked capitals |
| `tip` | Tooltip: label plus its `kbd` |
| `osd` | On-screen message, top-left of the content, mono, scrim behind |
| `loading_line` | The indeterminate line |
| `brand_mark` | The app icon, 16 px |
| `TextInput` (`ui/input.rs`) | GPUI's text-input example, ported: selection, clipboard, IME, masking for passwords |
| `menu::panel` / `menu::row` (`ui/menu.rs`) | Menu surface and a row with a tick column and its shortcut |
| `scrollbar` (`ui/scrollbar.rs`) | 6 px thumb in a 10 px hit area; drag it or press the track |
