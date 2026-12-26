# Browse the web

Open **Browser** from the desktop or the **SalmOS** menu, write an address and press ++enter++.

![A page of crates.io in the Browser app, as it really looks](../images/browser-picture.png)

You use the page like in every other browser: click, drag, scroll and type. A real Chromium that nobody sees
loads it and runs its code. You can ask the agent about the page, because it gets the text of it.

It needs Chromium, Chrome, Brave or Edge on your computer. SalmOS finds it by itself, or you say where it is
with `--browser /path/to/chrome`. When there is none, the window says so, and **Install it** writes the command
for your system into the Terminal. Read it, press ++enter++, and go back to **Try again** when it has finished.

All windows share one Chromium. It starts with the first page and ends with the last window. A small one that
only works without windows, `chromium-headless-shell` from Debian or `chrome-headless-shell` from Google, needs
half the memory. SalmOS takes the one from Debian before all others, because your system keeps it up to date.

## Around a page

| To do this | Do that |
| :-- | :-- |
| Open an address | `a.org` is enough. SalmOS adds `https://`, or `http://` for this computer |
| Search | Write words instead of an address. They go to DuckDuckGo |
| Follow a link | Click on it |
| Open another page beside this one | Press **+**. The tabs are below the toolbar, and the button at their end closes the one that you see. A window has up to eight |
| Keep a page as a bookmark | Press the star. A new tab lists all bookmarks. Press the star again to remove it |
| Open the page in your own browser, with your logins | Press the button with the arrow to the right of the address. Only you can do this, no agent |
| See the page as widgets, in your theme | Press the last button of the toolbar |

## What the page gets, and nobody else

- The page gets your mouse and your keys, and nothing else does. SalmOS does not store them, because they can
  be a password.
- Once you typed on a page, SalmOS doesn't read anymore what the fields of its pages contain. So an agent can
  read a page after you logged in, but not your password. A website can still show what you typed
  somewhere else on the page.
- The text of the page is not in the [history](../how-it-works/history.md). An agent gets it when you ask
  something in this window, and then it goes to the provider of your model.
- Bookmarks are in your settings as addresses, without the names of the pages. An agent can read them, but only
  you can change them.
- Only you can use the page like this, at this computer. Agents and guests use the widgets.

A video has no sound. A page that never stops moving stands still after about ten minutes, until you use it
again. It also rests while its window is minimized.

## The page as widgets

![The same page with buttons, links and fields of the first theme](../images/browser.png)

The last button of the toolbar shows the page with the widgets of SalmOS. For that, SalmOS reads what Chromium
would tell a screen reader. An agent can [change the window](../apps/patches.md) then, for example to
leave out what you don't need. A page that an agent opens, or a window that it changed, always shows
widgets.

| To do this | Do that |
| :-- | :-- |
| Follow a link in a table | Double click on the row to open its first link |
| Use the menu of a site | It is a menu bar in the page |
| Read a long page | It comes in parts. **Next** is at the end of each |

### Forms

What you write in the widgets of a page stays in SalmOS until you press a button of the page, or ++enter++ in a field.
Then the website gets all of it at once. Some pages react while you write, for example with a list that
gets shorter. For those, press **Fill in** below the page.

There are no fields for passwords, card numbers and one-time codes. SalmOS remembers in its history what you
type in a widget, and a password has no place there. Write them in the page as it really looks.

## With an agent

The agent can follow links, go back, open tabs and read. Only you can close a tab. The agent sees how many tabs there
are, but not the names of the pages in them. But it asks you before it opens an address, presses a
button or sends a form, because an address or a form can carry your data to a website. The question
shows everything that would be sent. A link that only runs a script of the page counts as a button. When
the page gives the button another name before you answer, such as a higher price, nobody presses it.
[Permissions and safety](../how-it-works/permissions.md) has the details.

For a question such as "What does the museum cost on Sundays?" an agent doesn't need a window. It reads pages in the
background, one after the other, and your tabs stay as they are. Such a page has none of your cookies and closes when
the agent is done. You are asked before it opens an address. Afterwards, the steps of the agent say which addresses it
read, without the text. [Helpers](../agents/overview.md#helpers) can read several pages at the same time.

A page can contain text that tries to give the agent orders. SalmOS shows it as text and nothing else,
and removes letters that people can't see. The agent is told not to follow such text, but only the
question protects you if it does.

Some sites offer functions to agents with [WebMCP](https://github.com/webmachinelearning/webmcp), such as
a search. They are at the end of the page, with a button for each. This needs a new Chromium.

## What it can't do

- **Remember a login.** The tabs of a window share their cookies. Each window has its own, starts without any, and forgets everything when you close it.
- **Download or upload** files.
- **Show pictures, videos and maps** as widgets. There pictures appear as their description.
- **Go everywhere.** Some websites turn away a Chromium without a window, or ask whether you are human.
