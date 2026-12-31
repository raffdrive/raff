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
  number: "#8a5200"
  number-dark: "#f0b429"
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
  night: "#0a0d14"
  white: "#ffffff"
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
- Tile shapes only as file icons and for progress, never as wallpaper.
- Two switches that are always one press away: list or tiles, slim or wide sidebar.
- Light and dark are equals. Every colour exists in both.

The working name must not become part of the look, because it will change. The star in the corner is a placeholder.

## Rules for every screen

- **Known words.** Call things what every other app calls them: authenticator app, passkey, disabled, theme. Never describe a thing instead of naming it.
- **Same kind, same look.** Two login methods, two kinds of settings, two lists: same line, same place for the button. A difference has to mean something.
- **One main button.** Only one filled blue button per screen. In lists the buttons are only words, because many boxes shout.
- **At once.** What is known shows at once, and the server is asked behind it. What comes next is loaded before anybody asks. Small changes show right away and go back if the server says no. Only what protects an account waits.
- **Say what is going on.** Whatever takes more than a moment shows how much is left, how fast it is and how long it still takes. If something waits or did not work, a plain sentence says why, and what helps.
- **No circles.** Nothing ever turns in a circle, and no plain bar fills. How far something is shows as one row of tiles, see *Tiles for progress*. What is missing shows as a skeleton: grey shapes with the size and place of what comes. Nothing blinks, nothing jumps.
- **What belongs together stands together.** A list has one kind of thing in it. Several settings of one thing get a page or a heading of their own, and the list above has one line for them that says how it is.
- **Only what is of use now.** A panel, a column or a hint without anything to say is not there, and the list gets its room. A line below a name is only there if people would do something wrong without it, never to explain the name.
- **Everybody.** Every screen works with a keyboard, a screen reader, letters twice the size, right to left, light and dark.

## Colors

Every colour has a dark partner with the same name plus `-dark`.

### Primary
- **Cabinet Blue** (`bar`, `button`, `accent`): the sidebar, the one main button on a screen, folder icons and progress. In dark mode these three split into separate blues, so text and shapes stay readable.

### Secondary
- **Brass** (`gold`): the add button on the phone, the account badge, the storage bar and the count on the bell. Nowhere else.
- **Glaze Green** (`second`): every third tile of progress, and the older versions where it shows what takes the space. Also what stands in quotes in program code.

### Neutral
- **Skeletons** use `line`, the same grey as the lines between rows.
- **Paper** (`paper`) is the page, **panel** the details and quick access, **line** separates rows, **field** is the edge of inputs.
- **Ink** (`ink`) for names, **mute** for dates and sizes.
- **Night** (`night`) is what stands around a video and a picture that is being changed, in both modes.
- **White** (`white`) is behind every picture and every page of a PDF, in both modes: many are black on nothing.

### Program code
The same few colours on the web and in the app: `accent` for the words of the language, `second` for what stands in quotes, `number` for numbers, `mute` for remarks, `ink` for the rest. In the app, a text lies on `night` in both modes and takes the dark colours.

### Other themes
Green, purple, brown and grey are the blue theme turned to another hue: as light, as dark and as readable. `web/themes.ts` makes them for the web and for Android, so a colour is only ever chosen here, for blue. Gold, red and the kinds of files are the same in every theme. Where this text says blue, it means the colour of the theme.

### File kinds
`pdf` red, `doc` blue, `sheet` green, `picture` ochre, `video` purple, `zip` grey. Used only inside file icons.

### Named Rules
**The Same Folder Rule.** Every folder has the same icon in the same blue. No folder gets its own colour or pattern.

**The Red Means Trouble Rule.** `danger` is only for something that went wrong or is about to be lost. It always comes with words, never colour alone.

## Typography

**One family:** Readex Pro, with the system font behind it. It has Latin and Arabic letters drawn to match. We ship the font with the app, never from another server.

### Hierarchy
- **Title** (600, 27px, phone 21px): the name of the open folder. One per screen.
- **Subtitle** (600, 17.5px): the file name in the details.
- **File name** (500, 15px, phone 15.5px): rows and tiles.
- **Body** (400, 14.5px): everything else. Numbers have equal widths so columns line up.
- **Small** (400, 12.5px): the second line in tiles. Nothing is smaller, only the count on the bell.

With large letters rows grow in height, buttons go below, and text is never cut to keep a row short. What somebody types is 16px on the phone, or Safari zooms in.

