# Files, the bin and the desktop

**Files** shows the workspace: the one folder that your apps and the agent can reach. It works like the file
managers that you know.

## Work with files

Click on a file to select it. ++ctrl++ and a click adds or removes one, ++shift++ and a click selects everything up
to there, and ++ctrl+a++ selects all of them. On a Mac, use ++cmd++ instead of ++ctrl++.

A right click shows what you can do, and most of it has a key too:

| To do this | Do that |
| :-- | :-- |
| Open it | Double click, or ++enter++ |
| Copy or move it to another folder | ++ctrl+c++ or ++ctrl+x++, open the folder, ++ctrl+v++ |
| Move it, faster | Drag it onto a folder in the table or at the left |
| Give it another name | ++f2++ |
| Delete it | ++delete++ |
| Make a folder or a file | The two buttons with a plus. A right click beside the files has them too |
| Put it on the desktop | **Add to the desktop** in the menu |

- **Paste never replaces a file.** When the name is taken, what you paste is called `plan (2).txt`.
- **A new name keeps the ending.** Write `plans` over `ideas.txt`, and the file is called `plans.txt`.
- **Several files are one step.** ++ctrl+z++ takes back a whole paste, move or delete. While
  a large copy is being made, undo waits for it.
- **Delete** moves things to the bin at once, without a question. An agent has to ask you first.
- **Copy works with your other programs too.** What you copy here can be pasted in the file manager of your computer. The other way round, use ++ctrl+v++.

## Bring files in

Drag files from your computer onto SalmOS. While you hold them, a label says what will happen where you are:

| Let go over | What happens |
| :-- | :-- |
| Files | They go into the folder that you see. This works with whole folders too |
| A letter that you write | They are attached |
| A Word file in Write | Pictures go into the text |
| The [agent box](../agents/overview.md) | They go along with your question |
| The desktop | They become icons |
| Any other window | One file opens in the app for it. Several show in Files |

++ctrl+v++ does the same with files that you copied in another program, and with a screenshot. They go to the window in front.

- **Only a copy comes in.** Your own files stay as they are, where they are. The copies are in the folder `Downloads`, if nothing else fits better.
- **++ctrl+z++ takes all of it back:** the copies, and what the app did with them.
- **An app never learns** where a file was on your computer. It gets the copy.
- An app that you made can [take files](../apps/widgets.md#files-from-outside) too.
- On Linux with Wayland, use ++ctrl+v++. Dropping doesn't work there yet.

## The bin

Deleted files and folders go to the **Bin**. Its icon is on the desktop.

- **Put back** moves something to the folder where it was. If that folder is gone, it comes back too, and if
  there is a new file with the name, both stay.
- **Delete for good** and **Empty the bin** make room on the disk. Nothing brings those files back, not even
  undo, so SalmOS always asks. No agent and no app of an agent can do it, not even with a question.

The bin empties only when you say so. It is the one of SalmOS, not the one of your computer: undo has to
find everything again, and a command of an agent must not reach it.

## Icons on the desktop

- **Move an icon** by dragging it to another place. In themes with a dock, this works in the dock.
- **Remove an icon** with a right click, or with ++delete++. The app is not gone: **App drawer** and ++ctrl+k++ still
  open it, and **Put all apps back** in the menu of the desktop brings the icons of SalmOS back.
- **Add an icon** for a file or folder in Files, or for an app of your own in the [app drawer](../apps/drawer.md):
  right click on it and choose **Add to the desktop**. The icon follows the file when you rename or move it in SalmOS.

Only you can change the icons. They are not part of the history, so undo is always about your work.

## Right click

It works nearly everywhere: on a text for **Cut**, **Copy** and **Paste**, on a title bar or a button in the taskbar for the
window, and on lists for what their app can do with a row. On most things in a window, **Ask the agent about
this** opens the agent box with that widget in it. The Menu key and ++shift+f10++ open the same menu without a mouse.
