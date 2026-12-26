# The app drawer

An app that the agent made lives in its window. Close the window, and only undo or History brings it back.
The **App drawer** keeps the ones that you like.

## Keep an app

Open **App drawer** and choose **Not saved** at the left. It has every app of the agent that is open and that
the drawer doesn't have yet. Choose one and press **Save**. The drawer keeps its code, together with all that the agent changed in it later.

It does not keep the data. A saved timer starts at 00:00 each time you open it, unless the app writes its
data to a file.

![The app drawer: tags at the left, the apps in the middle, and the chosen app at the right](../images/drawer.png)

A saved app opens with a double click, or with its name in the [Ctrl+K box](../get-started/finding.md). When
the agent changes it again, the drawer offers to save the new version, which replaces the old one.
++ctrl+z++ takes back all of this.

The agent's changes to an installed app, such as Notes, are not for the drawer. They stay in that window.

A larger app that the agent makes in the background comes into the drawer from [Builds](builds.md), when you install
it there.

## Tags

Choose an app and write some words with commas in the field at the right: `time, kitchen`. ++enter++ keeps
them. They appear at the left, and a click on one shows only those apps. ++ctrl+k++ finds tags too.

## Share an app

**Export** writes the app to `apps/` in your workspace, as one Lua file. Send that file to anybody.

To import one, copy the file into your workspace and press the import button in the toolbar. SalmOS shows the files that it
finds there. Choose one, and you see its name, what it may do and its code. Nothing is kept until you press
**Add to the drawer**.

!!! warning "Look before you add"
    To show you the name and the abilities, SalmOS runs the first lines of the code, in the sandbox: it
    reaches no file, no network and no other window. After that, the app has the same limits as one that
    the agent made. SalmOS asks before it overwrites or deletes a file or runs a command. It can read the
    files of the workspace without a question, if *read files* is in its list.

## Where the files are

In `.salmos/apps`, one Lua file for each app, or in the folder of `--drawer`. The first line has the tags.
Apps and agents can't reach this folder. It is a normal folder, so you can back it up.

An app in there is still an app of the agent. If you trust it like your own, and want no more questions, move
the file to the folder `apps` next to the program. Read it first.
