# Working with the agent

The agent has one place, and it is always one key away. It uses the same windows as you do. You need a
[model](../get-started/models.md) for it, or the demo with `--brain demo`.

## Ask

Press ++ctrl+k++ anywhere, or click on **Ask** in the taskbar. The agent box opens above the taskbar:

![The agent box above the taskbar, with the window Notes and the text "add a word count"](../images/ask.png)

Write what you want and press ++enter++. While you type, the box also [finds things](../get-started/finding.md).
When one of them is highlighted, ++ctrl+enter++ asks the agent instead of opening it. The box shows what the request is about: the window in front. The
agent sees the data, the widgets and the code of this window, as they are now. It also sees the names of your other windows and of the files in your
workspace, so that it knows where to look. All this goes to the provider of your model with each request.

- To ask about something else, click on another window while the box is open.
- To ask about no window, such as "make a timer", click on the ++x++ next to its name, or press
  ++backspace++ in the empty box. It then says *Whole desktop*. A click on that brings the window back.
- ++up++ in the empty box brings back earlier requests.
- ++escape++ or ++ctrl+k++ closes the box. What you wrote is still there the next time.

While the agent works, the box says what it does, and **Stop** ends it. **Steps** opens the app
[Agents](../get-started/apps.md#agents), which shows everything that it did so far. Its answer appears while it
writes it. You can close the box and go on. The button in the taskbar then says *Working*. To make all agents
wait, use **Pause** in [Activity](../get-started/apps.md#activity).

### Go on with the rest

Begin a job yourself, and let the agent finish it. Type three rows into a table, write two sections of a document the way you want them, or change three tasks. Then press
++ctrl+k++ and ++enter++:

![The agent box above a table with three rows, with the row "Go on with the rest" on top](../images/go-on.png)

- The agent sees what you just did in this window, and does the same with everything that is left. What it needs can be in the windows that are open beside it, such as the letters
  that the rows come from.
- You see all changes in one question before they happen, unless the [mode](#ask-auto-and-yolo) says otherwise. ++ctrl+z++ takes all of them back in one step, and
  your own work stays.
- The answer names the places where the agent was not sure. Look at these.
- It works in every app, also in one that you or an agent made, because it does what your hands would do. It does not work in Mail, in SalmIRC and with
  files that probably have keys or passwords.
- The row is there after you changed something in the window in front, for an hour. When you type something else, it is gone.
- For one column of a table there is a shorter way: [++ctrl+e++](../get-started/sheets.md#fill-the-rest-of-a-column).

You can also say it in your own words, such as "do the others like this, but leave out Greta". The agent knows then too what "like this" is. That takes longer, because it can use all of its [tools](tools.md).

A model can take out too much. When your example removes something, read the red lines of the question. [How often it was right](tests.md#go-on-with-what-you-began).

### Several at once

Requests about different windows go on at the same time, and so do [scheduled tasks](../get-started/apps.md#scheduled).
Requests of the same conversation wait for each other, because the next one often builds on the one before.

- Every window that an agent works on has a sparkle at its corner.
- The box shows the work and the question of the window in front first. What comes from another window has its
  name.
- When an agent in another window is done while you write or read in the box, that window gets a dot in the
  taskbar. Go to it, and the answer is there.

Up to four agents can wait for their model at the same time, and the others wait until one of them has its
answer. The limits in **Settings**, **Agent** count for all of them together. A question that is under way when
a limit is reached still ends, so a day can cost a little more than its limit.

One of the four places is only for what a person asked for, so helpers and scheduled tasks never use up all of
them.

### Helpers

For a long job, an agent can start helpers, which each do a part of it at the same time. You see them in the app
[Agents](../get-started/apps.md#agents) below the agent that started them, each with its goal, its steps and
what it cost. There you can pause or stop one of them. The others go on, and the agent that started it hears
that you stopped it. When you pause, stop or undo a request, that counts for its helpers too.

- A helper may do without asking only what the agent that started it may do.
- A helper can't start others. One call starts up to 6, and one request up to 12.
- What helpers use counts for the token limit of the request, and for your limits for a day and a month.
- An agent can show a plan for a long job, and mark what is done.

### When two agents want the same thing

Nothing is locked, and no agent waits for another one. Each agent remembers the files that it read or wrote,
and the code of the windows. When it wants to write or delete a file that somebody else has changed since
then, this step fails, and the agent hears who it was: you, another agent, or somebody else, such as your
editor. The same goes for a change to the code of a window. The agent then looks again and goes on with what
is there now. Its request doesn't fail, and you see the step in the conversation.

What you type in a window, or what a timer changes there, doesn't stop an agent that changes the code of this
window. SalmOS can't check what a shell command is going to write, so there you decide: the agent has to ask
you first.

## One window for a goal

The agent can put what belongs to a call, a trip or a report into one window, from the files of several apps: a document to write in, some rows of a table, your
tasks. [One window for a goal](one-window.md) has examples, and what can't be in it.

## The answer

The answer appears in the box, also when you had closed it. It never takes the keyboard away from you.

- What the agent wrote has [marks](marks.md) in the window, and what you should look at stands out.
- An answer in words stays until you close it. **Save as note** keeps a long one.
- "Done" goes away after a few seconds. Until then, **Undo** takes back everything that the request changed,
  not only the last step. What you or another agent did since then stays. If something of the request has to
  stay because of that, the front window names it. See
  [Take back one request](../how-it-works/history.md#take-back-one-request).
- When the request changed an app that came with SalmOS, such as Notes, **Keep** is beside **Undo**. Without it, the
  change goes away when the window closes. See [Keep a change](../apps/patches.md#keep-a-change).
- When something went wrong, the box says why, and **Try again** sends the request once more.

The answer to a question that you asked [in the terminal](../get-started/terminal.md) with `| ?` is there, and not in
the box.

The output of a shell command that you allowed is in **History**, in the list of events, as
`os.result`.

### When it asks you first

Some steps need [your permission](../how-it-works/permissions.md). The question waits on a card in the box:

![A question on a yellow card in the agent box: a file with one new line, and the buttons Allow for this request, Allow once and Deny](../images/question.png){ width="420" }

- It opens the box, but it doesn't take the keyboard, so you can finish your sentence first.
- ++escape++ puts it away. The button in the taskbar then says *Question* until you answer.
- With the keyboard, ++tab++ goes from the input to the buttons. ++enter++ in the input never answers.
- **Stop** ends the request that asks.

### Ask, Auto and YOLO

The button beside the target says how much the agent may do without a question. A click on it shows the three
modes, and two ways to work on a copy of your files:

![The choice in the agent box: Ask, Auto and YOLO, each with one line about what it means, Work on a copy, and Try it three times](../images/mode.png){ width="420" }

- The mode belongs to the conversation that the box is about, such as the one about Notes. All others keep theirs.
- YOLO begins only after you have read what it means and pressed **Start YOLO**. The mode is yellow then, and the
  button in the taskbar says *YOLO*.
- After YOLO, the same list has **Undo everything since YOLO began**.

[Ask, Auto and YOLO](modes.md) says what exactly each mode allows, and what Undo can't take back. With
[Work on a copy](copies.md), your files change only when you have seen what the agent did. Below that, you can let
[Codex or Claude Code](other-agents.md) do it, once you have set them up.

### The conversation

When you ask again after an answer, the box grows upwards and shows the conversation: what you asked, what the
agent did for it, and what it said. The buttons below it belong to the last answer.

![The agent box with two questions about a trip, what the agent read, and its answers](../images/talk.png)

- Every window has a conversation of its own, and so has the whole desktop.
- The arrow at the right shows the conversation, or hides it. While it is there, the box doesn't search.
- The agent knows what was said before, and what it did for it. So "make it blue instead" works.
- It is still there after a restart. A request that the restart interrupted is marked as failed, because
  nobody knows how far it got. Ask the agent to go on, and it knows what it did.
- It keeps your last 12 requests. The app [Agents](../get-started/apps.md#agents) shows the last 40 of all
  conversations with every step.
- A scheduled task has a conversation of its own too, so it knows what it said the last time.

## What it always knows

Write on [the page about you](about-you.md) in Settings who you are and how you like things done. The agent reads it with each request, and only you write there.

## Skills

What you explain again and again can be a [skill](skills.md): a text that your agent reads when it fits. Type `/` in the box to choose one.
When the agent has just done something the way you want it, **Make a skill** below its answer keeps how it was done.

## Ask for a whole app

For something larger, such as *Build me an app for my trips*, the agent works in the background, with several files
and tests. The app **Agents** shows under [Builds](../apps/builds.md) how far it is. There you try the app, and
decide whether to install it.

When the agent has done something that you will need again, press **Make an app** below its answer. The app then
does it [without the agent](../apps/builds.md#make-an-app-from-a-task).

## Point at a widget

Hold ++alt++ and click on a widget, or click on the target in the box and then on the widget. The box now
names it, so that "make this bigger" has a "this". The ++x++ next to it drops it again.

## Suggestions

Press ++ctrl+space++ when you want an idea for what to do next. The agent box opens with up to three, for the window in front:

![The agent box with three ideas for a list of costs. Each has a short name, and below it what the agent would be asked](../images/ideas.png){ width="640" }

- ++up++ and ++down++ choose one, and ++enter++ does it. A click works too. The small text says what the agent will be asked.
- ++escape++ closes the box, and nothing happens. Or type a request of your own instead.
- Select a text first, and the ideas are about that text. This also works for what a terminal or a letter shows.
- Press the keys again for other ideas.

The button with the stars in the box does the same. No model looks at your windows until you press it or ask something, and nothing
changes until you choose an idea. What an idea does counts as the work of the agent, so it asks you where the
agent would, and ++ctrl+z++ takes it back.

You can [choose other keys](../get-started/keys.md#change-the-shortcuts). On a Mac they are ++cmd+shift+space++, and ++ctrl+shift+space++
works on every other computer too, when an input method already uses ++ctrl+space++.

## Fix an error

When an agent is connected, an error in a window has a **Fix** button. It gives the error to the agent.
In Terminal, the button is in the output, behind the line that says how a command failed. It goes away
with the next command.

## Three tiers

Models are slow and cost money, so SalmOS asks as little as possible:

| Tier | Who | When | What it can do |
| :-- | :-- | :-- | :-- |
| 1. Reflexes | The app's own code | Always, at once | Whatever `update` does |
| 2. One quick question | The large model, with little thinking | When you [ask for suggestions](#suggestions), or let it [go on with the rest](#go-on-with-the-rest) or [fill a column](../get-started/sheets.md#fill-the-rest-of-a-column) | Offer up to three ideas, or make changes like yours |
| 3. Architect | The large model | When you ask, or choose an idea | Use the [tools](tools.md) |

An agent never starts to work in your windows without your request. A small, cheap model has the small tasks: a step for
[each new letter](../get-started/mail.md#with-the-agent), if you turn that on, and
[background work near a limit](../get-started/models.md#what-it-costs).

When others have to answer first, the agent can [go on by itself for weeks](long-work.md).
For something that it should do later, or every day, see [Scheduled](../get-started/apps.md#scheduled).

## Who did what

The agent appears as *Agent* in the history and as *the agent* in questions. In the [headless
mode](../reference/headless.md), its events come from `agent:salmos`. Everything it changes in your apps
and files is in the [history](../how-it-works/history.md), so ++ctrl+z++ works on the agent's changes too.
