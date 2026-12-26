# Your first app

You will build Water, which counts the glasses of water you drink. It is one Lua file. Each step adds
one idea.

![The finished app: a heading, a progress bar and four buttons](../images/water.png){ width="420" }

## 1. A window

Save this as `apps/water.lua`:

```lua
app = { title = "Water", icon = "info" }

function init()
  return { glasses = 0 }
end

function update(m, msg)
  return m
end

function view(m)
  return Window("Water", {
    w = 340,
    Text(m.glasses .. " glasses today", "heading"),
  })
end
```

!!! note "Where that folder is"
    In the repository it is `apps`. For an installed SalmOS it is `~/.local/share/salmos/apps`, or
    `%LOCALAPPDATA%\SalmOS\apps` on Windows. Make it if it is not there.

Every app has these parts:

- `app` says how the app appears on the desktop.
- `init` returns the first model, the data of the app.
- `update` gets the model and a message, and returns the new model.
- `view` gets the model and returns the window.

The window is 340 pixels wide. Without an `h` it is as high as what is in it.

Start SalmOS. Water has an icon on the desktop now. Its name in the system is the name of the file,
`water`.

!!! tip "While you are working on an app"
    SalmOS reads the folder `apps` when it starts, so restart it after a change. A window that was
    open keeps its old model. Close it and open it again to begin with a fresh `init`.

    If the file has a mistake, the terminal says what is wrong and in which line.

## 2. A button

Replace `update` and `view`:

```lua
function update(m, msg)
  if msg.type == "drink" then
    m.glasses = m.glasses + 1
  end
  return m
end

function view(m)
  return Window("Water", {
    w = 340,
    Text(m.glasses .. " glasses today", "heading"),
    Button { id = "drink", label = "Drink a glass", kind = "primary" },
  })
end
```

The `id` of the button is the name of the message that it sends. That is the only connection between
the two functions. Nobody else has to know about the button: undo already works, and an agent can
already press it.

## 3. More buttons, one message

Now the goal. Three buttons could send three messages, but there is a shorter way. A button with the
id `goal:8` sends the message `goal`, with the text `"8"` in `msg.arg`.

```lua
function init()
  return { glasses = 0, goal = 8 }
end

function update(m, msg)
  if msg.type == "drink" then
    m.glasses = m.glasses + 1
  elseif msg.type == "goal" then
    m.goal = tonumber(msg.arg)
  end
  return m
end

function view(m)
  return Window("Water", {
    w = 340,
    Text(m.glasses .. " of " .. m.goal .. " glasses", "heading"),
    Progress { value = m.glasses, max = m.goal },
    m.glasses >= m.goal and Text("Goal reached!", "dim"),
    Row {
      Button { id = "drink", label = "Drink a glass", kind = "primary" },
      goal_buttons(m),
    },
  })
end

function goal_buttons(m)
  local buttons = {}
  for i, goal in ipairs { 6, 8, 10 } do
    buttons[i] = Button { id = "goal:" .. goal, label = goal, disabled = goal == m.goal }
  end
  return buttons
end
```

Three things to notice:

- `m.glasses >= m.goal and Text(...)` is `false` while the goal is not reached, and `false` children
  are skipped.
- A list of widgets counts as its members, so `goal_buttons` can return one.
- `goal_buttons` is a global function. That way a patch can replace it later.

## 4. Keep the number in a file

An app never opens a file. It returns a command, and the answer arrives as a message. First the app
has to say what it needs:

```lua
app = {
  title = "Water",
  icon = "info",
  capabilities = { "fs_read", "fs_write" },
  messages = { "files_changed" },
}
```

Then `update` returns commands next to the model:

```lua
function update(m, msg)
  if msg.type == "drink" then
    m.glasses = m.glasses + 1
    return m, { cmd.write_file("water.txt", m.glasses) }
  elseif msg.type == "goal" then
    m.goal = tonumber(msg.arg)

  elseif msg.type == "files_changed" then
    return m, { cmd.list_dir(".") }
  elseif msg.type == "dir_listed" then
    for _, entry in ipairs(msg.entries) do
      if entry.name == "water.txt" then return m, { cmd.read_file("water.txt") } end
    end
  elseif msg.type == "file_read" then
    m.glasses = tonumber(msg.content) or 0
  end
  return m
end
```

| Command | Answer |
| :-- | :-- |
| `cmd.write_file(path, content)` | `file_written` |
| `cmd.list_dir(path)` | `dir_listed`, with `msg.entries` |
| `cmd.read_file(path)` | `file_read`, with `msg.content` |

`files_changed` is special. An app that lists it in `app.messages` gets it when it opens, and
whenever somebody changes a file. Edit `workspace/water.txt` in Notes, and Water shows the new number
at once. The app looks at the folder first because reading a file that doesn't exist is an error.

## 5. Try it without the mouse

The same app works as text, which is handy for tests. The two temporary folders keep your real desktop
and your real `water.txt` out of it:

```bash
cargo run -- --headless --workspace "$(mktemp -d)" --data "$(mktemp -d)/water.db" \
  --run 'open water' --run 'click water drink' --run 'state water'
```

```text
opened water
ok
{
  "glasses": 1,
  "goal": 8
}
```

## Where to go next

- [Change the app while it is running](patches.md), by hand or with the agent.
- Look at `apps/todo.lua` for a list with checkboxes and `apps/notes.lua` for a larger app.
- Read about all [widgets](widgets.md) and all [commands](commands.md).
