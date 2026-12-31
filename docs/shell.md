# zestshell

`zestshell` without a command starts the bar, the launcher, the notifications and the quick settings. It needs Hyprland or zestwm. `zestshell --help` lists all commands.

The settings are in `~/.config/zestshell/shell.toml` and can be changed in the settings app. The file is read again when it changes. `zestshell check` reports mistakes in it.

Without this file the settings are read from `zestshell/shell.toml` in the folders of `XDG_CONFIG_DIRS`, which is `/etc/xdg` if it is not set. The first change in the settings app copies them to the own file.

## Fonts

```toml
font = "Inter"
fixed-font = "JetBrainsMono Nerd Font"
fonts-everywhere = true
```

These keys are at the top of the file, before the first table. In the settings app they are on the pages Appearance and Time and language.

- `font` is used by the bar, the launcher, all popups and the settings app. It can be a list such as `"Adwaita Sans,Inter,sans-serif"`, where the first installed font is used
- `fixed-font` is for terminals and code. Without it, each program keeps its own
- `fonts-everywhere` also sets the fonts of other programs. It is off by default

| Program | `font` | `fixed-font` | Written to |
| --- | --- | --- | --- |
| GTK apps | Text and documents | Fixed width | `gsettings`, and `settings.ini` in `~/.config/gtk-3.0` and `gtk-4.0` |
| KDE apps | Text, menus, toolbars, window titles | Fixed width | `kdeglobals`, with `kwriteconfig6` |
| zestfiles | Text | | `~/.config/zestfiles/config.toml` |
| zestterm | | Text | `~/.config/zestterm/config.toml` |

The other programs are changed when `fonts-everywhere` is turned on, and after that when one of the two fonts changes. Only the font that changed is written. A font that is changed in one program stays until then. The sizes are not changed. When `fonts-everywhere` is turned off, the programs keep the fonts they have.

Some programs have to be started again to use a new font. The login and lock screen have their own setting. Programs that are not in the table are not changed.

## Language

```toml
language = "de"
```

The shell and the settings app have texts in English, German (`de`), Spanish (`es`) and French (`fr`). Without `language`, the language of the system is used (`LC_ALL`, `LC_MESSAGES` or `LANG`), and English when there is no translation for it. `en` is always English. The key is at the top of the file, before the first table.

Another language can be added with the file `~/.local/share/zestshell/lang/<code>.po`, such as `it.po`. It has the format of gettext, with one `msgid` and `msgstr` for each text. The files in [crates/common/lang](../crates/common/lang) can be used as a start. A file for a language that is built in replaces the built-in texts. The programs read it when they start. In a `msgstr`, `{}` is replaced by the values in their order, and `{0}`, `{1}` by the value with this number.

With `language`, the names of days and months are in this language. Without it, they follow `LC_TIME` of the system. Messages in the terminal, the commands, error texts of other programs and names of files are not translated.

The German, Spanish and French texts were not checked by native speakers.

## Bar

There is one bar on each monitor. `left`, `centre` and `right` name its parts.

```toml
animations = "all"

[bar]
place = "top"
style = "islands"
height = 42
width = 52
opacity = 0.78
text-size = 13.0
left = ["launcher", "apps", "workspaces", "tiling", "title"]
centre = ["media", "clock", "activity"]
right = ["privacy", "tray", "system", "quick", "notifications"]
monitors = []
```

- `place` is `top`, `bottom`, `left` or `right`. Popups and notifications open next to the bar. At the left and right edge, `left` is the upper group and `right` the lower one, the parts show icons without text, and `width` is used instead of `height`
- `style` is one of these:
  - `islands`: parts that belong together share a surface
  - `solid`: the bar is one surface from edge to edge
  - `groups`: each of the three lists is one surface
  - `parts`: each part has its own surface
- The parts are shown in the order of the lists. The page Bar of the settings app adds, removes and moves them, with the pointer or with the arrow keys and Delete. The bar changes at once, and Undo takes back the last step
- The settings app has the bar on one page with the tabs Look, Each screen and Parts
- A list that is not in the file has its usual parts, without those that are in one of your lists
- `monitors` names the monitors that have a bar, such as `["DP-3"]`. An empty list means all of them
- `clock` in `centre` is always in the middle of the monitor. The parts before and after it are placed next to it. Without `clock`, the whole group is in the middle
- `animations` is `all`, `short` or `off`. It is at the top of the file, before the first table. `short` leaves out the moving bars next to the song, which are drawn 11 times a second while music plays

`[bar.look]` is the look of the surfaces. `preset` is `theme`, `glass`, `flat`, `transparent`, `neon`, `outline`, `gradient` or `round`. `theme` takes the one of the theme of zestwm, and is `glass` without one. The other keys change single things of the preset:

```toml
[bar.look]
preset = "neon"
colour = "#101820"
second-colour = "#203040"
text-colour = "#e8eaee"
border-colour = "#8cc4ff"
opacity = 0.7
corners = 14
border = 2
glow = 12
blur = true
```

- `second-colour` makes a gradient from `colour`
- `corners` has no effect with the style `solid`
- `blur` needs a window manager that blurs behind panels, such as zestwm and Hyprland
- Without `text-colour`, the text has the colour of the theme. On a bar without a background it can be hard to read on some wallpapers

In the settings app the presets are cards below the preview, which shows the chosen one before it is applied. Another preset takes back the changes of single things.

`[bar.hidden]` names the parts that are not shown on a monitor. `[bar.same]` names a monitor whose parts another one copies. Its own list in `[bar.hidden]` is then not used, and is used again when the line is removed. A monitor that copies itself, also through others, is a mistake in the file.

