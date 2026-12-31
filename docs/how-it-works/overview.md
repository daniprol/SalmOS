# The big picture

*Fifteen minutes. For people who want to know what it is made of, without reading the code. It describes version 0.9.0.*

SalmOS is one program, written in Rust. It opens one window on the system that you have, and that window is a desktop. The
apps on it are not programs of your computer. They are pieces of code that live inside of SalmOS, and that can do nothing
without it.

## The parts

The code is divided into parts with fixed directions. An arrow means "knows about".

<div class="diagram">
--8<-- "docs/diagrams/crates.svg"
</div>

- **`os-core`** is the language that all others speak: what a widget is, what a message is, what an app can ask for. It does
  nothing by itself.
- **`os-engine`** is the desktop: it runs the apps, checks permissions, keeps the history and leads the agents. It never touches a
  screen, a network or a language model.
- **`os-adapters`** is everything outside: drawing on the screen, the database, other computers, web pages, mail, models.
- **`os-look`** has the themes, the letters and the painters of the widgets.
- **`os-bin`** puts the parts together to the program `salmos`.

The engine and the adapters don't know each other. This has a practical effect. The whole desktop runs without a screen, without a
network and with a stand-in for the model, so about two thousand tests can check it in a short time, and always with the
same result. The [demo in a web page](../get-started/demo.md) is the same engine with other wiring.

## What happens when you click

Everything goes around [one loop](loop.md). You press the checkbox of a task in To-do:

1. The screen knows which widget is below your mouse, and makes the message `toggle` from it, from `human` to the window
   `todo`.
2. The message is written down. Nothing happens before that.
3. The function `update` of the app gets it. It marks the task as done, and returns the wish to write `todo.txt`.
4. The change to the data goes into the [history](history.md).
5. The wish comes to the [permission gate](permissions.md). You pressed the button yourself, in an app with its original code, so it
   passes.
6. The file is written. The history gets the old text and the new one, as part of the same step.
7. The app gets the message `file_written`. Other windows that show files hear of it too.
8. SalmOS calls `view` and gets the new widgets. The screen draws them, and guests get only the difference.

All of this is over before you notice it. When a wish takes longer, such as a command in the terminal or a question to a model, it runs in
the background, and its result comes back as a message, at step 2.

## What happens when you ask the agent

An agent is not a part of the engine with special rights. It is one more user, with another kind of hands.

<div class="diagram">
--8<-- "docs/diagrams/request.svg"
</div>

1. Your request becomes a *run*, with a number. Everything that follows from it carries this number: steps, costs, changes.
2. The model gets the window as data, the messages that it understands, what was said before, and your sentence. It sees no
   picture.
3. It answers with calls of [tools](../agents/tools.md), such as "send this message to this window" or "put this code on top of that
   app".
4. Each call becomes a message or a command, and goes the way of a click. At the gate, it is a command from an agent and not
   from you, so more of them become a question.
5. The result goes back to the model, together with the window as it is now. It goes on until it has an answer for you.

Several runs go on at the same time. None of them locks anything. Each one remembers what it has seen, and a run that wants to
overwrite something newer has to look again. And because all changes of a run carry its number, **Undo** can take back this run
alone, also when others went on.

## What runs where

SalmOS starts more programs when it needs them, and only then:

| Program | For | Why it is separate |
| :-- | :-- | :-- |
| `salmos` | The desktop, all apps, the history, the agents | |
| A shell | Each command in the terminal or of an agent | On Linux, the system keeps those that you didn't type yourself in your SalmOS folder |
| Chromium | Web pages. One for all windows, without a window of its own | It ends with the last page. A page that crashes takes nothing else with it |
| `salmos read-picture` | One photo or PDF | A broken file ends this small program and not the desktop |
| `salmos read-paper` | One PDF or photo, for its words or for a model that looks at it | The same |
| `salmos word`, `salmos book` | One Word or Excel file, to read it or to save it | The same |

Inside of `salmos`, the loop has one thread for itself. So two things never happen at once, and nobody has to think about
that when they write an app. Everything slow is on other threads: models, the network, searching in files.

The apps run in the loop, but in a closed box. One call may take a limited time and memory. An app that goes in circles is stopped, and
the others don't notice.

## Where your things are

| What | Where on Linux | What is special |
| :-- | :-- | :-- |
| Your files | `~/SalmOS` | Normal files, and the only folder for apps and agents. For commands, that depends on [your system](permissions.md#shell-commands) |
| Deleted files | `~/.SalmOS-trash` | From here, undo brings them back |
| Copies that agents work on | `~/.SalmOS-copies` | Until you decide about them |
| Windows, history, events, costs | `~/.local/share/salmos/salmos.db` | One SQLite file. You can read it with other tools |
| Mail | `salmos.mail.db`, beside it | A copy of your mailbox, so that searching needs no network |
| Saved apps, themes | `drawer`, `builds`, `themes`, beside it | No app and no agent can write there |
| Keys | The keyring of your system | Or a file that only you can read, where there is no keyring |

Everything is saved after every message. When the power fails, the next start shows the desktop as it was, with the text that
you had not saved. [Install and run](../get-started/install.md#where-things-are) has the places on Windows.

## Who your computer talks to

By itself, to nearly nobody. Each of these connections begins with something that you set up or open:

<div class="diagram">
--8<-- "docs/diagrams/network.svg"
</div>

- **The model** gets what the agent works on: your request, the window, files that it reads. It gets nothing until you ask
  something, press the key for suggestions, or turn on steps for new letters in Mail. This is the most that ever leaves your computer, and
  [you choose who gets it](../get-started/models.md#what-the-model-gets-to-see). With a model at home, all of this stays at home.
- **Your other computers and guests** get widgets, and send messages back. The apps and files stay with you. Your
  [other computers](../devices.md) count as you, [guests](../sharing.md) don't.
- **Websites, mail, chat and services** are reached directly from your computer. What comes from there is marked as foreign, and
  an agent that has read it [asks more](../agents/modes.md#when-it-asks-in-every-mode).
- **The small server** helps people to find each other. It has names that people chose, a list of apps, and sealed letters that it can't
  read. You can use [another one, or none](../reference/server.md).

## The words that you will meet

| Word | Meaning |
| :-- | :-- |
| **Actor** | Who did something: you, an agent, a guest, another computer of yours, or the system |
| **Message** | Something that happened, addressed to a window |
| **Command** | What an app wants from SalmOS |
| **Widget** | A piece of a window, such as a button. A window is a tree of them |
| **Model** | The data of an app. Not to be confused with a language model, which these pages call *the model* only when they talk about agents |
| **Patch** | Code that an agent, or you, put on top of a running app |
| **Run** | One request to the agent, with everything that came of it |
| **Copy** | A second version of your folder, where an agent can try something. The code calls it *branch* |
| **Drawer** | Where the apps are that you kept |
| **Workspace** | In the code, your SalmOS folder. On the screen, a second desktop for one thing that you do, which you can share |

## Go deeper

- [The loop](loop.md), [permissions](permissions.md) and [history](history.md) describe the three things that everything else needs.
- [The decisions](decisions.md) say why it was done in this way.
- [Architecture](architecture.md) is the map of the code, with a page for each part.
