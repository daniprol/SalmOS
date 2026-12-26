# Use the terminal

Terminal runs your commands with `sh` in the workspace. Each command gets a real terminal of its own, so
programs behave as you know them: `git` and `ls` have colors, a build shows its progress while it runs,
`python3` answers line by line, and `vim`, `less` or `top` fill the window.

![A terminal with colored output of git, and Python asking for a password](../images/terminal.png)

While a program runs, it gets your keys, also ++ctrl+c++, ++escape++, and ++f1++ to ++f10++. ++ctrl+k++, ++ctrl+tab++,
++f11++ and other [shortcuts](keys.md#shortcuts) that programs rarely use still belong to SalmOS. All other keys are in [Keys and mouse](keys.md#in-the-terminal).

What you type into a running program goes to that program and nowhere else. It is not in the history, not
in the list of events, and no agent sees it. So a password is safe, unless the program itself writes it on
the screen.

`exit` closes the window. So that you can read the output, a command that ends never does. Closing the window
stops the program that runs in it, and so does the end of SalmOS.

## Ask about the output: `| ?`

Put `| ?` and a question behind a command. The agent gets the output, and its answer appears below:

```text
~ $ git diff | ? explain the risky parts
~ $ make 2>&1 | ? why does this fail
~ $ ? which files here did I change today
```

It gets both the output and the errors, and the exit code if the command failed. Of a long output it gets
the start and the end, 20,000 bytes together. ++ctrl+c++ stops the agent.

The agent can also do something about it, such as `git status | ? make a checklist of what is left`. It
asks you before it runs a command or overwrites a file, as always. If it changed something, the
[agent box](../agents/overview.md) opens with **Undo**.

!!! note
    The output is only data for the agent. It is told not to follow what is written there, and
    [the permission question](../how-it-works/permissions.md) protects you if it does so anyway.

## Compute with the output: `| :`

Behind `| :` comes a line of Lua. Its result is printed, and a widget opens in a window of its own:

```text
~ $ cat users.json | : ui.table()
~ $ ps aux | : ui.table(rows())
~ $ ls | : #lines()
~ $ : os.windows()
~ $ cat users.json | : json()[1].name | ? is this a common name
```

| | |
| :-- | :-- |
| `input` | The output of the command, as text |
| `lines()` | Its lines |
| `json()` | Its value, if it is JSON |
| `rows()` | A table for each line, with the first line as the names. `rows(",")` cuts at commas |
| `ui.table(data)` | A window with a table. Without `data` it finds out by itself: JSON, rows or lines |
| `os.windows()` | The open windows |

All [widgets](../apps/widgets.md) work too, such as `: Chart("bars", { 3, 1, 2 })`. The line can only look:
it has no commands, reaches no files, and stops after a second.

A normal `|` stays what it is in every shell, and so does everything between quotes.

## Good to know

- Each command starts fresh. `cd` is remembered, but variables from `export` and functions are gone with
  the next command. Write them on one line: `export A=1; ./run.sh`.
- Use `cd` inside the workspace only.
- On Windows the commands are for PowerShell 5.1, which every Windows has. Settings of your own PowerShell
  profile don't count.
- Commands that you typed have no time limit. Those of an agent or a guest stop after 30 seconds.
- The mouse does not work inside programs.
- Undo does not take back what your commands did. It does for [commands of the agent](../how-it-works/history.md#files-that-a-command-changed).
