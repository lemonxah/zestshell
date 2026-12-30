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
| `pages` | The pages of the program, see [Pages](#pages) |
| `note` | Optional text of a page or group |
| `admin` | The changes of this group need the password of an administrator. The program asks for it, the settings app only says so |
| `id` | Name of the setting. Used once in the description |
| `label`, `help` | Name and explanation. `help` is optional |
| `named` | Optional, for a field or a group. `true` when its `label` or `title` is a name, such as the one of a device. The settings app does not translate it |
| `value` | The value that is set now |
| `usual` | The value without a setting |
| `when` | Optional, `{"id", "values", "hides"}`. The field can be used while the field `id` has one of these values. A field that cannot be used is shown without a function, or not at all with `hides`. Its change is not sent |
| `at_once` | Optional. `true` applies a change of this field without Apply |
| `spread` | Optional, for a choice. `true` shows the options side by side instead of in a list |
| `second` | Optional, for a choice whose options have a `group`. The group is then chosen first, and `second` is the label of the rest, such as "Refresh rate in Hz" |

`value` and `usual` can be `null` for a choice or font with `unset` and for a file.

### Types

| `type` | Value | Other keys |
| --- | --- | --- |
| `toggle` | `true` or `false` | |
| `text` | Text | |
| `fact` | Text | Shown and not changed. It has a button that copies it |
| `font` | Name of a font family | Optional `fixed`, `true` for fonts with a fixed width only. Optional `sized`, `true` when the size follows the name, as in `"Adwaita Sans 11"`. Optional `unset`, the label for `null` |
| `number` | Number | `min`, `max`, `step`, optional `unit` |
| `choice` | `value` of one option | `options`, a list of `{"value", "label"}` with an optional `picture`, the path of an icon, `sign`, the name of a sign of the settings app, `group`, and `note`, a line that is shown while the option is chosen. Optional `unset`, the label for `null` |
| `several` | List of the `value` of the chosen options | `options`. If all of them have a `sign`, they are shown as tiles |
| `share` | List of the `value` of the options this field has | `options` and `holders`. A holder is `{"value", "label"}`, where `value` is the `id` of a field of the same type. An option belongs to one holder. Taking it here takes it from the other |
| `list` | List of the `value` of the chosen options, in the order of the user | `options`. Optional `add`, the label of the button that adds one |
| `colour` | `"#rrggbb"` | |
| `file` | Full path | Optional `endings` such as `["png", "jpg"]`. Optional `picture`, the path of a picture that shows the present file. `offers`, `true` to show the pictures of other fields to choose from. `round`, `true` to show the picture as a circle |
| `monitors` | Rows of monitor names, `[["DP-2", "DP-3"], ["DP-1"]]` | `monitors`, a list of `{"name", "label", "width", "height"}`, see [Monitors](#monitors). `label` is optional |
| `action` | None | `button`, the label of the button. It calls `Run` with the `id` |
| `buttons` | None | `buttons`, a list of [buttons](#buttons). |
| `form` | None | `inputs`, `buttons`, and optional `sign`, `note`, `about`, `problem` and `on`, see [Forms](#forms) |

A field with an unknown type is shown without a control. New types can be added without a new protocol number.

A choice with more than 12 options is shown as a list that can be searched.

### Buttons

`{"id", "label", "other", "disabled", "opens", "sets", "sends"}`. Only `id` and `label` are required. A button calls `Run` with its own `id`, unless it has one of the last three keys.

| Key | Meaning |
| --- | --- |
| `other` | The label that the button has at another time, such as "Disconnect" for "Connect". The button keeps room for both, so that it does not change its width |
| `opens` | The `id` of an item or a form that is opened |
| `sets` | `{"id", "value"}`. Changes this field. For the monitor that already has the value, `other` is shown behind its name |
| `sends` | In a form only. Sends the inputs |

### Forms

A line that opens and has its own inputs. An input is `{"id", "label", "help", "value", "type", "least", "when"}`. The types are `text`, `secret`, `choice` with `options`, and `file` with `endings`. `least` is the smallest number of letters. The button with `sends` can be pressed when all inputs that can be used are long enough. It calls `Apply` with one change: the `id` of the form and an object with the inputs.

`about` is shown below the name, `note` in the open form, and `problem` is why it did not work the last time. An input of the type `secret` is shown as dots and is not kept by the settings app. It goes over the session bus.

### Pages

| Key | Meaning |
| --- | --- |
| `title`, `note`, `groups` | Name, text and settings |
| `buttons` | Optional. Shown beside the title |
| `items` | Optional. Things with their own settings, such as connections or monitors |
| `picker` | Optional. The `id` of a field of the type `monitors` that chooses the item. Its settings are shown below the monitors, in up to three columns |
| `columns` | Optional. `true` shows the groups in up to three columns below the monitors that are `fixed` |

An item is `{"id", "title", "named", "about", "state", "sign", "on", "adds", "within", "switch", "buttons", "steps", "tabs"}`:

| Key | Meaning |
| --- | --- |
| `about`, `state` | A line for the page of the item, and a short one for the list |
| `on` | It is in use |
| `adds` | It adds something. It is shown at the end of the list |
| `within` | The `id` of an item. This one is reached from there and is not in the list |
| `switch` | The `id` of a field of the type `toggle` that is shown beside the title |
| `steps` | A row of `{"label", "value", "state"}` with the state `good`, `bad` or `unknown` |
| `tabs` | A list of `{"title", "groups"}` |

The pages of `shell` and `system`, and of a program with more than 6 pages, are lines in the list at the left, below the name of the program. Another program has one line, and its pages are tabs.

### Monitors

| Key | Meaning |
| --- | --- |
| `main` of the field | The `id` of a choice with the name of the main monitor |
| `fixed` of the field | `true` when the monitors cannot be moved here |
| `live` of the field | What the monitors show |
| `opens` of a monitor | The `id` of an item, or of a field that is shown while the monitor is chosen |
| `main` of a monitor | `true` when it is the main one while the choice has no value |
| `picture` of a monitor | Path of its own background |

The main monitor is chosen when the page opens.

`live` has `values`, an object with the values below, and `fields`, an object with the `id` of the field that has the value. A field is used before a value, so that a change is seen before it is applied.

| Name | Value |
| --- | --- |
| `picture` | Path of the background of all monitors |
| `way` | `each`: the file field that the monitor opens. `repeat`: on every monitor. `spread`: over all of them. `auto`: depends on the shape |
| `pointer` | List of `ripples`, `gas` and `particles` |
| `falling`, `amount`, `wind` | Effects of zestwall |
| `accent`, `second`, `danger`, `text`, `muted`, `raised`, `border` | Colours |
| `face` | Path of the picture of the user |

`tip` is a line below the monitors. `card` draws a lock screen on the main monitor: `{"clock", "date", "name", "ask", "views", "button"}`. `views` is a list of `{"value", "label", "words", "signs"}` to choose from, where `words` is shown at the bottom left and `signs` at the bottom right.

Of a GIF or video the first picture is shown.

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
