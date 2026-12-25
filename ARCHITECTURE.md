# SalmOS architecture

SalmOS is a desktop where every window is live data. An app is a model, an `update` and a `view`
that returns a tree of widgets. People see the tree drawn in a theme. AI agents read the same tree
and send the same messages.

## Four crates, one direction

```text
os-bin ──► os-engine ──► os-core
   └─────► os-adapters ──► os-core
```

| Crate | Job | May depend on |
| :-- | :-- | :-- |
| `os-core` | The contracts: widgets, messages, commands, themes, five traits | serde only |
| `os-engine` | The brain: Elm loop, Lua, permissions, undo, agent harness, built-in apps | `os-core`, mlua |
| `os-adapters` | The plumbing: layout and drawing, SQLite, WebSockets, LLM clients | `os-core` |
| `os-bin` | The wiring: the `salmos` program and its flags | everything |

`os-engine` and `os-adapters` never depend on each other. The five traits are `App`, `Renderer`,
`EventStore`, `Transport` and `Brain`. Everything else is plain structs and functions.

## One loop

```text
person, agent, remote viewer, timer
        │ Message { actor, window_id, msg_type, payload }
        ▼
    event bus ──► app.update(msg) ──► Vec<Command> ──► permission gate ──► effect
        ▲                │                                                   │
        │                ▼                                                   │
        │         undo history                                               │
        └──────────────────── result, as another Message ◄───────────────────┘

    app.view() ──► OS adds hints, errors and the magic bar ──► Desktop ──► screen, text, network
```

1. Everything that happens is a `Message` on the event bus, including moving a window (`os.move`).
2. `update` is fast and never does slow work. It returns `Command`s.
3. Commands pass the permission gate, then run. Slow ones run on a background thread.
4. Results come back as messages, so there is only one way in.

## Rules

- **Permissions follow the cause.** A command has the actor of the message that caused it. An app
  can do only what its capabilities list, and a Lua patch can't add to that list.
- **Agents ask first.** Deleting files always asks a person. Shell commands ask unless a person
  typed them into an app whose code was not patched. Only `Actor::Human` can answer.
- **Everything can be undone.** Each change to an app's model or code, each file write and each
  delete is one entry in the history. System apps such as Files and Settings record only changes
  to their code, so that looking around is never a step to undo.
- **View state stays local.** Hover, focus, scroll, caret and open menus belong to the renderer.
  They are not in the tree and never go over the network.
- **No LLM call in the loop.** The brain runs on a background thread.
- **Files stay short**, about 150 to 300 lines, with one subject each.

## Checks

```bash
prek run --all-files                               # format and lint
cargo test --workspace --no-default-features       # everything, no display needed
cargo run                                          # the desktop
```
