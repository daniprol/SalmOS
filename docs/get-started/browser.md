# Browse the web

Open **Browser** from the desktop or the **SalmOS** menu, write an address and press ++enter++.

![The Browser app shows a page of crates.io with buttons, links and fields of the first theme](../images/browser.png)

What you see is not a picture of the page. A real Chromium that nobody sees loads the page and runs its
code. SalmOS reads what Chromium would tell a screen reader, and shows it with its own widgets in your
theme. So the agent reads a page like any other window, and you can ask it about the page or let it
[change the window](../apps/patches.md).

It needs Chromium, Chrome, Brave or Edge on your computer. SalmOS finds it by itself, or you say where it is
with `--browser /path/to/chrome`. When there is none, the window says so, and **Install it** writes the command
for your system into the Terminal. Read it, press ++enter++, and go back to **Try again** when it has finished.

## Around a page

| To do this | Do that |
| :-- | :-- |
| Open an address | `a.org` is enough. SalmOS adds `https://`, or `http://` for this computer |
| Search | Write words instead of an address. They go to DuckDuckGo |
| Follow a link | Click on it. In a table, double click on the row to open its first link |
| Use the menu of a site | It is a menu bar in the page |
| Read a long page | It comes in parts. **Next** is at the end of each |
| See and use the page as it really looks | Press the last button of the toolbar |

## The page as it really looks

![The same window with a page of crates.io as it really looks](../images/browser-picture.png)

The last button of the toolbar switches between the widgets and a picture of the page. You can use the
picture like in every other browser: click, drag, scroll and type. It is as large as the window, and follows
the page while that moves. Use it for whatever the widgets leave out, such as pictures, maps and logins.

- The page gets your mouse and your keys, and nothing else does. SalmOS does not store them, because they can
  be a password.
- Only you can use it, at this computer. Agents and guests can't click on the picture, and nobody can after an
  agent changed the window.
- A video looks jerky and has no sound. A page that never stops moving stands still after a while, until you
  use it again.

## Forms

What you write in a page stays in SalmOS until you press a button of the page, or ++enter++ in a field.
Then the website gets all of it at once. Some pages react while you write, for example with a list that
gets shorter. For those, press **Fill in** below the page.

There are no fields for passwords, card numbers and one-time codes. SalmOS remembers what you type in its
[history](../how-it-works/history.md), and a password has no place there. Write them in the
[picture of the page](#the-page-as-it-really-looks).

## With an agent

The agent can follow links, go back and read. But it asks you before it opens an address, presses a
button or sends a form, because an address or a form can carry your data to a website. The question
shows everything that would be sent. [Permissions and safety](../how-it-works/permissions.md) has the
details.

A page can contain text that tries to give the agent orders. SalmOS shows it as text and nothing else,
and removes letters that people can't see. The agent is told not to follow such text, but only the
question protects you if it does.

Some sites offer functions to agents with [WebMCP](https://github.com/webmachinelearning/webmcp), such as
a search. They are at the end of the page, with a button for each. This needs a new Chromium.

## What it can't do

- **Remember a login.** Each window starts without cookies, and forgets everything when you close it.
- **Download or upload** files.
- **Show pictures, videos and maps** as widgets. There pictures appear as their description.
- **Go everywhere.** Some websites turn away a Chromium without a window, or ask whether you are human.
