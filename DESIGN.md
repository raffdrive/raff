---
name: Raff
description: Calm blue file app with small tile icons, for web and Android
colors:
  paper: "#ffffff"
  paper-dark: "#10141f"
  panel: "#f3f6fd"
  panel-dark: "#181e2e"
  ink: "#10182e"
  ink-dark: "#e8ecf7"
  mute: "#525d78"
  mute-dark: "#a5afc7"
  line: "#dfe5f2"
  line-dark: "#2a334a"
  field: "#8791a9"
  field-dark: "#66718d"
  bar: "#1c3f94"
  bar-dark: "#172c66"
  bar-ink: "#dbe5ff"
  bar-ink-dark: "#c9d6fb"
  bar-on: "#ffffff"
  bar-on-dark: "#2f52b3"
  bar-on-ink: "#17357e"
  bar-on-ink-dark: "#ffffff"
  button: "#1c3f94"
  button-dark: "#3a64d4"
  button-ink: "#ffffff"
  button-ink-dark: "#ffffff"
  soft: "#e9eefb"
  soft-dark: "#202a44"
  soft-ink: "#17357e"
  soft-ink-dark: "#b9ccff"
  selected: "#e0e8fa"
  selected-dark: "#263a72"
  accent: "#1c3f94"
  accent-dark: "#8fb0ff"
  second: "#0f7478"
  second-dark: "#45b8b4"
  track: "#d5ddef"
  track-dark: "#2c3650"
  gold: "#f0b429"
  gold-dark: "#f0b429"
  gold-ink: "#221802"
  gold-ink-dark: "#221802"
  danger: "#b3261e"
  danger-dark: "#ff9d92"
  pdf: "#b3412a"
  pdf-dark: "#c9563d"
  doc: "#1c4e9c"
  doc-dark: "#3a74d0"
  sheet: "#0f7478"
  sheet-dark: "#1b8689"
  picture: "#b06a0c"
  picture-dark: "#b8741a"
  video: "#5a3b86"
  video-dark: "#7d57b4"
  zip: "#4f5b73"
  zip-dark: "#65738f"
typography:
  title: { fontFamily: "Readex Pro Variable, Readex Pro, system-ui, sans-serif", fontSize: "27px", fontWeight: 600, lineHeight: 1.25, letterSpacing: "-0.015em" }
  title-phone: { fontFamily: "Readex Pro", fontSize: "21px", fontWeight: 600, lineHeight: 1.25, letterSpacing: "-0.01em" }
  subtitle: { fontFamily: "Readex Pro Variable, Readex Pro, system-ui, sans-serif", fontSize: "17.5px", fontWeight: 600, lineHeight: 1.3 }
  file-name: { fontFamily: "Readex Pro Variable, Readex Pro, system-ui, sans-serif", fontSize: "15px", fontWeight: 500, lineHeight: 1.4 }
  body: { fontFamily: "Readex Pro Variable, Readex Pro, system-ui, sans-serif", fontSize: "14.5px", fontWeight: 400, lineHeight: 1.4, fontFeature: "tnum" }
  small: { fontFamily: "Readex Pro Variable, Readex Pro, system-ui, sans-serif", fontSize: "12.5px", fontWeight: 400, lineHeight: 1.4 }
rounded:
  progress: "2px"
  icon: "6px"
  control: "10px"
  card: "11px"
  panel: "16px"
  add-button: "18px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "12px"
  lg: "16px"
  xl: "28px"
  gutter: "32px"
components:
  button-primary: { backgroundColor: "{colors.button}", textColor: "{colors.button-ink}", rounded: "{rounded.control}", height: "46px", padding: "0 17px" }
  button-quiet: { backgroundColor: "{colors.soft}", textColor: "{colors.soft-ink}", rounded: "{rounded.control}", height: "46px", padding: "0 17px" }
  search-field: { backgroundColor: "{colors.paper}", textColor: "{colors.mute}", rounded: "{rounded.control}", height: "46px" }
  list-row: { textColor: "{colors.ink}", typography: "{typography.file-name}", height: "46px" }
  list-row-selected: { backgroundColor: "{colors.selected}", textColor: "{colors.ink}", rounded: "{rounded.control}" }
  side-bar-slim: { backgroundColor: "{colors.bar}", textColor: "{colors.bar-ink}", width: "104px" }
  side-bar-wide: { backgroundColor: "{colors.bar}", textColor: "{colors.bar-ink}", width: "240px" }
  side-bar-item-active: { backgroundColor: "{colors.bar-on}", textColor: "{colors.bar-on-ink}" }
  add-button-phone: { backgroundColor: "{colors.gold}", textColor: "{colors.gold-ink}", rounded: "{rounded.add-button}", size: "60px" }
