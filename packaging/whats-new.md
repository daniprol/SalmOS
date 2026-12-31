Get it with `salmos update`, or install it with the command in the
[README](https://github.com/daniprol/salmos#quick-start). Your files, open windows and settings stay.

A small version with one new thing: the Claude Code or Codex in your own terminal can use your windows.

## Agents outside of SalmOS

Keep Claude Code or Codex where you always use them, with your own settings and your own plan, and
[let them use windows of SalmOS](https://daniprol.github.io/SalmOS/agents/from-outside/). For example, *put what is left to do here into my To-do window in SalmOS*.

1. Open **Settings**, page **Agent**, and switch on **Agents outside of SalmOS may ask for my windows**. It is off until you do.
2. Click on **Claude Code** or **Codex** below it. A command comes into Terminal, and you start it with **Enter**.
3. Start that program again and ask it for something in SalmOS.

- **You choose what it gets.** SalmOS asks you the first time: only one window, all windows, or nothing. The answer counts until that program ends.
- **You see what it did.** Its changes have a mark, its steps are in the app **Agents**, and Undo takes them back.
- **It asks before it changes a file**, in every mode. To-do keeps its tasks in a file, so the first task brings a second question.
- **It never gets** Mail, Browser, Terminal, SalmIRC or Settings.
- What it sees goes to the company of its model. SalmOS has to be open on the same computer.

SalmOS protects its windows, not your computer: a program in your terminal can do there what it could do before.

## Good to know

- You can go back to 0.8.0 with the same data. It doesn't have this switch, and nobody from outside can come in there.
- Versions up to 0.7.0 don't have the safety fixes of [0.8.0](https://github.com/daniprol/salmos/releases/tag/v0.8.0), so please update from them.

## Not tested yet

- **Claude Code with a real model.** We tried the real program, with prepared answers in place of the model. Codex was tried with a small model.
- **This on Windows by hand.** The automatic tests pass there.

[What it can't do yet](https://daniprol.github.io/SalmOS/how-it-works/limits/) has the whole list.
