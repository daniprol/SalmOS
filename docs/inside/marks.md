# Inside: the marks

*For people who read or change the code. [See what the agent did](../agents/marks.md) shows them from the outside.*

No app knows about marks, and nobody has to say what changed. SalmOS looks at a window before the first change of a run and after
its last one, and compares.

## Where it is

| File | What it does |
| :-- | :-- |
| `os-core/src/marks.rs` | The types: `Desktop.marks`, `AgentMark`, `Remark` |
| `os-core/src/doubts.rs` | The checks by plain code |
| `os-engine/src/marking/windows.rs` | When the work of a run in a window begins and ends |
| `marking/things.rs`, `comparing.rs`, `model.rs`, `pieces.rs` | A view as a list of rows and texts, what is different, and word by word |
| `marking/files.rs`, `lines.rs` | The same for files. The lines are compared with `documents/comparing.rs`, as in Code |
| `marking/doubting.rs` | Doubts and remarks |
| `marking/placing.rs` | Where a mark is now, each time that the desktop is drawn |
| `marking/putting_back.rs`, `reversing.rs` | Taking back one of them |
| `os-adapters/src/ui/layout/marks.rs`, `draw/marks.rs` | Their boxes, for the eye and for the mouse |
| `ui/layout/mark_card.rs`, `ui/events/marking.rs` | What a click says |

## Rules

- **Compare, don't believe.** What a model says about its work is never the reason for a mark. It can only add a word to one.
- **A mark is about words, not about a position.** It is looked for again for each picture. When its words aren't there any more, because of an
  undo, a filter or another page, it isn't shown.
- **Another page is no change.** What shows is only new when the model of the app has it more often than before.
- **Put back is a change by the person.** A field is typed again, a file gets one step, and for the model of an app
  `reversing.rs` tries on a second copy which of its changes brings the old view back. Among boxes of the same name, the other words of the row say which one it was. When none does, the mark doesn't offer it. No app has code for it.
- **Private apps keep nothing.** Of Mail only the fields that the person writes in are compared, and nothing of it is stored. A field that comes with another page has no mark, but a line that was
  empty beside others that were not has one. A new address in a line, such as Bcc, is a doubt, so it stays until the person has looked.
- **They move nothing.** They are drawn over the finished window, and what is gone shows only where there is free room.
- **Colors are not the only sign.** What needs a look has a thicker edge, and a broken one in High Contrast.
- **Marks never leave this desktop.** They are not in the event store, and `os-core/src/share.rs` takes them out for guests.

## Say something about a value

Whoever writes for an agent calls `Runtime::remark(run, window, Remark { value, beside, words, is_doubt, source })`. An agent sends the same with `os.remark`. `value` is the text to
look for, and `beside` other values of the same row. When the run ends, it becomes a part of the mark that is there, or a mark of its own.
Of a value that isn't there, nobody hears. `Run.unsure` is read in the same way.

A new check goes into `os_core::doubts`, as a function from texts to a sentence, and is called in `marking/doubting.rs`. A check that is often wrong is
worse than none: people stop to look.