```toml
[bar.hidden]
DP-1 = ["system", "media"]

[bar.same]
DP-2 = "DP-1"
```

The settings app has both on the page Bar, in the tab Each screen, in a table with one column for each monitor. A change is used at once, and Undo takes back the last one. A click on the name of a part shows or hides it on all of them. The page also has which monitors have a bar and which one is the main one.

| Part | Shows | Click | Right click | Middle click | Wheel |
| --- | --- | --- | --- | --- | --- |
| `launcher` | A button | Launcher | Commands | | |
| `apps` | The apps of `pinned` | Start the app | | | |
| `workspaces` | The workspaces of this monitor | Go there | | | Next or previous |
| `tiling` | How the workspace of this monitor places its windows. The tip names it | All styles to choose from | Next mode: tiled, tabbed or stacked | | Previous or next layout for tiles |
| `title` | The window of this monitor. On a stacked workspace of zestwm, a button for each window | Show the window. In front, put it aside | | | |
| `media` | The song | Player | | Play or pause | Previous or next |
| `clock` | The time | Calendar and timers | Other format | | |
| `activity`, recording | The time since a recording started | Stop it | | | |
| `activity`, timer | The next timer | Calendar and timers | | | |
| `activity`, event | An event that starts soon | Calendar and timers | | | |
| `privacy` | Programs that use the microphone or the camera, and a shared screen | Mute the microphone | | | |
| `tray` | An arrow that opens the tray | Open the program | Menu | Sent to the program | Sent to the program |
| `system` | Rings for disks, memory, temperature and processor | Details | | | |
| `quick` | Network, Bluetooth, volume and battery | Quick settings | Settings app | Mute | Volume |
| `notifications` | How many are kept | Notifications | Do not disturb | | |

These parts can be added. Most of what they do is also in the quick settings.

| Part | Shows | Click | Right click | Middle click | Wheel |
| --- | --- | --- | --- | --- | --- |
| `sound` | Volume | Outputs in the quick settings | Mute | Mixer | Volume |
| `sound`, microphone | Microphone | Mute | | | Volume |
| `connections` | Wi-Fi, VPN and Bluetooth | Their list in the quick settings | On or off | | |
| `battery` | Charge | Quick settings | | | |
| `devices` | The lowest battery of the wireless devices | Quick settings | | | |
| `profile` | The power profile | Next profile | | | |
| `focus` | How windows get the focus | Focus by click or by pointer | | | |
| `theme` | Light or dark | Change it | Wallpaper picker | | |
| `power` | A button | Power menu | | | |

`battery`, `profile`, `connections`, `media`, `activity` and `privacy` are not shown when there is nothing to show. While the tray is closed, a dot on its arrow means that an icon needs attention.

In zestwm, `title` also has a button for each window that was put aside on the workspace of this monitor, in all modes. A window that is put aside has a dimmed title and no line below it. The buttons are in the order in which the windows were opened, and get narrower when there is no more room.

`tiling` is shown in zestwm only. A layout for tiles makes a tabbed or stacked workspace tiled again. The list closes when the pointer leaves it.

In zestwm, `focus` changes `focus-follows-mouse` in `~/.config/zestwm/config.toml`, which is also on the page Windows of the settings app. In Hyprland it changes `input:follow_mouse`, and zestshell remembers it.

Numbers, the clock and the badge of `notifications` keep the same width, so a new value does not move the other parts. `media`, `activity`, `privacy` and `tray` appear, disappear and grow, which moves the parts between them and the end of their group.

### Workspaces

```toml
[workspaces]
per-screen = 3
order = ["DP-3", "DP-2", "DP-1"]
labels = "name"
all-screens = false
```

Each bar shows the workspaces that belong to its monitor. This follows the workspace rules of Hyprland:

```lua
hl.workspace_rule({ workspace = "1", monitor = "DP-3", persistent = true })
```

In a session of zestwm, `per-screen` and `order` have no effect and are not in the settings app. There the page Workspaces shares them out, see `[displays]` in the README of zestwm.

- `per-screen` gives each monitor this many workspaces, and replaces the persistent workspace rules of Hyprland with its own. A workspace with a higher number is shown as long as it has windows or is open. With 0, the rules of Hyprland are used
- `order` names the monitors that get the first numbers. With 3 for each monitor and the order above, DP-3 has 1 to 3, DP-2 has 4 to 6 and DP-1 has 7 to 9. Monitors that are not named come after them, in the order of the workspace rules of Hyprland and then from left to right. It has no effect when `per-screen` is 0
- When one of the two changes, windows stay on their monitor and move to the workspace with the new number. With fewer workspaces, the windows of the removed ones move to the last workspace of the monitor
- `labels` is `name`, `place` (1, 2, 3 on every monitor), `dots` or `apps` (the icon of the last used window of the workspace)
- `all-screens` shows the workspaces of all monitors on each bar

`zestshell workspace 2` goes to the second workspace of the focused monitor, and `zestshell move-to-workspace 2` moves the focused window there.

### System

```toml
[system]
every = 3
numbers = false
disks = ["/", "~"]
temperature = "/sys/class/hwmon/hwmon3/temp1_input"
hottest = 85.0

[apps]
pinned = ["kitty", "firefox"]
```

`disks` are folders. The free space is that of the disk which holds the folder, so use the folder where a disk is mounted, as `findmnt` shows it. `~` is the home folder. The settings app offers the disks that are mounted. The details name a disk by the last folder of its path, with the folder above it if two have the same name. The tooltip of the part has the whole path.

