# Launcher

A search box for starting apps, like wofi or Noctalia's launcher: a window centred on the focused
monitor that lists everything Start lists and starts what you pick.

It opens on Tile's focused monitor, which is right even when that monitor has no windows. With
tiling off or paused, it opens on the monitor of the focused window (whatever that window is), or
else the monitor under the pointer.

Open it with the `launcher` dispatcher, which is bound to `Win+R` by default (a bound `Win` key
replaces Windows' own shortcut, here the Run dialog). To use another key, bind it in your config:

```yaml
binds:
  super+space: launcher
```

`tile dispatch launcher` opens it too. It works with tiling off or paused. Pressing the bind
again closes it.

This is not the `Tile.exe --launcher` helper that starts programs with your normal rights; the
launcher uses that helper too, so apps it starts never run as administrator, unless you ask for it
(see [running as administrator](#running-as-administrator)).

## What it lists

Every app in Start's All apps list (`shell:AppsFolder`): desktop programs and Store apps alike,
with their icons. The list is read again in the background each time the launcher opens, so new
installs show up. Hide entries you never want (uninstallers, help files) with `launcher.hide`,
regexes matched against the app's name or id.

Rows with no picture of their own get a symbol from Windows' icon font: a prompt for a command
line to run, a keyboard for a Tile dispatcher, a calculator for a sum, one per kind for the system
items, and a generic app for an app or tray icon whose icon is missing.

Each row shows the app name and its id after it on the same line: the AppUserModelID of a Store
app or the path of a desktop program. With `compact` off, rows are two lines, with the id under the name.

## Your own apps

Add programs Start doesn't list, such as one you built yourself, with `launcher.apps`:

```yaml
launcher:
  apps:
    - name: DAW
      path: ~\dev\daw\target\release\daw.exe
    - name: Notes
      path: '%WINDIR%\notepad.exe'
      args: '"C:\Users\me\notes.txt"'
```

`path` can start with `~` for your user folder and can use `%VARIABLES%`. `args` is optional and
written as on a command line. A program starts in its own folder. These apps are searched,
pinned, hidden and run as administrator like any other.

## Searching

Type to filter. Matching is fuzzy: the letters must appear in order, not next to each other, and
case doesn't matter. Matches are ranked as in Noctalia:

- A match on the app name always beats a match on its id.
- A name that starts with what you typed gets a bonus.
- Letters that start words (`vs` in **V**isual **S**tudio) and runs of consecutive letters score
  higher than scattered ones.
- With `sort_by_usage` on, apps you launch often win close matches, without beating a much
  better match.

Before anything is typed the list shows `pinned` apps first, in their order, then (with
`sort_by_usage`) the 20 most recently launched, newest first, then everything else by name.

### Running as administrator

**Right click** an app for a menu with **Open** and **Run as administrator**, or press
**Shift+Enter** on the selected app. Windows asks for consent unless Tile already runs elevated.
Windows has no consent prompt for Store apps: Tile starts them from its own process, so they
run as administrator only when Tile does, and otherwise it behaves like Open.

## Calculator

Type a sum and its value is the first row: `12 * 3` shows `= 36`. Enter (or a click) copies the
value to the clipboard and closes the launcher. Apps that match the same text are listed under it.

A search counts as a calculation when it has a digit and is more than a bare number, so `7zip`
or `42` stay app searches. It understands:

- `+`, `-`, `*` (or `x` or `×`), `/` (or `÷`), `%` (remainder) and `^` (or `**`), with
  brackets; spaces don't matter, so `5x5` and `5 * 5` are the same
- numbers like `1.5`, `1_000`, `2.5e3` and hex `0x1f` (`0x` is always hex, never times zero)
- `pi`, `tau` and `e`
- `sqrt`, `cbrt`, `abs`, `ln`, `log` (base 10), `log2`, `exp`, `sin`, `cos`, `tan`, `asin`,
  `acos`, `atan` (radians), `floor`, `ceil` and `round`, as `sqrt(2)`

A sign binds looser than `^`, so `-2^2` is -4. Multiplication is never implied: write `2 * pi`,
not `2pi`. Set `calculator: false` to switch it off.

### Unit conversion

A sum followed by a unit, then `in` or `to` and another unit, converts it: `5 km in mi` shows
`= 3.1068559612 mi` and `20 c in f` shows `= 68 °F`. Enter copies the result. The amount can be a
calculation (`2 * 3 hours in min`). Units convert only within their kind:

- length: `mm`, `cm`, `m`, `km`, `in`, `ft`, `yd`, `mi`, `nmi`
- mass: `mg`, `g`, `kg`, `t`, `oz`, `lb`, `st`
- volume: `ml`, `l`, `tsp`, `tbsp`, `floz`, `cup`, `pt`, `qt`, `gal`
- time: `ms`, `s`, `min`, `h`, `d`, `wk`
- data: `b`, `kb`, `mb`, `gb`, `tb` (powers of 1000) and `kib`, `mib`, `gib`, `tib` (powers of 1024)
- speed: `mps`, `kph`, `mph`, `kn`
- area: `m2`, `km2`, `ha`, `ft2`, `mi2`, `acre`
- temperature: `c`, `f`, `k`

Common long names and plurals work too (`kilometres`, `feet`, `celsius`).

## Commands

There is no prefix: commands are results like any other, after the apps and system items. What
you type can match:

- **A Tile dispatcher**, as in a bind: `workspace 3`, `layout monocle`, `reload`. Typing part
  of a name (`work`) lists the dispatchers that start with it; picking one that takes an
  argument puts its name in the search box for you to finish (`workspace `), and picking one
  that doesn't runs it. Dispatchers that act on a window act on the one that had focus before
  the launcher opened.
- **A command line**, like the Run dialog: `notepad notes.txt`, `\\server\share`, a path or a
  URL. A **Run command** row appears last when the text has a space in it (and is not a sum), or
  when nothing else matched. It runs as `exec` does, through `start` and with your normal
  rights.

Set `commands: false` to leave both out.

## System items and tray icons

The launcher also finds what Explorer's taskbar tray would show. They appear after the apps when
what you type matches them (`vol`, `bluetooth`, `shut`). The bar's buttons list them all. Set
`system_items: false` to leave them out of the results.

| Row | Enter does |
| --- | --- |
| **Volume: 45%** | mutes or unmutes the default output |
| **Volume up** / **Volume down** | steps the volume by 10% |
| **Set volume to 30%** (type `volume 30`) | sets the volume |
| **Output: Headphones (RME Babyface Pro)** | makes that device the output, for every role (default, media and communications); the one in use says **In use** |
| **Microphone: 70%** | mutes or unmutes the default input |
| **Microphone up** / **Microphone down** | steps the input level by 10% |
| **Set microphone volume to 30%** (type `mic 30`) | sets the input level |
| **Input: SM7b (RME Babyface Pro)** | makes that device the input |
| **Network: Home** | opens the network settings |
| **Wi-Fi: Home** | for each saved network in range, connects to it; the connected one disconnects (new networks need a password, so use **Wi-Fi settings**) |
| **Wi-Fi** and **Bluetooth** | turn the radio on or off (only on a machine that has one) |
| **Wi-Fi settings**, **Bluetooth devices** | open the Settings page, to join a network or to pair and connect a device |
| **Battery: 80%** | opens the battery settings (only on a machine with a battery) |
| **Clock** | opens the date and time settings |
| **Keyboard: United States-Dvorak** | switches to that keyboard layout, like the taskbar's input switcher; the one in use says **In use** (only with more than one layout installed) |
| **System Properties**, **Environment Variables**, **Control Panel**, **Device Manager**, **Services** | open the classic Windows tools that Start's app list doesn't have |
| **Display** (type `display`) | opens the display settings: resolution, scale, layout and brightness |
| **Screens: PC screen only**, **Duplicate**, **Extend**, **Second screen only** | set how the displays are used, as Win+P does |
| **Recycle Bin** | opens it in File Explorer; the icon is Windows' own, empty or full, and the row says how many items it holds |
| **Empty Recycle Bin** | empties it, after Windows' own confirmation (only listed when it holds something) |
| **Turn off display** | switches the monitors off until the next input |
| **Night light**, **Airplane mode** | open their Settings page |
| **Next wallpaper**, **Previous wallpaper**, **Random wallpaper**, **Pause wallpaper cycle** | change the [desktop](shell.md#the-desktop)'s wallpaper (only while Tile paints it) |
| **Toggle tiling**, **Pause Tile**, **Toggle key remapper**, **Reload config**, **Reset layout**, **Do not disturb** | run the dispatcher of that name |
| **Open config**, **Open config folder**, **Open logs** | open them |
| **Quit Tile** | stops Tile |
| **Lock**, **Sleep**, **Hibernate** | do it now |
| **Sign out**, **Restart**, **Shut down** | do it now |

The rows are read in the background when the launcher opens, so the current values show up a
moment after it does. The device lists are what is plugged in and enabled right now; disabled
devices are left out. Bluetooth devices can't be connected from here, only through Settings.

### Tray icons

When Tile hosts the notification area ([shell mode](shell.md)), the apps' tray icons sit in
rows in the sidebar at the right of the launcher, under the bar's buttons, for as long as it is
open. They wrap onto as many rows as the sidebar needs, split evenly, so a long tray makes the
window taller rather than wider. With Explorer's taskbar running, Explorer owns the tray and there
are none to show.

- **Hover** an icon to see its name in a tip under it.
- **Click** it as you would on a taskbar. The launcher closes and the app opens or focuses.
- **Right click** it for the app's own menu. The launcher stays open behind the menu and comes
  back to the front when the menu closes, unless your choice brought another window forward.
  Tile notices the menu by its window, Windows' own or one an app draws itself, not by what it
  looks like; if none shows up within a couple of seconds it gives up quietly, leaving the
  launcher and the menu (if one is open after all) alone, rather than guessing and closing one
  of them.

Tray icons are tiny, usually 16 or 32 pixels. One at least as big as the size shown is shrunk
with a smoothing filter. A smaller one gives way to the icon of the app's program, which Windows
has at larger sizes (up to 64 pixels is asked for, then shrunk to fit), and failing that it is
grown with a smoothing filter instead of being stretched into blocks. Only the size shown is kept
in memory.

Some apps (G HUB is one) place the popup of their tray icon by finding the taskbar, which isn't
there, and open it in the corner of the monitor. For two seconds after a click Tile watches the
app for that: a small borderless window, not showing before the click, whose top left corner is
exactly a monitor's, is moved next to the pointer (above it, or below if there is no room),
kept on that monitor. Nothing else is touched. `fix_popups: false` switches it off.

They are also found by typing, like the other items: Enter clicks the icon, and Shift+Enter
right clicks it, which also leaves the launcher open.


## The bar

The launcher has a sidebar at its right (`bar: false` hides the bar part of it), with the search
box and the results beside it. At its top the bar shows the time in bold with seconds, ticking
while the launcher is open, with the date under it; they never change to show anything else.
Under that are icon buttons, drawn with Windows' own icons (Segoe Fluent Icons, or Segoe MDL2
Assets on an older Windows): a row of five for Tile itself, a row of four that open controls
(plus the [battery](#battery), the [keyboard layout](#keyboard-layout) and an [update](#updates)
when there are any), then
a row of five for the session. Hovering a button shows a tip naming it and, for a switch, whether
it is on. The config button's tip also shows the version of Tile running.
The tray icons ([above](#tray-icons)) follow. With neither the bar nor any tray icons there is no
sidebar, and the search column takes the whole width.

### Tile buttons

The first row holds the tray menu's switches and its Config item, so they are a click away
without the tray (which shell mode with no taskbar has nowhere to show). Like the controls below, a
switch is lit while on and dim while off, and the launcher stays open after a click.

| Button | Click |
| --- | --- |
| **Tile** (tiles) | pause or resume the window manager, like the tray's Tile item |
| **Remap** (keyboard) | pause or resume the key remapper, like the tray's Remap item |
| **Shell** (monitor) | switch [shell mode](shell.md) on or off, like the tray's Shell item |
| **Log** (diagnostics) | log to the log file or stop, like the tray's Log item |
| **Config** (gear) | open `config.yml`, creating it if needed, and close the launcher |

### Controls

The second row's four buttons, a speaker, a microphone, Wi-Fi and Bluetooth, are switches that show
their state: lit while sound is on, the microphone is live, or the radio is on, and dim while it
is muted or off (also dim when the machine has none). A **left click** flips the switch. A
**right click** replaces the results with a list you can pick from, like the taskbar's quick
settings, with a line under the button while it is open. Move with the arrow keys or the mouse
and press Enter or click; Esc, or a right click on the same button again, goes back to the
results. A search in the box narrows the list.

| Button | Left click | List (right click) |
| --- | --- | --- |
| **Speaker** | mute or unmute | the volume and its mute, up and down, and every output device, the one in use marked |
| **Microphone** | mute or unmute | the input's level and its mute, up and down, and every input device |
| **Wi-Fi** | radio on or off | the radio's on and off, the saved networks in range (the connected one disconnects, the others connect), and a link to Wi-Fi settings |
| **Bluetooth** | radio on or off | the radio's on and off, the paired devices with whether each is connected, and a link to Bluetooth settings |

Picking an output or input device makes it the default for every role. The launcher stays open
after a change so you can make more, and the list catches up a moment later; opening Settings
closes it. Windows has no way to connect a Bluetooth device from outside Settings, so a paired
device's row opens Settings.

### Battery

On a machine with a battery, the controls row also has a button drawn like one: an outline that
fills with green from the left as far as the battery is charged, with the percentage in bold over
it. The digits are dark over the green and in the text colour beside it, and sized so `100` fits,
so they stay readable at any charge and font size. Its tip says whether it is charging or plugged
in, or how long Windows estimates it has left. A click opens Power Options (`powercfg.cpl`) and
closes the launcher. Tile also warns with a popup when the battery runs low; see
[low battery](windows-integration.md#low-battery).

### Keyboard layout

With more than one keyboard layout installed (Settings, Time & language, Language & region), the
controls row also has a button showing the layout in use the way the taskbar's input indicator
does: **DV** for any Dvorak, **CM** for Colemak, otherwise the country the layout is for, like
**US** or **GB**. Its tip names the layout. A click switches to the next one, wrapping round, as
Win+Space does, and the launcher stays open. Windows applies the change to every window unless
it is set to remember a layout per app. A row that doesn't fit wraps onto a line of its own.

### Updates

While a newer release is on offer (see [updates](windows-integration.md#updates)), the controls row
ends with a lit **Update** button (an upward arrow) whose tip names the version, and searching
`update` finds an **Update Tile** row. Either one closes the launcher and installs it, like the
tray's Update item.

### Session buttons

**Switch user**, **Log out**, **Lock**, **Restart** and **Shut down**. Switch user leaves your
session running and shows the sign-in screen (`tsdisconnect`). A click does it
at once, and so does Enter on a row. The window widens to hold the sidebar beside a usable search column when `width` is too
narrow for it.

## Keys

| Key | Action |
| --- | --- |
| `Enter` | start the selected row (run a command, copy a sum, change a system item, click a tray icon found by typing) |
| `Shift+Enter` | run the selected app as administrator, or right click the selected tray icon found by typing |
| `Esc` | close |
| `Up` / `Down`, `Ctrl+K` / `Ctrl+J`, `Ctrl+P` / `Ctrl+N` | select the previous / next row, wrapping from the last row to the first and back |
| `Tab` / `Shift+Tab` | next / previous row, wrapping like `Down` / `Up` |
| `Page Up` / `Page Down` | move a page |
| `Left` / `Right`, `Ctrl+H` / `Ctrl+L` | move the caret a character |
| `Ctrl+Left` / `Ctrl+Right` | move the caret a word |
| `Home` / `End` | move the caret to the start / end |
| `Backspace` / `Delete` | delete the character before / after the caret |
| `Ctrl+Backspace` / `Ctrl+W` | delete the word before the caret |
| `Ctrl+U` | delete everything before the caret |
| `Ctrl+V` / `Shift+Insert` | paste the clipboard's text at the caret, on one line |

Keys you remap to the arrows (a `remap` layer) work the same as the arrows.

With the mouse, hovering selects, clicking starts, the wheel scrolls, and the tray row takes left and right clicks (unless `ignore_mouse` is
on). Clicking anywhere else, or switching to another window, closes it.

## Launch history

With `track_usage` on, each launch is counted in `%LOCALAPPDATA%\Tile\launcher.json`, which
holds the launch count per app and the 20 most recent. Delete the file to forget them.

## Appearance

The window is exactly as tall as what it shows: the sidebar or the search box and as
many result rows as there are, whichever is taller, up to `max_visible` (6 by default), so it shrinks as the matches
narrow and grows again as you delete. It keeps its top where it is, and it opens centred for the
full number of rows. More results than rows scroll.

Width, the position of the search box, font, colours, corners and opacity are all in the
[`launcher` section](configuration.md#launcher) of the config. The font, corners and colours
follow the shared [`theme`](configuration.md#theme) unless set there. Sizes are in pixels at 100%
scaling and grow with the monitor's scaling. Changes apply the next time it opens.
