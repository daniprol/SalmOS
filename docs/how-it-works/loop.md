# The loop

Everything in SalmOS goes around one loop. If you know the Elm architecture, you know most of it.

<div class="diagram">
--8<-- "docs/diagrams/loop.svg"
</div>

## The four words

**Message.** Something that happened, addressed to one window: who did it (the *actor*), the name of
the message, and a few fields. A click on the button `save` is the message `save` from `human`. When
an agent sends `save`, the app gets the same message from `agent:salmos`.

**Model.** The data of an app. It is plain data, so SalmOS can save it, undo it and show it to an
agent.

**Command.** What an app asks for. `update` never opens a file itself. It returns "write this file",
and hears later how it went. This keeps apps fast, and gives SalmOS one place to check permissions.

**View.** A function from the model to a tree of widgets. It runs again after every change.

## One click, step by step

You write a note called "Groceries" and press **Save**. These are the main events that follow.
The **Events** tab of History shows all of them.

| Who | Message | Why |
| :-- | :-- | :-- |
| `human` | `save` | You pressed the button. `update` returned a command to write the file |
| `system` | `file_written` | The file is written |
| `system` | `files_changed` | Every window that shows files hears that something changed |
| `system` | `dir_listed` | Notes asked for a new list of files, and this is it |

The change to the model and the new file have the same cause, so they are one step in the history.
One ++ctrl+z++ takes both back.

## Messages of the OS

Moving a window, changing the theme and undo are messages too. Their names start with `os.`, and the
[full list](../reference/os-messages.md) is short. This is why an agent can do what you can do with
the mouse.

## What keeps it fast and safe

- A slow command, such as a shell command or a question to a model, runs in the background.
- If two apps keep answering each other, SalmOS stops them after 100 messages. The other windows go on.
- A window can wait for at most 100 timers.
- The desktop is saved after every message. After a crash it comes back as it was.
- Hover, scrolling, the text cursor and open menus are not messages. They belong to each screen.