---
# Design System: Raff

## Overview

**Creative North Star: "The Tiled Filing Cabinet"**

A quiet blue cabinet. The drawers are plain and all alike. The only decoration is on the small labels: every kind of file has its own tile shape, like a single piece from a Moroccan wall.

The list is the product, so everything else steps back. Anyone who knows Google Drive finds every control where they expect it.

**Key Characteristics:**
- One strong blue, white paper, and a little gold.
- Tile shapes only as file icons and in the upload line, never as wallpaper.
- Two switches that are always one press away: list or tiles, slim or wide side bar.
- Light and dark are equals. Every colour exists in both.

The working name must not become part of the look, because it will change. The star in the corner is a placeholder.

## Colors

Every colour has a dark partner with the same name plus `-dark`.

### Primary
- **Cabinet Blue** (`bar`, `button`, `accent`): the side bar, the one main button on a screen, folder icons and progress. In dark mode these three split into separate blues, so text and shapes stay readable.

### Secondary
- **Brass** (`gold`): the add button on the phone, the account badge and the storage bar. Nowhere else.
- **Glaze Green** (`second`): every third tile in the upload line. Nowhere else.

### Neutral
- **Bones** use `line`, the same grey as the lines between rows.
- **Paper** (`paper`) is the page, **panel** the preview and quick access, **line** separates rows, **field** is the edge of inputs.
- **Ink** (`ink`) for names, **mute** for dates and sizes.

### File kinds
`pdf` red, `doc` blue, `sheet` green, `picture` ochre, `video` purple, `zip` grey. Used only inside file icons.

### Named Rules
**The Same Folder Rule.** Every folder has the same icon in the same blue. No folder gets its own colour or pattern.

**The Red Means Trouble Rule.** `danger` is only for something that went wrong or is about to be lost. It always comes with an icon and words, never colour alone.

**The No Circles Rule.** Nothing ever turns in a circle, on no screen, in no button and in no app. What is not there yet shows as bones: grey shapes with the size and place of what comes.

**The At Once Rule.** Whatever we know already is on the screen at once, and the server is asked behind it. Whatever somebody will probably need next is loaded before they ask. A small change that nearly always works shows at once too: if the server says no, it goes back and says why. Only what protects an account waits for the answer.

## Typography

**One family:** Readex Pro, with the system font behind it. It has Latin and Arabic letters drawn to match. We ship the font with the app, never from another server.

### Hierarchy
- **Title** (600, 27px, phone 21px): the name of the open folder. One per screen.
- **Subtitle** (600, 17.5px): the file name in the preview.
- **File name** (500, 15px, phone 15.5px): rows and tiles.
- **Body** (400, 14.5px): everything else. Numbers have equal widths so columns line up.
- **Small** (400, 12.5px): the second line in tiles. Nothing is smaller.

Whoever needs large letters gets them: every screen also works with letters twice the size, on the web and with `sp` on Android. Rows grow in height, buttons go below, and text is never cut to keep a row short. What somebody types is 16px on the phone, or Safari zooms in.

## Layout

| Window width | Side bar | Preview |
|---|---|---|
| Phone, under 600px | Bottom bar with 4 places at most | Full screen |
| 600 to 1099px | Slim | Opens over the list |
| 1100px and up | Slim or wide, the user chooses | Beside the list, 380px |

- The phone has the blue bar at the top, 56px, with the title of the screen. It stays there while scrolling. The bottom bar is paper with a line above, 56px, and only the icon of the current place has a small pill behind it.
- The gesture line, the camera and round corners belong to the phone. Bars reach into those places with their colour only, and nothing to read or press is there. Browsers move the line in and out while scrolling, so the bottom bar keeps its room from the start.
- List rows are 46px on the web and 66px on the phone. Tiles are at least 170px wide, and as many fit in a row as there is room for.
- Everything you can press is at least 44px on the web and 48dp on Android.
- Quick access is only on the start page: one row, four things at most, and it folds away.
- Right-to-left languages mirror the whole layout. File names keep their own direction.

