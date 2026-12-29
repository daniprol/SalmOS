# Share a window or a desktop

Another computer can show one of your windows, or your whole desktop, and work on it with you. SalmOS doesn't
send a video. It sends the widgets as data and then only what changed. The other computer draws them itself, so
the picture is sharp and scrolling is immediate.

For a second computer of your own, there is an [easier way](devices.md) that you set up once.

The two computers can have different versions of SalmOS. What the older one doesn't know yet is a line that says **This part
needs a newer SalmOS**, and all else works. The strip below the title says who has to update. A computer with 0.6.0 or
older still loses the connection then, so update that one first.

## Share one window

1. Click with the right button on the title of the window and choose **Share…**.
2. Choose whether the others may only **watch**, or **use it with you**.
3. Click **Copy a link** and send it to them. When you [know somebody](get-started/people.md) in People, choose them below
   **With whom** instead and click **Invite**. They find the invitation in People, with a button that opens it.

They see this window and nothing else of your desktop. A strip below its title says who has it, with
**Stop sharing**. It is over when you click that, when you close the window, or when SalmOS ends.

When you let them use it, what they change is saved without a question, and Undo takes it back. Everything else asks
you: deleting files, running a command, or changing a private file such as `.env`.

Some windows can't be shared, because they are about all of your computer: Settings, People, Mail, SalmIRC, History,
the app drawer and the like. The same goes for a window in which a command runs.

## Open a window that somebody shares

Open **People**, choose **Shared**, and paste the link into **Join somebody else**. The window opens on your desktop
like any other, in your theme. You can move it, make it larger, and minimize it. A strip says whose computer it is
from, with **Leave**.

- The app runs on the other computer. When that one doesn't answer, the window keeps what it showed, and
  **Try again** connects again.
- Your agent can change how the window looks for you. The other person doesn't see that.
- The window is gone after a restart. Use the link again.

The link leads to an address in the network of the other person. Over the internet, you both need a VPN, or a port that
their router lets through.

When you both type in the same text at the same time, SalmOS puts both changes together.

## Share a workspace

A workspace is a second desktop for one thing that you do, such as a trip. It has windows and files of its own, and you
can share all of it with one link.

1. Open **People** and choose **Shared**. Below **New workspace**, type a name and click **Create**.
2. SalmOS goes there. Open the apps that you need, as always.
3. In **People**, choose the workspace and click **Share…**, as for one window.

The taskbar now has a list with **My desktop** and your workspaces. Choose one to go there. A number behind a name says
that somebody wrote there while you were away.

- Others see all windows of the workspace, also those that you minimized, and nothing of your other desktops.
- An app in a workspace has only the files in its folder, such as `Workspaces/Lisbon trip`. To put something in, copy it
  in Files and paste it there. Commands don't run in a workspace, because they could reach all your files.
- Settings, Mail, the browser, the terminal and other windows about your whole computer are on every desktop. The others
  never see them.
- An app remembers different things in each workspace. Its To-do list is not your own To-do list.
- **Remove** closes its windows and ends its links. The folder stays.

### Join a workspace

Paste the link in the same place as for a window. The workspace appears in your taskbar with the windows of the other
person. Arrange them as you like: only you see it that way. When you close one of them, it is only minimized for you.
What you open yourself goes to your own desktop. **Leave** in People ends the visit.

The taskbar says who is there and what they look at, such as `With Marta (Notes)`.

### Talk

Every workspace has the window **Talk**, where everybody writes to each other. It has nothing to do with SalmIRC: the
lines stay on the computer that has the workspace, the last 500 of them. Nobody sees what you type until you press
++enter++. Undo doesn't take back what somebody said.

### Put an app into the talk

Click **Add an app** in Talk and choose one, such as **Poll**. It appears between the messages, live: everybody votes
right there, and all see the result at once. **Open as a window** shows the same app in its own window, only on your
screen. Undo works as in any window.

The menu has the apps that are made for it: Poll, To-do, and those in your App drawer with
[a card](apps/rules.md#a-card-in-a-talk).

## A workspace as one file

**Save as a file** on the page of a workspace in **People** writes all of it into one file, such as
`Lisbon trip.salmos`: its windows with what is in them, and its files. Choose whether the files and the talk go along.
Send the file as you like, or keep it.

To open one, copy it into your SalmOS folder, open the **App drawer**, and choose the file with the button at the top
left. You see the windows in it and what its apps may do, before anything happens. **Open** makes a workspace of your
own out of it. It has nothing to do with the old one: what you change stays with you.

Files that may have a key in them, such as `.env`, and hidden files never go along. More than 40 MB don't fit.

## Share the whole desktop

```bash
salmos --server 0.0.0.0:7070
```

SalmOS prints two links: one for people who may only **watch**, and one for people who may **use** it.
Send one of them to the other person.

### Open it

```bash
salmos --connect 'ws://192.168.1.20:7070/?token=...' --name Ana
```

Use the whole link, in quotes. `--theme win95` changes the theme on your screen only.

### Who may do what

| | Watcher | Guest who uses it |
| :-- | :-- | :-- |
| See all windows, live | Yes | Yes |
| Use apps, move and close windows, undo | No | Yes |
| Open the files in your SalmOS folder | No | Yes. Private ones, such as `.env`, only after *you* allow it |
| Ask your agent | No | Yes, with your model and your key |
| Run a command, or overwrite a file | No | Only after *you* allow it |
| Answer permission questions | No | No |

While SalmOS asks *you* something, your guests see the question without buttons and wait for your answer.

Everybody works in the same windows. What a guest does has their name in the history, and
undo works on it too. A guest can go back in the history, but what somebody else did can always be redone: until
then, or until you go on, the guest can't change anything. Scrolling, open menus and the text cursor
are private to each screen. The taskbar says who else is here and which window they look at, such
as `With Ana (Notes)`.

## Keep it safe

There are two ways to connect. What people see and may do is the same with both.

| | `--server 0.0.0.0:7070` | `--server quic://0.0.0.0:7070` |
| :-- | :-- | :-- |
| Protocol | WebSocket, over TCP | QUIC, over UDP |
| Encrypted | No | Always |
| Works through an SSH tunnel | Yes | No |

### Encrypted, with QUIC

```bash
salmos --server quic://0.0.0.0:7070
```

The other person opens the link in the same way as before. It is longer now, because it ends with the
fingerprint of your certificate:

```bash
salmos --connect 'quic://192.168.1.20:7070/?token=...#cert=...' --name Ana
```

There is nothing to set up. SalmOS makes a new certificate each time you start to share, or keeps one if you
have [devices](devices.md). The other SalmOS connects only to the computer that has it. Send the link in a way that only the other person can
read, such as an encrypted chat.

A firewall must let **UDP** through on that port. SalmOS doesn't open a way through your router: over
the internet, use a VPN, or forward the port yourself.

### With WebSocket

!!! warning "Without `quic://`, the connection is not encrypted"
    It is plain `ws://`. Anybody on the way can read your desktop and the link. Use it only in a network
    that you trust.

An SSH tunnel makes it safe over the internet. Share only with your own computer:

```bash
salmos --server 127.0.0.1:7070
```

On the other computer, open the tunnel and then the link exactly as SalmOS printed it:

```bash
ssh -L 7070:localhost:7070 you@your-computer
salmos --connect 'ws://127.0.0.1:7070/?token=...'
```

### With both

- Whoever has a link can use it. New links are made at every start, and the old ones stop working.
- Up to 16 people can be connected.

## A desktop on a server

Sharing works without a screen too. The program runs until you stop it:

```bash
salmos --headless --server 127.0.0.1:7070
```
