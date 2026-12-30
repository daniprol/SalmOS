Get it with `salmos update`, or install it with the command in the
[README](https://github.com/daniprol/salmos#quick-start). Your files, open windows and settings stay.

In this version SalmOS draws much faster, your letters can be in the window that the agent makes for a task, and sharing needs far less data.

**If you share with somebody, or use several computers, update all of them.** Version 0.6.0 loses the connection when the other computer
shows something new. From this version on, that no longer happens.

## Letters in one window for a goal

Ask *Prepare my call with Nordwind*, and [the window](https://daniprol.github.io/SalmOS/agents/one-window/#letters-in-it) has their conversation too, beside the contract, the open
invoices and your tasks. The agent says in short what they want from you, and drafts the answer.

- It is Mail itself, only smaller. You read, answer and send right there, and a new letter shows up by itself.
- **Only you send.** The small app around the letters gets nothing of them, and guests don't see them.
- What a web page says can be in the window too: the facts that you need, and a button that opens the page.

## Faster

- **Only what changed is drawn again.** In our test on Linux, a letter that you type was on the screen after 4 milliseconds instead of 10, and moving a window took a sixth of the
  work for the processor. In 4K the difference is larger.
- **Apps can move things**, with up to 60 steps a second instead of 4. See [a clock](https://daniprol.github.io/SalmOS/apps/commands/#a-clock).

## Sharing

- **Far less data.** A letter in a long note took 20 KB and takes 145 bytes now, a photo 160 KB instead of 4.9 MB, and a page of code 1 KB instead of 50.
- **Different versions work together.** The older computer shows all that it knows, says in one line what is missing, and tells you who has to update. A
  question that it doesn't understand completely has no **Allow** there.
- **Documents in a shared window.** When somebody opened your window of Write, Code or Sheets on their desktop, it only said "This document is not open". Now they see it, and can write in it
  if you invited them to use it. Both need this version for that.

## The agent

- *Put my notes and my to-do list next to each other* arranges your two windows, in about 4 seconds. Before, a small model made a new app out of both.
- When it says "I'll compare them", it goes on and does it. Before, the request could end there, without an answer.

## Apps

- **An app can say which SalmOS it [needs](https://daniprol.github.io/SalmOS/apps/packages/#which-salmos-it-needs).** With an older one, you read that you have to update, and no longer an error.

## What is different after the update

- **You can go back to 0.6.0** with the same data. A window with letters shows an error there, and works again in this version.
- **An app that opens a web page** asks you first, and shows the address.

## Not tested yet

- Letters in a window with a real mailbox. We used a mail server of our own.
- Drawing on real monitors, and by hand on Windows, macOS and Wayland.
- Sharing between two physical computers, and over a really slow network.
- The agent with other models than GPT-6 Luna.

[What it can't do yet](https://daniprol.github.io/SalmOS/how-it-works/limits/) has the whole list.
