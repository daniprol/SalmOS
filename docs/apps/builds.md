# Apps that the agent builds

A small app, such as a timer, appears in a window a moment after you ask for it. Something larger takes the agent
longer: it makes a plan, writes several files, and tests them. That is a **build**. The agent works on it in
the background while you do something else, and the page **Builds** of the app **Agents** shows how far it is.

![The page Builds of the app Agents, and a new app in its trial window](../images/builds.png)

Nothing ever installs itself. A finished build waits until you decide about it.

## Start one

Press ++ctrl+k++ and say what you need, for example *Build me an app for my trips*. Then open **Agents** and choose **Builds**. At the
left are all builds, the latest change first. At the right is the chosen one: what you asked for, its parts,
whether its tests passed, and what the app may do. While the agent works, you also see its plan, and **Every step**
shows what exactly it does.

When the agent is done, the agent box says so. **See the app** opens the page with the build:

![The agent box says that the Trip planner is done, with the buttons See the app and Steps](../images/ready.png){ width="420" }

## Make an app from a task

When the agent has done something that you will need again, such as adding up the invoices of a month, press
**Make an app** below its answer, or on the page of the task in **Agents**. The box asks what should be
different each time. Write it, for example *the month*, or leave it empty, and press ++enter++. An agent then
builds an app that does the same without asking the agent every time. Nothing starts before you say so.

![The agent box asks what should be different each time, with the task that the app is made from above it](../images/make-app.png){ width="580" }

That agent gets:

- your request, the steps that the agent took, and what came back
- copies of the files that it read, as they were then, for practice
- what it wrote, to compare the app with

Private files, files over 80 KB and everything after the first 40 files stay out, and the agent hears which ones. A
test checks that the app writes the same files as the task did, and the page of the build says so: *Writes the
same as the task: total.txt*. If that line is not there, the agent didn't compare them, so look closer when you
try the app. The page also says whether the app still asks the agent when you use it, and **Look at the task**
opens the task.

The button is there when a finished task worked with files, commands or services. It isn't there for an answer in words, for a
task that made or changed an app, or for one that read web pages, because an app couldn't do that again.

## The states of a build

| State | What it means | What you can do |
| :-- | :-- | :-- |
| Working | The agent works on it | Press **Watch it grow**, or stop the agent |
| Ready | The agent is done, and all checks passed | Try it, install it, or ask for a change |
| Stopped | The agent ended without a finished app. The window says why | Press **Continue**, or say what to do differently |
| Installed | It is in the [app drawer](drawer.md) | Open it, or ask for a change |

## Try it

**Try it** opens the app in a window of its own, without installing it. You can use it like any other app, but
it can't reach anything of yours:

- It has practice data that the agent made up, and a folder with practice files instead of your workspace. What
  you enter and what it writes is gone after you close the window.
- A new version of an app that you use starts with a copy of your data. The original stays as it is.
- Commands, the agent and the web are off. The app gets an error when it wants to use them.
- A line below its title says that it is a trial. SalmOS draws it, so no app can leave it out.
- Nothing that happens in it goes into the [history](../how-it-works/history.md).

**Watch it grow** opens the same window while the agent still works. Each new version that starts takes the place of
the one before, and what you typed stays.

## Look at the code

**Look at the code** shows everything that is new. For a new version of an app that you have already, that is
the difference between the two. At the left you can choose a single file, also the tests and the practice files.
A character that would be invisible is shown as �.

## Install it

If the agent had read something that is not from you, such as a web page, the build lists it below
**What the agent read elsewhere**, and the app counts as [foreign](../agents/modes.md) after you install it.

**Install…** first shows what you say yes to: what the app may do, how many tests passed, and which version it
is. Only the button **Install version 7** puts it in the app drawer, and only that version. If the agent changes
the app while you read, the question goes away, and nothing is installed.

!!! warning "Tests are not a promise"
    The agent wrote the app, and the tests too. An installed app is still an app of the agent: SalmOS asks you
    before it overwrites or deletes a file or runs a command. It can read the files of the workspace without a
    question, if *read files* is in its list.

Only you can try, change, install and remove a build. The agent and your guests can't.

## Ask for a change

