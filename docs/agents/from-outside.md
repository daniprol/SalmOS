# Agents outside of SalmOS

You can keep Claude Code or Codex in the terminal where you always use them, and let them use windows of SalmOS from there. For example, while
Claude Code works on your project, it puts what is left into your To-do window, or changes that app for you.

This is not the same as [giving a request to them in SalmOS](other-agents.md). Here you talk to them in their own program, with your own settings and
your own plan, and SalmOS is only a tool that they have.

## Let them ask

1. Open **Settings** and go to the page **Agent**. Below **Agents outside of SalmOS**, switch on **Agents outside of SalmOS may ask for my windows**. It
   is off until you do.
2. Click on **Claude Code** or **Codex**. A command comes into Terminal, and you start it with ++enter++. It tells that program about SalmOS, once
   and for all of your folders. You can also copy it into any other terminal of this computer.
3. Start Claude Code or Codex again, and ask it for something, such as "Add these three things to my to-do window in SalmOS".

Any other program that knows MCP works too. Give it the command that stands behind the `--`.

## You choose the windows

The first time that it wants something, SalmOS asks you:

![SalmOS asks: “Claude Code” wants to use your windows. The buttons are All windows, Only To-do and Don't let it in](../images/from-outside.png){ width="420" }

- **Only To-do** gives it the window that it asks for, or the one in front.
- **All windows** gives it the windows that you have and those that you open later. In a [workspace](../sharing.md) it is **The workspace** with its name instead.
- **Don't let it in** ends it. It can't ask again until you start it again.

The answer counts until the other program ends. The next one asks again, also when it has the same name, because any program can call itself Claude Code. In
Settings you see who is in, and **End it** takes the windows away at once. So does **Stop** while it works, and closing the window.

## What it can do

It sees what is in its windows, uses them, and changes their apps as your own agent does. With all windows it can also open an app.

- **You see it like the work of your own agent.** What it changed has a [mark](marks.md), its steps are in the app [Agents](../get-started/apps.md#agents), and
  Undo takes back everything of one visit. A visit ends when the program says that it is done, or after two minutes without a sign of it.
- **It asks before it changes a file**, in every mode, because SalmOS can't know what it has read elsewhere. **Allow for this request** counts for this one file until
  the visit ends.
- **It waits for you.** When your answer takes longer, the other program hears that you have not answered yet, and gets the result later.

An app that reads files can read other files of your SalmOS folder for it, but never [private ones](copies.md#what-is-not-in-a-copy) without a question.

It never gets Mail, Browser, Terminal, SalmIRC, Settings or another app that can reach further than its own window, also not with **All windows**. It has no
commands, files, services or web pages of SalmOS. A program in your terminal has its own.

## What to know

- **What it sees goes to the company of its model**, as everything else that you show it.
- **SalmOS protects its windows, not your computer.** The other program runs with your rights and its own rules, as it does without SalmOS. The questions help when it makes a
  mistake or somebody tricks it. They don't stop a program that wants to do harm, because that one can do everything on your computer that you can.
- **SalmOS has to be open**, on the same computer. Nothing can come in over the network.
- Claude Code was tried only with prepared answers of a model, and Codex with a small one.
