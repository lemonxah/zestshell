# System settings

`zestshell-system` gives the settings app the settings of the computer. D-Bus starts it when the settings app opens and it ends 40 seconds after the settings app was closed, or a little later. `zestshell-system describe` prints everything it knows as JSON.

The pages of the system, of the shell, of the wallpaper and of the window manager are in the section System, sorted by their names. Settings of the same kind are on one page, also when they belong to different programs.

| Page | Settings | Done by |
| --- | --- | --- |
| Displays | Places, resolution, scale, rotation, variable refresh rate, in use | Hyprland |
| Sound | The usual output and input, volume, balance, mute, ports of the devices and profiles of the sound cards | `pipewire-pulse` or PulseAudio |
| Network | Network cards, Wi-Fi, connections for a cable, VPN and their settings | NetworkManager |
| Bluetooth | On or off, name, visible, search, devices and their settings | BlueZ |
| Light and power | Profile | power-profiles-daemon |
| Keyboard and mouse, Windows | Layout, speed, focus, gaps, borders, effects | Hyprland |
| Displays, Shortcuts, Windows, Window rules, Workspaces, Title bars, Keyboard and mouse | Everything zestwm offers | zestwm |
| Apps & startup | Programs that start with the session, environment variables | zestwm |
| Screenshots | Colour picker | zestwm |
| Appearance, tab Theme | Dynamic, themes of windows, the bar and popups | zestwm |
| Appearance, tab Theme | Light or dark, themes of programs, icons, pointer | `gsettings` |
| Appearance, tab Effects | Opacity, shadows, glow, blur, particles, animations | zestwm |
| Appearance, tab Fonts | Fonts | `gsettings` |
| Apps & startup | Browser, mail and other default apps | `xdg-mime` |
| Time and language | Time zone, time from the internet | `timedatectl` |

## Sound

The page Sound has the usual output and input, and the volume, the balance and "Muted" of the chosen device. The balance is only there for a device with a left and a right channel. The volume goes up to 150 %. Above 100 % the sound can be distorted.

Each sound card has a group with its profile, which sets the outputs and inputs the card has, and the port of each of its devices, for example speakers or headphones. "Not plugged in" and "Not available" mark the ports and profiles that cannot be used at the moment.

