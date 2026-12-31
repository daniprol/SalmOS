# Permissions and safety

Every command of every app and agent passes one check before it runs. The check has two parts.

## 1. May this app do it at all?

An app lists its capabilities. A command outside the list fails, whoever asked for it.

| Capability | Allows |
| :-- | :-- |
| `fs_read` | List folders, find files and read them |
| `fs_write` | Create and overwrite files |
| `fs_delete` | Move files and folders to the bin, and put them back |
| `shell` | Run shell commands |
| `ask_agent` | Ask the agent for help |
| `web` | Use web pages. Only Browser has it, and the app drawer for links to apps |
| `mail` | Use your mail. Only [Mail](../get-started/mail.md) has it |
| `show_mail` | Show letters of Mail in its window, as [a part](../apps/widgets.md#partid-app-show) that the app can't read |
| `show_apps` | Show parts of other apps in its window, and say what they show. It gets nothing of them |
| `chat` | Talk on chat networks. Only [SalmIRC](../get-started/chat.md) has it |
| `desktop` | Control other windows and the desktop |

The tools of [services that you connected](../get-started/connections.md) are not a capability. An app lists each
tool that it uses in `services`, and it works only when you switched it on.

An app can also say which folders it uses, and which websites it gets data from: see
[`folders` and `sites`](../apps/rules.md#the-app-table). Everything else is refused, whoever asked for it. An app such as a feed reader can let you
[add websites](../apps/commands.md#websites-that-the-person-adds): each new one is a question, and nothing is sent before your answer.

A live patch can't add to these lists. An agent can write a *new* app with any capabilities, but that
app is agent code, so the second part applies.

## 2. Does a person have to agree first?

| Action | You, in an app with its original code | Everybody else |
| :-- | :-- | :-- |
| Read a file, create a new one, copy one, make a folder | Runs | Runs |
| Copy a folder, because something private can be in it | Runs | Asks |
| Overwrite or rename a file | Runs | Asks |
| Run a shell command | Runs | Asks |
| Follow a link, go back, reload, open or choose a tab, look at a page | Runs | Runs |
| Open an address or a link to an app, send a form, press a button of a page or a link that only runs a script | Runs | Asks |
| Get data from a website that the app lists | Runs | Asks |
| Get data from a new website, with an app that lets you add some | Asks | Asks, in every mode |
| Close a tab of the Browser | Runs | Never |
| Open a page in your own browser, where your logins are | Runs | Never |
| Delete a file or folder, which goes to the bin | Runs | Asks |
| Put something back from the bin | Runs | Asks |
| Delete something in the bin for good | Asks | Never |
| Write, rename or delete a hidden file, such as `.git/config` | As above | Asks |
| Read a private file, such as `.env` | Runs | Asks |
| Read something at a connected service, such as GitHub | Runs | Asks, an app [once for all that it reads there](../get-started/connections.md#one-question-for-an-app). The agent itself doesn't, until it has something that is not from you. A request from a guest, or from an app that an agent made, isn't from you either |
| Let [Codex or Claude Code](../agents/other-agents.md) run a command or read a page, in its copy of the files | | Only these two can ask, and they ask each time, or once for a request |
| Change or send something at a connected service, or use a tool of [a server that you added](../get-started/connections.md#what-an-added-one-may-do) before you said that it only reads | Asks | Asks |
| Say something on a [chat network](../get-started/chat.md), or connect to one | Runs | Asks each time, in every mode. The words of an agent begin with `[AI]` |
| Move, mark or delete [mail](../get-started/mail.md), or put a file into a letter | Runs | Asks |
| Send a letter, answer an invitation, leave a mailing list, change an account | Runs | Never |
| Go on by itself when something happens, see [work that takes weeks](../agents/long-work.md) | | The agent asks, and again for each new sender, event or file. Nobody else can |
| Make, change, start or delete a [scheduled task](../get-started/apps.md#scheduled) | Runs | Asks |

"Everybody else" is an agent, a remote guest, and also *you* in a window whose code an agent changed.
You can't know what a button does after somebody rewrote it, so your click is not a yes. The question
then says who really asks: *Code changed by the agent in Notes wants to delete notes/Groceries.txt*. An app that
is not one of the original ones asks with its own name: *The app Trips wants to overwrite trips.txt*.
It makes no difference what made that code run: a click, a timer or the result of a command.

**An app that you installed and that says where it stays asks less.** You saw its folders and websites before you pressed
**Get it**, **Install** or **Save**. So it creates, overwrites and renames files in its folders, and gets data from its websites, without a
question each time. Hidden and private files, deleting and everything else ask as before. That ends when
an agent changes the code of the window, until you save the new version.

This table is for the mode Ask, which every conversation begins with. For what an agent does itself, you can
choose [another mode](../agents/modes.md) in each conversation. Code that an agent wrote always has these rules.

**Content that is not from you.** SalmOS marks the files and windows that got something from a web page, from a command
that may use the network, from a letter, from a connected service, or from a guest. Code of an agent that has such a mark also asks before it makes
a new file, and an earlier **Allow for this request** no longer counts for it. The marks are names of files, so a copy that you make in another
program has none.

Before a file is overwritten, the question shows the change: the old text beside the new one, and only
the parts that differ. If the agent wants to overwrite several files in one go, they are all in one
question. **Allow once** counts for exactly the texts that you see, and **Allow for this request** for
everything else that the agent writes to these files until it is done. If a file changes while the
question is open, for example because you edit it, SalmOS asks again with the new comparison.

![The question before the agent overwrites a file, with the new line](../images/question.png){ width="420" }

Questions about a request to the agent wait in the [agent box](../agents/overview.md#when-it-asks-you-first), and you
can go on with your work. The question of an app covers the desktop, because you just did something in
that app.

Code from an agent also asks before it closes another window or moves through your history. A widget with an
`os.` id has the same limits as a command, so a button called *Save* can't be an undo.

A command in Terminal is yours only if you typed or pasted it. When an agent or a guest wrote any part of
the line and you press ++enter++, SalmOS asks, until the line was empty once. Pasted lines never run by
themselves: they wait for ++enter++ too.

Only you and your guests can stop a command that is running, pause the agent or let it go on. Code from an
agent has to ask. And only you can type into a program that is running, because a program does whatever it
is told: a guest or an agent could otherwise wait until you start `python3`.

What a command writes can go on to the agent, with [`| ?`](../get-started/terminal.md). Only you can do that. The
output is data for the agent, and what the agent then wants to do passes the same check as always.

An address or a form in the Browser works like the line in Terminal: one word of somebody else in it is
enough for a question, which shows all that would be sent.

Only you can answer, here or on [another computer of yours](../devices.md). A remote guest sees the question without buttons. No app,
agent or remote guest can send that answer, and the OS rejects an app that tries to create the question
itself.

After you press **Deny**, the window can't ask again until you use it: type in it or press one of its
buttons. So no app can wear you down.

## Apps from somebody else

An app that you [import](../apps/drawer.md#share-an-app) is code that a stranger may have written, in Lua or [compiled](../apps/webassembly.md).
SalmOS treats it like an app of the agent, from the first time you open it and for ever: the same sandbox,
and the same questions as for "everybody else". Before it is in your drawer, you see its code and what it
may do, and it never gets more than that. For an agent, the texts in such an app are
[not from you](../agents/modes.md). An agent can't put anything in your drawer, change what is there, or import an app.

The mark [Checked by SalmOS](../apps/drawer.md#checked-by-salmos) and a [review by your agent](../apps/drawer.md#a-review-by-your-agent) help you to
decide if you want an app. They change none of these rules.

A [skill](../agents/skills.md) from somebody else is only text for your agent. It gets no right at all, and an agent that has read it asks more, until
you say that you have read it too.

## Closing windows

An agent can close only the apps that it made. You and your guests can close every window, and undo
opens it again.

## Files

Apps and agents reach one folder, the workspace. A path that leaves it is refused, also through a
symbolic link. Only text files can be read and written: up to 1 MB as a whole, and up to 10 MB in parts and in an editor.

Deleted files go to a hidden folder next to the workspace, so undo can bring them back. The app
[Bin](../get-started/files.md#the-bin) shows them, and only you can empty it. For the workspace
`~/SalmOS` it is `~/.SalmOS-trash`. A confined command can't reach it. When nothing can move there, for example
because the workspace is a disk of its own, deleted files go to `.trash` in the workspace, and undo can't take back
[what a command changed](history.md#files-that-a-command-changed).

Photos and PDFs are read by a separate process that has none of your keys and little time and memory. On
Windows only its time has a limit. See [Viewer](../get-started/apps.md#viewer).
When an agent or an app reads one, the same kind of process does it. What it says then counts as foreign, wherever the file is from, because
others made most of these files, and a page can have words that you don't see.

The workspace can't contain the folder with the apps, the app drawer, the themes or SalmOS's own data. An agent could
otherwise install an app that you trust. SalmOS refuses to start then, and says which folder it is.

## Shell commands

A command that you did not write yourself is confined to the workspace. That is every command of an agent, in each
of its [modes](../agents/modes.md), and also those of a guest, a scheduled task, an idea of the agent that you chose, and an app whose
code is from an agent or from somebody else. Your yes doesn't change that. What you type into Terminal is free, and
so is the button of an original app: they can do what you can do.

| A confined command can | It can't |
| :-- | :-- |
| Read and change files in the workspace | Read or change other files of yours, such as `~/.ssh`, your documents or the keys and the history of SalmOS |
| Use the programs of the system, and tools in your home such as Rust, Node or `uv` | Use `sudo`, or ask other programs such as Docker for help |
| Use a home of its own, which is empty and gone afterwards | Find your settings there, such as `~/.gitconfig` |
| Use the network, when it asked for it and you or the mode allowed it | Use the network otherwise |

The question before it runs says which of the two it is:

> The agent wants to run a shell command
>
> The command is confined to your SalmOS folder and has no network.

A line that somebody else wrote in Terminal can always use the network after your yes, because a line can't say
whether it needs it.

The Linux kernel enforces this, with [Landlock](https://docs.kernel.org/userspace-api/landlock.html) for the files and
seccomp for the network, so there is nothing to install. If a command can't be confined although this computer could do it
at the start, it doesn't run.

All commands but your own in Terminal stop after 30 seconds. None sees the environment variables of SalmOS, such
as an API key.

## Agents outside of SalmOS

[An agent in your terminal](../agents/from-outside.md) gets the windows that you choose, and only those of apps that can't reach further than their own window: apps that use files at
most. It always counts as an agent that has read something from elsewhere, so it asks before it changes a file, in every mode. It can't close, move or share windows, change
settings or answer questions.

## The code of apps

App code runs in a sandbox, in Lua and in [WebAssembly](../apps/webassembly.md). It has no access to files or the network.
It can read the clock and nothing else of the system. One call may use 64 MB of memory, and is stopped when it takes too
long: after a second in Lua, and after a billion steps in WebAssembly.

An app in WebAssembly can ask to work on large files beside the desktop. SalmOS checks each file as if the app read it, and the
program gets these files only for this one piece of work, and only to read them. It has 256 MB of memory then, and stops after two
minutes, or as soon as its window closes.

## The limits, honestly

!!! warning "Not every computer can confine a command"
    On macOS, Windows and a Linux before 5.19, a shell command that you allow can read and change every file that
    you can, and use the network. The question says so: *This computer can't confine the command*. Read the
    command before you press **Allow once**. Undo only
    [brings back files in the workspace](history.md#files-that-a-command-changed).

- **A confined command can still do harm in the workspace.** It can delete everything there. Undo brings back
  [what it has copies of](history.md#files-that-a-command-changed). It can also write a script or a hook of git that
  *you* run later.
- **What it starts ends with it.** On a Linux before 6.12, a program that hides on purpose can go on in the background. It stays confined,
  and SalmOS follows no link that it puts in the way of a file.
- **What it can send, it can send anywhere.** With the network, a command can upload any file of the workspace and
  reach programs that listen on this computer or in your home network.
- **It can see that a file exists** outside of the workspace, how large it is, and which programs run. If a file is
  yours, it can change who may open it. It can't read or change what is in it.
- **It can stop your other programs** on a Linux before 6.12.
- **A few programs don't work inside**, such as `multiprocessing` in Python, because they share memory in a place that
  is for all programs. Run them yourself in Terminal.
- **Text can try to fool the agent.** A file or web text can contain instructions. The agent is told
  to ignore them, and models sometimes fail at that. The questions above are what protects you.
  Agents follow links without a question, so a page could learn a little from *which* of its links an
  agent chooses. They only open the address of the link, and nothing runs that the page does on a click. A few websites
  do something as soon as an address is opened, such as sign you out.
- **Reading is hardly ever asked.** An agent can read every text file in the workspace but those whose names look
  private, and what it reads goes to your model's provider. Don't put secrets there.
- **Sharing is encrypted only with `quic://`.** Without it, the connection is plain `ws://`. See
  [Share a desktop](../sharing.md).
- **Your other computers count as you.** Whoever sits at one of your [devices](../devices.md) can use this desktop and
  answer its questions. Remove a device that you lost.
- **The history is not encrypted either.** `.salmos/salmos.db` holds the last events and changes, with
  the text that you typed. What you type on a web page as it really looks is not there, and the text of the
  page isn't either. The addresses are.
