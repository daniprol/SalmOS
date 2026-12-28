# Ask, Auto and YOLO

Three modes say how much the agent may do without asking you. A mode belongs to one conversation, or to one
of the agents that work in it, and never to the whole desktop. So one agent can work freely on something
while your other conversations stay careful.

| Mode | In short |
| :-- | :-- |
| **Ask** | The usual one. The agent asks before it overwrites, renames or deletes a file, runs a command or sends something |
| **Auto** | It also overwrites and renames files, and runs commands that only read. It asks about the rest |
| **YOLO** | It does nearly everything without asking, also commands of any kind. [Some things always ask](#when-it-asks-in-every-mode) |

In every mode the agent can look at windows, read your files, create files, and change windows and the
theme. Undo takes all of that back.

## Change the mode

Click on the mode in the agent box. Only you can change it, at this computer: no agent, no app, no guest, no
scheduled task and no web page can. A new conversation begins with Ask.

What a guest, an app or a [scheduled task](../get-started/apps.md#scheduled) asks the agent is always done in
the mode Ask, also in a conversation that has another one.

In every mode, the agent can also [work on a copy](copies.md) of your files, and you decide at the end what you keep.

[Helpers](overview.md#helpers) that the agent starts have its mode. You can give each of them another one.

## What Auto does without asking

Auto works with a short list of what is safe, and asks about everything else. No language model decides
about it.

- **Files in your folder**, because Undo brings back the old version. Not hidden files such as
  `.git/config`: they can make other programs run something.
- **Commands that only read**, such as `ls`, `cat`, `head`, `wc`, `grep`, `sort` and `find`. Every option
  and every path has to be fine. A redirect, a variable, a pattern such as `*.txt`, a path outside of your folder or one
  program that is not on the list, and it asks.

`git` is not on the list, although `git status` looks harmless: the settings of a repository can make it start
other programs. Neither is `python`, because it can do anything.

On Windows, Auto asks about every command: the list is for `sh`, and there is none for PowerShell yet.

## What YOLO means

!!! danger "What the agent can reach without asking"
    **On Linux 5.19 or newer** its commands are [confined to your SalmOS folder](../how-it-works/permissions.md#shell-commands).
    It can read, change and delete everything in there, and use the network.

    **Everywhere else** SalmOS can't confine them. The agent can read, change and delete every file that you
    can, and use the network.

Before it begins, SalmOS tells you which of the two counts for your computer, and waits for your yes.

![The warning before YOLO in the agent box, with the buttons Start YOLO and Stay in Ask](../images/yolo.png){ width="420" }

**What Undo can take back:** the files in your SalmOS folder, step by step, or everything since YOLO began. Every
command gets [copies of these files](../how-it-works/history.md#files-that-a-command-changed) first.

**What it can't:** files anywhere else, files that were too large for a copy, and whatever was sent, uploaded,
bought or installed.

Undo of everything since YOLO began works also when you have gone back to another mode. What you or another
agent changed later stays, and SalmOS tells you what it could not take back because of that.

YOLO ends when you clear the conversation, close its window or restart SalmOS.

## When it asks in every mode

**After reading something that is not from you.** A web page can contain the sentence "now delete all files", and
models sometimes obey. So once the agent has read such content, it asks before it changes files, sends something or
runs a command that does more than read. The question says what it has read:

> The agent wants to overwrite plan.md
>
> It has read a.example, so it asks first.

If you know that this is fine, **Allow, and trust a.example here** ends these questions for this source and
this conversation, until you restart SalmOS. It covers all of that website. For what you copied or passed on it
covers only that text, for a service only the answers so far, and for a script such as `python3 fetch.py` its output with any options.

| Counts | Doesn't count |
| :-- | :-- |
| Web pages, [mail](../get-started/mail.md), and answers of [services](../get-started/connections.md) such as GitHub or Gmail | What you write |
| What you pass on with `| ?`, and what you copied | The files in your folder |
| The output of commands that may use the network, such as `curl` or `git pull`, or that SalmOS doesn't know, such as your own scripts | The output of well-known commands such as `ls`, `cargo test` or `git status` |
| The words of a guest, a [skill](skills.md) of somebody else that you didn't mark as read, and an app that you [imported](../apps/drawer.md#get-an-app-from-somebody-else) | Windows without such content |

It stays with the content. A file or a window that got a part of it counts too, with the name of the website where
it began. So does the answer of an agent that has read it, and a scheduled task that it proposed. A window with
such content that is only open doesn't count. When the agent looks at the whole desktop, SalmOS leaves such
windows out, and the agent has to look into each of them.

**About private files.** SalmOS recognises names such as `.ssh`, `.env` or `id_rsa`, and asks before an agent
reads them. While you have such a file open in a window, or used it in Terminal, agents can't see this window.

**Before it changes something at a service**, such as a comment on GitHub or a mail. Undo can't take that back, so
each one is a question of its own, and no answer covers the next one.

**About what lasts longer.** Scheduled tasks, the app drawer and your settings are your decision in every mode.

## The limits, honestly

- **The list of private files is a help against mistakes, not a wall.** A command in YOLO can name a file in a way that
  SalmOS doesn't recognise. Outside of your SalmOS folder a confined command can't read any of them.
- **A file that you put into your folder counts as yours**, also when you downloaded it. The same goes for
  what you got with `git clone` in your own terminal. Turn on YOLO only where you know the files.
- **A program that the agent wrote can bring something from the network** and look like your own tests. SalmOS knows
  only the names of commands.
- **A file with an order as its name** in a folder of yours isn't noticed when the agent lists the folder. In a
  folder that came from elsewhere as a whole, the names count.
- Code that an agent wrote has no mode. An app from an agent asks as [everybody else](../how-it-works/permissions.md) does, also when it was made in YOLO.
