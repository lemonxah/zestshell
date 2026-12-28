# zestshell

`zestshell` without a command starts the bar, the launcher, the notifications and the control centre. It needs Hyprland. `zestshell --help` lists all commands.

The settings are in `~/.config/zestshell/shell.toml` and can be changed in the settings app. The file is read again when it changes. `zestshell check` reports mistakes in it.

## Fonts

```toml
font = "Inter"
fixed-font = "JetBrainsMono Nerd Font"
fonts-everywhere = true
```

These keys are at the top of the file, before the first table. In the settings app they are on the page Fonts.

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

## Bar

There is one bar at the top of each monitor. `left`, `centre` and `right` name its parts.

```toml
[bar]
height = 42
opacity = 0.78
text-size = 13.0
left = ["launcher", "apps", "system", "title"]
centre = ["workspaces"]
right = ["media", "privacy", "focus", "theme", "profile", "sound", "connections", "battery", "tray", "clock", "notifications"]
monitors = []
```

`monitors` names the monitors that have a bar, such as `["DP-3"]`. An empty list means all of them.

`[bar.hidden]` names the parts that are not shown on a monitor. The settings app has them on the page Monitors.

```toml
[bar.hidden]
DP-1 = ["system", "media"]
DP-2 = ["apps", "tray"]
```

| Part | Shows | Click | Right click | Middle click | Wheel |
| --- | --- | --- | --- | --- | --- |
| `launcher` | A button | Launcher | | | |
| `apps` | The apps of `pinned` | Start the app | | | |
| `system` | Free disk space, memory, temperature, processor | Details | | | |
| `title` | The window of this monitor | | | | |
| `workspaces` | The workspaces of this monitor | Go there | | | Next or previous |
| `privacy` | A program that records sound, or a shared screen | | | | |
| `media` | The song | Player | | Play or pause | Previous or next |
| `focus` | How windows get the focus | Focus by click or by pointer | | | |
| `theme` | Light or dark | Change it | Wallpaper picker | | |
| `profile` | The power profile | Next profile | | | |
| `sound` | Volume | Control centre | Mute | Mixer | Volume |
| `sound`, microphone | Microphone | Mute | | | Volume |
| `connections` | Network and Bluetooth | Control centre | On or off | | |
| `battery` | Charge | Control centre | | | |
| `tray` | An arrow that opens the tray | Open the program | Menu | Sent to the program | Sent to the program |
| `clock` | The time | Calendar | Other format | | |
| `notifications` | How many are kept | Notifications | Do not disturb | | |
| `power` | A button | Power menu | | | |

`battery`, `profile`, `connections` and `media` are not shown when there is nothing to show. `privacy` and the arrow of `tray` are dimmed instead. While the tray is closed, a dot on the arrow means that an icon needs attention.

In zestwm, `focus` changes `focus-follows-mouse` in `~/.config/zestwm/config.toml`, which is also on the page Windows of the settings app. In Hyprland it changes `input:follow_mouse`, and zestshell remembers it.

Numbers, the clock and the badge of `notifications` keep the same width, so a new value does not move the other parts. `media` and `tray` grow and shrink, which moves the parts to the left of them in `right`.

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

- `per-screen` gives each monitor this many workspaces, and replaces the persistent workspace rules of Hyprland with its own. A workspace with a higher number is shown as long as it has windows or is open. With 0, the rules of Hyprland are used
- `order` names the monitors that get the first numbers. With 3 for each monitor and the order above, DP-3 has 1 to 3, DP-2 has 4 to 6 and DP-1 has 7 to 9. Monitors that are not named come after them, in the order of the workspace rules of Hyprland and then from left to right. It has no effect when `per-screen` is 0
- When one of the two changes, windows stay on their monitor and move to the workspace with the new number. With fewer workspaces, the windows of the removed ones move to the last workspace of the monitor
- `labels` is `name`, `place` (1, 2, 3 on every monitor) or `dots`
- `all-screens` shows the workspaces of all monitors on each bar

