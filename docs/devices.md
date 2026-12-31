# Use your other computers

Two computers of yours can know each other. Then you open the desktop of one from the other, answer its agent
wherever you are, use a laptop as a second screen, and take your settings along.

It is all in the app **People**, on the page **You**. For other people there is
[sharing](sharing.md).

## Add a device

1. On the first computer, open People and choose **Add a device**. It shows three words, such as
   `river otter 42`.
2. On the second one, choose **Join…** and type them.
3. The first one asks whether that computer is yours. Say yes, and choose what goes along to it.

![Add a device: Laptop knows the words. Is it yours? Below it, what to take along](images/device-words.png)

Both know each other from now on, also after a restart and with another address. The words work for ten
minutes, once, and for three tries.

The computers find each other in the same network. For one in another network that can reach this one, such as a
VPN, type the address too: `river otter 42 at 100.64.0.5`. SalmOS doesn't open a way through your router.

## Open its desktop

Choose the device in the list and then **Open its desktop**. You see all of it, in its own theme, and use it as if you
sat there. **Back to Laptop** in the taskbar brings you home.

![The desktop of the other computer, in its own theme. The taskbar has a button to go back](images/device-visit.png)

When the other computer doesn't answer, its last picture stays and the taskbar says so. SalmOS tries
again until it is back.

## Answer its agent

When the agent on one computer has a question, all your devices show it, with the name of the computer in front. Answer
on any of them.

![A question of the agent on Desk, in the agent box of Laptop](images/device-question.png)

With different versions of SalmOS, a question can have something in it that this computer doesn't know. Then it has no buttons
here: answer it on the computer that asks, or update this one. The page **You** says which device has another version.

If you don't want that from a device, take the check mark away at **Its agent asks me here too**.

## A second screen

**Use as second screen** turns the chosen device into more room for this desktop. It starts with the app Agents, so that
you see from the corner of your eye what they do.

![A laptop as second screen, with the windows Agents and Terminal](images/device-screen.png)

- Right-click the title of a window and choose **Move to Laptop**. From there, **Move to Desk** brings it back.
- What you open on the second screen stays there.
- It ends with the cross in its taskbar, with **End the second screen**, or when the device goes away. Then all
  windows go back to their old places.

## Take your settings along

Choose this when you add a device, or later with **Bring my settings here…**

| | |
| :-- | :-- |
| Theme, sizes and shortcuts | Also the language, the icons, the bookmarks of the browser and [the page about you](agents/about-you.md) |
| The apps in the drawer | With what is in them |
| The files in the SalmOS folder | Up to 40 MB. Not the hidden ones, and none that look private, such as `.env` |

Apps and files that are on the new computer already stay as they are.

**Keys never go along**, and neither do the choice of the agent, what it may do and its budget. A theme that you made
yourself stays behind too: [share it](themes/make-your-own.md#share-a-theme) as a file.

Without a network, use a file: Settings, page **About**, **Save my settings as a file**. Copy `settings.salmos` into the
SalmOS folder of the new computer, and choose **Use settings.salmos** there. Its apps then get the same limits as
[apps from somebody else](how-it-works/permissions.md#apps-from-somebody-else), since anybody can write such a file. So look
at your shortcuts afterwards if you didn't make it yourself.

## What a device may do

A device of yours counts as you: it uses every app, answers questions and goes back in the history. Some things are only
possible at the computer itself: its settings, its scale, the mode of the agent, keys, sharing, and adding or removing devices.

- The connection is always encrypted, with QUIC. The two recognize each other by their certificates, and nobody
  learns the words from listening.
- Each computer keeps what it needs for that in `salmos.devices.json`, which only your account can read. Whoever has that file
  can come in as you.
- If you lose a device, choose it in the list and press the bin. It is out at once.
- The words are not shown while somebody else can see the whole desktop.

A firewall has to let **UDP** through on the ports 7070, for the desktops, and 7071, for finding each other. SalmOS listens
there only when you have devices, add one, or share something.
