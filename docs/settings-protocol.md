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
| `Ask(s) → s` | Answer a question, both as JSON. Optional, see [Questions](#questions) |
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
| `problem` | Optional. Shown above every page of the program, for example a mistake in the configuration file. That of the program with the section is above every page of the section |
| `pages` | The pages of the program, see [Pages](#pages) |
| `note` | Optional text of a page or group |
| `admin` | The changes of this group need the password of an administrator. The program asks for it, the settings app only says so |
| `id` | Name of the setting. Used once in the description |
| `label`, `help` | Name and explanation. `help` is optional |
| `named` | Optional, for a field or a group. `true` when its `label` or `title` is a name, such as the one of a device. The settings app does not translate it |
| `value` | The value that is set now |
| `usual` | The value without a setting |
| `when` | Optional, `{"id", "values", "hides"}`. The field can be used while the field `id` has one of these values. A field that cannot be used is shown without a function, or not at all with `hides`. Its change is not sent |
| `hint` | Optional, for a text and for an input. Shown in it while it is empty |
| `keys` | Optional, for a text and for an input. `true` when it is a shortcut. The control then has the button Record, see [Questions](#questions) |
| `tall` | Optional, for a text and for an input. `true` shows several lines, in a font with fixed width |
| `at_once` | Optional. `true` applies a change of this field without Apply |
| `spread` | Optional, for a choice. `true` shows the options side by side instead of in a list |
| `drawn` | Optional, for a choice and for the type `windows`. `true` when the program draws the pictures itself, see [Drawn pictures](#drawn-pictures) |
| `free` | Optional, for a choice whose values are numbers. `{"min", "max", "times", "unit"}`. An input beside the options takes any other number from `min` to `max`. The input shows the value multiplied by `times`, which is 1 without it, and then `unit`. With `times` 100 and `unit` "%", the value `"1.3"` is shown as 130% |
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
| `choice` | `value` of one option | `options`, a list of `{"value", "label"}` with an optional `picture`, the path of an icon, `sign`, the name of a sign of the settings app, `group`, `note`, a line that is shown while the option is chosen, `hidden`, `true` for an option that is not shown, such as the present value of a choice with `free`, and `drawing`, see [Layouts](#layouts). Optional `unset`, the label for `null` |
| `several` | List of the `value` of the chosen options | `options`. If all of them have a `sign`, they are shown as tiles |
| `share` | List of the `value` of the options this field has | `options` and `holders`. A holder is `{"value", "label"}`, where `value` is the `id` of a field of the same type. An option belongs to one holder. Taking it here takes it from the other |
| `list` | List of the `value` of the chosen options, in the order of the user | `options`. Optional `add`, the label of the button that adds one. A change is applied without Apply |
| `colour` | `"#rrggbb"` | |
| `file` | Full path | Optional `endings` such as `["png", "jpg"]`. Optional `picture`, the path of a picture that shows the present file. `offers`, `true` to show the pictures of other fields to choose from. `round`, `true` to show the picture as a circle. `chooser`, an `id` that `Run` is called with instead of opening the file browser. The program then lets the user choose, and tells the new value with `Changed` |
| `monitors` | Rows of monitor names, `[["DP-2", "DP-3"], ["DP-1"]]` | `monitors`, a list of `{"name", "label", "width", "height"}`, see [Monitors](#monitors). `label` is optional |
| `windows` | None | `live`, see [Windows](#windows). It is a preview of windows and panels and has no value |
| `action` | None | `button`, the label of the button. It calls `Run` with the `id` |
| `buttons` | None | `buttons`, a list of [buttons](#buttons). |
| `form` | None | `inputs`, `buttons`, and optional `sign`, `note`, `about`, `problem` and `on`, see [Forms](#forms) |

A field with an unknown type is shown without a control. New types can be added without a new protocol number.

A choice with more than 12 options is shown as a list that can be searched.

### Buttons

`{"id", "label", "other", "disabled", "opens", "sets", "sends", "closes", "undoes"}`. Only `id` and `label` are required. A button calls `Run` with its own `id`, unless it has `opens`, `sets` or `sends`.

| Key | Meaning |
| --- | --- |
| `other` | The label that the button has at another time, such as "Disconnect" for "Connect". The button keeps room for both, so that it does not change its width |
| `opens` | The `id` of an item, a form or a field that is opened. A field can be on another page of the program |
| `sets` | `{"id", "value"}`. Changes this field. For the monitor that already has the value, `other` is shown behind its name |
| `sends` | In a form only. Sends the inputs |
| `closes` | With `sends`. The form is closed when the inputs are saved. If they are refused, it stays open and shows the error |
| `undoes` | Among the buttons of a page. It takes back the last thing that was added, changed or removed on the page. A page has one button Undo, also when several programs have one there. It takes back the last step, whether the program or the settings app made it. The button is `disabled` while there is nothing to take back |

### Forms

A line that opens and has its own inputs. An input is `{"id", "label", "help", "value", "type", "least", "when", "hint", "keys"}`. The types are `text`, `secret`, `choice` with `options`, and `file` with `endings`. `least` is the smallest number of letters. The button with `sends` can be pressed when all inputs that can be used are long enough. It calls `Apply` with one change: the `id` of the form and an object with the inputs.

`about` is shown below the name, `note` in the open form, and `problem` is why it did not work the last time. An input of the type `secret` is shown as dots and is not kept by the settings app. It goes over the session bus.

A list of words, such as folders or keys, is a group with one form that adds an entry and one form for each entry, with the buttons Save and Remove. `Words` in the crate makes the group and reads what the forms send.

### Pages

| Key | Meaning |
| --- | --- |
| `title`, `note`, `groups` | Name, text and settings |
| `buttons` | Optional. Shown beside the title |
| `first` | Optional. `true` puts this page before the others of its program, which are sorted |
| `under` | Optional. The name of an entry. Pages with the same `under` are one entry in the list at the left and its tabs |
| `last` | Optional. `true` puts the groups of this page behind those of other programs, see below |
| `problem` | Optional. A mistake that is shown above this page only |
| `items` | Optional. Things with their own settings, such as connections or monitors |
| `picker` | Optional. The `id` of a field of the type `monitors` that chooses the item. Its settings are shown below the monitors, in up to three columns |
| `columns` | Optional. Used by versions up to 0.1.7, which showed the groups in columns only with `true`. Now every page has its groups in up to three columns, below monitors that are `fixed` and `windows` |
| `bars` | Optional. The page is a table of the bars of the screens, see [Bars](#bars) |
| `strip` | Optional. The page is an editor for a bar, see [Strip](#strip) |
| `own` | Optional. The items of the page are commands that the user made, see [Own parts](#own-parts) |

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

The pages are sorted by their title in the language of the user, and those with `first` come before them in the order of the description. The tabs of `under` are in the order in which the programs give them. The programs that are not part of the system are sorted by their name.

With `within`, the pages of several programs are in one section. Pages with the same title are joined to one page: the groups of the program with the section come first, then those of the others, and those with `last` at the end. A page with `items`, `picker`, `bars`, `strip` or `own` is not joined. An `id` has to be used once in a program only. The settings app adds the bus name to the `id` of a program in the section of another one.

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

The group with the pictures of `fixed` monitors is shown directly below them, before the other groups. It is the first group with a field that a monitor `opens`, or with the field that has the `picture` of all monitors.

`live` has `values`, an object with the values below, and `fields`, an object with the `id` of the field that has the value. A field is used before a value, so that a change is seen before it is applied.

| Name | Value |
| --- | --- |
| `picture` | Path of the background of all monitors |
| `way` | `each`: the file field that the monitor opens. `repeat`: on every monitor. `spread`: over all of them. `auto`: depends on the shape |
| `pointer` | List of `ripples`, `gas` and `particles` |
| `falling`, `amount`, `wind` | Effects of zestwall |
| `accent`, `second`, `danger`, `text`, `muted`, `raised`, `border`, `background` | Colours |
| `layout` | A choice whose options have a `drawing` |
| `panels` | `solid` draws the panes of a layout without the background behind them |
| `face` | Path of the picture of the user |

With `count` and `order` in `fields`, the `id` of a number and of a list of monitor names, `fixed` monitors show which workspaces they get. The number is shared evenly in the order of the list, and the first ones get the rest. While it is 0, `own` in `values` has the numbers, `{"DP-1": [1, 2]}`.

`tip` is a line below the monitors. `card` draws a lock screen on the main monitor: `{"clock", "date", "name", "ask", "views", "button"}`. `views` is a list of `{"value", "label", "words", "signs"}` to choose from, where `words` is shown at the bottom left and `signs` at the bottom right.

Of a GIF or video the first picture is shown.

### Layouts

A choice whose options have a `drawing` is shown as cards, in up to three columns. Each card is a picture of the main monitor with its background. `layout` in `live.fields` of a field of the type `monitors` has the `id` of the choice, and the main monitor there shows the chosen one.

`drawing` is an object. Its keys are the values of `views` in `card`, and its values are lists of pieces:

```json
{"kind": "clock", "x": 0.04, "y": 0.06, "width": 0.3, "height": 0.12, "align": "left", "lines": 1}
```

| Key | Meaning |
| --- | --- |
| `kind` | `pane`, `clock`, `date`, `face`, `name`, `field`, `note`, `users`, `status`, `session`, `tools` or `text`. Another kind is not drawn |
| `x`, `y`, `width`, `height` | Place, as parts of the width and the height of the monitor |
| `align` | `left`, `centre` or `right`. `centre` without it |
| `radius` | Optional. Radius of the corners, as a part of the height of the monitor |
| `opacity` | Optional, for a pane. 0 to 1 |
| `lines` | Optional. `2` shows the hours above the minutes |
| `text` | Optional. The words of a piece of the kind `text` or `note` |

The pieces are drawn in their order. The words of the other kinds come from `card`. The clock, the date and the texts that are not on a pane have the colour `text` or `background`, whichever differs more from the picture behind them.

### Bars

A table with one column for each screen, for the bars of a shell. The fields it names are on the same page.

| Key | Meaning |
| --- | --- |
| `on` | The `id` of a field of the type `several` with the screens that have a bar. An empty list means all of them |
| `main` | The `id` of the choice with the main screen |
| `edge` | Optional. The `id` of the choice with the edge of the bar |
| `lists` | The three lists of parts, for the preview |
| `live` | The background, as for monitors |
| `screens` | A list of monitors with the keys below |

| Key of a screen | Meaning |
| --- | --- |
| `x`, `y` | Its place on the desk |
| `place` | Optional. Words for the place, such as "left" |
| `away` | `true` when it is in the file but not connected |
| `parts` | The `id` of a field of the type `several` with the parts that it shows |
| `same` | The `id` of a choice with the screen that it copies |

### Strip

A preview of a bar at its real size, and the lists of its parts, which are moved with the pointer or the keyboard. The groups before the one with the lists are between the preview and the parts, the others are below the parts.

| Key | Meaning |
| --- | --- |
| `edge`, `style` | The `id` of a choice. The edges are `top`, `bottom`, `left` and `right`, the styles `islands`, `solid`, `groups` and `parts` |
| `high`, `wide`, `text`, `opacity` | The `id` of a number: height, width at the left and right edge, size of the text, opacity |
| `lists` | The `id` of three fields of the type `list` with the same options |
| `samples` | Optional. An object with the value of a part and what the preview shows for it |
| `makes` | Optional. A button behind the parts that are not in use |
| `look` | Optional. The `id` of the fields with the look of the bar: the colours `colour`, `second`, `text` and `line`, and the numbers `border`, `corners` and `glow` |

A sample is `{"signs", "text", "short", "pictures", "dots", "alone", "first"}`. `signs` are icons, `text` and `short` the words in a wide and in a narrow bar, `pictures` the `id` of a list whose pictures are shown, and `dots` a number of workspaces. In the style `islands`, `alone` gives the part its own surface and `first` starts a new one.

### Own parts

The items are commands that are shown in a bar. An item with the `id` `X` has a field for each of these: `X.place`, `X.run`, `X.when`, `X.every`, `X.name`, `X.battery`, `X.copy`, `X.remove`, `X.icon`, `X.icons`, `X.text`, `X.tip`, `X.longest`, `X.click`, `X.right-click`, `X.middle-click`, `X.wheel-up` and `X.wheel-down`. The page is not valid without one of them. `own` is `{"undo"}`, where `undo` is an optional button for the last part that was added, copied or removed.

The page asks the program for the output of the commands, see [Questions](#questions). The item with `adds` has the forms for a new part.

### Windows

A window with focus, one without focus, a bar and a panel, drawn with the settings of zestwm. `live` has `values`, `fields` and `tip` as for monitors. The names are:

| Name | Value |
| --- | --- |
| `picture` | Path of the background |
| `windows.rounding`, `windows.border` | Numbers in pixels |
| `windows.active`, `windows.inactive` | Colours of the border |
| `windows.opacity`, `windows.inactive-opacity` | 0 to 100 |
| `gradient.enabled`, `gradient.middle`, `gradient.end`, `gradient.angle` | Border of the window with focus |
| `shadow.enabled`, `shadow.range`, `shadow.falloff`, `shadow.opacity`, `shadow.colour` | Shadow of every window |
| `glow.enabled`, `glow.range`, `glow.falloff`, `glow.opacity`, `glow.colour` | Glow of the window with focus |
| `blur.windows`, `blur.panels`, `blur.size`, `blur.passes`, `blur.vibrancy`, `blur.noise` | Blur |

The window with focus is drawn with 72 % of its opacity, so that the blur behind it is seen. The picture is drawn again only when a value changes.

With `drawn`, the program draws the picture and `live` has no `values` and `fields`.

`switches` in `live` is an optional list of `id`. Each has to be a field of the type `toggle`, on any page of the program. They are shown as switches below the preview and change these fields.

### Drawn pictures

A field with `drawn` gets its pictures from the program. For the type `windows` this is the preview. For a choice it is a card for each option, in up to four columns, with the label and the `note` of the option below the picture. The options of a `group` are together, below its name. A choice with `unset` or `second` has no cards.

The settings app asks for a picture with the question `draw`, see [Questions](#questions). It asks when the picture is on the screen, and again when its size, the scale of the screen, a change or the description is new. The last picture stays until the new one is there.

## Changes

An object with the `id` and the new value of each setting that was changed. `null` sets a setting back to its usual value. A setting that is not named stays as it is.

```json
{"date": false, "keyboard": "de", "accent": null}
```

The program checks every value itself. If one is wrong, it should change nothing and return an error.

## Questions

The settings app calls `Ask` on a page with `own`, for fields with `drawn`, and for the button Record of a text with `keys`. A program without them does not need it.

| Question | Answer |
| --- | --- |
| `{"say": "NAME"}` | What the command of the part printed last, or `null` |
| `{"try": {"run": "COMMAND", "stays": false}}` | Runs the command once and answers with what it printed. With `stays`, the first line is enough. It is stopped after 10 seconds |

An answer to these two is `{"raw", "code", "failed"}`: the text, the exit code and whether it failed.

`record` waits for a shortcut:

| Question | Answer |
| --- | --- |
| `{"record": "start"}` | `{"keys": "Super+E"}` when the keys were pressed. They have no other effect while the program waits. `{"keys": null}` after Escape, after `stop` and when no key is pressed for 15 seconds |
| `{"record": "stop"}` | `null`. The program does not wait any longer |

`draw` asks for a picture:

```json
{"draw": {"id": "theme.name", "option": "flat", "width": 320, "height": 180, "scale": 1.5, "changes": {"glow.enabled": true}, "titles": ["Files", "Terminal"]}}
```

| Key | Meaning |
| --- | --- |
| `id` | The field |
| `option` | The `value` of the option that is drawn. It is left out for a preview |
| `width`, `height`, `scale` | Size on the screen, and pixels for each of its units. The picture has `width` × `scale` pixels |
| `changes` | The changes that are not applied yet. The program draws with them and does not keep them |
| `titles` | Words for the windows, in the language of the user |

The answer is `{"picture", "values", "usual", "problem"}`:

| Key | Meaning |
| --- | --- |
| `picture` | Full path of the picture. Another picture needs another path, because the settings app keeps the ones it knows |
| `values` | Optional. The values of the `switches` with these changes, but without a change of the switch itself. Other fields that depend on the changes can be in it too, such as those that a theme sets. A field without a change of its own shows this value. For a choice with cards, the values of the card of the chosen option are used |
| `usual` | Optional. The new `usual` of fields that depend on the changes. Reset goes back to it |
| `problem` | Optional. A mistake, such as one in the file of a theme. It is shown on the card in place of the note |

An error of `Ask` is shown in the same place.

## Check a program

```
zestshell-settings --check zestlogin
```

This reads the description and reports a missing key, an id that is there twice, or a value that does not fit its type.
