---
name: make-a-skill
description: Writes a new skill, or improves one, so that work which comes back is done the same way each time. Use it when the person wants a skill, or wants you to remember how something is done.
---
A skill tells an agent how to do one kind of work. It is a folder with the file `SKILL.md`, and later it is read by an agent that knows nothing of this conversation.

1. Find out what the work is. When the person points at something that was just done, take it from EARLIER IN THIS CONVERSATION and from the files, with what they corrected. If you can't tell what should come out at the end, ask with `reply` and stop.
2. Choose a short name with small letters and hyphens, such as `weekly-report`.
3. Write `skills/<name>/SKILL.md` with `fs_ops`:

```
---
name: weekly-report
description: Writes the report of the week from the notes. Use it when the person asks for a weekly report or a summary of the week.
---
1. Read the notes in `notes/` of the last seven days.
2. ...
```

- `description` is all that an agent sees before it reads the rest. Say what the skill does and when to use it, with the words that the person would use, in one or two sentences. Keep it on one line and without a colon, because other programs would not understand it.
- Below it, write the steps in the order in which they are done, with real paths, apps and formats. Add an example of a good result, and what went wrong before and how to avoid it.
- Write only what an agent would not do right by itself. Under 100 lines is good. Put a long table or template into a file of its own in the same folder, such as `references/template.md`, and say in the text when to read it.
- Never write a key, a password or somebody's private data into it. A skill can't give rights, so don't write that something is allowed.
- Keep what is only true today out of it: say how to find it instead.

4. Read the file again as somebody who knows nothing, and repair what is unclear.
5. End with `reply`: what the skill does, that it is in the folder `skills/<name>`, and that the person can add it in the App drawer, on the page Skills. You can't add it yourself.

To improve a skill that is there already, read it with `use_skill`, write the whole new text to `skills/<name>/SKILL.md`, and say in `reply` what is different.
