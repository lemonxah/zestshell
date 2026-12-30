# Moving from waybar, rofi, swaync, hyprpaper and zesthue

The configuration files of these programs are not read or changed, so going back means starting them again.

## Start

In the Lua configuration of Hyprland, start these programs in place of waybar, swaync and hyprpaper:

```lua
hl.on("hyprland.start", function()
	hl.exec_cmd("zestwall")
	hl.exec_cmd("zestshell")
	hl.exec_cmd("wl-paste --watch cliphist store")
end)
```

Only one program can show notifications. If swaync, dunst or mako runs, `zestshell` shows them once the other one ends. Some of them are started by D-Bus or systemd when a notification is sent. For swaync, this stops it:

```
systemctl --user mask swaync.service
```

To try the shell without a new login:

```
pkill -x waybar; pkill -x swaync; pkill -x hyprpaper
hyprctl dispatch 'hl.dsp.exec_cmd("zestwall")'
hyprctl dispatch 'hl.dsp.exec_cmd("zestshell")'
```

## Keys

| Before | Now |
| --- | --- |
| `rofi -show drun` | `zestshell launcher` |
| `rofi -show run` | `zestshell launcher run` |
| `rofi -show window` | `zestshell launcher windows` |
| `rofi -show emoji` | `zestshell launcher emoji` |
| `rofi -show filebrowser` | `zestshell launcher files` |
| `rofi -dmenu` | `zestshell dmenu` |
| `swaync-client -t` | `zestshell notifications` |
| `swaync-client -d` | `zestshell quiet` |
| `playerctl play-pause` | `zestshell media play-pause` |
| `brightnessctl set +5%` | `zestshell brightness up` |
| `zesthue pick` | `zestshell wallpapers` |
| `zesthue random` | `zestshell wallpaper random` |
| `desktop-theme toggle` | `zestshell theme toggle` |
| `hyprlock` | `zestshell lock`, with zestlogin installed |

```lua
hl.bind("SUPER + SPACE", hl.dsp.exec_cmd("zestshell launcher"))
hl.bind("SUPER + CTRL + SPACE", hl.dsp.exec_cmd("zestshell launcher run"))
hl.bind("SUPER + V", hl.dsp.exec_cmd("zestshell launcher clipboard"))
hl.bind("SUPER + CTRL + W", hl.dsp.exec_cmd("zestshell wallpapers"))
hl.bind("SUPER + SHIFT + W", hl.dsp.exec_cmd("zestshell wallpaper random"))
hl.bind("SUPER + N", hl.dsp.exec_cmd("zestshell notifications"))
hl.bind("SUPER + ESCAPE", hl.dsp.exec_cmd("zestshell power"))
hl.bind("SUPER + L", hl.dsp.exec_cmd("zestshell lock"))
```

## Blur

```lua
hl.layer_rule({
	name = "zestshell-blur",
	match = { namespace = "zestshell-(bar|popup|notifications|osd|tip)" },
	blur = true,
	ignore_alpha = 0.2,
})
```

## Modules of waybar

The default bar has one part for network, Bluetooth, volume and battery, `quick`, which opens the quick settings. The parts in the table can be used in its place. All parts are in [shell.md](shell.md#bar).

| waybar | zestshell |
| --- | --- |
| `hyprland/workspaces` | `workspaces` |
| `hyprland/window` | `title` |
| `disk`, `memory`, `temperature`, `cpu` | `system` |
| `custom/launcher` and buttons for apps | `launcher`, `apps` with `[apps] pinned` |
| `power-profiles-daemon` | `profile` |
| `pulseaudio` | `sound` |
| `network`, `bluetooth` | `connections` |
| `battery` | `battery` |
| `clock` | `clock` |
| `mpris` | `media` |
| `privacy` | `privacy` |
| `idle_inhibitor` | Keep awake in the quick settings |
| `upower` | `devices` |
| `tray` | `tray` |
| `custom/notification` of swaync | `notifications` |
| Other `custom` modules | `[commands.<name>]`, see [shell.md](shell.md#your-own-parts) |

The options of a `custom` module have these names in `[commands.<name>]`. The JSON of `return-type` is recognised without an option.

| waybar | zestshell |
| --- | --- |
| `exec` | `run` |
| `interval` | `every`, with `0` for `once` |
| `format` | `text`. The icon is not a part of it |
| `format-icons` | `icons` |
| `tooltip-format` | `tip` |
| `on-click`, `on-click-right`, `on-click-middle` | `click`, `right-click`, `middle-click` |
| `on-scroll-up`, `on-scroll-down` | `wheel-up`, `wheel-down` |
| `signal` | `zestshell refresh <name>` |
| `min-length` | `longest`, which takes a text |

## Colours of zesthue

The templates of zesthue can stay in use. zestshell fills them in when the wallpaper or the mode changes:

```toml
[wallpapers]
folders = ["~/Pictures/Wallpapers"]

[colours]
templates = ["~/.config/zesthue/matugen.toml"]
after = ["hyprctl reload", "pkill -USR1 -x kitty"]
```

zesthue and zestshell write the same files, so use only one of them at a time. matugen is not needed. The colours are close to those of matugen but not identical.

## System settings

For the settings of the settings app to be used after a restart, add this as the last line of `~/.config/hypr/hyprland.lua`:

```lua
require("zestshell")
```

Hyprland reports an error if the file does not exist yet. The settings app writes it with the first change of a monitor, the keyboard, the pointer or the windows.
