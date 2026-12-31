Get it with `salmos update`, or install it with the command in the
[README](https://github.com/daniprol/salmos#quick-start). Your files, open windows and settings stay.

In this version you begin a job by hand and the agent finishes it, things go from one app to another, and work that takes weeks goes on by itself.

**Please update: this version has safety fixes.** They make the limits stricter for commands that an agent runs, and for how SalmOS opens the files that such a command
changed. Versions up to 0.7.0 don't have them.

## The agent goes on where you stopped

- **[Go on with the rest](https://daniprol.github.io/SalmOS/agents/overview/#go-on-with-the-rest).** Type three rows, or change three tasks. Then press **Ctrl+K** and **Enter**, and the agent does the others like yours. It
  works in every app, except Mail and SalmIRC.
- **[Fill a column](https://daniprol.github.io/SalmOS/get-started/sheets/#fill-the-rest-of-a-column) in Sheets.** Write a few cells and press **Ctrl+E**, or drag the small square.
- **[See what it did](https://daniprol.github.io/SalmOS/agents/marks/).** What the agent wrote has a green mark, in every app. Orange means: look at this. Click a mark to put back only this one.
- **[A page about you](https://daniprol.github.io/SalmOS/agents/about-you/)** in Settings. Say once who you are and how you like things done. Only you write there.

## Work that takes weeks

*Get my money back from my insurance, and stay with it until it is settled.* [The agent](https://daniprol.github.io/SalmOS/agents/long-work/) does what it can now, waits for a letter, a day or a file, and then goes on. Its window says how
far it is and when it needs you.

- You agree once to what may wake it. It **never sends a letter** by itself, and it stops after ten rounds without you.
- SalmOS has to be open for this. What happened meanwhile counts when you start it again.
- **[If nobody answers](https://daniprol.github.io/SalmOS/get-started/mail/#if-nobody-answers)** in Mail: choose a day beside **Send**, and your letter comes back with a reminder ready. This needs no agent.

## Things go from one place to another

- **[Drop files](https://daniprol.github.io/SalmOS/get-started/files/#bring-files-in)** from your computer onto a window, or paste them and screenshots with **Ctrl+V**.
- **[Files become entries](https://daniprol.github.io/SalmOS/get-started/files/#files-that-become-entries).** Drop bills or photos of receipts on To-do or on an app that collects such things, and the agent adds what is in them.
- **[Rows, tasks and letters](https://daniprol.github.io/SalmOS/get-started/files/#from-one-app-to-another)** can be dragged or copied into another app. SalmOS copies the values letter by letter.
- **The agent reads PDFs, photos and scans.** They go to the company of your model, like everything that it reads.

New apps that the agent makes for you can do all of this from the start.

## Codex and Claude Code, on Linux only

[Let one of them](https://daniprol.github.io/SalmOS/agents/other-agents/) do a request, in your windows and always on a copy of your files. You look at the changes and keep what you like. It needs Linux 5.19 or newer, because only there
can SalmOS keep them inside of the copy. Codex works with your plan or a key, and Claude Code with a key only.

## With a screen reader

SalmOS now tells [the screen reader](https://daniprol.github.io/SalmOS/get-started/screen-readers/) of your computer what is on the screen, in every app. Nobody who uses one every day has tried it yet. If you do, please
[tell us what gets in your way](https://github.com/daniprol/salmos/issues).

## For people who make apps

- [Rows and files](https://daniprol.github.io/SalmOS/apps/widgets/#rows-for-another-window) come into your app without code of yours, when it says in `app.fields` what an entry has.
- An app can [show a part of itself](https://daniprol.github.io/SalmOS/apps/rules/#parts-for-other-windows) in other windows, and [tell](https://daniprol.github.io/SalmOS/apps/commands/#telling-others) what happens in it.

## What is different after the update

- **You can go back to 0.7.0** with the same data. It doesn't know what is new here: a work for weeks doesn't go on there, and a window that the
  agent made in this version can show an error until you update again.
- **What a command of the agent started ends with it**, on Linux. From Linux 6.12 on this is complete. Before that, a program that hides on purpose can go on, but it
  stays confined.

## Not tested yet

- **Windows by hand.** The automatic tests pass there, but nobody has dropped files or listened to a screen reader on it. The same goes for Wayland, where dropping files doesn't work yet: use
  **Ctrl+V**.
- **Claude Code with a real model**, and Codex with a plan. Codex was tried with a small model.
- **Work over weeks in real time.** We tried it with a clock that runs faster, and with a mail server of our own.
- The agent with other models than GPT-6 Luna. A small model makes mistakes, so check amounts and accounts.
- Sharing between two physical computers, and real monitors.

[What it can't do yet](https://daniprol.github.io/SalmOS/how-it-works/limits/) has the whole list.