Write what should be different into **Ask for a change** and press ++enter++. While you try the app, ++ctrl+k++
does the same and shows the conversation about the app, and **Fix** below an error asks for a repair. The agent goes on with the same
files and tests. This also works for an app that you installed. The version in the drawer stays as it is, until
the new one is ready and you install it. It then replaces the old one, and an open window of the old one closes if the
app [remembers](rules.md#what-an-app-remembers) something. Undo brings both back.

If you stop the agent before it changed anything, the finished version stays ready.

The button with the bin removes a build with its code, tests and practice files, after one more question. An app
that you installed stays in the drawer.

## What a build is made of

| File | What it is |
| :-- | :-- |
| `main.lua` | The table `app`, and the functions `init`, `update` and `view` |
| Other `.lua` files | More functions, such as `views.lua`. Small apps don't need them |
| `tests.lua` | The tests. They are not a part of the installed app |
| `samples/remembered.json` | Practice data: what [`app.remember`](rules.md#what-an-app-remembers) has at the start |
| `task/steps.json`, `task/wrote/` | Only for an app from a task: what the agent did, and the files that it wrote. They are not a part of the installed app |
| `samples/` | Practice files. They are in the workspace of the app while it is tested or tried |

All files with code become one, in the order of their names and with `main.lua` at the end. So a function in
`views.lua` can be used in `main.lua` without loading it. That one file is what the tests run, and it is letter for
letter what goes into the drawer.

## Tests

A test uses the app like a person: it types, clicks, and looks at what is on the screen.

```lua
test("adds a trip", function(app)
  app:send("name", { value = "Rome" })
  app:send("add")
  app:reopen()
  assert(app:shows("Rome"), "the trip is not there tomorrow")
end)
```

Each test has a new window with the practice data.

| In a test | What it does |
| :-- | :-- |
| `app:send(id, payload)` | Uses a widget that is on the screen, with the fields that `update` gets: `{ value = "Rome" }`, `{ checked = true }`, `{ index = 1 }`. It also sends what is in `app.messages` |
| `app:wait(ms)` | Lets time go by, so that timers go off. Nobody really waits |
| `app:reopen()` | Closes the window and opens a new one, in which the code starts again |
| `app:show_part(name, show)` | Shows [a part of the app](rules.md#parts-for-other-windows), as another window does |
| `app:shows(text)`, `app:tree()` | Whether a text is on the screen, and all widgets as text |
| `app.model`, `app.error` | A copy of the model, and the error that the window shows |
| `app.notified` | The last [notification](commands.md#notifications), with `title` and `text`, or `nil` |
| `app.told` | What the app [told last](commands.md#telling-others), with `event` and `fields`, or `nil` |
| `app.opened` | What the app opened last [in another app](commands.md#from-one-app-to-another), with `path` and `line`, or `nil`. Nothing really opens in a test, but `app.error` says when the file isn't there |
| `app:file(path)` | The text of a file, or `nil` |
| `app:same_as_task(path)` | Fails if the app didn't write the same text into this file as the task that it is made from. Spaces at the ends of lines don't count |
| `app:answer_shell(command, text)`, `app:answer_agent(text)` | What a command prints and what the agent says. Neither really runs in a test |
| `app:answer_service(tool, answer)` | What a tool of a [connected service](commands.md#services) answers. Nothing goes to the service in a test, and not while you try the app |
| `app:answer_fetch(address, data)` | What a [website](commands.md#data-from-a-website) gives: a table for JSON, or a text. A test never uses the network. When you try the app, it does get data from its websites, but not from new ones |
| `app:answer_moved(address, new)` | That a website leads to this address on [another one](commands.md#websites-that-the-person-adds) |
| `assert(condition, text)`, `equals(actual, expected)`, `print(...)` | |

Before the tests, SalmOS uses every widget of the first screens once by itself, of a list or table only the first
row, and looks for errors, for text and
buttons that are cut off, and for commands that the app is not allowed to use. A build has at most 100 tests, and
all of them together may take 20 seconds.

## What gets checked

Before a build is ready, SalmOS starts the app without a window and uses each of its widgets once, with the practice data. It runs the tests, and
sends the agent back with a list when something is wrong:

- An error, a view that can't be drawn, a loop that never ends, or an app that needs a file that is not there yet.
- **Buttons that stand for tabs or a choice.** When one of a row of buttons is always the chosen one, it has to be
  [`Tabs`](widgets.md#tabs-id-labels), a `Radio` or a `Select`.
- **A date that people have to type.** [`DateInput`](widgets.md#controls) opens a calendar.
- **Numbers that nobody can read**, such as `33.333333333333`, `nil` or `inf`.
- A button that looks like a suggestion of the agent of the desktop.

An app that is installed already keeps running as it is, also when it would not pass today.

## How large can an app be?

It depends on the model. In our experiments the smallest Claude model, Haiku, made each of these in one go, without
help:

| App | Code | Files | Tests | Answers of the model |
| :-- | :-- | :-- | :-- | :-- |
| Habits with a view of four weeks, and later a change for single days of the week | 203 lines | 3 | 8 | 5 |
| Trip planner with plans, packing lists, costs in several currencies, and who owes whom | 743 lines | 8 | 10 | 5 |
| Language school with timetable, attendance, invoices, and import and export | 1280 lines | 13 | 6 | 8 |

They worked when we used them, but not everything was perfect: in the language school, for example, nothing can be
deleted. Read what the agent says about the limits of its app, and ask for changes. The agent can answer 80 times for one
request, and the limit for tokens in Settings counts as well.
