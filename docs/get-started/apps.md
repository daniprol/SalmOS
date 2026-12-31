# More built-in apps

## Viewer

**Viewer** shows photos and PDFs from the workspace. Double click on one in **Files**, or open Viewer and
choose from its list.

| To do this | Do that |
| :-- | :-- |
| See the next photo of the folder | Press the arrows in the toolbar |
| Turn the pages of a PDF | Press the arrows. They turn pages while a document is open |
| See all of a page, or read small print | The button at the right switches between the whole picture and the width of the window |
| Go back to the list | Press the first button, **All files** |

It opens PNG, JPEG, GIF, WebP and BMP pictures and PDFs up to 256 MB. Of an animation it shows the first
picture.

A file from somewhere else may be broken, or made to break the program that opens it. So a separate process
reads it, without your keys, with limits for time and memory. If the file is bad, that process ends and
Viewer says that it can't show it.

A photo or PDF can also be [in a window with other things](../agents/one-window.md), such as a contract beside your notes about it. Ask the agent for that.

An agent can open files in Viewer and go to any page. Ask it about a file, open or not:
it reads the words of a PDF, and looks at photos and scans if your model can see. See [PDFs and pictures](../agents/tools.md#pdfs-and-pictures).

## Agents

**Agents** shows what the agent works on and what it did before: your latest requests, the newest at the top.
When an agent gets help from others, they are below it, each with its own steps.

![Agents with two requests, and the steps and the answer of one of them](../images/agents.png)

- The right side has the plan of a long request, every step and the answer. A click on a step shows what
  exactly the agent wanted and what came of it.
- **Pause** and **Stop** are about the chosen request, together with its helpers.
- **Undo** takes back everything that the request changed. The clock beside it shows these changes in
  **History**.

**Work** has what the agent [goes on with by itself](../agents/long-work.md) for days or weeks, and says which of it needs you.

For a short question the [agent box](../agents/overview.md) is enough. Agents is for the long ones.

### Builds

The second page has the apps that the agent makes in the background: how far each one is, whether its tests passed,
and what it may do. You can try an app with practice files, read its code, ask for a change, and install it. Nothing
installs itself. See [Apps that the agent builds](../apps/builds.md).

### Copies

The third page has the changes that agents made on [copies of your files](../agents/copies.md). You look at them, and keep
or discard them.

## Scheduled

In **Scheduled** you write down what the agent should do later: once, every hour, every day, from Monday to
Friday, or every week. For example every morning at eight: *Read my notes and write what is due today into
today.txt*. Changes to a task save themselves. You can also just ask for it in the agent box: `every friday at five, sum up my notes`.

The agent then works on it as if you had asked at that moment, also when nobody is there. Its answer is in
the list, and in the agent box.

- **It gets no extra rights.** What needs your permission, such as a shell command, waits until you are back.
  A task that still waits is not started a second time.
- **Only you make tasks.** The agent, a guest, and an app that the agent changed have to ask you first, and
  the question shows the time and all the words.
- **SalmOS has to be running.** What was missed runs once after the next start, however often it was missed.
- While you look at the past in **History** and could still go forward again, a task changes nothing.

Tasks are not part of the history, so undo doesn't bring back one that you deleted.

## Activity

**Activity** shows how busy the computer is, how much of that is SalmOS itself, and everything that runs: what
the agent does, what waits for it, and shell commands. It measures only while its window is open.

*Used by SalmOS* has a line for SalmOS alone. The browser, and commands with other programs that SalmOS started, have
lines of their own while they run. The bottom of the window has the sum. The processor is counted as part of all
cores together. The parts of the browser share memory, which counts once on Linux and Windows. macOS doesn't tell how
much that is, so the number for the browser is too high there.

- **Pause** makes the agent wait. It keeps its requests and starts nothing new: no call to the model, no
  command, no scheduled task. What runs already comes to its end. The agent box and the button in the taskbar
  say *Paused*, and **Continue** in the box lets it go on. A restart doesn't end the pause.
- **Stop** ends the selected line: one request, or one shell command with all that it started.

Only you and your guests can pause the agent or let it go on.
