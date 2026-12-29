Get it with `salmos update`, or install it with the command in the
[README](https://github.com/daniprol/salmos#quick-start). Your files, open windows and settings stay.

This version is about the agent: it puts what you need for a task into one window, works faster, does things your way, and reaches the services
that you use.

**If you share with somebody, or use several computers, update all of them.** Version 0.5.0 loses the connection when the other computer
shows something new, such as the App drawer. Messages between people go on working.

## One window for a goal

Stop going around between windows. Say what you are going to do, and the agent makes
[one window that has all of it](https://daniprol.github.io/SalmOS/agents/one-window/):

> I have a call with Nordwind in ten minutes. Put everything that I need in one window: their contract, their open invoices with a button to
> mark one as paid, my tasks about them, and the notes of our meetings where I can write during the call.

It is no copy. The window shows and changes the same files as Write, Sheets and To-do. GPT-6 Luna made five such windows three times each, all of them
right, and [most in less than 35 seconds](https://daniprol.github.io/SalmOS/agents/tests/#one-window-for-a-goal). Letters, chats, web pages and terminals can't be a part of it yet.

## The agent

- **Faster, and more often right.** With GPT-6 Luna, a small model, it changed open apps in 2 to 15 seconds, and made small new ones in 4 to 26. Each change of
  an app is [tried on a copy first](https://daniprol.github.io/SalmOS/agents/tests/#everyday-requests), so you don't see what didn't work.
- **You see what it changed.** Thin outlines show for a moment [which parts of an app are new](https://daniprol.github.io/SalmOS/apps/patches/#see-what-changed).
- **[Keep a change](https://daniprol.github.io/SalmOS/apps/patches/#keep-a-change)** to an app such as Notes, and it is there each time that you open it. Or remove
  it, and the original is back.
- **[Skills](https://daniprol.github.io/SalmOS/agents/skills/)** tell the agent how you want something done, such as your weekly report. Write one, let the
  agent write it, or get one from a folder or GitHub. They have the open format `SKILL.md`, so those that you have for other agents work too.
- **[Ideas when you want them](https://daniprol.github.io/SalmOS/agents/overview/#suggestions)**: press Ctrl+Space, and it suggests up to three things to do next. Suggestions no
  longer come by themselves.

## Connections

- **[Connect any MCP server](https://daniprol.github.io/SalmOS/get-started/connections/)**, for the agent and for your apps: services such as Notion, Linear or Sentry, and programs on
  your computer. Choose a well-known one, search the public list, or paste what its website shows.
- SalmOS asks you before each use of a tool, until you decide otherwise. A program starts only after you have seen its whole command.
- **Always allow** works now for an app that reads a service when its window opens, such as your calendar. Before, it asked every time.
- When a request needs a service that you don't have yet, the answer has a button to connect it.

## Models

- **[Azure](https://daniprol.github.io/SalmOS/get-started/models/#azure)** works, and you choose how much each of the two models thinks.
- **[`--env-file`](https://daniprol.github.io/SalmOS/reference/command-line/#a-file-with-variables)** starts SalmOS with everything about the model in one file.

## Apps

- **[Comments in Word files](https://daniprol.github.io/SalmOS/get-started/write/#word-files)**: read, write, answer and resolve them in Write, or let the agent do it.
- **[Who looked at an app](https://daniprol.github.io/SalmOS/apps/drawer/#checked-by-salmos)**: a new page shows what it may do, whether SalmOS checked exactly this version, and what
  your own agent found when you let it read the code.
- **[New parts for apps](https://daniprol.github.io/SalmOS/apps/widgets/)**: a calendar to choose a day, tabs that close, charts with several series that answer to the
  mouse, colors for good and bad, and dividers that you can drag.
- **Charts in Sheets** show the days below the bars, when the first column has days.
- **Delete my card** in People takes your card away from the server.

## What is different after the update

- **A key for a server of your own**, other than the usual one on your computer, has to be entered once more, in Settings, on the page Agent. Each key now belongs to one
  server, so that it never goes to another one.
- **GitHub, Google and Cloudflare** are in the App drawer now, under Connections, and no longer in Settings. They stay connected.
- **With each request**, the model now also gets the names of your windows, apps and files, so that it knows where to look.
- **Version 0.5.0 can't read the history of this one.** If you go back, it says so and doesn't start until you move the file `salmos.db` away. Your files stay.
- **Apps that read tables** get a day as `2026-12-29` now, and no longer as the number that Excel has for it.
- The mark "Checked by SalmOS" shows for an app that you already have after you get it again, or after its next update.

## Not tested yet

- A complete sign-in at a real service such as Notion or Linear. All three that we tried let SalmOS go as far as their page for it.
- The speed and the results above with other models than GPT-6 Luna, and one window for a goal with real accounts or large folders.
- Comments in Word itself. LibreOffice shows them.
- The new parts by hand on Windows, where only automatic tests ran, and macOS at all.

[What it can't do yet](https://daniprol.github.io/SalmOS/how-it-works/limits/) has the whole list.