`zestshell workspace 2` goes to the second workspace of the focused monitor, and `zestshell move-to-workspace 2` moves the focused window there.

### System

```toml
[system]
every = 3
disks = ["/", "~"]
temperature = "/sys/class/hwmon/hwmon3/temp1_input"
hottest = 85.0

[clock]
format = "%a %H:%M"
other-format = "%d %b %Y"
week-starts-on-sunday = false

[apps]
pinned = ["kitty", "firefox"]
```

`disks` are folders. The free space is that of the disk which holds the folder, so use the folder where a disk is mounted, as `findmnt` shows it. `~` is the home folder. The settings app offers the disks that are mounted.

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
```

- With `every = 30` the command runs every 30 seconds. Without it, the command keeps running and each line that it prints replaces the last one
- A line is text, or the JSON of a custom module of waybar with `text`, `tooltip`, `class`, `alt` and `percentage`. The classes `critical`, `urgent` and `warning` change the colour. Markup is removed
- `icon` is the name of an icon in `crates/ui/icons`, an icon of the icon theme, or text. With `percentage`, a ring around the icon shows the value
- `longest` is the longest text that is expected. The part keeps the width of it and is dimmed while `text` and `alt` are empty. Without `longest`, the part is hidden then

## Launcher

```
zestshell launcher             Apps
zestshell launcher windows     Open windows
zestshell launcher run         Commands
zestshell launcher clipboard   Clipboard history
zestshell wallpapers           Wallpaper picker
```

The same command closes it again. Tab changes between the lists. In the list of apps, a sum such as `12*1.21` shows its result, and Enter copies it. Apps that are used often come first.

The clipboard history is the one of cliphist. This has to run in the session:

```
wl-paste --watch cliphist store
```

`zestshell dmenu` reads lines, shows them and prints the chosen one. It takes these options of rofi: `-p`, `-mesg`, `-format i|s`, `-selected-row`, `-sep`, `-no-custom`. It works without the running shell.

## Notifications

```toml
[notifications]
seconds = 8
low-seconds = 5
most = 4
kept = 100
monitor = "DP-3"
```

`zestshell` is the notification service of the session, so swaync, dunst and mako must not run. `most` is how many are on the screen at the same time and `kept` how many the list remembers. Without `monitor`, they are on the focused monitor. Critical notifications stay until they are closed. With do not disturb, only critical ones are shown and the others are kept in the list.

## Volume and other keys

```lua
hl.bind("XF86AudioRaiseVolume", hl.dsp.exec_cmd("zestshell volume up"), { repeating = true, locked = true })
hl.bind("XF86AudioLowerVolume", hl.dsp.exec_cmd("zestshell volume down"), { repeating = true, locked = true })
hl.bind("XF86AudioMute", hl.dsp.exec_cmd("zestshell volume mute"), { locked = true })
hl.bind("XF86AudioMicMute", hl.dsp.exec_cmd("zestshell microphone mute"), { locked = true })
```

A change of the volume is shown on the screen, whichever program made it. `[osd]` `enabled = false` turns this off.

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

`zestshell wallpaper set <file>`, `zestshell wallpaper random` and the picker give the file to `zestwall`. With `--monitor`, the file is for one monitor. `zestshell theme dark|light|toggle` makes the same colours for the other mode, and `zestshell theme refresh` makes them again.

The colours are made again when a wallpaper or one of these settings changes, also when the change comes from the settings app or from `zestwall`.

- `wallpapers = "all"` takes one colour from the wallpaper of each connected monitor and averages them. The hue is the average, and the strength of the colours is kept, so that different hues do not turn grey. A wallpaper on two monitors counts twice, and a grey wallpaper has little weight. If the colours cancel each other out, the strongest one is used
- `wallpapers = "main"` takes the colour from the wallpaper of the main monitor
- `main-monitor` is the name of the main monitor. Without it, the largest one is used. In the settings app it is on the page Monitors
- `scheme` is `vibrant`, `tonal-spot`, `expressive`, `fidelity`, `content`, `neutral`, `monochrome`, `rainbow` or `fruit-salad`
- `icons` makes a copy of the Papirus folders in the colour of the wallpaper, in `~/.local/share/icons`
- `templates` are configuration files of matugen. The `input_path` of each template is written to its `output_path` with the new colours. The filters `set_alpha` and `lighten` are supported, other filters are not
- `after` are commands that run afterwards, each for up to 20 seconds

The mode, the icon theme and the GTK theme are also set for GTK and KDE programs.

## Programs

```toml
[programs]
terminal = "kitty"
lock = "zestlogin lock"
log-out = "hyprshutdown"
settings = "zestshell-settings"
sound = "pavucontrol"
screenshot = "~/.config/hypr/scripts/screenshot.sh region clipboard"
recorder = "gpu-screen-recorder-gtk"
colour-picker = "zwmctl dispatch pick-colour"
```

`lock` is the program that locks the screen, see [Idle and lock](#idle-and-lock).

`screenshot`, `recorder` and `colour-picker` have a button in the control centre when they are set. In zestwm, `colour-picker` is set to the picker of zestwm by default. In Hyprland it has no default. The three programs start after the control centre has faded out. The time is that of the animation `fadeLayersOut` in Hyprland and 200 ms in zestwm.

Without `log-out`, zestwm is told to exit. In Hyprland, `hyprshutdown` is used if it is installed, and otherwise Hyprland is told to exit.

## Idle and lock

```toml
[screens]
dim-minutes = 5
off-minutes = 15

