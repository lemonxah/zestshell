# zestwall

`zestwall` shows the background of all monitors. It needs a compositor with wlr-layer-shell and OpenGL ES 3.1.

```
zestwall set mountains.jpg                      The same for all monitors
zestwall set --monitor DP-1 rain.mp4            Another one for this monitor
zestwall set --fit spread panorama.png          One picture across all monitors
zestwall effects --ripples on --falling leaves  Effects
```

`zestwall --help` lists all commands. `zestshell wallpaper set` also makes the colours of the desktop from the file.

## Settings

`~/.config/zestshell/wallpaper.toml`. It can be changed in the settings app and is read again when it changes.

Without this file the settings are read from `zestshell/wallpaper.toml` in the folders of `XDG_CONFIG_DIRS`, which is `/etc/xdg` if it is not set. The first change in the settings app copies them to the own file.

```toml
background = "~/Pictures/Wallpapers/mountains.jpg"
fit = "auto"
colour = "#101216"
frame-rate = 240
pause-when-covered = true
pause-in-games = true
pause-in-vr = true

[monitors]
DP-1 = "~/Videos/rain.mp4"

[effects]
ripples = true
gas = true
particles = true
falling = "leaves"
amount = 1.0
wind = 1.0
```

In the settings app, the page Wallpaper has a preview of the monitors that are connected. Screens has these choices:

| Choice | In the file |
| --- | --- |
| Each | Every monitor has an own background in `[monitors]`. Those without one get `background` |
| Same, Across, Auto | `fit` is `repeat`, `spread` or `auto`. After Each, `[monitors]` is removed. Without `background`, the first one of the monitors is used |

With one monitor there is no such choice.

Below the preview is one picture: the one of the chosen monitor with Each, and the one of all monitors with the other choices. A click on it opens the wallpaper picker of `zestshell`, which changes that background only. If `zestshell` does not run, a file browser opens instead.

| Key | Meaning |
| --- | --- |
| `background` | For every monitor without an own one in `[monitors]` |
| `fit` | `spread` puts one background across all monitors, `repeat` shows the whole background on each one, `auto` spreads a background if its shape is closer to that of all monitors together than to that of one |
| `colour` | Shown while there is no background |
| `frame-rate` | The most pictures in a second, 1 to 240. Each monitor is drawn at its refresh rate, up to this. A video is not drawn faster than its own rate |
| `pause-when-covered` | Videos and effects stop on monitors with a fullscreen window |
| `pause-in-games` | Videos and effects stop on all monitors while a game is fullscreen, or fills a monitor without borders |
| `pause-in-vr` | Videos and effects stop on all monitors while a VR headset is connected to WiVRn |
| `ripples` | The pointer makes waves in the background |
| `gas` | The pointer leaves gas that swirls and fades. A click makes a cloud |
| `particles` | The pointer leaves glowing particles. A click makes more. With `gas`, the gas carries them |
| `falling` | `none`, `leaves`, `petals`, `roses`, `blossoms`, `bamboo`, `feathers`, `seeds`, `butterflies`, `bubbles`, `snow`, `rain` or `fireflies`. The pointer blows them away |
| `amount` | How much falls, and how much gas and how many particles there are, 0 to 4 |
| `wind` | How strong the wind is, 0 to 3 |

Gas and particles have the colours `accent` and `accent-second` of `~/.config/zestshell/theme.toml`. Without `accent-second`, a mix of `accent` and `danger` is used. The file is read again when it changes.

## Games

A window is a game if one of these is true:

- Its class is `gamescope`, starts with `steam_app_` or ends with `.exe`
- It says so with the content type `game`
- Steam, Lutris or Heroic started it, which is read from `SteamAppId`, `SteamGameId`, `LUTRIS_GAME_UUID` or `HEROIC_APP_NAME` in its environment

Other games only stop the background of their own monitor, with `pause-when-covered`. Hyprland does not tell when a window changes its size, so a game without borders is looked for every 5 seconds while its window is open.

## VR

`zestwall` reads `HeadsetConnected` of `io.github.wivrn.Server` on the session bus. The background stops when the headset connects and goes on when it disconnects or WiVRn ends. While the WiVRn server waits for a headset, the background moves. SteamVR and Monado without WiVRn are not noticed.

## Files

Pictures are PNG, JPEG, WebP, BMP and others of the `image` crate. GIFs and videos are read by ffmpeg, inside a sandbox of bubblewrap without network and without your files. Videos have no sound.

## Memory

Measured with three monitors, two with 1920×1080 and one with 2560×1440, in a test session. The second number counts memory that is shared with other programs only in part (Pss).

| Background | Resident | Pss |
| --- | --- | --- |
| Picture | 5.6 MB | |
| Picture with ripples | | 38 MB |
| Picture with ripples and leaves | 175 MB | 58 MB |
| Video, 2560×1440 at 60 Hz | 179 MB | 57 MB, and ffmpeg |

After a picture is drawn, its memory and the connection to the graphics driver are given back.

## Limits

- The pointer is followed only over the background, not over windows
- Effects keep the graphics card busy while they move
- `pause-when-covered` and `pause-in-games` need Hyprland
