# Work on a copy

For something risky, such as "clean up my invoices", let the agent work on a copy of your files. Your own files
stay as they are. When the agent is done, you look at what it changed, and keep all of it, a part of it or nothing.

## Ask for it

Click on the mode in the agent box, and choose **Work on a copy**. The box then says *On a copy* for this
conversation, until you click on the ++x++ next to it. Now ask as always.

- The agent doesn't ask before it changes or deletes files, because they are only a copy. On Linux 5.19 or newer the same
  goes for shell commands, which are [confined to the copy](../how-it-works/permissions.md#shell-commands).
  Elsewhere a command could reach your real files, so the agent still asks.
- A command that wants to use the network still asks.
- Windows and [connected services](../get-started/connections.md) have no copy. The agent can look at them, but not
  change anything there.
- An agent can also decide by itself to work on a copy.

## Decide

Below its answer, the agent box says how much is different:

![An answer in the agent box. Below it: On a copy, 3 changed, 1 new, 1 deleted, your files are as before, and the buttons Look at it, Keep all and Discard](../images/copy.png){ width="420" }

**Look at it** opens the page **Copies** in the app [Agents](../get-started/apps.md#agents), with every file and every line that
is different:

![The page Copies with five files. One has no check mark, because the person changed it too](../images/copies.png)

- Files with a check mark are kept. Take it away from those that you don't want.
- With more than 500 changes, the files of a folder are one row, and their names stand below. Without the check mark, nothing in this folder is
  kept.
- A file that you changed too, since the copy was made, stands at the top without a check mark. You decide which version
  you want. SalmOS doesn't mix the two.
- **Keep** puts the files into your folder. This is one step in the [history](../how-it-works/history.md), so Undo takes all
  of it back.
- **Open in Code** shows one file with what is different between its lines, and there you can [correct it](#correct-it-first).
- **Discard** leaves everything as it is. For a week, **Bring it back** opens the copy again.

There is no hurry: a copy waits for you, also after a restart. When you ask for something else in the same conversation, the
agent goes on in the copy, and the box says *On the same copy*. Click on the ++x++ to ask about your real files.

## Correct it first

Often an agent is almost right. **Open in Code** opens the file of the copy in [Code](../get-started/code.md). New lines are green, and
those that are gone stand in red where they were:

![A file of the copy in Code. Seven red lines stand above two green ones. At the top: Change 2 of 3, Next, Put it back](../images/review.png)

- **Next** goes from change to change, and **Put it back** brings back your own lines in one place.
- Write over whatever you want, as in all files. It is still only the copy, and undo works there too.
- **Keep** on the page Copies then takes the file as you left it.

## Three attempts

**Try it three times** starts three agents with the same request, each on a copy of its own. At the end, the agent that you
asked compares them, and **Compare them** shows each one on a page of its own:

![Three attempts at the same request as tabs, with what the agent says about the second one](../images/attempts.png)

When you keep one, the others are discarded. Three attempts also use three times as many tokens. An attempt that changed no file
is not in the list.

## What is not in a copy

- **Private files**, such as `.env` and keys. The page names them.
- **Files larger than 200 MB**, and the folder `target` of Rust projects.
- **Large workspaces.** With more than 2 GB or 100,000 files there is no copy. The request then fails, and your files stay
  untouched.

The copies are in a hidden folder next to your workspace, and take as much space as your files. SalmOS deletes a copy
without changes at once, and those that you decided about after a week, or when there are more than six.
