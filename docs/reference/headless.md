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
| `ascii` | The screen, drawn with characters |
| `json` | The whole desktop as JSON |
| `windows` | The open windows, back to front, also the minimized ones |
| `state <window>` | The model of an app |
| `events` | The latest events |
| `screenshot <file.png> [scale]` | A picture of the screen |

With `--brain stdio` and without `--allow-permit`, the commands are a guest's. Then `screenshot` makes
new files in the workspace only, and `patch` reads its file from there.

## Use

| Command | |
| :-- | :-- |
| `open <app>` | Open an app |
| `click <window> <widget>` | Press a button, link, icon or preview |
| `type <window> <widget> <text>` | Replace the text of an input, or the line in a terminal. In an input, `\n` starts a new line |
| `submit <window> <widget> <text>` | Type into an input or a terminal and press ++enter++ |
| `toggle <window> <widget>` | Switch a checkbox |
| `slide <window> <widget> <value>` | Move a slider |
| `pick <window> <widget> <n>` | Choose an entry of a list, table, feed, menu, select, radio or tabs. The first is 0 |
| `double-click <window> <widget> <n>` | Open an entry of a list, table or feed |
| `send <window> <msg_type> [json]` | Send any message, such as `send notes os.close` |
| `theme <id>` | Change the theme |

A button that is not on the screen, or that is disabled, can't be clicked.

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

A place is `<window> <widget>` or `<x> <y>`. The widgets of the agent box are in the window `desktop`:
`box.ask` (the button in the taskbar), `box.input`, `box.window`, `box.point`, `box.grow`, `box.close`, `box.undo`,
`box.save`, `box.retry` and `box.stop`.

```bash
salmos --headless --brain demo --run 'key ctrl+k' --run 'write make a timer' --run 'key enter' \
  --run 'screenshot timer.png'
```

## The agent

| Command | |
| :-- | :-- |
| `copy <text>` | Copy a text, as in another program. For when [the clipboard is watched](../get-started/models.md#the-clipboard) |
| `ask <window> <request>` | Ask the agent. `desktop` is about all windows |
| `patch <window> <file.lua>` | [Change a running app](../apps/patches.md) with Lua code |
| `instructions` | What a model has to know to [answer for `--brain stdio`](../agents/programs.md#as-the-model) |
| `permit`, `permit always`, `permit trust`, `deny` | Answer the question on the screen. `always` and `trust` are its other buttons |

## Time

| Command | |
| :-- | :-- |
| `undo`, `redo` | One step in the history of the whole desktop |
| `wait [seconds]` | Wait until all work is done, or that long for timers and suggestions |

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
