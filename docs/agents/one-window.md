# One window for a goal

A call with a client needs a contract, some invoices, a few tasks and a place to write. Each of these is in another app, so you go around between
windows. Instead, say what you are going to do, and the agent makes one window that has it all.

![One window for a call: the notes of the meetings at the left, the contract, invoices and tasks at the right](../images/one-window.png)

Press ++ctrl+k++ and try one of these, with the names of your own files:

- *I have a call with Nordwind in ten minutes. Put everything that I need in one window: their contract, their open invoices with a button to
  mark one as paid, my tasks about them, and the notes of our meetings where I can write during the call.*
- *Make one window for my trip to Lisbon: my plan, where I can write, what is left of the budget and a field to add what I spent, and my tasks
  for the trip that I can tick off.*
- *Prepare my call with Nordwind: what they are waiting for, their contract, their open invoices, and an answer to their last letter that I can check and send.*
- *Show the floor plan of the flat beside my list of furniture, so that I can write down what fits.*
- *Two tests of the shop fail. Give me one window to repair that: the code where I can edit it, the tests, and a button that runs them and shows me what failed.*
- *Show my open tasks from the to-do list below the note, so that I can tick them off here.*

Say what you want to **do** there, and not only what you want to see. "Where I can write" and "with a button to mark one as paid" make the difference.
[We test](tests.md#one-window-for-a-goal) how often a small model gets this right, and how long it takes.

## It is no copy

The window shows and changes the same files as the apps. Tick off a task in it, and it is ticked off in To-do. Put a row into the table with Sheets, and the
window has it a moment later. ++ctrl+z++ takes back what you did there, as everywhere. When you close the window, all of your work is still in the files.

## Letters in it

When your [mail](../get-started/mail.md) is connected, a conversation can be a part of the window. It is Mail itself, only smaller: you read it, answer and send right there, and a
new letter shows up by itself.

![A window for a call: the last letter of the client with a short summary and a drafted answer at the left, invoices, tasks and the contract at the right](../images/one-window-mail.png)

The agent looks for the conversation, writes in one or two sentences what they want from you, and drafts the answer. What only you can decide stays open, as in `[price]`.

- **Only you send.** The agent can't press **Send**, in none of its [modes](modes.md).
- **What the agent reads goes to the company of your model**, as when you ask it about your mail in Mail.
- **The small app around the letters gets nothing of them.** It only says what to search for. So a window that somebody else wrote can't read your mail.
- When you share the window, the others see everything but the letters.
- A search with more than one conversation shows a list. The mail button opens the same search in Mail.
- An answer that you began is in **Drafts** when you close the window.

## What can be in it

| | |
| :-- | :-- |
| **Text, Markdown, Word files and code** | To read, or to write in as in the app for it |
| **CSV and Excel files** | The whole table, some of its rows, totals, charts, and buttons that change a cell |
| **Tasks** | Those of To-do that are about your goal |
| **Commands** | A button that runs your tests, for example, and what they say |
| **[Connected services](../get-started/connections.md)** | Such as the events of today, or your open issues. The window asks for them again when you want, because a service doesn't say when something is new |
| **Public data from a website** | When the website offers it for programs |
| **Letters** | One conversation of Mail, or what a search finds. See above |
| **PDFs and photos** | The Viewer is a part of the window: you turn the pages there |
| **Apps that offer a part** | Such as [Cloud Status](https://github.com/daniprol/salmos-apps/tree/main/cloud-status): how one of your Workers does, beside your notes. The app runs in there itself, so the window around it gets nothing of your account |
| **How far the agent is** | When it goes on by itself, see [work that takes weeks](long-work.md) |
| **What a web page says** | The few facts that you need, as they were when the agent read the page, and a button that opens the page beside. The window asks you before it opens an address for the first time |

Until you save the window, a part that uses a website or a service asks you once, also when you agreed to that for the app before.

These can't be a part of it: chats of SalmIRC, a whole web page, and a terminal. They keep to their own app, so that no other code sees your sessions. Put their window
beside it.

## Questions, and keeping it

An app that the agent made asks you before it changes a file for the first time. Choose **Always**, and it doesn't ask again about that file.

To use the window again tomorrow, open **App drawer**, **Not saved**, and press **Save**. The page there shows what it may do. From then on it changes the files that it
names in [`folders`](../apps/rules.md) without a question, and no others. A window that runs commands goes on asking.

It is a [normal small app](../apps/tutorial.md), so you can go on: *put the contract below*, or *only show invoices from this year*.
