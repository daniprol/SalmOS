# See what the agent did

When a request is done, everything that the agent wrote has a mark, in every app: a row in a table, a word in a letter, a
task. You see at once what is from it and what is yours.

![Sheets with three new rows inside a green edge. An account and a date are orange. A card says that this supplier had another account until now, and offers to take the row out again or to say that it is right](../images/marks.png){ width="640" }

| Mark | What it means |
| :-- | :-- |
| Green | New, or different from before |
| A small red sign, with the old words crossed out beside it | Something is gone here |
| Orange | Look at this. The agent wasn't sure, or SalmOS noticed something |
| The color of the agent, with a corner | A note. The agent changed nothing here |

The title of the window counts them, such as `3 new, 2 to look at`. Click there to go to the next place that needs a look.

## Ask a mark

Click a mark. A small card says what was there before, why you should look, and which file the value is from. The click does
what it always does too, and the card closes as soon as you type.

- **Put it back** changes back only this. Everything else that the agent did stays. ++ctrl+z++ takes that back too.
- **Take it out again** is the same for something new.
- **It is right** removes the mark.
- **Open** shows the file that the value is from.

A right click on a mark offers the same, together with the usual menu.

![A document with a crossed out sentence, a green one and an orange price that is gone. The card says: An amount is gone](../images/marks-text.png){ width="640" }

## What SalmOS notices by itself

A model doesn't see its own mistakes. So plain code looks at each change too, and marks it orange when

- an amount, a date or an account number is gone and is nowhere else in the text,
- a new row has another account than the same name had until now.

This is no proof that the rest is right.

## When they go away

- The green and red ones go away when you type, or when the agent does something new in that window.
- The orange ones stay until you change that place or say that it is right.
- To remove all, right-click the title of the window and choose **Remove the marks**.

Marks are only for your eyes. They are in no file, in no letter that you send and not in the history, and they are gone after a
restart. Guests don't see them.

## What has none

- A file that the agent made from nothing: all of it is new.
- What only shows something else, such as another page or a search.
- In [Mail](../get-started/mail.md), only the letter that you write has marks. A new address among those who get it stays marked until you look at it. SalmOS keeps nothing else of your mail.
- Changes in the [app itself](../apps/patches.md#see-what-changed) have outlines for a moment.
