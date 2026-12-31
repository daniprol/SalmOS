# History and undo

There is one history for the whole desktop. ++ctrl+z++ takes back the latest step, whoever did it and
in whichever window.

## What is in it

- Changes to the model of an app: typing, a new task, a pressed button.
- Changes to the code of an app, made by an agent.
- Files and folders that were made, copied, renamed, deleted, or put back from the
  [bin](../get-started/files.md#the-bin).
- Files in the workspace that a command of the agent changed.
- What you save, tag, import or remove in the [app drawer](../apps/drawer.md).
- Windows that were closed. Undo opens them again with everything in them: unsaved text, changes by
  the agent, and also a whole app that the agent made.
- What an agent arranged on the desktop: a window that it opened, moved, resized or hid, and a new
  theme. Undo leaves alone what you moved or chose yourself since then.

Changes with the same cause are one step. A task in To-do changes the app and writes a file, and one undo
takes both back. What an app does by itself right after a change is part of it too: Notes saves a second
after the last key, and undo takes back the words and the file together. Typing without a pause of 1.5 seconds is one step too.
The same goes for all that [Codex or Claude Code](../agents/other-agents.md) did to your windows for one request.

The history keeps the last 1000 changes, more or less.

## What is not in it

- What your own commands in Terminal did, and whatever a command did outside the workspace.
- Windows that you open or move yourself, a theme that you choose, and the icons on the desktop.
- What you delete for good in the bin.
- What you look at in the built-in apps Files, Terminal, History, Settings and Code, such as the chosen
  folder. Changes to their code are in the history. Your own apps can [do the same](../apps/rules.md#the-app-table).

## Go to any moment

Open **History**. It shows every step, newest first. The picture says which app it was in, or that the agent
did it. Move the slider, and the whole desktop goes to that moment. A click on a step does the same. **Back to
now** brings you back, and nothing is lost: the steps after the moment are marked *undone*. As soon as you
change something new, they are gone.

Only you can end them. While you look at the past, a clock goes on ticking without a step in the
history, and an agent that wants to change something is refused and told why. If you want its help
from there, ask it: a new request is a new start.

At the right is what the selected step changed: lines of a file, the code of an app or its data. Below the list
is who did it and when, and for the agent also why, such as *because of the request “add a word count”*.

The buttons at the right of the toolbar search in the steps, show only those of the agent, or show every event.
++ctrl+k++ finds steps too, and opens History with the one that you choose.

The two arrows in the taskbar undo and redo one step. Rest the mouse on one to read which step that is.

After the agent changed texts, data or the code of an app, its answer has the button **Show changes**
beside **Undo**. It opens History with the changes of this request.

## Take back one request

**Undo** in the agent box and in [Agents](../get-started/apps.md#agents) takes back everything that the agent and
its helpers changed for one request. You or other agents may have gone on in the meantime.

- If nothing else happened since then, the desktop goes back in the history, and redo brings all of it again.
- Otherwise, the history gets one new step, such as *Took back: Saved a.txt*. ++ctrl+z++ takes back this step
  too, and then the work of the agent is there again.

Later work of somebody else always stays. So some changes of the agent can stay too:

- A file that somebody changed, renamed or deleted afterwards, also when it was another program.
- An app that somebody used afterwards. But if the agent changed only its code and you changed only its
  data, the old code comes back and your data stays. The same goes for the other way round.
- An app whose window is closed now.
- A window that the agent opened and that somebody used afterwards. It stays open.
- Files that a command changed when there is no copy of them.

The front window tells you what stayed and why. The list of steps in Agents has it too. What the agent sent to a
website can't be taken back, and nothing tells you about that.

## Files that a command changed

When you allow a command that you did not write yourself, SalmOS first copies the files of the workspace
to a [hidden folder next to it](permissions.md#files). Afterwards it keeps the copies of the files that the command changed or deleted. All of them
are one step in the history, such as *A command changed 3 files*. This works for every kind of file, also for photos.

It has limits:

- Files over 50 MB have no copy. If the workspace has more than 200 MB, the smallest files get theirs
  first. The step names the changed files that undo can't bring back.
- With more than 100,000 files and folders in the workspace, nothing is copied. The history
  then has the step *A command ran. There are no copies, so undo can't take it back*.
- If you go back in the history while the command runs, it gets no step either, so that you can still redo.
- Links, and files outside the workspace, are not covered. Neither is anything that a command did
  elsewhere, for example on the network.

A workspace with 20,000 small files makes a command about half a second slower.

## When undo refuses

If another program changed a file after SalmOS wrote it, undo leaves the file alone and tells you.
It never destroys newer work.

Files are replaced as a whole. If the disk is full in the middle of a write, the old file is still
there, and Notes says *Could not save* and keeps your text.

Agents can't use undo and redo. They could undo your work and then change something, and then nobody
could redo it.

A [guest](../sharing.md) can use both. But when the undone steps are not all their own, a guest can't change
anything until somebody redoes them, or you do something new.

## After a restart

Windows, models, patches and the history are saved after every message, in one SQLite file. The next
start continues there, also with the folder that Files showed and the last lines of Terminal. The file
keeps the latest 2000 events or a few more.

If the agent was working when SalmOS stopped, it does not simply go on: the window tells you that the
work was interrupted, and you decide.

If an app can't start any more, for example because of a mistake in `notes.lua`, its window says why.
Nothing in it is lost. Repair the app and start SalmOS again, and the window is as it was.
