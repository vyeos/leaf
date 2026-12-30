# Design

How Leaf's window looks and behaves, and why. The colors, shapes, type, motion,
icons, shared keys and the theme file are described once, in
[src/family/README.md](../src/family/README.md); this page is what is Leaf's own.

## What Leaf is after

1. **The page is the brightest and largest thing in the window.** The title bar
   and the sidebar are one quiet color that frames it. The pages keep the
   reader's chosen tone and never take on the window's colors.
2. **Pictures of pages before lists of names.** A recent file is known by its
   cover, a place in a document by its thumbnail, a page layout or a reading
   tone by a small drawing of it.
3. **The current place is always marked the same way:** a soft `active` card
   behind it and its page number in gold. It is so in the thumbnails and in the
   outline.
4. **Gold only for "on" and "here".** Tabs, the sidebar's button and the choices
   in a menu are marked without it.

## The window

```text
 side ( Field notes.pdf v x )  Mixed sizes.pdf   +          ( open keys settings )  _ [] x
 ( Pages | Outline ) .-----------------------------------------------------------
    +---------+     /                                ( find  query  3 of 12  Aa ^ v x )
    |         |     |
    +---------+     |          the pages, on the stage
        11          |
  .-------------.   |
  | +---------+ |   |
  | |         | |   |
  | +---------+ |   |
  |     12      |   |
  '-------------'   |   ( < 12 / 340 > )  ( - 116% + )  ( view find full more )
```

The stage is darker than the frame around it. There is no line between them:
the difference is the edge, and with islands the stage's corner between the
title bar and the sidebar is round (`inner_corner` in `src/ui/mod.rs`).

**Title bar.** At the left the sidebar's toggle, the tabs, and the button for
another. At the right the update button when there is an update, then Open,
Shortcuts and Settings. The rest drags the window, and some of it is always left
empty for that.

**Tabs** are always shown: 30 px tall, 104 to 220 px wide (wider with larger
text), in `text_muted`, without a box around the row.

- The active one has `active` behind it and a small chevron: it is the file's
  name as a button. The panel under it has the folder, the page count, the
  size (and "Protected" if it has a password), Copy path and Show in folder. Other
  tabs show their path as a tooltip.
- The close button shows on the active tab and on hover; a middle click closes
  too.
- With many tabs the widest give way first, names end in "…", and once all are
  104 px the row scrolls, with the active tab kept in view. The new-tab button
  stays where it is.
- A dragged tab follows the pointer as a small panel and leaves a faint copy
  where it will land.

**The sidebar** has two segments at its top, Pages and Outline. Drag its edge
to make it 170 to 420 px wide; it always leaves the pages 320 px.

- A thumbnail stands on a card that shows only under the pointer (`hover`) and
  for the current page (`active`). The page's number is under it, never on it:
  plain, or on gold for the current page. While finding, the number of matches on
  the page is beside it.
- Outline rows are 30 px tall, 14 px further in for each level. Where there
  are levels, chapters are in `text` and medium. The current section has `active`
  behind it and its page number in gold, and the list scrolls to it when
  reading reaches another section, not while the reader looks around in it.

**The controls** are three groups. With islands they are centered in the page
area, not under the sidebar; with one bar, the view group goes to the far end.

| Group | Controls |
| --- | --- |
| Pages | previous, the page field "12 / 340", next |
| Zoom | zoom out, the level and its menu, zoom in |
| View | the view menu, find, full screen, more (copy, print, save a copy, properties) |

- The page field is plain text until it is pressed. That takes the whole
  number, to type another; Enter goes there, Esc backs out.
- The page field and the zoom level have room for their longest value, so
  nothing moves under the pointer.
- The zoom menu has the three fits with their keys, then six levels to press.
- The view menu shows the page layouts and the reading tones as pictures. It
  stays open after a choice, to compare; a press beside it or Esc closes it.
- Below 456 px of page area the zoom's − and + go; their keys and the menu stay.
  If the groups still don't fit side by side (the window goes down to 640 × 420)
  they wrap, and the pages keep clear of the extra rows too.
- With nothing open there are no controls.

