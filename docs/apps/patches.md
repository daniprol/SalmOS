# Change a running app

A patch is Lua code that runs on top of an app while its window is open. The model stays, so you
lose nothing. This is how the agent changes apps, and you can do it by hand too. When you like a change to an
app that came with SalmOS, you can [keep it](#keep-a-change).

## Ask the agent

Open [Water](tutorial.md), press ++ctrl+k++ and write:

> Add a button that takes one glass away

A model answers with a patch like the one below. If you don't like it, press ++ctrl+z++.

## See what changed

When the agent changes an app, thin outlines show for about three seconds which parts are new or different. The title says
the rest, such as `2 new, 1 removed`. They go away earlier when you click or type in the window.

![A window with outlines around two new boxes, a new column of a table, a new chart and a changed line. The title says: 3 new, 1 changed, 1 removed](../images/outlines.png){ width="520" }

- Click the small star behind the title to see them again, or right-click the title and choose **Show what changed**. This time
  they show everything that is different from the original app.
- A short line at the edge of the window means that the change is further up or down.
- **Works differently now** means that everything looks as before, for example because the agent changed what a button does.

This is about the app itself. What the agent writes into your documents and tables has [marks](../agents/marks.md).

## Keep a change

A small star behind the title of a window says that the agent changed this app. Rest the mouse on it to see for how long:
until the window closes, or each time that you open the app.

![Notes with a small star behind its title and a new button Sort A-Z. In the agent box below: Done, and the buttons Show changes, Undo and Keep](../images/keep.png){ width="520" }

- To keep a change, press **Keep** beside **Undo** when the agent is done. Or right-click the title of the
  window later and choose **Keep changes**. From then on, every new window of this app opens with it, also after
  a restart.
- To get the original app back, right-click the title and choose **Remove changes**. What you wrote in the
  window stays.

Both are one step for ++ctrl+z++. **Undo** for the whole request also forgets that you kept its change.

Good to know:

- What you keep is the code and not your data. It stays on this computer, and doesn't go to
  [your other ones](../devices.md) with your settings.
- When the agent changes the app once more, only the next **Keep** makes that permanent.
- After an update of SalmOS, an old change may not fit the app any more. Then the original app opens and says why.
  Remove the change, or ask the agent for a new one.
- An app that the agent made for you is kept in the [app drawer](drawer.md) instead, with everything that was
  changed in it. Changes to the taskbar last anyway, because it never closes. Mail and SalmIRC can't be changed.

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