Without `numbers`, `system` shows rings and the values are in the text under the pointer and in the popup. The popup closes when the pointer leaves it.

`temperature` is a file with thousandths of a degree. Without it, the sensor of the processor is used. `hottest` is the temperature in degrees that is shown as a warning. `pinned` takes the names of desktop files without the ending. The settings app offers the installed apps.

### Your own parts

A command can be a part of the bar. Its name is used in `left`, `centre` or `right`.

```toml
[bar]
right = ["pad", "clock"]

[commands.pad]
run = "u2ctl waybar"
icon = "gamepad-2"
click = "u2gui"
right-click = "notify-send Controller"
longest = "100%"
battery = "8BitDo Ultimate 2"
```

The page Bar parts of the settings app makes, changes, places, copies and removes them:

- It shows the part as it is in the bar, what the command printed last, and what the shell reads from it. "Try" runs a command before it is applied, for 10 seconds at most
- A new part starts empty, or from a custom module of a waybar configuration. `exec`, `interval`, `format`, `format-icons`, `on-click` and the other keys for the mouse are taken over. Keys that zestshell does not have are named
- A new name also changes the lists of the bar and `[bar.hidden]`
- Adding, copying and removing a part is done at once. The last one can be undone until the file changes again. Other changes wait for Apply

| Key | Meaning |
| --- | --- |
| `run` | The command whose output is shown. Without it, the part is a button or a label |
| `every` | Seconds until the command runs again. With `0` it runs once. Without `every`, the command keeps running and each line that it prints replaces the last one |
| `text` | What is shown. `{}` or `{text}` is the text of the command, `{alt}` and `{percentage}` are values of its JSON. Without it, the text of the command is shown |
| `icon` | The name of an icon in `crates/ui/icons`, an icon of the icon theme, or text. Without it, the first one of `icons` is used |
| `icons` | Icons that follow the state. `["moon", "sun"]` goes by `percentage`, `{ on = "sun", off = "moon", default = "circle" }` by `alt` and then `class`. `icon` is used when nothing fits |
| `tip` | The text under the pointer, when the command gives no `tooltip` |
| `click`, `right-click`, `middle-click`, `wheel-up`, `wheel-down` | Commands for the mouse |
| `longest` | The longest text that is expected |
| `battery` | A name for the list of batteries |

A button without a command, and a part that shows and changes a state:

```toml
[commands.shot]
icon = "camera"
tip = "Screenshot"
click = "zestshell screenshot region"

[commands.vpn]
run = "vpn-state"
every = 30
text = "VPN {}"
icons = { on = "shield-check", default = "shield" }
click = "vpn-toggle"
```

