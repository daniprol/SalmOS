# Working with the agent

The agent is not a chat window next to your work. It lives in the windows and uses them as you do. You
need a [model](../get-started/models.md) for it, or the demo with `--brain demo`.

## Ask in any window

Every window has a line at the bottom, the *magic bar*. Press ++ctrl+k++, write what you want and press
++enter++. The request is about this window: the agent sees its data and its widgets, as they are now.

While the agent works, the line shows your request. ++escape++ in the line stops it. When it is done,
you see the result in the window. If it could not do it, the window says why. If you
said no to one of its questions, it stops without a word.

The output of a shell command that you allowed is in **History**, on the tab *Events*, as
`os.result`.

The agent works on one request at a time. Others wait for their turn.

## Ask on the desktop

A request can also be about no window, such as "make a timer" or "open my notes and the calculator". Press
++ctrl+shift+k++ to open the magic bar of the desktop. When no window is open, ++ctrl+k++ does the same,
and so does a click on the quiet line at the bottom of the screen. ++escape++ closes it and keeps what you
wrote.

![The magic bar of the desktop above three windows, with the text "make a timer"](../images/ask.png)

## Point at a widget

Hold ++alt++ and click on a widget to choose it. Press ++space++, and the cursor goes to the magic bar.
Now "make this bigger" has a "this". ++escape++ chooses nothing again.

## Suggestions

After you do something in an app, a small model may offer a next step. It appears as a dotted button:

![A dotted button with the text "Count the words" and the key Tab](../images/suggestion.png)

++tab++ accepts it and ++escape++ removes it. Nothing happens until you accept. To turn suggestions off,
start with `--no-suggestions`.

## Fix an error

When an agent is connected, an error in a window has a **Fix** button. It gives the error to the agent.
In Terminal, the button is in the output, behind the line that says how a command failed. It goes away
with the next command.

## Three tiers

Models are slow and cost money, so SalmOS asks as little as possible:

| Tier | Who | When | What it can do |
| :-- | :-- | :-- | :-- |
| 1. Reflexes | The app's own code | Always, at once | Whatever `update` does |
| 2. Intuition | A small, fast model | After you did something and paused | Only offer a dotted button |
| 3. Architect | A large model | When you ask, or accept a suggestion | Use the [six tools](tools.md) |

The small model can also say "this is work for the large one". You still get a button first. An agent
never starts to work in your windows without your request.

## Who did what

The agent appears as *Agent* in the history and as *the agent* in questions. In the [headless
mode](../reference/headless.md), its events come from `agent:salmos`. Everything it changes in your apps
and files is in the [history](../how-it-works/history.md), so ++ctrl+z++ works on the agent's changes too.
