# History and undo

There is one history for the whole desktop. ++ctrl+z++ takes back the latest step, whoever did it and
in whichever window.

## What is in it

- Changes to the model of an app: typing, a new task, a pressed button.
- Changes to the code of an app, made by an agent.
- Files that were written, and files that were deleted.

Changes with the same cause are one step. Saving a note changes the app and writes a file, and one
undo takes both back. Typing without a pause of 1.5 seconds is one step too.

## What is not in it

- What a shell command did.
- Opening, closing and moving windows, and the theme.
- What you look at in the built-in apps Files, Terminal, History and Settings, such as the chosen
  folder. Changes to their code are in the history.
- Changes in a window that you closed later. Undo passes over them.

## Go to any moment

Open **SalmOS > History**. The first tab shows every step, newest first. Click one, and the whole
desktop goes to that moment. The steps after it are marked *undone*, and you can go forward again. As
soon as you change something new, the undone steps are gone.

## When undo refuses

If another program changed a file after SalmOS wrote it, undo leaves the file alone and tells you.
It never destroys newer work.

Agents can't use undo and redo. They could undo your work and then change something, and then nobody
could redo it.

## After a restart

Windows, models, patches and the history are saved after every message, in one SQLite file. The next
start continues there, also with the folder that Files showed and the last lines of Terminal. If the agent was working when SalmOS stopped, it does not simply go on: the
window tells you that the work was interrupted, and you decide.
