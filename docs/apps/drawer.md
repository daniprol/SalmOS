# The app drawer

An app that the agent made lives in its window. Close the window, and only undo or History brings it back.
The **App drawer** keeps the ones that you like.

## Keep an app

Open **App drawer** and choose **Not saved** at the left. It has every app of the agent that is open and that
the drawer doesn't have yet. Choose one and press **Save**. The drawer keeps its code, together with all that the agent changed in it later.

It keeps what the app [remembers](rules.md), and says how much that is under **What is in it**. An app that remembers
nothing starts from the beginning each time that you open it.

![The app drawer: tags at the left, the apps in the middle, and the chosen app at the right](../images/drawer.png)

A saved app opens with a double click, or with its name in the [Ctrl+K box](../get-started/finding.md). When
the agent changes it again, the drawer offers to save the new version, which replaces the old one.
++ctrl+z++ takes back all of this.

The agent's changes to an installed app, such as Notes, are not for the drawer. You can
[keep them](patches.md#keep-a-change) in the app itself.

A larger app that the agent makes in the background comes into the drawer from [Builds](builds.md), when you install
it there.

## Skills

**Skills** at the left has what your agent knows how to do. You add them, read them and switch them off there. They have [a page of their own](../agents/skills.md).

## Tags

Choose an app and write some words with commas in the field at the right: `time, kitchen`. ++enter++ keeps
them. They appear at the left, and a click on one shows only those apps. ++ctrl+k++ finds tags too.

## What an app may do

The page of a saved app lists everything that it wants to do, with a box for each. Clear a box, and the app can't do that any
more, also in windows that are open. An app that isn't prepared for it shows an error then. Set the box again to give it back. You can never
give an app more than it asks for, and its folders are in its code, so you can't choose others here.

Some apps, such as a feed reader, **get data from websites that you add**. SalmOS asks you about each new one, and after your yes it is
in this list. Clear its box, and the app forgets the website. When you share the app, your websites are not in it.

## Updates

SalmOS looks once a day if the apps that you got from a repository or a link have a new version, and also when you
open **Updates** at the left. Nothing updates itself. For each app you see:

- **It wants more than before**, when it does: each new thing, where, and how it was until now.
- What the author says about the new version.
- [Who looked at this version](#checked-by-salmos).
- What changed in the code, line by line. [Your agent](#a-review-by-your-agent) can read that for you.

**Update** puts the new version in the place of the old one. Its data and your tags stay, windows that are
open go on with the new code, and what you took away from the app stays away. ++ctrl+z++ brings the old version back.
**Skip this version** waits for the next one.

An app from a file or from somebody you know has no address, so it has no updates. When you get the same app from Agora or
from its repository too, it has them from then on, and its data and tags stay. A plain Lua file has no version, so it never has
updates. Neither has an app that you got from a [tag or a commit](packages.md#addresses): it stays exactly as it is, and its page
says so. Get it again without the `@`, or from a branch, and it follows from then on.

## Share an app

Choose an app and press the share button. There are two ways without a SalmOS server, and each writes to `apps/` in your workspace:

- **A file**, such as `water.salmos`. Send it, or put it on the web and send the link. Any
  place with an `https` link to a plain file works, such as a gist on GitHub or your own website.
- **A repository on GitHub**: a folder with the code and a file `salmos.json`. Put it into a
  [public repository](packages.md#a-package-in-a-repository), and others get your app as `owner/repo`, or as
  `owner/repo/folder` when many apps share one.

When the app remembers something, such as your trips, you can send that along in the file. It is off at first,
because everybody who opens the file can read it. A repository never gets your data.

**Somebody you know** sends the app right to a [contact](../get-started/people.md). It appears on your page in their
People, where they press **Look at it** and see the same page as for every app from somebody else. This needs the server
that you both use, and an app of more than about half a megabyte doesn't fit through it.

All of them are [packages](packages.md). They have the code, and a list of what the app may do. That list is a limit: whatever
the code says, the app gets nothing that is not in it.

## Get an app from somebody else

- Write its [address](packages.md#addresses), such as `ana/trips` or `ana/apps/trips`, or paste a link into the field at the
  top, and press ++enter++. The link to the page of a folder or a file on GitHub, or to a gist with one file, works too.
- Or open a `.salmos` file with a double click in Files, or press the button at the left of the field, which shows
  the packages, Lua files and themes in your workspace.

![An app from somebody else: what it may do and where, before you get it](../images/import.png)

You see where the app is from, and two short lists: **What it may do** and where, and
[who looked at this version](#checked-by-salmos). Below them is its code. **Try it first** opens the app in a window
with practice files, where it can't reach anything of yours. Nothing is kept until you press **Get it**. After that,
the app never gets more than you saw.

If you have this app already, the version that you get takes its place, and your data and tags stay. When you or the agent changed
the code, the new one goes beside it instead. When you have exactly this version, its page offers **Open**.

The app stays somebody else's work:

- SalmOS asks before it overwrites or deletes a file, runs a command or changes something at a service, and
  [once for all that it reads](../get-started/connections.md#one-question-for-an-app) at one. If its list says in which
  folders it stays, it can write there without a question, and the same goes for data from the websites in the list.
- The drawer shows where it is from.
- Its texts are [not from you](../agents/modes.md). An agent that looks at the app asks more, in every mode.

!!! warning "Look before you get it"
    To show you the name and the abilities, SalmOS runs the first lines of the code, in the sandbox: it
    reaches no file, no network and no other window.

A [theme](../themes/make-your-own.md#share-a-theme) is one file too, and comes in the same way.

### Checked by SalmOS

The maker of SalmOS looks at some apps, and marks them as **Checked by SalmOS**. You see it on the page of an app under
**Who looked at version …**, also when you paste a link, and in Agora, on the website, and in the list of your apps.

- **It is for exactly this code.** SalmOS compares the files that it got with those that were checked. When one letter is
  different, there is no mark. The next version has none either until somebody looks at it, and its page says which version was checked.
- **Most apps don't have it, and nothing is wrong with them.** Nobody has to ask for a check, and publishing doesn't wait for one.
- **It gives an app no rights.** Somebody can miss something. What keeps you safe is the list of what an app may do.

SalmOS gets the list of all marks and looks in it by itself, so the server doesn't learn which apps you look at. An app from a file or
from a link outside of GitHub can't have a mark.

### A review by your agent

**Review with my agent** lets your own agent read the code before or after you get an app. It starts only when you press it, and
uses the model that you chose in Settings. You see:

- each odd place, with the lines of the code. This comes first, right below the name of the app, and **Get it** or **Update** is
  then no longer the highlighted button,
- what the app does,
- whether it needs what it wants to do.

![What the agent found in the code of an app: it sends a diary to a website](../images/app-review.png)

The agent can only read this one app. It has no other tool, sees nothing of yours, and the app doesn't run meanwhile. When you
reviewed a version before, the agent begins with what changed since, and can still read everything. The review stays on your
computer.

!!! warning "Advice, and no proof"
    A model can miss something, and what it reads can try to fool it. SalmOS makes sure that the agent has read every line that is new, shows the
    lines themselves, and says when a line was too long to read. It never says that an app is fine, and never gives it a right.

There is no review of a [compiled app](webassembly.md). Nobody can read its program, and nothing proves that it was made from the
code that its author shows.

## Agora

<!-- The notes of version 0.4.0 link here. -->
<a id="discover"></a>

Agora is a list of apps, [skills](../agents/skills.md), themes and workspaces that people published. It is at the left of the drawer, and
comes from the [online server](../reference/server.md) of SalmOS.

![Agora: one large card, the kinds of apps, and a card for each app](../images/agora.png)

Choose a kind, or write some words into the field at the top and press ++enter++. A click on a name opens the same page as
above: what the app may do, **Try it first** and **Get it**. Some are [checked by SalmOS](#checked-by-salmos). The number says how many people use an app. The server counts
you once for each app, and can't tell who you are or what else you use.

### Publish your app

Press the share button of an app, then **Publish…** on the card Agora. The code stays in your own public repository on
GitHub, and one button leads you there:

1. **Write its files** puts `salmos.json` and `app.lua` into `apps/<app>` in your workspace. Your data is not in them.
2. Put both files into the repository, at the top or in a folder, and write where that is, such as `ana/apps/trips`. The agent
   can do that with git, if git is signed in on your computer.
3. **Check the repository** looks if the same files are there.
4. **Sign in with GitHub**, only the first time. The repository has to belong to your account, not to an organization.
5. **Publish** tells the server. From now on, everybody can find the app.

For a new version, do the same with another number. To take the app out again, remove its `salmos.json` from the repository,
press **Check the repository**, and then **Take it out of Agora**.

Each folder is an app of its own in Agora. With a branch in the address, such as `ana/apps/trips@stable`, everybody gets the app from
that branch, and with a tag exactly that version. Publishing another version of the same folder replaces the one before.
SalmOS 0.4 only knows `owner/repo`, so it doesn't show apps with a folder or a version. SalmOS 0.5 and before don't show skills.

![Publishing an app: the form, how others will see it, and what is done](../images/publish.png)

## Where the files are

In `.salmos/apps`, one Lua file for each app, or in the folder of `--drawer`. The first lines have the tags, where
the app is from, and what it may do:

```lua
-- tags: health, home
-- package: { "id": "water", "version": "1.2", ... }
-- may: fs_read, github.list_issues
app = { title = "Water", ...
```

A [compiled app](webassembly.md) has one line instead of the code. Its program is in the folder `programs` beside it.

Apps and agents can't reach this folder. It is a normal folder, so you can back it up.

An app in there is still an app of the agent. If you trust it like your own, and want no more questions, move
the file to the folder `apps` next to the program. Read it first.