## Layout

| Window width | Side bar | Details |
|---|---|---|
| Phone, under 600px | Bottom bar with 4 places at most | A drawer from below |
| 600 to 1099px | Slim | The panel lies over the end of the screen |
| 1100px and up | Slim or wide, the user chooses | The panel is beside the list or the open file, 380px, only while it has something to show |

- The phone has the blue bar at the top, 56px, with the title of the screen. It stays there while scrolling. The bottom bar is paper with a line above, 56px, and only the icon of the current place has a small pill behind it.
- The gesture line and the camera belong to the phone. Bars reach there only with their colour, never with something to read or press.
- List rows are 46px on the web and 66px on the phone. Tiles of files are at least 170px wide, those of folders 220px, and as many fit in a row as there is room for.
- Everything you can press is at least 44px on the web and 48dp on Android.
- Quick access is only on the start page: one row, four things at most, and it folds away.
- Right-to-left languages mirror the whole layout. Arrows that mean back and forward turn too, but what plays a film never does. File names keep their own direction, and several things on one line go through `line`, so names and dates do not mix. German and French need more room than English: nothing has a fixed width because an English word fits.

## Elevation & Depth

Flat. Depth comes from paper, panel and the blue sidebar. Only two things float: the add button on the phone (`0 8px 18px rgb(6 14 34 / 0.3)`), and menus and dialogs with the same shadow.

## Shapes

Gently rounded, and rounder as things get bigger: 2px for progress tiles, 6px for icons, 10px for buttons and rows, 16px for panels. Icons are Lucide, 1.75px lines. File icons are white shapes on a coloured square.

## Components

### List or tiles
One switch, top right above the files, with both icons visible and the current one filled. Pressing it anywhere changes the view. On the phone it is one 48dp button in the sort row that shows the view you would get.
- **List:** folders first, then files, with columns for name, state, changed and size.
- **Tiles:** folders as small equal cards, then files with a large picture. A file without a picture shows its icon.
- The choice counts for every folder and is remembered on that device. The scroll position and the selection stay.
- A long list has a handle at its edge on the phone. Pulling it says where one is: a letter, a date or a size.

### Pictures of files
A photo, a film or a PDF shows itself wherever there is room for it. In a line that is small, so only photos and films do, and everything else keeps its icon. The small picture is there first and becomes sharp in place, without a jump.

### An open file
The file has the whole screen, and a bar above it has what one can do with it.
- It is as big as there is room for. Buttons, `+` `-` `0`, Ctrl with the wheel, two fingers and two taps make it bigger, and what is under the mouse or between the fingers stays there.
- Swipes and arrow keys go to the next file. When this one is wider than the screen, they move it instead.
- A picture can be turned, flipped, cut and made smaller. The file gets a new version, so there is always a way back.
- A film has the buttons that everybody knows from films: press it to stop, twice for full screen, on a phone twice at the side for 10 seconds. While somebody watches, they go away. While it loads, they stay and the line breathes.
- Its details stand beside it and stay while one goes to the next file.
- Every kind of file opens in here that can be shown at all, whatever its name says. If one cannot, a sentence says why, with a button to download it.

### Search
One field for everything. Names come first, then what is written in files, with a piece of the text around the words. What was found stands out by its weight, not only by colour. If files are still being read, it says so: nobody should think that something is gone.

### Keyboard
Everything works without a mouse. Shortcuts are the ones people know from other drives, and `?` shows them all. A letter alone goes to the file that begins with it, so shortcuts have Shift or Ctrl. What the menu can do, the keys can do.

### Slim or wide sidebar
The button is first in the top bar, always in the same spot next to the sidebar.
- **Slim** (104px): icon above a short word. **Wide** (240px): icon, full name and account name. Both show below how much storage is used.
- The list gets narrower, and no button jumps to another place. Remembered on that device.

### Tiles for progress
One row of small tiles that fills from the reading start, for everything that takes a while: uploads, opening a file, the virus scanner, copying. If nobody knows how much is left, all tiles are filled and breathe. Words beside them always say what goes on. Never more than one row. Screen readers get a normal progress bar with the same numbers.

### Upload line
Two short lines above the tiles: how many of how many and how long is left, and below that smaller how much of how much and how fast. What is there still counts while it is paused or offline.

### Where a file is
The details of a file or folder always name the folder it is in, wherever somebody opened them, and a press goes there. The name alone is enough.

