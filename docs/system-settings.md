# System settings

`zestshell-system` gives the settings app the settings of the computer. D-Bus starts it when the settings app opens and it ends after 40 seconds without use. `zestshell-system describe` prints everything it knows as JSON.

| Page | Settings | Done by |
| --- | --- | --- |
| Displays | Places, resolution, scale, rotation, variable refresh rate, in use | Hyprland |
| Sound | Outputs, inputs, volume | `pactl` |
| Network | Wi-Fi | `nmcli` |
| Bluetooth | On or off, visible, devices | `bluetoothctl` |
| Power | Profile | power-profiles-daemon |
| Keyboard, Mouse, Windows | Layout, speed, focus, gaps, borders, effects | Hyprland |
| Displays, Shortcuts, Windows, Keyboard, Mouse, Startup, Apps, Colour picker | Everything zestwm offers | zestwm |
| Appearance | Light or dark, themes, icons, pointer, fonts | `gsettings` |
| Default apps | Browser, mail and others | `xdg-mime` |
| Date and time | Time zone, time from the internet | `timedatectl` |

## Window manager

The pages are those of the window manager that runs the session. It is zestwm if `$XDG_RUNTIME_DIR/zestwm/$WAYLAND_DISPLAY.sock` answers, and otherwise Hyprland. The displays, the mouse and the settings in `system.toml` belong to Hyprland and are not shown or changed in a session of zestwm.

D-Bus starts `zestshell-system` with the environment of the session. When zestwm runs in a window of Hyprland, the session is that of Hyprland, and the settings of zestwm are only in the section Window manager. In a session of zestwm itself there is no section Window manager, because its pages are in the section System.

## zestwm

The pages and the values come from zestwm through `org.zest.Wm`. A change is given to zestwm, which checks it, uses it at once and keeps it in `~/.config/zestwm/config.toml`.

The page Displays has the arrangement of the monitors, the main screen, and for each monitor whether it is in use, its resolution, scale and rotation. The arrangement and the main screen are kept at once. The other settings are undone after 20 seconds if they are not kept, and are written to the file when they are kept. zestshell asks for this in the middle of the screen. If zestshell does not run, the page has the buttons Keep and Undo. zestwm offers this page when it runs on the screens itself. In a window there is no page Displays.

## Hyprland

The settings of Hyprland are kept in `~/.config/zestshell/system.toml` and written to `~/.config/hypr/zestshell.lua`. They are used at once. To use them after a restart too, add this as the last line of `~/.config/hypr/hyprland.lua`:

```lua
require("zestshell")
```

The file has only the settings that were changed in the settings app. For a monitor that was changed it has the resolution, place, scale, rotation and HDR settings of that moment, so a later change of these in another file has no effect until the monitor is removed from `system.toml`. Settings that come after this line win over it. A setting that is put back to its default is removed from the file.

## Displays

A change of the displays is undone after 20 seconds unless it is kept. zestshell asks for this in the middle of the screen. If zestshell does not run, the page has the buttons Keep and Undo. The last monitor cannot be turned off. HDR and colour settings from the configuration of Hyprland are kept.

## zestterm

`zestshell-system zestterm` gives the settings app the settings of zestterm. They are kept in `~/.config/zestterm/config.toml`, where zestterm reads them again after each change. The rest of the file stays as it is.

| Page | Settings |
| --- | --- |
| Look | Font, size, line height, theme, opacity, blur, size of new windows, cursor |
| Animations | Trail and fade of the cursor, scrolling, change of the pane, bell |
| Status line | Place, parts, own text, format of the clock and the date, form of the folder, counts of git, tabs |
| Behaviour | Scrollback, sessions, command line in vi mode, selection, clipboard |

The settings and their defaults come from `zestterm --default-config`, so only those of the installed version are shown. The parts `user`, `host`, `date`, `clock` and `text` of the status line are offered when the installed version has `status.clock_format`.

Keys, single colours, the shell and the text console can only be set in the file.

## Limits

- Joining Wi-Fi networks and connecting Bluetooth devices is in the control centre of `zestshell`
- Settings of the whole computer, such as the time zone, need a polkit agent. `zestshell` is one, see [Administrator passwords](shell.md#administrator-passwords)
