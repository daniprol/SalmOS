# Rules for Lua code

## The `app` table

```lua
app = {
  title = "Notes",
  icon = "notes",
  capabilities = { "fs_read", "fs_write" },
  messages = { "files_changed" },
  remember = { "draft" },
}
```

| Field | |
| :-- | :-- |
| `title` | The name on the desktop. The default is the name of the file |
| `icon` | One of the [icons](widgets.md#content). The default is `file` |
| `capabilities` | The most that the app may ever do: `fs_read`, `fs_write`, `fs_delete`, `shell`, `ask_agent`, `show_mail`, `show_apps`, `desktop` |
| `services` | The tools of [connected services](commands.md#services) that it uses, such as `github.list_issues` |
| `folders` | The only folders of the workspace that it uses, such as `{ "Trips" }`. A file can be there too: `{ "Trips", "todo.txt" }`. Without this field it is all of them |
| `sites` | The [websites](commands.md#data-from-a-website) that it gets data from, such as `{ "api.open-meteo.com" }`. With `"*"`, the [person adds them](commands.md#websites-that-the-person-adds) |
| `messages` | Messages that the app understands but no widget sends, so that agents know about them |
| `fields` | What belongs into those messages, for agents: `{ add = { value = "the text of the task" } }` |
| `views` | The names of [other views](#other-views-of-the-same-data) of the same data, such as `{ "Table", "Board" }` |
| `parts` | What [other windows can show](#parts-for-other-windows) of the app: `{ status = "the name of a Worker" }` |
| `tells` | What the app [tells others](commands.md#telling-others) when it happens, with the fields of each event: `{ failed = { site = "the name of the site" } }` |
| `undo` | `false` for an app whose model says only what the person looks at, such as which file. Then undo is about its files and its code, and leaves the model alone |
| `remember` | The fields of the model that a [new window starts with](#what-an-app-remembers) |

SalmOS holds the app to `folders`: it can't read, list or write anything else, also not through a link. An app with
`folders` can't run shell commands, because a command can reach every folder. Somebody who installs your app agrees to
its `folders` and `sites` once. Then it writes files there and gets data from there without a question each time.

Three messages of the OS come only to apps that list them: `files_changed` when a
[file changed](commands.md#hearing-about-changed-files), `closing` before the
[window closes](commands.md#before-the-window-closes), and `agent_done` with the answer to `cmd.ask`.

The name of the file is the id of the app: `apps/notes.lua` is `notes`.

## The functions

| Function | Gets | Returns |
| :-- | :-- | :-- |
| `init()` | | The first model. Optional |
| `update(m, msg)` | The model and a message | The new model, and a list of commands if needed |
| `view(m, name)` | The model, and the name of a view or part when something else than the main window shows it | A `Window` |

`update` may change `m` and return nothing.

## The model is plain data

It can hold texts, numbers, `true` and `false`, lists, and tables with named fields. It can't hold
functions. SalmOS saves it, undoes it and shows it to agents.

You can add a field to `init` at any time. A window that is open already gets it with its first value.

Don't keep data in global variables. They are not saved, not undone, and no agent sees them.

Helper functions *should* be global. A patch can replace a global function, but it can't reach a
`local` one.

## Other views of the same data

The title of a window with a Lua app has `Open another view` in its menu. It opens a second window on the same live app:
both have one model, and what you do in one is in the other at once. An app can offer its own views by name:

```lua
app = { title = "Trip", views = { "Table", "Board" } }

function view(m, name)
  if name == "Board" then return board(m) end
  return table_of(m)
end
```

- `name` is `nil` in the main window.
- `Ask the agent for a view…` opens a second window and the agent box. The agent changes only that window. It can also give
  it buttons that the app doesn't have.
- Closing the main window closes its views. Undo brings all of them back.
- The apps of SalmOS that are written in Rust have no second view.

### A card in a talk

An app with the view `Card` can be put into the [talk of a workspace](../sharing.md#put-an-app-into-the-talk). Its widgets
are between the messages, and everybody uses them there. `apps/poll.lua` is a small example.

- Keep it small: a few lines and buttons, and inputs with one line.
- `msg.actor` says who did it: `human`, or a guest such as `remote:Marta`.
- Give an input `own = true`. Then everybody types their own text, and the app hears it with ++enter++.

## Parts for other windows

An app can show a part of itself in the windows of others, such as the state of one server beside the notes about it. It says what there is, and what
`show` means, in at most 80 letters. Agents read that:

```lua
app = { title = "Weather", remember = { "unit" }, sites = { "api.open-meteo.com" },
  parts = { today = "the name of a city" } }

function update(m, msg)
  if msg.type == "part" then
    m.city = msg.show
    return m, { cmd.fetch(address_of(m.city)) }
  end
  -- …
end

function view(m, name)
  if name == "today" then return today(m) end
  return everything(m)
end
```

Another window then has [`Part("weather", "weather", "Lisbon")`](widgets.md#partid-app-show).

- The part is your app in a new window that nobody sees: `init`, then what it remembers, and then the message `part` with `msg.part` and `msg.show`. It comes again when
  the other window wants to show something else.
- Make it small. It has about half of a window, with a title of its own, because the window around it adds none.
- `show` can be anything that somebody wrote, so say it in words when you know nothing by that name, and show something useful for `""`.
- It may do what your app may do. The person agreed to that for your app, and not for a window that an agent just made. So until that window is saved, SalmOS asks before the part
  gets something from a website or a service.
- What changes in a part is not remembered, and is no step for Undo.
- Test it with `app:show_part("today", "Lisbon")`, see [tests](builds.md#tests).

Apps in [WebAssembly](webassembly.md) can't offer parts yet.

## What an app remembers

The model of a window is gone when the window closes, and the next one starts with `init`. An app that has to
keep something names those fields of its model:

```lua
app = { title = "Trips", remember = { "trips", "currency" } }
```

SalmOS saves them after every change and puts them into the model of the next window, after `init`. A field that is `nil` is forgotten. The app needs no
capability and no file for that, and nobody is asked. Undo goes for them too.

- Such an app has only one window. Opening it again brings that window to the front.
- It works for apps that are installed or in the [app drawer](drawer.md), and only for the app itself: an app of an agent
  with the same name gets nothing.
- A new version gets the data of the old one, so it has to understand them. Fields that it doesn't name any more stay in
  the file, in case you go back to the old version.
- Only what is in the model counts. A `local` outside of the functions is gone with the window.
- The data are in the folder `memory` of the drawer, one JSON file for each app. They stay when you remove the app, and
  are there again when you undo that.
- Words from elsewhere, such as a web page, stay [marked](../agents/modes.md) as such in the next window.

Use a [file](commands.md) for what you want to use elsewhere, such as an export.

## What is there and what is not

Lua 5.4 with the libraries `string`, `table`, `math` and `utf8`, and two functions of `os`: `os.date` and
`os.time`, in the time zone of the computer. There is no `io`, `require`, `print`, `load`,
`setmetatable` or `coroutine`. Everything that reaches outside is a [command](commands.md).

`tonumber(text:gsub(",", "."))` works here, and is an error in other Lua: `gsub` also returns how often it replaced something, and
`tonumber` takes that for a base.

A window is drawn again only after a message. An app that shows the time sends itself one with
`cmd.schedule`.

One call of `update` or `view` may run for one second or ten million steps, and an app may use 64 MB
of memory.

## Mistakes

SalmOS checks each widget and command, and says what is wrong:

```text
Button "a" needs the field `label`
Button "a" has no field `colour`. Its fields are: active, disabled, ghost, icon, id, kind, label, tip
stopped because it ran too long (is there an endless loop?)
```

If `update` fails, the model stays as it was and the window shows the error, with a **Fix** button that
gives it to the agent. If `view` fails, the window shows the error instead of its content.
