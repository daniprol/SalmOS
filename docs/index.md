![The SalmOS logo: a salmon in the shape of an S](images/logo.svg){ .logo width="112" height="112" }

# SalmOS

SalmOS is a desktop where every window is live data. You see widgets, and AI agents read and use
the same widgets. You can tell any window what to change, and it changes while it is running.

![The SalmOS desktop in its first theme, with a Word file, an Excel file and a program open](images/desktop.png)

## Why "UI as live data" matters

Most desktops are pixels. An agent that wants to help has to take a screenshot, guess what is on it
and move the mouse. In SalmOS an app never draws. It returns a tree of widgets, and that tree is the
whole truth:

- **People** see it drawn in one of [eleven themes](themes/gallery.md).
- **Agents** read it as a few lines of JSON, and press a button by sending the same message as you.
- **Other computers** receive only what changed in it, and draw it themselves.

An app's code is data as well. An agent can add a button to a program that is running, and
++ctrl+z++ takes it back, like everything else that changed.

## What is in it

- A desktop with windows, menus and seventeen apps: Notes, [Write](get-started/write.md),
  [Sheets](get-started/sheets.md), [Code](get-started/code.md), To-do, Calculator, Showcase, Files,
  Terminal, [Browser](get-started/browser.md), [Mail](get-started/mail.md),
  [SalmIRC](get-started/chat.md), [Viewer](get-started/apps.md#viewer),
  [Scheduled](get-started/apps.md#scheduled), [Activity](get-started/apps.md#activity), History and Settings.
- An agent that you call with ++ctrl+k++ from any window. It works with Claude, with a model on your own computer, or as a small demo without any model.
- A permission question, answered only by you, before an agent deletes a file or runs a command.
- Web pages as widgets, so that the agent reads a page the same way it reads any window.
- One history for the whole desktop, with undo, redo and a way back to any moment.
- [Your other computers](devices.md), which open this desktop, answer its agent, or are a second screen.
- Apps in about a hundred lines of Lua, and themes in one JSON file.

It is a normal program for Linux and Windows, written in Rust. It runs in a window on the system that
you have, and does not replace it.

## Where to go next

- [Install and run](get-started/install.md), then take the [tour](get-started/tour.md).
- [Write your first app](apps/tutorial.md) in ten minutes.
- [Connect a model](get-started/models.md), or [write a program](agents/programs.md) that plays one.
- Read [why SalmOS exists](how-it-works/why.md), then [the ideas](how-it-works/ideas.md) and [the big picture](how-it-works/overview.md).
- Before you open the code, read [the architecture](how-it-works/architecture.md).
