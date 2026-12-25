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

| State | What it means | What you can do |
| :-- | :-- | :-- |
| Working | The agent works on it | Press **Watch it grow**, or stop the agent |
| Ready | The agent is done, and all checks passed | Try it, install it, or ask for a change |
| Stopped | The agent ended without a finished app. The window says why | Press **Continue**, or say what to do differently |
| Installed | It is in the [app drawer](drawer.md) | Open it, or ask for a change |

## Try it

**Try it** opens the app in a window of its own, without installing it. You can use it like any other app, but
it can't reach anything of yours:

- It sees a folder with a few practice files, and not your workspace. What it writes stays there.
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

**Install…** first shows what you say yes to: what the app may do, how many tests passed, and which version it
is. Only the button **Install version 7** puts it in the app drawer, and only that version. If the agent changes
the app while you read, the question goes away, and nothing is installed.

!!! warning "Tests are not a promise"
    The agent wrote the app, and the tests too. An installed app is still an app of the agent: SalmOS asks you
    before it overwrites or deletes a file or runs a command. It can read the files of the workspace without a
    question, if *read files* is in its list.

Only you can try, change, install and remove a build. The agent and your guests can't.

## Ask for a change

Write what should be different into **Ask for a change** and press ++enter++. The agent goes on with the same
files and tests. This also works for an app that you installed. The version in the drawer stays as it is, until
the new one is ready and you install it. It then replaces the old one.

The button with the bin removes a build with its code, tests and practice files, after one more question. An app
that you installed stays in the drawer.

## What a build is made of

| File | What it is |
| :-- | :-- |
| `main.lua` | The table `app`, and the functions `init`, `update` and `view` |
| Other `.lua` files | More functions, such as `views.lua`. Small apps don't need them |
| `tests.lua` | The tests. They are not a part of the installed app |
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
  assert(app:shows("Rome"))
end)
```