## Elevation & Depth

Flat. Depth comes from paper, panel and the blue side bar. Only two things float: the add button on the phone (`0 8px 18px rgb(6 14 34 / 0.3)`), and menus and dialogs with the same shadow.

## Shapes

Gently rounded, and rounder as things get bigger: 2px for upload tiles, 6px for icons, 10px for buttons and rows, 16px for panels. Icons are Lucide, 1.75px lines. File icons are white shapes on a coloured square.

## Components

### List or tiles
One switch, top right above the files, with both icons visible and the current one filled. Pressing it anywhere changes the view. On the phone it is one 48dp button in the sort row that shows the view you would get.
- **List:** folders first, then files, with columns for name, state, changed and size.
- **Tiles:** folders as small equal cards, then files with a large picture. A file without a picture shows its icon.
- The choice counts for every folder and is remembered on that device. The scroll position and the selection stay.

### Slim or wide side bar
The button is first in the top bar, always in the same spot next to the side bar.
- **Slim** (104px): icon above a short word. **Wide** (240px): icon, full name, storage used and account name.
- The list gets narrower, and no button jumps to another place. Remembered on that device.

### Upload line
One row of small tiles that fills from the reading start, with a sentence above it: how many of how many, and how long is left. Never more than one row. Screen readers get a normal progress bar with the same numbers.

### File states
Shown in the row as icon plus words: uploading with percent, checking for viruses, shared with a count, public, not uploaded, virus found. "Not uploaded" always offers trying again.

### Buttons
One filled blue button per screen. The rest are quiet (soft blue). Hover is one step darker, disabled is 45% opacity and says why. While a button works, it keeps its words and its width and breathes.

### Focus
A 3px ring in `accent`, 2px away from the control. On the blue side bar the ring is white, and dark blue on its white current place.

### Empty, loading, offline
- **Empty folder:** one sentence, the upload button, and on the web a hint that you can drop files.
- **Loading:** first, avoid it. All places load quietly once the app is open, a link loads its screen as soon as a finger or the mouse reaches it, and what was seen in the last hour stays. What is still missing shows as bones.
- **Bones:** the real frame, titles and buttons are there from the start, and only the unknown parts are bones, in the real row height, so nothing jumps when the content comes. They keep their place at once and become visible after 100 ms, so a quick answer does not flicker. The first moment of the app has bones too, never an empty page. Bones on the screen never blink, and they take the room their part needed the last time.
- **Every new screen brings its bones with it, and is measured.** Without that it is not finished. `web/tests/feel.test.ts` looks at every single frame for blinks and jumps, and `./check speed` says how long a slow phone waits. Going from place to place takes less than 100 ms.
- **Offline:** what is saved on the phone stays usable, and one line at the top says so.

### Motion
150 to 200 ms, easing out, and only when something changes: the side bar width, the view switch, a new row. A finished upload tile fades in. Only waiting moves by itself: bones and working buttons breathe, 900 ms to and fro. With "reduce motion" on, everything switches at once.

### Android
Built from Google's own Compose Material 3 parts with these colours and shapes, so back gesture, dialogs, text fields and selection behave like the phone. Raff's colours always win over the wallpaper colours. Tablets and unfolded phones use the slim side bar.

## Do's and Don'ts

### Do:
- **Do** say truthfully where a file is: on this phone, on its way, on the server, or being checked.
- **Do** keep both switches one press away, not inside a settings page.
- **Do** use the named colours in code, so other themes stay possible later.
- **Do** check every screen in light, dark, list, tiles, slim, wide and right-to-left.

### Don't:
- **Don't** show a loading circle. Not even a small one, and not in Android's parts either.
- **Don't** give single folders a colour, a pattern or a large card.
- **Don't** use star patterns as backgrounds.
- **Don't** use more than one row of tiles for progress.
- **Don't** move a button to another place when the side bar changes width.
