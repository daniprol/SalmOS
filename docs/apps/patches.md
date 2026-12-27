# Change a running app

A patch is Lua code that runs on top of an app while its window is open. The model stays, so you
lose nothing. This is how the agent changes apps, and you can do it by hand too.

## Ask the agent

Open [Water](tutorial.md), press ++ctrl+k++ and write:

> Add a button that takes one glass away

A model answers with a patch like the one below. If you don't like it, press ++ctrl+z++.

## Write it yourself

Save this as `oops.lua`, anywhere outside `apps`:

```lua
local old_view, old_update = view, update

function view(m, default)
  local window = old_view(m, default)
  table.insert(window.children, Button { id = "undrink", label = "Oops, one less" })
  return window
end

function update(m, msg)
  if msg.type == "undrink" then
    m.glasses = math.max(0, m.glasses - 1)
    return m, { cmd.write_file("water.txt", m.glasses) }
  end
  return old_update(m, msg)
end
```

Close SalmOS and apply the patch to the open window from the command line:

```bash
cargo run -- --headless --run 'patch water oops.lua'
```

Start the desktop again. The button is there, and **History** has a new step.

## How to write a good patch

- Keep the old function in a local variable and call it. Then everything that you don't change goes
  on working, also earlier patches.
- Always write `view(m, default)` and pass both values on. The built-in apps need `default`, and a
  Lua app gets the name of [the view](rules.md#other-views-of-the-same-data) there.
- Pass every message that you don't know to the old `update`.
- A new field in the model needs a default, because the model is older than your patch: `m.cups or 0`.
  The other way is to patch `init`. New fields that it returns are added to the model.

If the patch has an error, or its first `view` fails, the app stays as it was.

## What a patch can't do

It can't add capabilities. It can't create the permission question. And it costs the app some trust:
your click in a patched window no longer counts as your consent. Press **Oops, one less**, and SalmOS
asks before it overwrites `water.txt`. [Permissions](../how-it-works/permissions.md) explains why.

## The built-in apps

Files, Viewer, Browser, Terminal, Scheduled, Activity, History, Settings and the taskbar are written in
Rust, and patches work on them too. There are two differences: the model is read-only, and `update` returns only a list of commands.
Return `nil` to let the app handle the message itself.

```lua
local old_view, old_update = view, update

function view(m, default)
  local window = old_view(m, default)
  table.insert(window.children, Button { id = "count", label = "Count files" })
  return window
end

function update(m, msg)
  if msg.type == "count" then return { cmd.shell("ls | wc -l") } end
  return old_update(m, msg)
end
```

A message that no widget sends, such as the `tick` of a clock, needs a name in the patch:
`app.messages = { "tick" }`.

The capabilities still hold. Files has no `shell`, so this patch works in Terminal and not in Files.
