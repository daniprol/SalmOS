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

**Export** writes the app to `apps/` in your workspace, as one Lua file that anybody can read. Send that file, or
put it on the web and send the link. There is no store and no SalmOS server: any place with an `https` link to a
plain file works, such as a repository or a gist on GitHub, or your own website.

The first lines of the file say what is not in the code itself:

```lua
-- tags: health, home
-- may: fs_read, github.list_issues
app = { title = "Water", ...
```

`-- may:` lists the [capabilities](rules.md#the-app-table) and the tools of services that the app can use. It is a
limit: whatever the code says, the app gets nothing that is not in this line. An app that needs nothing has `-- may:
nothing`.

## Get an app from somebody else

Press the import button in the toolbar. Then

- paste a link and press ++enter++. The link to the page of a file on GitHub, or to a gist with one file, works too, or
- choose a file. SalmOS shows the Lua files in your workspace, so copy it there first.

![An app from a link: where it is from, what it can do, and its code below](../images/import.png)

You see where the app is from, each thing that it can do, when SalmOS asks you about it, and its code. Nothing is kept
until you press **Add to the drawer**. After that, the app never gets more than you saw. The author can change the
file later, but your app stays as it is. To get a new version, import it again.

The app stays somebody else's work:

- SalmOS asks before it writes or deletes a file, runs a command or uses a service. It can read the files of the
  workspace without a question, if that is in its list.
- The drawer shows where it is from.
- Its texts are [not from you](../agents/modes.md). An agent that looks at the app asks more, in every mode.

!!! warning "Look before you add"
    To show you the name and the abilities, SalmOS runs the first lines of the code, in the sandbox: it
    reaches no file, no network and no other window.

A [theme](../themes/make-your-own.md) is one file too. Send the JSON file, and the other person puts it in their folder `themes`.

## Where the files are

In `.salmos/apps`, one Lua file for each app, or in the folder of `--drawer`. The first line has the tags.
Apps and agents can't reach this folder. It is a normal folder, so you can back it up.

An app in there is still an app of the agent. If you trust it like your own, and want no more questions, move
the file to the folder `apps` next to the program. Read it first.
