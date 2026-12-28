# zestshell

A shell for Hyprland: bar, launcher, notifications, control centre, wallpaper and settings. It takes the place of waybar, rofi, swaync and hyprpaper.

| Program | Task |
| --- | --- |
| `zestshell` | Bar, tray, launcher, notifications, control centre, media, calendar, power menu, wallpaper picker, colours. See [docs/shell.md](docs/shell.md) |
| `zsctl` | Starts, stops and restarts `zestshell` and `zestwall`, and takes all commands of `zestshell`. See [docs/shell.md](docs/shell.md#zsctl) |
| `zestwall` | Background of the monitors: pictures, GIFs, videos and effects that react to the pointer. See [docs/wallpaper.md](docs/wallpaper.md) |
| `zestshell-settings` | Settings app. It shows the settings of every program that registers |
| `zestshell-system` | Monitors, sound, network, Bluetooth, power, time and other settings of the computer, for the settings app. See [docs/system-settings.md](docs/system-settings.md) |

The programs run on their own. `zestwall` also works without `zestshell`, on compositors with wlr-layer-shell. `crates/wallpaper-engine` is the library that draws the background. [zestlogin](https://github.com/lemonxah/zestlogin) uses it for the login screen and the lock screen.

How to replace waybar, rofi, swaync, hyprpaper and zesthue is in [docs/moving.md](docs/moving.md).

## Install

The packages are on the [releases page](https://github.com/lemonxah/zestshell/releases). All are for x86_64.

| System | How |
| --- | --- |
| Ubuntu 24.04 and 26.04 | `sudo add-apt-repository ppa:lemonxah/tools && sudo apt install zestshell` |
| Debian 12, Ubuntu 22.04 and newer | `sudo apt install ./zestshell_*-debian12_amd64.deb` |
| Debian 13, Ubuntu 24.04 and newer | `sudo apt install ./zestshell_*-debian13_amd64.deb` |
| Fedora | `sudo dnf install ./zestshell-*.rpm` |
| Other systems | The AppImage. `./zestshell-*.AppImage --install` puts links to the programs into `~/.local/bin` and the D-Bus services and the menu entry into `~/.local/share`. Keep the AppImage where it is |
| Without a package manager | Unpack `zestshell-*-linux-x86_64.tar.xz` and run `./install.sh`, which installs into `~/.local` |

The AppImage and the archive need glibc 2.35 or newer.

From source on Arch Linux. This builds the package `zestshell` and installs it with pacman:

```
just install
```

`just uninstall` removes it. On other distributions, copy the files to `/usr`:

```
just build
sudo just install-files
```

Start both programs with Hyprland:

```lua
hl.on("hyprland.start", function()
	hl.exec_cmd("zestwall")
	hl.exec_cmd("zestshell")
end)
```

## Requirements

- Hyprland, for workspaces, window titles, monitors and the generated settings. `zestshell` was tested with 0.57
- A session bus, which systemd starts
- A graphics driver with OpenGL ES 3.1, for `zestwall`. The other programs are drawn by the processor
- A polkit agent in the session, such as hyprpolkitagent, for settings of the whole computer

These programs are used when they are there:

| Program | Without it |
| --- | --- |
| `ffmpeg` and `bwrap` | No videos as wallpaper |
| `pactl` | The volume cannot be changed |
| `nmcli`, `bluetoothctl` | No Wi-Fi and Bluetooth in the settings app |
| `cliphist` and `wl-clipboard` | No clipboard history |
| Papirus icons | Folders do not get the colour of the wallpaper |
| adw-gtk-theme | GTK 3 programs use Adwaita |
| `curl` | No covers of songs that are on the internet |
| xdg-desktop-portal | No file chooser in the settings app |

Ubuntu 24.04 does not let `bwrap` work for normal users, so GIFs and videos do not play as wallpaper. Ubuntu has a profile that allows it:

```
sudo apt install apparmor-profiles
sudo cp /usr/share/apparmor/extra-profiles/bwrap-userns-restrict /etc/apparmor.d/
sudo systemctl reload apparmor
```

## Settings app

```
zestshell-settings                    Open the settings
zestshell-settings shell              Open the settings of one program
zestshell-settings --list             List the programs with settings
zestshell-settings --check shell      Read the settings of a program and report mistakes
```

The app has no settings of its own. Each program describes its settings and applies the changes itself, over D-Bus. How a program adds its settings is in [docs/settings-protocol.md](docs/settings-protocol.md).

| Program | Settings |
| --- | --- |
| Shell | Fonts for all programs, parts of the bar, workspaces, clock, notifications, colours, programs |
| Wallpaper | Backgrounds, effects |
| System | Monitors, sound, network, Bluetooth, power, time, windows, keyboard, pointer, default programs |
| [zestterm](https://github.com/lemonxah/zestterm) | Font, theme, window, cursor, status line, sessions, clipboard. Shown when zestterm is installed. See [docs/system-settings.md](docs/system-settings.md#zestterm) |
| [zestlogin](https://github.com/lemonxah/zestlogin) | Login and lock screen: background, effects, colours, picture, monitors, keyboard, users |

Changes are kept until Apply is pressed. If a change is for all users, the program asks for the password of an administrator through polkit.

## Colours

`~/.config/zestshell/theme.toml`. `zestshell` writes it when the wallpaper changes, unless `from-wallpaper` is off. Every key is optional and other keys are ignored, so a theme of zestfiles or zestlogin can be used.

```toml
background = "#101216"
surface = "#1a1d23"
surface-raised = "#282c34"
text = "#e8eaee"
text-muted = "#b0b6c2"
accent = "#8cc4ff"
accent-text = "#06233d"
border = "#454b57"
success = "#8fe0a6"
warning = "#ffc46b"
danger = "#ffa8a3"
```

## Tests

```
just check
just test
```

The tests need `dbus-daemon`. With `PICTURES=<folder>` they also save pictures of the settings app in that folder.

## Releases

| Command | What it does |
| --- | --- |
| `just packages` | Build the AppImage, the archive, both Debian packages and the Fedora package in containers with podman or docker: `target/packages` |
| `pkg/try.sh debian:13 fedora:latest` | Install the built packages on clean systems and start the programs |
| `just release` | Set the version, tag it and push it. GitHub then runs the tests, builds the packages and publishes the release. `--alpha`, `--beta`, `--dry-run` and a version such as `0.2.0` can be added |
| `just ppa` | Sign the released version and upload it to the Ubuntu PPA `ppa:lemonxah/tools`, where Launchpad builds it for Ubuntu 24.04 and 26.04. `--rev 2` uploads the same version again, `--no-upload` only builds and signs |
| `pkg/deb/test-source-build.sh ubuntu:24.04` | Try the build of the PPA on this computer |
| `just aur` | Push the released version to the AUR. `just release` does it for stable versions once the package is there |

## Licence

MIT. The icons are from [Lucide](https://lucide.dev), ISC licence, in [crates/ui/icons](crates/ui/icons/LICENSE).