### Links on the web
Whatever opens a file or a folder is a link. The middle button opens it in another tab, also beside its name.

### File states
Shown in the row as icon plus words, and only what matters there: shared with a count, public, virus found. How the virus check went stands in the details. What is on its way stands together in one line at the bottom: how much of it is done, how long it still takes, and what did not work with "Try again". It comes after half a second, like everything that says that something goes on, and whoever sees the new files in front of them reads nothing at the end. On an iPhone it stands right on the bar at the bottom, and since iOS 26, where that bar floats, in the capsule that iOS has above it.

### Buttons
Filled blue for the main one, soft blue for others, only words in the lines of a list. Hover is one step darker, disabled is 45% opacity and says why. While a button works, it keeps its words and its width and breathes.

### Nothing from the browser
Lists to choose from, calendars, hints, warnings and questions are drawn by Raff, in its own look and language. What a browser or a system draws by itself looks different on every device. Only what nobody else can do stays with the system: choosing files, and sending something to another app.

### Panel and window
What somebody asks for decides how it looks, never the place where they asked.
- **Reading about something**, like the details of a file: the panel at the end of the screen, beside the list or the open file. Without room it lies over them. If it is there already, its edge lights up for a moment. A menu never moves the list behind it.
- **Doing something**, like rename, move, share or delete: a window in the middle. If everything in it happens at once, like sharing or tags, it has an X and no button at the end.

### Drawer
On the phone, menus and everything that is only for looking or choosing come from below: a small handle on top, a title, and then the list. Pull it down, press next to it, or go back, and it is gone. What is behind it can never be pressed, on no screen. Where somebody types or decides something, the window stays in the middle, and a press next to it does nothing.

### Settings
What belongs together stands on one panel with a title above. Every line: icon, name, how it is now, and one button that says what happens. What belongs to the line above has no icon. A list that can grow ends with the button for one more. What the server fixes with environment variables is shown without a button, and says so. Lists that are the page itself, such as files and people, stand on paper without a panel.

### Focus
A 3px ring in `accent`, 2px away from the control. On the blue sidebar the ring is white, and dark blue on its white current place.

### Empty, loading, offline
- **Empty folder:** one sentence, and on the web a hint that you can drop files.
- **Loading:** the real frame, titles and buttons are there from the start, only the unknown parts are skeletons, as tall as they were the last time. They become visible after 100 ms, so a quick answer does not flicker. Every new screen brings its skeleton with it, and `web/tests/feel.test.ts` looks for blinks and jumps.
- **Asking again:** the last answer stays until the new one is there, and turns pale if that takes a moment. "Nothing found" is only said when it is sure. What comes later stands at the end, so nothing moves away from under a finger.
- **Offline:** what is known already stays usable, and one line at the bottom says so.

### Motion
150 to 200 ms, easing out, and only when something changes: the sidebar width, the view switch, a new row. A finished upload tile fades in. Only waiting moves by itself: skeletons and working buttons breathe, 900 ms to and fro. With "reduce motion" on, everything switches at once.

### Android
Built from Google's own Compose Material 3 parts with these colours and shapes, so back gesture, dialogs, text fields and selection behave like the phone. Raff's colours always win over the wallpaper colours. Tablets and unfolded phones use the slim sidebar. From about 840 dp on, a file opens beside its list and one button gives it the whole screen. Going to another place closes it, because it belongs to that list.

## Do's and Don'ts

### Do:
- **Do** say truthfully where a file is: on this phone, on its way, on the server, or being checked.
- **Do** keep both switches one press away, not inside a settings page.
- **Do** ask before what nobody can take back, and say what will be gone. Ask too before something big begins, like all photos of a phone: say how much it is and let somebody choose. A folder never comes from nowhere: suggest one with a name, and somebody creates it with a press or takes another. Everything else happens at once, with a way back.
- **Do** show more when somebody presses something that is going on. Only its own switch or button stops it. What stands in the notifications of a phone goes away as soon as nothing moves.
- **Do** use the named colours in code. Every one of them can be another one in another theme.
- **Do** check every screen in light, dark, list, tiles, slim, wide and right-to-left.

### Don't:
- **Don't** explain what a name says already. A second line is there for something new: how it is now, or what somebody cannot know.
- **Don't** give single folders a colour, a pattern or a large card.
- **Don't** use star patterns as backgrounds.
- **Don't** use more than one row of tiles for progress.
- **Don't** move a button to another place when the sidebar changes width.
