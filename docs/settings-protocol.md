# Settings protocol

A program adds its settings to the settings app with two things: a file that registers it, and an object on the session bus that describes the settings and applies changes.

The crate `crates/settings-protocol` has the types for Rust.

## Registration

A TOML file in `zestshell/settings` below one of the data folders, such as `/usr/share/zestshell/settings/zestlogin.toml`:

```toml
name = "Login & Lock"
bus = "org.zest.Login"
```

| Key | Meaning |
| --- | --- |
| `name` | Shown in the list of programs |
| `bus` | Name of the program on the session bus |
| `program` | Optional. The program is listed only when this command is installed |
| `within` | Optional. The name of another file without `.toml`, such as `zestlogin`. The pages are then added to the section of that program. If that program is not listed, this one has its own section |

The data folders are `$XDG_DATA_HOME` (`~/.local/share`) and then those in `$XDG_DATA_DIRS` (`/usr/local/share`, `/usr/share`). If two folders have a file with the same name, the first one is used. An empty `bus` in `~/.local/share/zestshell/settings` hides a program.

A program is listed if its bus name is in use or can be started by D-Bus.

## Starting

The program does not have to run all the time. D-Bus starts it with a file such as `/usr/share/dbus-1/services/org.zest.Login.service`:

```ini
[D-BUS Service]
Name=org.zest.Login
Exec=/usr/lib/zestlogin/settings
```

It can end when it was not called for a time. zestlogin does this after 30 seconds. With `serve_until_idle` of the crate it stays while a program that called it is on the bus, so that `Changed` reaches a settings app that is open.

After such a file is installed, D-Bus may need to be told:

```
busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig
```

## Interface

The object is `/org/zest/Settings1`, the interface `org.zest.Settings1`.

| Member | Meaning |
| --- | --- |
| `Describe() → s` | The settings and their values as JSON |
| `Apply(s)` | Apply changes, as JSON |
| `Run(s)` | Run the action with this id |
| `Changed()`, a signal | The description is different now |

A method that fails returns a D-Bus error. Its message is shown to the user, so it has to say what is wrong.

The settings app waits 20 seconds for `Describe`. It does not limit `Apply`, because the program may ask for a password.

## Description

```json
{
  "protocol": 1,
  "problem": null,
  "pages": [
    {
      "title": "Keyboard and time",
      "note": null,
      "groups": [
        {
          "title": "Time",
          "note": null,
          "admin": true,
          "fields": [
            {
              "id": "date",
              "label": "Show the date",
              "help": "Below the time.",
              "type": "toggle",
              "value": true,
              "usual": true
            }
          ]
        }
      ]
    }
  ]
}
```

| Key | Meaning |
| --- | --- |
| `protocol` | 1. A description with another number is refused |
| `problem` | Optional. Shown above every page, for example a mistake in the configuration file |
| `pages` | Shown as tabs |
| `note` | Optional text of a page or group |
| `admin` | The changes of this group need the password of an administrator. The program asks for it, the settings app only says so |
| `id` | Name of the setting. Used once in the description |
| `label`, `help` | Name and explanation. `help` is optional |
| `named` | Optional, for a field or a group. `true` when its `label` or `title` is a name, such as the one of a device. The settings app does not translate it |
| `value` | The value that is set now |
| `usual` | The value without a setting |

`value` and `usual` can be `null` for a choice or font with `unset` and for a file.

### Types

| `type` | Value | Other keys |
| --- | --- | --- |
| `toggle` | `true` or `false` | |
| `text` | Text | |
| `font` | Name of a font family | Optional `fixed`, `true` for fonts with a fixed width only. Optional `sized`, `true` when the size follows the name, as in `"Adwaita Sans 11"`. Optional `unset`, the label for `null` |
| `number` | Number | `min`, `max`, `step`, optional `unit` |
| `choice` | `value` of one option | `options`, a list of `{"value", "label"}` with an optional `picture`, the path of an icon. Optional `unset`, the label for `null` |
| `several` | List of the `value` of the chosen options | `options` |
| `list` | List of the `value` of the chosen options, in the order of the user | `options`. Optional `add`, the label of the button that adds one |
| `colour` | `"#rrggbb"` | |
| `file` | Full path | Optional `endings` such as `["png", "jpg"]`. Optional `picture`, the path of a picture that shows the present file |
| `monitors` | Rows of monitor names, `[["DP-2", "DP-3"], ["DP-1"]]` | `monitors`, a list of `{"name", "label", "width", "height"}`. `label` is optional |
| `action` | None | `button`, the label of the button. It calls `Run` with the `id` |
| `buttons` | None | `buttons`, a list of `{"id", "label", "other", "disabled"}`. A button calls `Run` with its own `id`. `other` is optional: the label that the button has at another time, such as "Disconnect" for "Connect". The button keeps room for both, so that it does not change its width. `disabled` is optional |

A field with an unknown type is shown without a control. New types can be added without a new protocol number.

A choice with more than 12 options is shown as a list that can be searched.

## Changes

An object with the `id` and the new value of each setting that was changed. `null` sets a setting back to its usual value. A setting that is not named stays as it is.

```json
{"date": false, "keyboard": "de", "accent": null}
```

The program checks every value itself. If one is wrong, it should change nothing and return an error.

## Check a program

```
zestshell-settings --check zestlogin
```

This reads the description and reports a missing key, an id that is there twice, or a value that does not fit its type.
