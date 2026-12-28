# Inside: history and memory

*For people who read or change the code. [History and undo](../how-it-works/history.md) has the same from the outside.*

## Where it is

| File | What it does |
| :-- | :-- |
| `os-core/src/history.rs` | `Change` and `ChangeKind`: what one step can be |
| `os-engine/src/history.rs` | The line of changes, with a position |
| `os-engine/src/history/travel.rs` | Moves the desktop along the line |
| `os-engine/src/history/revert.rs` | What can be taken back while later changes stay |
| `os-engine/src/effects/copies.rs` | Copies of the files that a shell command changes |
| `os-engine/src/effects/workspace.rs` | The files of the person, and the bin |
| `os-engine/src/effects/workspace/paths.rs` | How a path becomes a full path, so that nothing leaves the folder |
| `os-engine/src/desktop/session.rs` | Saves the desktop and brings it back |
| `os-adapters/src/store_sqlite.rs` | The database. `os-core/src/memory_store.rs` is the same in memory, for tests |

## State, not events

SalmOS writes every event down, but doesn't rebuild anything from them. They are there to be read: by people, by the app History, in tests.

What counts is the state. After each message the session is saved: the windows, the model of each app, its patches. And each change in the
history holds *both sides*, so it works in either direction without running any code. This matters here, because the code of an app can
be another one tomorrow.

## What a step is

**Work can be undone.** Each change to an app's model or code, each file write, each delete and each closed window is one entry in the
history. So is what an agent arranges: new windows, their places and the theme (`desktop/arranging.rs`). A person's own arranging is not,
because they press undo to get their work back. But keeping the changes to an app is one (`ChangesKept`), because it changes what the app is.

- **What has the same cause is one step.** A click that changes the app and writes a file is undone at once. So is typing without a pause of 1.5
  seconds.
- **A timer right after a change of its window belongs to that change**, so an app that saves by itself adds no steps.
- **System apps such as Files and Settings record only changes to their code**, so that looking around is never a step to undo. The next start still
  brings back the open folder and the lines of the terminal.
- **Files that belong together are one command each and one step.** What a person copied is in `Runtime.copied_files`, only in memory.
- **Icons are settings.** `desktop/icons.rs` keeps their order in `Settings.icons`, by the id of the message that a click sends. They are not in the
  history.
- **A trial leaves nothing**, neither in the history nor in the session.

## Undo and other people's work

- **Only the person ends the undone future.** After an undo, timers, agents and guests change nothing that would be in the history, until the
  person goes forward again or does something new. A guest may end it when all the undone steps are their own.
- **Undo never destroys later work of somebody else.** To take back one run while others went on, the history gets new changes of the kind
  `Reverted`, which the person can undo like any other. `history/revert.rs` decides what is in the way, and `harness/undo.rs` names it for the
  person.
- **A file that another program changed is left alone**, and the person hears of it.
- **An agent can't use undo or redo.** It could undo somebody's work and then change something, and nobody could redo it.

## Files

- A write goes into a second file first, which then takes the place of the old one (`effects/safe_write.rs`). Nobody ever sees half of it.
- **The bin is what undo keeps.** A deleted file moves to the trash next to the workspace, and the app Bin shows that folder
  (`effects/workspace/bin.rs`). What undo keeps there for itself is not shown. Only the person can empty it.
- **A shell command that the person did not write gets copies first.** Nobody knows what a command will do. So `effects/copies.rs` copies the
  files of the workspace, and keeps those that turn out to be different. There are limits for size and number, and a step says which files it can't
  bring back. What the person's own commands did is not in the history.
- The trash is outside of the workspace, so that no confined command can reach it or put a link in the place of a copy.

## The database

One SQLite file. JSON is stored as text, so that any SQLite program can show it.

| Table | What is in it | How much |
| :-- | :-- | :-- |
| `events` | The event bus | The latest 2,000, or a few more |
| `changes` | The history | About 1,000 |
| `agent_steps`, `agent_runs` | What agents did, and the journal of each step | The last 40 requests |
| `timers` | What windows and tasks wait for | |
| `llm_calls` | What each question to a model cost | |
| `settings` | Small values with a name, such as the session, the theme, the changes to apps that the person keeps and the people that they know | |

- `store_sqlite/schema.rs` has a version number. An older file gets the new tables, and a file from a newer SalmOS is refused, with a sentence that says so.
- A lock file beside it keeps a second SalmOS away.
- Mail has a file of its own, and so do the keys of the person's devices. See [Mail](outside.md#mail) and
  [Other computers](together.md#computers-of-the-same-person).
- The folders for apps, themes and data must not be in the workspace. SalmOS refuses to start then, because an agent could otherwise put an app where
  people trust it.

## After a crash

A crash in one app stays in that app: see [Apps](apps.md). The rest of this part is about the whole program.

The next start reads the session and goes on. An app that can't start any more gets a stand-in that holds its data. A run of an agent that was at work is marked as
interrupted, and nothing of it runs a second time.