**The pages** run under the islands. `Frame` in `src/viewer/layout.rs` has the
rules:

| | Page area | Below the last page | Fit page |
| --- | --- | --- | --- |
| Islands | the window less the title bar and the sidebar | the islands and 14 px around them | clear of the islands |
| One bar | less the bar, and the find bar while it is open | 24 px | the whole area |
| Full screen | everything but the sidebar | the controls' height | the whole height: the controls come and go |

A page is paper: 3 px corners and a soft shadow (`page_shadow`), no border.

**The scroll bars** are thumbs of 4 px in a strip of 12 px that takes the
pointer, and 7 px wide with the pointer on it. While the pages' thumb is dragged,
a small panel beside it says which page is there ("37 / 500").

While the find bar is open the pages' bar has a mark for each result, 6 px wide
and 2 px high in a weaker accent, and a larger one in the full accent for the
result Enter went to. Pressing the bar at a mark brings that place to the middle
of the view. Marks that touch become one, so a common word fills the bar rather
than blurring it. The Reading page of Settings (`src/prefs.rs`), Leaf's only one
of its own, turns them off.

**The find bar** is an island at the top right of the page area, and the island
is the field: its edge turns gold while it is typed into. With one bar it is
a field in a 46 px row under the title bar, level with the sidebar's segments. The
count ("3 of 12", or "No results" in `danger`) is inside; after it come match
case, previous, next and close. Results are scrolled clear of the bar and the
islands.

**The selection's size** ("235 characters selected") and where a link leads show
in a small note at the bottom left of the pages, above the islands where they
leave it no room beside them. The pointer goes through it.

**Copying an area.** The pointer is a crosshair until the box is drawn or Esc ends
it, and a message says what to do. The box has a hairline in the accent and the
selection's tint inside, and no handles: a box that came out wrong is drawn again.

**Full screen.** What the title bar holds and the controls float over the pages,
on islands or on two bars, and fade out after 2 s without the pointer moving,
with the cursor. They stay while the pointer is over them, while a menu, a
dialog, Settings or the find bar is open, and while typing a page number. The
sidebar keeps its place.

**Dialogs.** Properties has two cards: the file, then what the document says about
itself, with dates as people write them. The password prompt says "This PDF is
locked" and names the file; a wrong password says so in `danger`.

**Messages** (copied, saved, an error while a document is open) show at the top
middle of the pages, below the find bar where it is in the way: 1.6 s, errors
4.5 s.

**Keys.** The thumbnails and the tabs are one stop each for Tab, however many
there are: the arrows, Home and End go through them (`src/ui/list_stop.rs`). A
click leaves the keys with the pages. A right click opens a menu of what can be
done there, the shortcut beside each row; what can't be done now is dimmed, not
left out.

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

The accent is brought to one lightness for this, whatever the window's
background did to it.

## States

- **Welcome, with recent files**: "Pick up where you left off", Open file, and
  up to eight files as cards, four side by side or as many as fit, scrolling
  where the window is low. A card has the first page, the name without ".pdf",
  and the place in it: "Page 12 of 23", or "26 pages" for one not begun. Covers
  fade in as they are drawn. A file that is locked, damaged, on a network drive or
  only in the cloud gets a plain sheet instead, since it can't be read quickly or
  at all. A right click has Open, Show in folder, Copy path and Remove from this list.
- **Welcome, the first time**: the app's icon, "Open a PDF to read it", one
  sentence, Open file and Shortcuts.
- **Loading**: a line along the top of the pages while they render or a search
  runs. A page that isn't ready shows its nearest image, or pulsing skeleton
  lines in its tone.
- **Error**: a red mark, "Can't open this file", the file's name and the
  reason, Open another file and Back. With a document open it is a message
  instead, and the document stays.
- **Drag and drop**: a file dropped anywhere opens. While it is held over the
  window, the content has a round accent ring and `accent_subtle` in it.

## The app icon

`assets/brand/logo.svg` is an amber leaf folded along its midrib, with a white
stem, on a near-black tile lit from above. It is amber where the accent is gold.
`logo-small.svg` is a simpler drawing for 16–32 px. `build.rs` renders both.