A program that was put on another output by hand stays there when the usual output changes. "Open the mixer" opens the [mixer](shell.md#mixer) of `zestshell`, which also has the volume of each program. The page is updated when the sound is changed somewhere else.

## Network

`zestshell-system` talks to NetworkManager over D-Bus.

The page Network lists the connections, the network cards without one, Wi-Fi and "Add VPN or profile". In a narrow window the list and the chosen connection are shown one after the other.

A connection has a row with the cable or Wi-Fi, the gateway, the DNS servers and the internet, each with its state, and these tabs:

| Tab | |
| --- | --- |
| Overview | Device, MAC address, driver, speed, addresses, gateway and DNS servers. Each can be copied |
| IPv4, IPv6, General | The settings below |

Wi-Fi has the switch, the networks you know and the others nearby. The password is asked in the line of the network. It goes over the session bus to `zestshell-system`, and NetworkManager keeps it. An open network and one with a saved password are connected at once. A network with a login of a company is added in the dialog of `zestshell`, which has to run for it. An open network is not saved when the connection fails.

"Add VPN or profile" has:

| | |
| --- | --- |
| Import a VPN file | A `.conf` of WireGuard, or an `.ovpn` when the plugin of NetworkManager for OpenVPN is installed. It is added without connecting. A file of WireGuard that runs commands, such as `PostUp`, is refused |
| Set up a VPN by hand | WireGuard with one server |
| Another profile for a cable | For example with a fixed address |
| Hidden Wi-Fi network | With its exact name |

Other kinds of VPN are added with `nm-connection-editor` when it is installed, or with `nmcli`.

The settings of a connection are:

| Setting | |
| --- | --- |
| Name, Connect by itself | |
| Limited data | Programs can ask NetworkManager for this and load less |
| Hidden, Band | Wi-Fi only |
| MAC address | The usual one, the one of the card, a random one each time, or one that stays the same for this connection |
| MTU | Empty is automatic |
| Wake this computer over the network | Cable only. With a magic packet |
| IPv4, IPv6 | How the computer gets its addresses, own addresses with their length such as `192.168.1.20/24`, gateway, DNS servers, whether only these DNS servers are used, whether only the addresses of this network go through it |
| Forget | Deletes the connection with its password. It is not asked again |

Several addresses or servers are separated by commas or spaces. A change is saved in NetworkManager. If it changes the link, a connection that is on uses it at once. When the card cannot do this, it connects again. A VPN uses the change the next time it connects.

A change of a connection that belongs to all users needs the password of an administrator, depending on the rules of polkit.

## Bluetooth

`zestshell-system` talks to BlueZ over D-Bus. "Search" looks for devices for 90 seconds, or until "Stop". "Pair" pairs a device, trusts it and connects it. A device that needs a code asks for it in the dialog of `zestshell`.

"Settings" of a paired device has its name on this computer, whether it is trusted, blocked and may wake the computer, its address and services, and "Forget". With several Bluetooth adapters, each has its own section.

## Window manager

The pages are those of the window manager that runs the session. It is zestwm if `$XDG_RUNTIME_DIR/zestwm/$WAYLAND_DISPLAY.sock` answers, and otherwise Hyprland. The displays, the mouse and the settings in `system.toml` belong to Hyprland and are not shown or changed in a session of zestwm.

D-Bus starts `zestshell-system` with the environment of the session. When zestwm runs in a window of Hyprland, the session is that of Hyprland, and the settings of zestwm are only in the section Window manager. In a session of zestwm itself there is no section Window manager, because its pages are in the section System.

## zestwm

The pages and the values come from zestwm through `org.zest.Wm`. A change is given to zestwm, which checks it, uses it at once and keeps it in `~/.config/zestwm/config.toml`.

Shortcuts, window rules, programs that start with the session, environment variables, keyboard layouts and the other lists are added, changed and removed without Apply. Undo takes back the last of these changes on the page, until the file changes again. Record beside a shortcut waits for the keys, which do nothing else during that time. Escape or 15 seconds without a key end it.

If zestwm does not answer, its pages are missing and every page of the section says so. `zwmctl restart` or a new login brings them back.

The tabs Theme and Effects of the page Appearance, and the page Title bars, have a preview that zestwm draws. It shows changes before they are applied.

The tab Theme has the themes in the folders of zestwm, each as a card with its picture. "Dynamic" takes the colours from the wallpaper. Without it, a theme has its own:

| Group | |
| --- | --- |
| Built in | The themes of zestwm. Glass is the usual one |
| Installed | The folders `zestwm/themes` in `/usr/share`, `/usr/local/share` and `~/.local/share` |
| Your own | `~/.config/zestwm/themes` |

A new or changed theme is shown without a restart. A mistake in the file of a theme is shown on its card. "New stylesheet" writes `my-theme.css` with an example to `~/.config/zestwm/themes` and opens it in the editor for text. How to write one is in the README of zestwm.

The switches below the preview turn shadows, glow, gradient and blur on and off. They show what the chosen theme does. A switch that is changed wins over the theme and stays for the next theme. In the tab Effects there are also switches for dimmed windows and particles.

The page Title bars has presets as cards below its preview. A preset changes title bars and no other part of the theme. What is set on this page wins over the theme. The other fields show the values of the theme or the preset, and Reset goes back to them.

The page Workspaces shares a number of workspaces evenly between the displays, in the order of a list. The preview shows which display gets which ones before the change is applied. A change of the number or the order replaces the lists of single displays.

The page Displays has the arrangement of the monitors, and below it the settings of the monitor that is chosen there: whether it is in use, its resolution, scale, rotation, colour settings and workspaces. The main screen is chosen when the page opens. A monitor is moved with the pointer or the arrow keys. zestwm places the monitors in rows, so there is no exact position. The arrangement and the main screen are kept at once. The other settings are undone after 20 seconds if they are not kept, and are written to the file when they are kept. zestshell asks for this on every monitor. If zestshell does not run, the page has the buttons Keep and Undo. zestwm offers this page when it runs on the screens itself. In a window there is no page Displays.

## Hyprland

The settings of Hyprland are kept in `~/.config/zestshell/system.toml` and written to `~/.config/hypr/zestshell.lua`. They are used at once. To use them after a restart too, add this as the last line of `~/.config/hypr/hyprland.lua`:

```lua
require("zestshell")
```

The file has only the settings that were changed in the settings app. For a monitor that was changed it has the resolution, place, scale, rotation and HDR settings of that moment, so a later change of these in another file has no effect until the monitor is removed from `system.toml`. Settings that come after this line win over it. A setting that is put back to its default is removed from the file.

## Displays

The monitors on the page show their wallpaper without its effects, from `~/.config/zestshell/wallpaper.toml`. "Show names on the screens" shows the name of each monitor on it for some seconds and needs `zestshell`.

A change of the displays is undone after 20 seconds unless it is kept. zestshell asks for this on every monitor. If zestshell does not run, the page has the buttons Keep and Undo. The last monitor cannot be turned off. HDR and colour settings from the configuration of Hyprland are kept.

The scale is one of the buttons or a number from 50% to 400% in the input Custom. Hyprland only takes a scale that is a multiple of 1/120 and gives whole pixels in both directions, so the nearest one is used. On 2560 × 1440, 130% becomes 133.33%. zestwm uses the number as it is.

## zestterm

`zestshell-system zestterm` gives the settings app the settings of zestterm. They are kept in `~/.config/zestterm/config.toml`, where zestterm reads them again after each change. The rest of the file stays as it is.

| Page | Settings |
| --- | --- |
| Look | Theme, font, size, line height, opacity, blur, size of new windows, cursor. A preview shows them before they are applied |
| Animations | Trail and fade of the cursor, scrolling, change of the pane, bell |
| Status line | Place, parts, own text, format of the clock and the date, form of the folder, counts of git, tabs |
| Behaviour | Scrollback, sessions, command line in vi mode, selection, clipboard |

The settings and their defaults come from `zestterm --default-config`, so only those of the installed version are shown. The parts `user`, `host`, `date`, `clock` and `text` of the status line are offered when the installed version has `status.clock_format`.

Keys, single colours, the shell and the text console can only be set in the file.

## Keyboard and screen readers

These keys work on all pages of the settings app:

| Key | |
| --- | --- |
| Tab, Shift+Tab | The next or previous control. The list of programs and pages counts as one |
| Up, Down | The next or previous control, also in the list of programs and pages |
| Left, Right | Change a slider by one step, with Shift by ten. Move the cursor in a text. Otherwise the same as Up and Down |
| Enter, Space | Press a button, turn a switch, open a list, go to a page |
| Page Up, Page Down | Scroll the page, or a long error while Close has the keyboard |
| Ctrl+F | Search. Up, Down and Enter choose a result |
| Escape | Close a list, the search or the menu of a narrow window |

In an open list, Up and Down mark a line, Enter or Space takes it, and Tab closes the list without a change. After a result is chosen with the keyboard, its control has the keyboard.

A ring shows the control that has the keyboard. It is drawn on top and does not move anything. A click with the mouse removes it, and Tab goes on from the place of the click.

Screen readers such as Orca read the settings app over AT-SPI:

- Each control has a name, a role, a state, a value, its help text and its place in the window. The reader can press a control, focus it and set a slider
- The value of a list is part of its name, such as "Layout, German". A setting that is changed or not complete has this in its description
- The number of results, the number of changes, "Saving" and "Saved" are announced. Errors interrupt the reader
- A page behind the search or behind the menu of a narrow window is not read

The tree is made only while a reader is active, see [Keyboard and screen readers](shell.md#keyboard-and-screen-readers) of the shell.

## Limits

- The password or login of a saved Wi-Fi network cannot be changed. Forget the network and enter it again
- The server and the keys of a saved VPN are not shown. `nm-connection-editor` and `nmcli` can change them
- Static routes, bridges, bonds and VLANs are not shown. Static routes stay as they are when other settings change
- Settings of the whole computer, such as the time zone, need a polkit agent. `zestshell` is one, see [Administrator passwords](shell.md#administrator-passwords)
- A screen reader is not told that a list is open. The library that is used for AT-SPI does not pass this on
- A screen reader can read a text field but not write to it. Text is typed with the keyboard
- The window for choosing a file belongs to the desktop. Its keys are not those of the settings app
