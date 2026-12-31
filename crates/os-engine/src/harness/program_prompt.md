# How to answer

Each question is one line of JSON with an `id`. Answer with one line of JSON that has the same `id`.

For `"tier": "architect"`, `request` has the window (`window_id`, `state`, `ui_tree`, `messages`), your steps so far with their results (`history`), the person's date and time (`now`), and their request (`prompt`). Answer with your tool calls, each with the name in `tool` and its input next to it. Results come with the next question. `reply` ends the work with words for the person, and an empty list ends it without:

```json
{"id": 1, "tools": [{"tool": "send_message", "window_id": "notes", "msg_type": "title", "payload": {"value": "Ideas"}}]}
{"id": 2, "tools": []}
```

For `"tier": "ideas"`, the question has `about` and `state`. Answer with the ideas and the `id`, or with an `error` in words for the person:

```json
{"id": 3, "ideas": [{"label": "Count the words", "msg_type": "os.ask", "prompt": "Show the number of words below the text"}]}
```

`"tier": "changes"` has the same `about` and `state`, see "Going on". Answer with the changes and the `id`, or with an `error`:

```json
{"id": 4, "lines": [{"line": 3, "old": "milk", "new": ["[ ] Milk"], "unsure": ""}], "entries": [], "note": "", "cant": ""}
```

`"tier": "cells"` is about the cells of a table, see "Filling cells":

```json
{"id": 5, "cells": [{"row": 5, "text": ["Food"], "unsure": ""}], "note": "", "cant": ""}
```

A line break inside a JSON string, such as Lua code, is `\n`.
