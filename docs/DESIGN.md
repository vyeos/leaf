# Design

How Leaf looks and why. It follows the house design, the same in
[Still](https://github.com/vyeos/still), [Reel](https://github.com/vyeos/reel)
and Leaf: soft panels, thin borders, quiet fills, islands floating over the
content, and one accent. The first part of this file is what all three share;
the second, from [Leaf's window](#leafs-window) on, is Leaf's own.

## Principles

1. **The content is the interface.** The window is mostly the document.
   The controls float over the pages on small islands and get out of the way
   in full screen. The pages keep the reader's chosen tone and never take on
   the window's colors.
2. **Quiet.** Everything is a thin veil of the foreground over the
   background. The accent is the only color, and it means something: this is
   on, this is selected, this is the one thing to do.
3. **Soft, not decorated.** Rounded panels, one hairline border, one shadow
   under what floats. No gradients, glows or tracked capitals. The app icon is
   the one thing with depth.
4. **Everything has a key.** Every action has a shortcut, tooltips name it,
   and `?` lists them all. Tab goes through the controls, Enter or Space
   presses the one with the ring, and Esc goes back to the content.
5. **Few settings.** Settings offers what most people would look for; the
   theme file has the rest.

## Shared keys

The apps answer the same keys for the actions they share. On macOS, Ctrl is
Cmd.

| Action | Keys |
| --- | --- |
| Full screen | `F` or `F11` |
| Leave full screen | `Esc`, once nothing else is open to close |
| Shortcuts | `?` |
| Settings | `Ctrl ,` |
| Show / hide the sidebar | `Ctrl B` |
| Zoom in / out | `Ctrl =` / `Ctrl -` |
| Fit page | `Ctrl 0` |
| Actual size | `Ctrl 1` |
| Fit width | `Ctrl 2` |

A shared action gets one key (two at most), not a key for every habit.

## The theme file

One file sets the look of every app: `theme.toml` in the folder the apps share
(`%APPDATA%\vyeos`, `~/Library/Application Support/vyeos`,
`~/.config/vyeos`). Open apps pick up a change within two seconds.

```toml
[look]                   # every app
background = "#141417"
foreground = "#fafafa"   # every grey, border and fill is mixed from these two
accent = ""              # "" = each app's own
corners = "soft"         # sharp, soft, round
bars = "islands"         # islands, bar
font = ""                # "" = Segoe UI Variable on Windows
mono_font = ""           # "" = JetBrains Mono
text_size = 100          # percent, 80 to 130

[leaf]                   # only what is different in Leaf
corners = "round"
```

Settings > Look changes the same file, for all apps or only this one: the
fonts too, from what is installed, and the text size. Any other color is for
the file. Everything drawn has to
work in all of it: light and dark, each kind of corners, 80 to 130% text,
islands and one bar, and a change between them while the app runs.

## Color

Worked out in `src/family/look.rs` from the background, the foreground and the
accent. Drawing code calls `theme::*` and never names a color itself.

| Function | What it is | Use |
| --- | --- | --- |
| `window` | the background | title bar, sidebar, empty and error screens |
| `stage` | background toward black, solid | behind the pages |
| `elevated` | a step above the background, solid | islands, messages, menus, dialogs, tooltips |
| `scrim` | black at 50% | behind a dialog |
| `border`, `border_strong` | foreground at 8%, 14% | dividers and controls; things that float |
| `fill`, `hover`, `active` | foreground at 6%, 9%, 14% | at rest; under the pointer; selected, open or pressed |
| `track` | foreground at 18% | scroll bars |
| `text`, `text_muted`, `text_faint` | foreground, 30% and up to 48% toward the background, `text_faint` never below 4.5 to 1 | main text; labels and idle icons; details and hints |
| `accent`, `accent_hover` | Leaf's is `#ebb83c`, gold | what is on, the current page, the primary button |
| `accent_subtle` | accent at 16% | behind something that is on |
| `on_accent` | near-black or white, whichever reads | text on the accent |
| `danger`, `on_danger` | `#f87171`, and what reads on it | errors; the close button under the pointer |

On a light background the accent is darkened until it reads. Something that is
on has the accent on `accent_subtle`; one choice among several has `active`
behind it and plain text.

## Type

| Role | Size | Weight |
| --- | --- | --- |
| Interface text | 13 | Regular; Medium for names and buttons |
| Buttons, tooltips, messages | 12.5 | Medium |
| Group heading | 12.5 | SemiBold, `text_muted` |
| Numbers that change, paths, keys | 11–12, mono | Regular |
| Page or dialog title | 16–17 | SemiBold |
| Empty screen headline | 22 | SemiBold |

- Windows' own Segoe UI Variable, and JetBrains Mono for numbers and keys, as in
  Hull, until other fonts are chosen in Settings. macOS and Linux get Barlow Semi
  Condensed for Segoe. The apps carry JetBrains Mono and Barlow (`assets/fonts`,
  SIL Open Font License).
- Every size goes through `fs()`, which applies the theme's text size.
- Sentence case everywhere. Short, plain copy: "Open a PDF to read it". An error says
  what happened and stops.

## Shape and spacing

| Element | Size | Radius |
| --- | --- | --- |
| Dialog, Settings | 20 px inside | 16 |
| Island, on-screen message | 42 px tall, 5 px inside | 14 |
| Menu, file info | 5 px inside | 12 |
| Title bar cluster | 32 px tall | 10 |
| Button, icon button, field, segments | 30 px tall | 9 |
| Menu row, chip | 30, 28 px tall | 8 |
| Key cap | 20 px tall | 5 |

- Every radius goes through `r()`, which applies the theme's corners; full
  rounds through `pill()`.
- Spacing steps: 2, 4, 6, 8, 10, 14, 20 px. Islands stand 14 px from the edge
  and 8 px apart.

## Icons

- 24 × 24 view box, shown at 16 px. Strokes 1.7, round caps and joins, 2–3 px
  corners on boxes.
- They are in `src/family/icons`, the same files in every app, and Hull draws
  the same shapes. The same action has the same icon everywhere.
- Color comes from the element, never from the SVG.
- The window's buttons are drawn like the rest: 31 px boxes with the same
  hover, in the title bar's row. Close turns `danger`, with `on_danger` on it.
- **The app icon** (`assets/brand/logo.svg`) is an amber leaf folded along its
  midrib, with a white stem, on a near-black tile lit from above. It is amber
  where the accent is gold. `logo-small.svg` is a simpler drawing for
  16–32 px. `build.rs` renders both.

## Motion

- Ease-out, 180 ms for what appears, 160 ms for a switch. What a key opens
  many times a day (Settings, dialogs, find) doesn't animate, and hover is instant.
- With Windows' animation effects off, nothing moves (`theme::still()`).

## Keys and focus

- What is open over the content has the keys: a menu, a dialog or Settings.
  Behind Settings only its own keys, `?` and `Esc` still work; behind a dialog
  or a menu nothing does. A picture never turns because someone typed in Settings.
- A dialog takes the keys as it opens, Tab stays inside it, and what had them
  gets them back.
- The ring is 2 px of the accent (of the text on an accent button), inside the
  control, so nothing moves. It shows only after Tab: a click presses a button
  but leaves the keys with the content.
- The thumbnails and the tabs are one stop each for Tab, however many there are:
  the arrows, Home and End go through them (`src/ui/list_stop.rs`).
- A right click opens a menu of what can be done there, the shortcut beside
  each row. What can't be done now is dimmed, not left out.

The widgets that follow all this are in `src/family/kit.rs`. Use them before
drawing something new, and change them in every app or in none. GPUI has no
text input or scroll bar: the first is `src/family/input.rs`, and Leaf has its
own `src/ui/scrollbar.rs`.

## Leaf's window

```text
( side  Field notes.pdf v x   Mixed sizes.pdf   + )        ( open keys settings )  _ [] x
 ( Pages | Outline ) |                                        ( query  3 of 12  Aa ^ v x )
  +---------+        |              the pages, on the stage
  |  page 1 |        |
  +---------+        |
  the thumbnails     |      ( < 12 / 340 > )  ( - 116% + )  ( view find full more )
```

**Title bar.** At the left, the sidebar's toggle (in the accent while it is
open), the tabs, and the button for another. At the right, the update button
when there is an update, then Open, Shortcuts and Settings. The rest drags the
window, and some of it is always left empty for that.

**Tabs** are always shown, as in a browser: 30 px tall, 104 to 220 px wide, in
`text_muted`.

- The active one has `active` behind it and a small chevron: it is the file's
  name as a button. The panel under it has the full path, the page count, the
  size ("Locked" if it has a password), Copy path and Show in folder. Other
  tabs show their path as a tooltip.
- The close button shows on the active tab and on hover; a middle click closes
  too.
- With many tabs the widest give way first, names end in "…", and once all are
  104 px the row scrolls, with the active tab kept in view. The new-tab button
  stays where it is.
- A dragged tab follows the pointer as a small panel and leaves a faint copy
  where it will land.

**The sidebar** has the window's color, with a hairline toward the
pages. Pages and Outline are segments at its top. Drag its edge to make it 170
to 420 px wide; it always leaves the pages 320 px.

- A thumbnail has 5 px corners and its page number in a small badge. The
  current page has an accent outline and its number on the accent. While
  finding, a second badge counts the matches on that page.
- Outline rows are 32 px tall. The current section has `active` behind it and
  its page number in the accent.

**The controls** are three groups. With islands they are centered in the page
area, not under the sidebar; with one bar, the view group goes to the far end.

| Group | Controls |
| --- | --- |
| Pages | previous, the page field "12 / 340", next |
| Zoom | zoom out, the level and its menu (fit width, fit page, actual size, presets), zoom in |
| View | the view menu (page layout, reading tone), find, full screen, more (copy, save a copy, properties) |

- A press on the page field takes the whole number, to type another; Enter
  goes there, Esc backs out.
- The page field and the zoom level have room for their longest value, so
  nothing moves under the pointer.
- Where they don't fit side by side (the window goes down to 640 × 420) the
  groups wrap onto more rows, and the pages keep clear of those too.
- With nothing open there are no controls.

**The pages** run under the islands. `Frame` in `src/viewer/layout.rs` has the
rules:

| | Page area | Below the last page | Fit page |
| --- | --- | --- | --- |
| Islands | the window less the title bar and the sidebar | the islands and 14 px around them | clear of the islands |
| One bar | less the bar, and the find bar while it is open | 24 px | the whole area |
| Full screen | everything but the sidebar | the controls' height | the whole height: the controls come and go |

A page is paper: 3 px corners and a soft shadow (`page_shadow`), no border. The
scroll bars are 4 px rounded thumbs (`track`) at the edge, in a 10 px strip
that takes the pointer.

**The find bar** is an island at the top right of the page area or, with one
bar, a 46 px row under the title bar, level with the sidebar's segments. The
count ("3 of 12", or "No results" in `danger`) is inside the field; after it
come match case, previous, next and close. Results are scrolled clear of the
bar and the islands.

**The selection's size** ("235 characters selected") shows in a small note at
the bottom left of the pages, above the islands where they leave it no room
beside them. The pointer goes through it.

**Copying an area.** The pointer is a crosshair until the box is drawn or Esc ends
it, and a message says what to do. The box has a hairline in the accent and the
selection's tint inside, and no handles: a box that came out wrong is drawn again.

**Full screen.** What the title bar holds and the controls float over the pages,
on islands or on two bars, and fade out after 2 s without the pointer moving,
with the cursor. They stay while the pointer is over them, while a menu, a
dialog, Settings or the find bar is open, and while typing a page number. The
sidebar keeps its place.

**Dialogs.** Properties is a list with a line between rows. The password prompt
names the file; a wrong password says so in `danger`.

**Messages** (copied, saved, an error while a document is open) show at the top
middle of the pages, below the find bar where it is in the way: 1.6 s, errors
4.5 s.

## On the page

These sit over the paper, so they are made for its three tones and not for the
window's background (`src/theme.rs`):

| Token | Value | Use |
| --- | --- | --- |
| Light paper | `#ffffff` | Light tone |
| Dark paper | `#1f1f22` | Dark tone: brightness inverted with hue kept, squeezed between `#1f1f1f` and `#dcdcdc` to cut glare |
| Sepia paper | `#f4ecd8` | Sepia tone: page pixels multiplied by the paper color |
| `selection` | `#74ade8` at 28% | Selected text: blue, so it can't be taken for a match |
| `match_bg` | the accent at 32% | Find results |
| `match_active` | the accent at 50%, 36% on dark paper, with a solid edge | The result Enter moves to |
| `skeleton` | black or white at 8% | Lines on a page that hasn't rendered yet |
| `badge` | black at 62% | Behind the white numbers on thumbnails |

The accent is brought to one lightness for this, whatever the window's
background did to it.

## States

- **Empty**: the app's icon, "Open a PDF to read it", one sentence, Open file
  and Shortcuts, then up to six recent files, as many as the window has the
  height for: the name, and the folder in faint mono, cut short with "…". The
  full path shows on hover.
- **Loading**: a line along the top of the pages while they render or a search
  runs. A page that isn't ready shows its nearest image, or pulsing skeleton
  lines in its tone.
- **Error**: a red mark, "Can't open this file", the file's name and the
  reason, Open another file and Back. With a document open it is a message
  instead, and the document stays.
- **Drag and drop**: a file dropped anywhere opens. While it is held over the
  window, the content has an accent border and `accent_subtle` over it.