[lock]
minutes = 10
before-sleep = true
```

- `dim-minutes` makes the screens darker when nothing is used for this time
- `minutes` locks the screen when nothing is used for this time
- `off-minutes` turns the monitors off when nothing is used for this time
- `before-sleep` locks the screen before the computer goes to sleep, whichever program starts it. It is on by default. The sleep waits up to 4 seconds until the screen is locked. If it is not locked by then, the computer sleeps without the lock and a message is shown afterwards

Each time is up to 120 minutes. The default is 0, which turns it off. Any use of the mouse or the keyboard brings the screens back to normal. A locked screen stays locked. A screen that was dimmed before the lock stays dimmed behind it.

The brightness of the monitor itself is not changed. zestshell draws a dark layer over everything. Before it turns the monitors off, it sets `misc.key_press_enables_dpms` and `misc.mouse_move_enables_dpms` of Hyprland to `true` until the configuration is read again, so that Hyprland turns them on even if zestshell is not running.

The power menu and `zsctl lock` lock the screen at once:

```lua
hl.bind("SUPER + L", hl.dsp.exec_cmd("zsctl lock"))
```

`loginctl lock-session` and programs that ask systemd-logind to lock the session do the same. `loginctl unlock-session` does nothing: only the lock screen opens the session.

The screen is locked by `lock` in `[programs]`. `zestlogin lock` is the [lock screen of zestlogin](https://github.com/lemonxah/zestlogin#lock-the-screen), which looks like its login screen. Another program can be set, such as `hyprlock`.

"Keep awake" in the control centre and programs that use the Wayland protocol idle-inhibit, such as most video players, hold back all three times. They do not hold back the lock before sleep. Input of game controllers does not count as use.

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

## Questions

```
zestshell confirm --text "It cannot be undone." --yes Delete --no Cancel --seconds 20 "Delete the file?"
```

The question is shown in the middle of the screen. `zestshell confirm` prints `yes` and ends with status 0, or prints `no` and ends with status 1. With `--seconds`, no answer in this time is a no. If the program that asks ends, the question goes away.

The settings app uses it after a change of the display settings that could leave a screen dark: without an answer, the change is undone.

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

- The computer does not go to sleep after a time without use. Use hypridle for that
- Programs that ask to stay awake only over D-Bus (`org.freedesktop.ScreenSaver`) do not hold back the times of `[screens]` and `[lock]`
- The lock screen is in zestlogin and not in this repository
- There is no control for the brightness of the screen
- The bar is at the top. Other edges are not supported