- A command with `every` runs again when a command of the mouse has ended. `zestshell refresh vpn` runs it again at any time, for example from a script. A command without `every` is started again by it
- A command without `every` that ends is started again after 15 seconds, and its part is empty until then. Use `every` for a command that prints something and ends
- A line is text, or the JSON of a custom module of waybar with `text`, `tooltip`, `class`, `alt` and `percentage`. The classes `critical`, `urgent` and `warning` change the colour. Markup is removed
- With `percentage`, a ring around a built-in icon shows the value
- With `longest`, the part keeps the width of it and is dimmed while `text` and `alt` are empty. Without `longest`, the part is hidden then
- `battery` lists the command under this name with the [batteries](#batteries) in the quick settings, while it prints a `percentage` or the class `charging`. A click on it runs `click`. The command then also runs when it is not a part of the bar. The list only has pictures for the icons `mouse`, `keyboard`, `headphones`, `gamepad-2` and `smartphone`

## Quick settings

`zestshell control` opens them, and so does the part `quick` of the bar. They close when the pointer leaves them, but stay open while a password is typed. They have the volume of the output, the microphone and each program, the brightness, Wi-Fi, Network, VPN, Bluetooth, batteries, the night light, keep awake, do not disturb, light and dark, the power profile, screenshots, the colour picker, the settings app and the power menu. A tile with an arrow opens a list below its row. A tile is left out when the computer does not have what it controls.

## Mixer

`zestshell mixer` opens the mixer. So do the button next to the programs in the quick settings, the middle click on the part `sound` of the bar and "Open the mixer" on the page Sound of the settings app. It stays open when the pointer leaves it, and Escape closes it.

| Tab | Shows |
| --- | --- |
| Playing | The programs that play sound, and the output of each |
| Recording | The programs that record sound, and the input of each. A program can also record the sound of an output |
| Outputs | Volume and port of each output, and which one is the usual one |
| Inputs | Volume and port of each input, and which one is the usual one |
| Devices | The sound cards and their profile, which sets the outputs and inputs a card has |

- The volume goes up to 150 %, with a mark at 100 %. Above 100 % the sound can be distorted
- The bar below a volume shows how loud the sound is now. The mixer only listens to the tab that is open, and stops when it is closed. Its own streams are not in the list of recording programs
- The button at the end of a row opens a volume for each channel. The volume of the row changes all of them and keeps the balance
- Streams that no program owns, such as the ones of loopbacks and filters, are in a list at the end that is closed at first
- With an own command for `sound` in [the programs](#programs), the middle click on the bar starts that command

## Calendar and timers

```toml
[clock]
format = "%a %H:%M"
other-format = "%d %b %Y"
week-starts-on-sunday = false

[calendars]
sources = ["~/.local/share/calendars", "https://example.org/team.ics"]
remind-minutes = 10
```

`zestshell calendar` opens the month, the events of the chosen day and the timers. The arrow keys, Page Up and Page Down change the month, and Home goes to today.

- `sources` are iCalendar files (`.ics`), folders with such files, and `https://` or `webcal://` addresses. Folders are searched three levels deep, as vdirsyncer writes them. Files are read again within a minute after a change, addresses every 30 minutes. Addresses need `curl`
- `remind-minutes` shows a notification before an event starts, and the event in the part `activity` of the bar. 0 turns it off
- Events are shown and not changed. Repeated events, moved and cancelled dates and time zones are used. The alarms in the file are ignored. A time zone that is not known counts as the local one

```
zestshell timer 25m Tea      A timer. 90s, 25m, 1h30 and 14:30 are times
zestshell timer stop         Stop the timer that ends first
```

When a timer ends, a critical notification is shown and a sound is played with `pw-play`. Timers continue after a restart of zestshell. They do not wake a sleeping computer.

## Launcher

```
zestshell launcher             Apps
zestshell launcher windows     Open windows
zestshell launcher files       Files
zestshell launcher clipboard   Clipboard history
zestshell launcher emoji       Emoji
zestshell launcher run         Commands
zestshell wallpapers           Wallpaper picker
zestshell wallpapers --monitor DP-1
                               The same for the wallpaper of one monitor
```

The same command closes it again. Tab changes between the lists.

- Apps: apps that are used often come first. The actions of an app, such as a private window, are found by their name. A sum such as `12*1.21` shows its result, and Enter copies it
- Windows: a window that was put aside in zestwm is listed too. Enter brings it back. From a stacked workspace it goes back to its place there, otherwise to the current workspace
- Files: without a word, the files that were used last. Enter opens a file, Ctrl+Enter its folder
- Clipboard: pictures have a preview. Delete removes an entry
- Emoji: found by their English names. Enter copies the emoji

```toml
[launcher]
folders = ["~"]
```

`folders` are searched by the list of files. Hidden files and the folders `node_modules`, `target`, `__pycache__` and `venv` are left out. The search ends after 300,000 files or 16 levels. It looks at names and not at the content.

The clipboard history is the one of cliphist. This has to run in the session:

```
wl-paste --watch cliphist store
```

## Shortcuts

`zestshell shortcuts` opens a list of the keyboard shortcuts above all windows, also above a fullscreen one. The same command or Escape closes it. In zestwm, bind it to a key in `~/.config/zestwm/config.toml`:

```toml
[commands]
"F1" = "zestshell shortcuts"
```

For Hyprland:

```lua
hl.bind("F1", hl.dsp.exec_cmd("zestshell shortcuts"))
```

A key without Super, Ctrl or Alt, such as F1, does not reach the programs any more.

- Typing searches the list for what a shortcut does, for the program that it starts, or for its keys, such as `volume`, `firefox` or `super+f`
- Up, Down, Page Up, Page Down, Home, End and the wheel move the list
- The shortcuts are read from the window manager each time the list opens: its actions, your commands, and the global shortcuts that programs asked for. The keys of the launcher and of the tool for screenshots are at the end
- A command of zestshell, `zwmctl`, `playerctl`, `wpctl`, `pactl` or `zbctl` has a text that says what it does. A command that is only the name of an installed program has the name of that program. Other commands are shown as they are
- In Hyprland, a shortcut with a `description` has this text. A Lua shortcut without one is listed as "Without a description". Shortcuts of a submap are left out

## Lines from a command

`zestshell dmenu` reads lines, shows them and prints the chosen one. It takes these options of rofi: `-p`, `-mesg`, `-format i|s`, `-selected-row`, `-sep`, `-no-custom`. It works without the running shell.

## Notifications

```toml
[notifications]
seconds = 8
low-seconds = 5
most = 4
kept = 100
monitor = "DP-3"
place = "top-right"
width = 380
stripe = false
remember = true
quiet-in-fullscreen = true
quiet-while-sharing = true

[notifications.apps]
Slack = "list"
"org.telegram.desktop" = "always"
```

The list opens with a click on the part `notifications` or with `zestshell notifications`. It closes when the pointer leaves it, and when the last notification is removed from it.

`zestshell` is the notification service of the session, so swaync, dunst and mako must not run. `most` is how many are on the screen at the same time and `kept` how many the list remembers. Without `monitor`, they are on the focused monitor. Critical notifications stay until they are closed. With do not disturb, only critical ones are shown and the others are kept in the list.

- `place` is `top-left`, `top`, `top-right`, `bottom-left`, `bottom` or `bottom-right`
- `width` is between 280 and 640
- `stripe` draws a coloured strip at the left side
- `[notifications.look]` has the same keys as `[bar.look]`
- The page Notifications of the settings app shows how they look, and sends a usual and a critical one as a test
- `remember` keeps the list after a restart, in `~/.local/state/zestshell/notifications.json`. Only the user can read the file. Their buttons do not work after a restart
- `quiet-in-fullscreen` and `quiet-while-sharing` turn do not disturb on while an app fills the monitor of the notifications, and while the screen is shared or recorded
- `[notifications.apps]` has a rule for each program: `show`, `always` (also with do not disturb), `list` (only in the list) or `nothing`. The name is the one that the program sends or that of its desktop file. The settings app offers the programs that have sent something

## Volume and other keys

```lua
hl.bind("XF86AudioRaiseVolume", hl.dsp.exec_cmd("zestshell volume up"), { repeating = true, locked = true })
hl.bind("XF86AudioLowerVolume", hl.dsp.exec_cmd("zestshell volume down"), { repeating = true, locked = true })
hl.bind("XF86AudioMute", hl.dsp.exec_cmd("zestshell volume mute"), { locked = true })
hl.bind("XF86AudioMicMute", hl.dsp.exec_cmd("zestshell microphone mute"), { locked = true })
```

A change of the volume is shown on the screen, whichever program made it. In zestwm, a new mode or layout of a workspace is shown as well, on its monitor, also when a shortcut changed it. `[osd]` `enabled = false` turns this off.

```
zestshell media play-pause|play|pause|stop|next|previous
zestshell brightness up|down
```

`media` controls the player that is shown in the bar. `brightness` changes the focused monitor.

## Night light and brightness

```toml
[night]
enabled = true
from = "20:00"
to = "07:00"
temperature = 4000

[brightness]
monitors = true
```

- `enabled` makes the colours warmer between `from` and `to`. `temperature` is between 1500 and 6500 kelvin. `zestshell night` and the quick settings turn it on or off until the next of the two times
- The night light needs the Wayland protocol wlr-gamma-control. Only one program can use it, so gammastep, wlsunset and hyprsunset must not run
- The brightness of a laptop screen is set through systemd-logind. With `monitors`, the lamp of external monitors is set over DDC/CI. This needs the kernel module `i2c-dev`, a monitor that supports it and access to `/dev/i2c-*`. With the package `i2c-tools` of Arch Linux, members of the group `i2c` have this access. Without these, and on an external monitor while HDR is on, the picture is made darker instead. Many monitors do not use their own brightness setting with HDR. If the lamp of a monitor changes too little, set `monitors` to `false`

## Batteries

```toml
[batteries]
low = 15
critical = 5
```

The quick settings list the batteries that UPower knows, such as those of mice, headsets and controllers. The Audeze Maxwell and Maxwell 2 are not known to UPower, so zestshell asks their USB dongle itself. When [HeadsetControl](https://github.com/Sapd/HeadsetControl) is installed, the headsets that it knows are listed too, such as those of SteelSeries, HyperX, Corsair and Logitech. Other devices can be added with [a command](#your-own-parts) that has `battery`. A notification is shown when the battery of the laptop or of a device falls to `low` percent, and a critical one at `critical` percent. `low = 0` turns this off.

- The Maxwell is asked once a minute while it is on. After it is switched on it can take about 20 seconds until it is listed. While it is off it is not listed. The dongle does not tell zestshell whether the headset is charging
- `headsetcontrol` is run once a minute while a headset is listed, and otherwise every 20 seconds. A headset that Linux reads itself is not listed twice
- Normal users can only read the dongle of the Maxwell with the udev rule `70-zestshell.rules`. The Arch, Debian and Fedora packages install it into `/usr/lib/udev/rules.d`. With the tarball or the AppImage, copy [the rule](https://github.com/lemonxah/zestshell/blob/main/data/udev/70-zestshell.rules) into `/etc/udev/rules.d`. If the headset is not listed after that, plug the dongle in again

## Wallpaper and colours

```toml
main-monitor = "DP-3"

[wallpapers]
folders = ["~/Pictures/Wallpapers"]

[colours]
from-wallpaper = true
wallpapers = "all"
scheme = "vibrant"
icons = true
templates = ["~/.config/zesthue/matugen.toml"]
after = ["hyprctl reload"]
```

`zestshell wallpapers --print` opens the picker for another program. The wallpaper stays as it is. Each choice is printed as a line with the name of the monitor, a tab and the file. The name is empty for all monitors. The picker stays open after a choice, and the command ends when it closes. zestlogin uses it for the background of the login and lock screen.

| Option | Meaning |
| --- | --- |
| `--monitor <name>` | The monitor that is chosen when the picker opens |
| `--used <file>`, `--used <name>=<file>` | The present file, for all monitors or for one. It is marked in the picker |
| `--endings <png,jpg>` | Show only files with these endings |
| `--title <text>` | Shown before the monitors |
| `--check` | Open nothing. Ends with 0 if the picker can be opened |

`zestshell wallpaper set <file>`, `zestshell wallpaper random` and the picker give the file to `zestwall`. With `--monitor`, the file is for one monitor. `zestshell theme dark|light|toggle` makes the same colours for the other mode, and `zestshell theme refresh` makes them again.

The colours are made again when a wallpaper or one of these settings changes, also when the change comes from the settings app or from `zestwall`.

- `wallpapers = "all"` takes one colour from the wallpaper of each connected monitor and averages them. The hue is the average, and the strength of the colours is kept, so that different hues do not turn grey. A wallpaper on two monitors counts twice, and a grey wallpaper has little weight. If the colours cancel each other out, the strongest one is used
- `wallpapers = "main"` takes the colour from the wallpaper of the main monitor
- `main-monitor` is the name of the main monitor. Without it, the largest one is used. In the settings app it is on the page Bar, in the tab Each screen
- `scheme` is `vibrant`, `tonal-spot`, `expressive`, `fidelity`, `content`, `neutral`, `monochrome`, `rainbow` or `fruit-salad`
- `icons` makes a copy of the Papirus folders in the colour of the wallpaper, in `~/.local/share/icons`
- `templates` are configuration files of matugen. The `input_path` of each template is written to its `output_path` with the new colours. The filters `set_alpha` and `lighten` are supported, other filters are not
- `after` are commands that run afterwards, each for up to 20 seconds

The mode, the icon theme and the GTK theme are also set for GTK and KDE programs.

In a session of zestwm, the switch Dynamic on the page Appearance decides instead of `from-wallpaper`. While it is off, the colours come from the theme of zestwm, also for programs. Without zestwm, `from-wallpaper` is used.

## Programs

```toml
[programs]
terminal = "kitty"
lock = "zestlogin lock"
log-out = "hyprshutdown"
settings = "zestshell-settings"
sound = "zestshell mixer"
screenshot = "~/.config/hypr/scripts/screenshot.sh region clipboard"
recorder = "gpu-screen-recorder-gtk"
colour-picker = "zwmctl dispatch pick-colour"
```

`lock` is the program that locks the screen, see [Idle and lock](#idle-and-lock).

`screenshot`, `recorder` and `colour-picker` are the programs of the three buttons at the top of the quick settings. Without `screenshot` and `recorder`, the buttons use the tools of zestshell, see [Screenshots and recordings](#screenshots-and-recordings). A program in `screenshot` replaces that tool, and the screen stands still while you choose only if the program does that itself. Without `colour-picker` there is no button for it. In zestwm, `colour-picker` is set to the picker of zestwm by default. In Hyprland it has no default. The three programs start after the quick settings have faded out. The time is that of the animation `fadeLayersOut` in Hyprland and 200 ms in zestwm.

Without `log-out`, zestwm is told to exit. In Hyprland, `hyprshutdown` is used if it is installed, and otherwise Hyprland is told to exit.

## Screenshots and recordings

```toml
[captures]
pictures = "~/Pictures/Screenshots"
videos = "~/Videos/Recordings"
frames = 60
sound = true
```

- `pictures` and `videos` are the folders for the files. They are made when they are missing. The name of a file has the date and the time, and a file that exists is not overwritten
- `frames` is the number of pictures per second in a recording, between 1 and 120
- `sound` plays a sound after a screenshot. It needs `pw-play` and the sound theme of freedesktop

| Command | |
| --- | --- |
| `zestshell screenshot` | Choose a part of the screen |
| `zestshell screenshot monitor` | Copy and save the focused monitor |
| `zestshell screenshot window` | Copy and save the focused window |
| `zestshell record start` | Choose a part of the screen and record it |
| `zestshell record start monitor` | Record the focused monitor |
| `zestshell record start window` | Record the focused window |
| `zestshell record stop` | End the recording |
| `zestshell record toggle` | End the recording, or start one if none is running. Takes the same words as `start` |

`--sound` after `record start` or `record toggle` also records the sound of the default output. The microphone is not recorded.

Key binds for zestwm, in `~/.config/zestwm/config.toml`:

```toml
[commands]
"Print" = "zestshell screenshot"
"Shift+Print" = "zestshell screenshot monitor"
"Alt+Print" = "zestshell screenshot window"
"Super+Print" = "zestshell record toggle"
```

For Hyprland:

```lua
hl.bind("Print", hl.dsp.exec_cmd("zestshell screenshot"))
hl.bind("SHIFT + Print", hl.dsp.exec_cmd("zestshell screenshot monitor"))
hl.bind("ALT + Print", hl.dsp.exec_cmd("zestshell screenshot window"))
hl.bind("SUPER + Print", hl.dsp.exec_cmd("zestshell record toggle"))
```

### Choosing a part

The picture on all monitors stands still while you choose. The window under the pointer is marked, and a click takes it. Outside of the windows, the whole monitor is marked. Dragging marks an area. It can be moved, and changed at its handles. An area is on one monitor.

| Key | |
| --- | --- |
| Enter, Space, Ctrl+C | Copy the picture, or start the recording |
| Ctrl+S | Save the picture to a file |
| Ctrl+Z | Take back the last drawing |
| Arrows | Move the area by one pixel, with Ctrl by ten |
| Shift+arrows | Change the size of the area by one pixel, with Ctrl by ten |
| Escape | Cancel. While a text is written, only the text |

The bar at the area has a pen, arrows, rectangles, text and a tool that makes a part unreadable, with six colours. A click on the chosen tool puts it away, so that the area can be moved again. Text is written after a click, and Enter ends it.

The tool for unreadable parts draws blocks that have only the average colour of the pixels in them, in 16 steps for each colour. Large letters can still be recognised by their shape. A rectangle does not cover what is in it.

For a recording, the bar has a button for the sound and one that starts it.

### Recording

While the screen is recorded, the bar shows a red dot with the time. A click on it ends the recording. The recorder is its own process: it goes on when zestshell is started again, and it ends the file when it is asked to stop with SIGTERM.

- The files are MP4 with H.264. The encoder is the first one that works of `h264_nvenc`, `h264_vaapi` and `libx264`. The sound is AAC
- The width and height are even numbers, so an area can lose a line of pixels
- The pointer is in recordings, but not in screenshots
- The recording ends early when the size, the scale or the rotation of the monitor changes. The file has the part until then
- On zestwm, a recording of a window has only that window and follows it when it moves. What is above it is not recorded, and a plain colour is behind transparent parts. It ends early when the window closes or changes its size. On other compositors, the place of the window on the screen is recorded and does not follow it
- A click on a window while choosing records the window. A dragged area records the place

Screenshots and recordings use the protocol `ext-image-copy-capture-v1`. When the compositor does not have it, they use `wlr-screencopy-unstable-v1`. One of the two is needed. Copying needs `wl-copy` of wl-clipboard, and recordings need `ffmpeg`.

## Idle and lock

```toml
[screens]
dim-minutes = 5
off-minutes = 15
controllers-keep-awake = true
programs-keep-awake = true

[lock]
minutes = 10
before-sleep = true

[sleep]
minutes = 30
only-on-battery = false
```

- `dim-minutes` makes the screens darker when nothing is used for this time
- `minutes` locks the screen when nothing is used for this time
- `off-minutes` turns the monitors off when nothing is used for this time
- `before-sleep` locks the screen before the computer goes to sleep, whichever program starts it. It is on by default. The sleep waits up to 4 seconds until the screen is locked. If it is not locked by then, the computer sleeps without the lock and a message is shown afterwards

- `minutes` of `[sleep]` lets the computer go to sleep when nothing is used for this time, up to 600 minutes. With `only-on-battery`, only while no charger is connected

Each of the other times is up to 120 minutes. The default is 0, which turns it off. Any use of the mouse or the keyboard brings the screens back to normal. A locked screen stays locked. A screen that was dimmed before the lock stays dimmed behind it.

The brightness of the monitor itself is not changed. zestshell draws a dark layer over everything. Before it turns the monitors off, it sets `misc.key_press_enables_dpms` and `misc.mouse_move_enables_dpms` of Hyprland to `true` until the configuration is read again, so that Hyprland turns them on even if zestshell is not running.

The power menu and `zsctl lock` lock the screen at once:

```lua
hl.bind("SUPER + L", hl.dsp.exec_cmd("zsctl lock"))
```

`loginctl lock-session` and programs that ask systemd-logind to lock the session do the same. `loginctl unlock-session` does nothing: only the lock screen opens the session.

The screen is locked by `lock` in `[programs]`. `zestlogin lock` is the [lock screen of zestlogin](https://github.com/lemonxah/zestlogin#lock-the-screen), which looks like its login screen. Another program can be set, such as `hyprlock`.

"Keep awake" in the quick settings and programs that use the Wayland protocol idle-inhibit, such as most video players, hold back all four times. With `programs-keep-awake`, so do programs that ask over D-Bus (`org.freedesktop.ScreenSaver`), such as browsers and games. They do not hold back the lock before sleep. With `controllers-keep-awake`, buttons and sticks of game controllers count as use.

In the settings app these settings are on the page Idle of "Login & Lock". Without zestlogin they have the section "Lock".

## Administrator passwords

```toml
[polkit]
enabled = true
```

zestshell is the polkit agent of the session. When a program needs the rights of an administrator, a dialog in the middle of the screen asks for the password. It shows the reason, the program that asks and the name of the action.

| Key | |
| --- | --- |
| Enter | Allow, or try again |
| Escape | Cancel |
| Tab | The next account, when there is more than one |
| Ctrl+U | Clear the password |
| Ctrl+V | Paste |

- `polkit-agent-helper-1` of polkit checks the password. zestshell does not store it
- The check starts when Allow is pressed, so Cancel before that does not count as a failed login. Methods without a password, such as a fingerprint, also start at that moment
- Requests that come at the same time are shown one after the other
- Only one agent can run in a session. If another one is running, zestshell tries again every 30 seconds
- `enabled = false` leaves this to another agent

## Networks, VPN and Bluetooth

The tiles Wi-Fi, Network, VPN and Bluetooth of the quick settings open their list. The first row of the lists of Wi-Fi and Bluetooth turns them on and off, and so does a right click on the tile. The last row opens the page of the settings app, see [Wi-Fi and network](system-settings.md#wi-fi-and-network). If `programs.settings` is not `zestshell-settings`, it starts that program.

zestshell needs NetworkManager for Wi-Fi, Network and VPN, and BlueZ for Bluetooth.

### Network

The tile is there when a cable is connected or NetworkManager has a saved connection for a cable. A click on a row turns this connection on or off.

### VPN

The tile is there when NetworkManager has a saved connection of the type `vpn` or `wireguard`. Make or import connections with `nm-connection-editor` or `nmcli`.

- A right click on the tile turns on the VPN that was used last, or turns off all that are on
- A click on a row of the list turns this one on or off. More than one can be on
- While a VPN is on, the network icon of the bar has a small shield, and its tip has the name. The shield is grey while it connects
- Programs with their own service, such as the one of NordVPN, are not in the list

### Wi-Fi

| Row | Click | Right click |
| --- | --- | --- |
| Connected | Disconnect | Forget |
| Saved | Connect | Forget |
| Open | Connect | |
| Password | Enter the password | |
| Login | Open the form for a login | |
| Hidden network | Open the form for a network that does not show its name | |

`zestshell join NAME` opens the form for a network, and `zestshell join` the one for a hidden network. The settings app uses it.

The form for a hidden network has the name and the security: none, WPA personal (WPA2 and WPA3), or enterprise (802.1X). An enterprise network needs these:

| Field | |
| --- | --- |
| Method | PEAP, TTLS or TLS |
| Inner authentication | MSCHAPv2, or PAP with TTLS |
| User, password | The login. With TLS, the password is the one of the private key |
| Anonymous identity | Optional. The name that is sent without encryption |
| Name of the server | Optional. The certificate of the server must have this name or end with it. Without it, every server with a certificate of a known authority is trusted, and the form says so |
| Client certificate, private key | For TLS. The full path of a file |
| Certificate of the server | System: signed by an authority that the computer knows. File: signed by the authority in this file. No check: every server is accepted |

Without the name of the server, every server with a certificate of a known authority is accepted. With No check, another network with the same name can read the password.

| Key | |
| --- | --- |
| Tab, Shift+Tab | The next or the previous field |
| Left, Right | Change a choice |
| Enter | Connect |
| Escape | Cancel, also while it connects |
| Ctrl+U, Ctrl+V | Clear the field, paste |

The line above the buttons shows why a connection failed. A new network that fails is not saved.

### Passwords of networks

zestshell is a secret agent of NetworkManager. When a VPN or a Wi-Fi network needs a password that NetworkManager does not have, a dialog asks for it. For a VPN, the plugin of NetworkManager says which fields are needed. A plugin without this ability, such as OpenConnect, opens its own window.

- NetworkManager keeps the passwords that its connection says it should keep. zestshell stores none, so a VPN with the setting "ask every time" or "only for this user" asks each time
- When NetworkManager starts a connection by itself, no dialog opens. A message says that a password is needed
- The preshared keys of WireGuard peers cannot be entered. They have to be saved in the connection
- WEP networks and logins with a SIM card cannot be added
- The user and password of a saved login cannot be changed. Forget the network and enter them again

### Bluetooth

A click on a new device pairs it, trusts it and connects it. A right click on a paired device forgets it. "Search for devices" finds devices that are ready to be paired.

Some devices need a code. The dialog names the device and shows what to do:

| Dialog | |
| --- | --- |
| Enter the PIN, or the code | Type what the device shows or what is in its manual |
| Type this code | Type the code on the device, then Enter. The typed digits are marked when the device reports them |
| Pair | Compare the two codes, or allow a device that asks to be paired |
| Allow to connect | A paired device that is not trusted wants to use a service |

- Left, Right and Tab choose a button, Enter presses it, Escape refuses. When the other device started the pairing, Refuse is chosen first
- The dialog closes after 60 seconds, or when the device stops the pairing
- zestshell is the default agent of BlueZ while it runs. Afterwards the agent that was there before is used again
- For a pairing that another device starts, the computer has to be visible. The page Bluetooth of the settings app does that

## Questions

```
zestshell confirm --text "It cannot be undone." --yes Delete --no Cancel --seconds 20 "Delete the file?"
```

The question is shown in the middle of the screen. `zestshell confirm` prints `yes` and ends with status 0, or prints `no` and ends with status 1. With `--seconds`, no answer in this time is a no. If the program that asks ends, the question goes away. With `--everywhere`, the question is on every monitor and can be answered on each.

The settings app uses it after a change of the display settings that could leave a screen dark: without an answer, the change is undone.

`zsctl names` shows the name of every monitor on it for 4 seconds.

## Keyboard and screen readers

Popups and dialogs get the keyboard when they open. `zestshell bar` gives it to the bar of the focused monitor. Escape, the same command or a click elsewhere gives it back. In zestwm or Hyprland, bind the command to a key.

| Where | Key | |
| --- | --- | --- |
| Popups | Tab, Shift+Tab, Up, Down | The next or previous control |
| | Left, Right | Change a slider by 5%, or the same as Up and Down. In the calendar, another month |
| | Enter, Space | Press |
| | Menu, Shift+F10 | Right click |
| | Escape | Close |
| Menus | Right, Left | Open a menu in the menu, or go back |
| Bar | Left, Right, Tab, Shift+Tab | The next or previous part |
| | Home, End | The first or last part |
| | Up, Down | The wheel of the mouse |
| | Enter, Space | Click |
| | Menu, Shift+F10 | Right click |
| Shortcuts | Up, Down, Page Up, Page Down, Home, End | Move the list |
| Wallpapers | Tab | The groups, then the monitors and the random wallpaper |
| | Arrows, Enter | Choose and set a wallpaper |
| Power menu, questions | Arrows, Enter, Space | Choose and press |
| Forms of networks | Tab, Shift+Tab, Up, Down | The next or previous field |
| | Left, Right | Another choice in the field |

In a bar at the left or right edge, Up and Down go to another part, and Left and Right are the wheel. The launcher keeps its own keys. While a Wi-Fi password is typed, the arrows and Enter belong to the password until Tab is pressed.

A ring shows the control that has the keyboard. It is drawn on top and does not move anything. A click with the mouse removes it. A popup that is opened from the bar with the keyboard gives the keyboard back to the bar when Escape closes it.

Screen readers such as Orca read the shell over AT-SPI:

- The shell is one window with the name `zestshell`. The bar, popups, dialogs, new notifications and the volume display are in it
- Each control has a name, a role, a state, a value and its place on the screen. The reader can press a control, focus it and set a slider
- New notifications, the volume, the month of the calendar and mistakes of a password are announced. Critical notifications and mistakes interrupt the reader
- Of a password, only the number of letters is known to the reader
- The tool for screenshots is announced when it opens. Its marks and colours are only for the mouse. `zestshell screenshot monitor` and `zestshell screenshot window` do not need it

The tree is made only while `IsEnabled` of `org.a11y.Status` is on. If a reader does not turn it on, this does so:

```
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
```

## zsctl

```
zsctl restart             Restart zestwall and zestshell
zsctl restart shell       Only zestshell
zsctl restart wallpaper   Only zestwall
zsctl start
zsctl stop
zsctl status
```

`zsctl` is another name of `zestshell` and takes all of its commands, such as `zsctl launcher`. `restart` also starts a program that was not running. A program that does not stop within three seconds is ended.

Only the programs of the current Wayland display are changed. They are started by Hyprland, so they have the environment of the session and not that of the terminal.

## Limits

- The lock screen is in zestlogin and not in this repository
- The bar has the same parts and the same edge on all monitors, except for hidden parts
- Events of calendars cannot be added or changed
- A screen reader is told that a button is pressed while its popup is open. The library that is used for AT-SPI does not pass on the state "expanded"
- The right click, the middle click and the wheel are not offered to a screen reader. Use the keys for the right click and the wheel. There is no key for the middle click
- Tips are not shown for the control that has the keyboard. A screen reader gets them as the description
