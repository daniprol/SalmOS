# Headless commands

`salmos --headless` runs the whole desktop without a window. It reads one command per line, or takes
them from `--run`:

```bash
salmos --headless --run 'open calculator' --run 'click calculator digit:7' --run ascii
```

Each command waits until everything that it caused is done. A script therefore gives the same result
every time.

A program in the terminal may wait for the keyboard, or never end. So the command also ends when such a
program has written nothing for one second, or after five seconds, and says that the program still runs. One that has
not written anything yet always gets the five seconds. Type into it with `write` and `key`, or give it more time with
`wait 60`.

`<window>` is an id such as `notes`. Use `os_bar` for the taskbar and `desktop` for the icons.
`<widget>` is the id of a widget. `tree` shows both.

## Look

| Command | |
| :-- | :-- |
| `tree` | All widgets as an outline, with their ids. Of a feed, the rows that show |
| `hear` | What a [screen reader](../get-started/screen-readers.md) gets: roles, names, and `>` before what has the keyboard |
| `ascii` | The screen, drawn with characters |
| `json` | The whole desktop as JSON |
| `windows` | The open windows, back to front, also the minimized ones |
| `state <window>` | The model of an app |
| `events` | The latest events |
| `screenshot <file.png> [scale]` | A picture of the screen, with `scale` pixels for each pixel of the screen: 2 if you don't say, or 1 with `--size` |

With `--brain stdio` and without `--allow-permit`, the commands are a guest's. Then `screenshot` makes
new files in the workspace only, and `patch` reads its file from there.

## Use

| Command | |
| :-- | :-- |
| `open <app>` | Open an app |
| `click <window> <widget>` | Press a button, link, icon or preview, or choose an [item of a menu](#menus-of-a-right-click) |
| `type <window> <widget> <text>` | Replace the text of an input, or the line in a terminal. In an input, `\n` starts a new line |
| `submit <window> <widget> <text>` | Type into an input or a terminal and press ++enter++ |
| `toggle <window> <widget>` | Switch a checkbox |
| `slide <window> <widget> <value>` | Move a slider, or the line of a split pane that has an `id`, from 0 to 1 |
| `close <window> <widget> <n>` | Close a tab that has a cross. The first is 0 |
| `pick <window> <widget> <n> <series>` | Click a point or a bar of a chart that has an `id`. Without a series it is the first one |
| `pick <window> <widget> <n>` | Choose an entry of a list, table, feed, menu, select, radio or tabs. The first is 0 |
| `pick <window> <widget> <n> <n>...` | Select these rows and no others, in a list or table where several can be selected. `none` selects nothing |
| `double-click <window> <widget> <n>` | Open an entry of a list, table or feed |
| `send <window> <msg_type> [json]` | Send any message, such as `send notes os.close` |
| `theme <id>` | Change the theme |

A button that is not on the screen, or that is disabled, can't be clicked.

### Menus of a right click

`tree` shows what a right click offers, so that nobody has to open a menu to know. `click` chooses an item by
its id, unless it is disabled:

```text
icons
  icon #os.open:notes "Notes" notes [os.unpin:os.open:notes]
window #files "Files" 170,60 560x400 focused
  table #pick 3 rows, 2 selected
  ...
  right_click #pick [cut "Cut" | paste "Paste" disabled]
  right_click [new_folder "New folder"]
```

After `right_click` is the widget that the menu belongs to. Without one, it is for the place beside the widgets. The items
are about the rows that are selected, so select them first:

```text
pick files pick 0 2
click files cut
```

Icons show only the ids that can be chosen now. Their window is `desktop`: `click desktop os.unpin:os.open:notes`.

## The keyboard and the mouse

These do what the keys and the mouse do in the window. So they also reach what is not in the tree: the agent
box, open menus and tips. `screenshot` and `ascii` show it.

| Command | |
| :-- | :-- |
| `key <key>` | Press a key, such as `enter`, `up`, `ctrl+k` or `shift+tab` |
| `hold <key>` | The same, but Ctrl and Alt stay down. `hold alt+tab` shows the window switcher |
| `release` | Let go of them |
| `write <text>` | Type letter by letter, to where the cursor is |
| `mouse <place>` | Move the mouse there |
| `mouse-click <place>` | Move there and click |
| `ctrl-click <place>`, `shift-click <place>` | The same with a key held, to select more rows |
| `mouse-double-click <place>` | Click twice, fast |
| `right-click <place>` | Open the menu for what is there |
| `drag <place> to <place>` | Press at the first place, move, and let go at the second |
| `hold-drag <place> to <place>` | The same without letting go. A screenshot shows what would happen |

| `drop <files> to <place>` | Drop files from outside of the workspace there, as from another program. Put commas between several. The place can also be just a window |
| `hold-files <files> to <place>` | The same without letting go. Prints what would happen, and a screenshot shows it |
| `paste-files <files>` | Paste them where the keyboard is |

A place is one of these:

- `<window> <widget>`: the middle of a widget. `desktop <id>` is an icon.
- `<window> <widget> <n>`: an entry of a list, table, feed, radio or tabs. The first is 0. A list scrolls to it.
- `<window> os.row:<n>`: a `Row` with `gives`, as people drag it to another window. The first in the window is 0.
- `<x> <y>`: two numbers are always a point of the screen.

```text
mouse-click files pick 3
shift-click files pick 5
drag files pick 4 to files pick 0
```

The widgets of the agent box are in the window `desktop`:
`box.ask` (the button in the taskbar), `box.input`, `box.window`, `box.point`, `box.grow`, `box.close`, `box.undo`,
`box.save`, `box.retry`, `box.stop`, `box.ideas` (asks for [suggestions](../agents/overview.md#suggestions)) `box.idea:0` for the first one, and `box.go_on` ([Go on with the rest](../agents/overview.md#go-on-with-the-rest)).

```bash
salmos --headless --brain demo --run 'key ctrl+k' --run 'write make a timer' --run 'key enter' \
  --run 'screenshot timer.png'
```

## The agent

| Command | |
| :-- | :-- |
| `copy <text>` | Copy a text, as in another program. For when [the clipboard is watched](../get-started/models.md#the-clipboard) |
| `ask <window> <request>` | Ask the agent. `desktop` is about all windows |
| `start <window> <request>` | The same, but the next commands don't wait for the agent. So the person can go on working beside it, until `wait` without a number |
| `patch <window> <file.lua>` | [Change a running app](../apps/patches.md) with Lua code |
| `instructions` | What a model has to know to [answer for `--brain stdio`](../agents/programs.md#as-the-model) |
| `permit`, `permit always`, `permit trust`, `deny` | Answer the question on the screen. `always` and `trust` are its other buttons |

## Time

| Command | |
| :-- | :-- |
| `undo`, `redo` | One step in the history of the whole desktop |
| `wait [seconds]` | Wait until all work is done, or that long for timers |

## Scripts

| Command | |
| :-- | :-- |
| `assert <text>` | Fail when `tree` doesn't contain this text |
| `help`, `quit` | |

Lines that start with `#` are comments. When a command failed, the program ends with exit code 1. A test
of an app can be a small file:

```text title="todo-test.txt"
open todo
submit todo draft buy milk
assert buy milk
toggle todo toggle:1
assert 0 of 1 left
```

```bash
salmos --headless --workspace "$(mktemp -d)" --data "$(mktemp -d)/test.db" < todo-test.txt
```

The two temporary folders keep the test away from your own files and history.
