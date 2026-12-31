# Widgets

`view` returns a `Window` with widgets in it. There are 28 of them, and four [ready-made parts](#ready-made-parts) of several widgets. The app Showcase has nearly all in
one place, and `apps/showcase.lua` is good to copy from.

![Four pages of the app Showcase](../images/widgets.png)

## How to write one

A widget is a function that takes a table. Named values are its fields, and the others are its
children:

```lua
Row { gap = 4, Button { id = "save", label = "Save" }, Text("Not saved yet", "dim") }
```

- **Short form.** Values without a name fill the first fields, in the order that the headings below
  show: `Text("hi", "dim")`, `Group("Size", { ... })`.
- **Children** can be `nil` or `false`, and are skipped then. A list of widgets counts as its members.
- **Positions count from 1**, as always in Lua: `selected_index`, and `msg.index` in messages. Leave
  out `selected_index` in a list or table when nothing is selected.
- **Text fields** also take numbers.

## Ids and messages

The `id` of a widget is the name of the message that it sends. `update` gets it in `msg.type`, and
who did it in `msg.actor`. An id with a colon carries a text: `remove:3` sends `remove` with
`msg.arg == "3"`.

A widget doesn't change by itself. When a checkbox is pressed, `update` has to store the new value,
and `view` has to show it.

## Colors that mean something

`tone` says what something means, and each theme has a readable color for it:

| `tone` | For |
| :-- | :-- |
| `"good"` | Paid, done, more than expected |
| `"warning"` | Needs a look soon |
| `"bad"` | Late, wrong, lost, or a button for what can't be taken back |

`Text`, `Badge`, `StatCard`, `Button`, `Progress`, `Chart` and each of its `series` take it. `List` and `Table` have `tones`, with one
for each row and `"neutral"` for those without a color. There are no other colors to choose, so an app looks right in all
themes, also in High Contrast. A color alone is not enough for everybody, so the words should say it too.

## Containers

### `Window(title, { ... })`

The root of every view.

| Field | |
| :-- | :-- |
| `title` | Required |
| `w`, `h` | The size when it opens, in logical pixels. The desktop has about 1280 by 680 of them. Without `h`, a window is as high as its content, or 340 with a list or a page in it. It is never too small for its content, and grows with it until somebody resizes it |
| `flush` | `true` for a window from edge to edge, without space around its content. See [below](#from-edge-to-edge) |
| `menus` | What a right click offers. See [below](#right-click) |
| `takes` | Which files the window takes when somebody drops or pastes some. See [below](#files-from-outside) |
| `modal` | `true` for a dialog: it dims everything behind it. ++escape++ presses its button with the id `cancel`, or closes it |

`id`, `x` and `y` exist as well, but SalmOS decides them.

### `Row { ... }` and `Column { ... }`

Children side by side, or one below the other. `gap` is the space between them in pixels. Without it,
the theme decides. A `Row` that starts with a `Menu` is drawn as a menu bar.

Columns in a row start at the top. So a grid is a `Row` of `Column`s, with cells of the same size.

### `Flow { ... }`

Children one after the other, like the words on a page. When a line is full, they go on in the next one.
A `Text` or a `Link` breaks between two words, and every other widget moves as a whole. This is how a text
gets links in it, and how a row of many buttons fits in a narrow window:

```lua
Flow { Text("Read "), Link { id = "help", label = "the guide" }, Text(" first.") }
```

### `Grid(cols, { ... })`

Children in rows of `cols`, in cells of the same size that fill the width. `gap` is the space between them.

`least` is the width that a cell needs, such as `160`. Where there is less room, the grid has fewer columns:

```lua
Grid { cols = 4, least = 160, cards }
```

### `SplitPane { left, right }`

Two widgets with a line between them. `ratio` is the share of the left one, from 0 to 1. The default
is 0.5. For more than one widget on a side, use a `Column`.

People can drag the line, and a double click on it brings back `ratio`. The window remembers the place while it is open. With an `id`, the
app gets the new share as `msg.value` when the line is let go, so that it can keep it in its model.

### `Group(label, { ... })`

A frame with a label around its children. With the label `""` it is a plain box, such as the display of
the calculator.

### `Scroll(id, { ... })`

A part of the window that scrolls. The `id` only tells several of them apart. It sends no message.

### `Tabs { id = ..., labels = { ... }, ... }`

| Field | |
| :-- | :-- |
| `id`, `labels` | Required |
| `selected_index` | The open page |
| `closable` | `true` for a cross on each tab |
| children | The content of the open page only |

Sends `msg.index`. A click on a cross, or ++delete++ while the tabs have the keyboard, sends `msg.close` instead, the position of the tab to close:

```lua
if msg.type == "tab" and msg.close then table.remove(m.files, msg.close)
elseif msg.type == "tab" then m.tab = msg.index end
```

Use `Tabs` for the pages of an app. A row of buttons that looks like tabs doesn't work with the arrow keys, and the
[check of an app](builds.md#what-gets-checked) refuses it.

### `Steps(id, items)`

Lines with a sign for how far each one is: what an agent does, a plan, or agents with their helpers.

```lua
Steps { id = "plan", selected_index = m.step, items = {
  { stage = "done", label = "Read the notes", detail = "2 s" },
  { stage = "working", label = "Make the app" },
  { stage = "working", label = "Test the buttons", depth = 1 },
  { stage = "waiting", label = "Install it" },
} }
```

- `stage`: `"waiting"`, `"working"`, `"paused"`, `"asking"` (a person has to answer), `"done"`, `"stopped"` or `"failed"`.
- `detail`: something short at the right. Optional.
- `depth`: how far the line is below another one. 0 without it.
- `follow = true` shows the end, also when there are more items, until somebody scrolls up.

Sends `msg.index`, and also `msg.open` for a double click or ++enter++.

### `Feed(id, rows)`

A long list with a few words about each entry, such as the letters in a mailbox. It fills its place. In a
narrow place each row has two lines, and from about 620 pixels one.

```lua
Feed { id = "letters:inbox", first = m.first, total = m.total, selected_index = m.letter, rows = {
  { title = "Anna Berg", line = "Lunch on Friday?", start = "Hey, are you free around noon?",
    note = "13:41", icons = { "attach" }, strong = true, hint = "Answer: Yes" },
  { title = "Pedro Lopez", line = "Contract", start = "I signed it.", note = "11:58" },
} }
```

| In a row | |
| :-- | :-- |
| `title` | Who or what it is. Required |
| `line`, `start` | What it is about, and more of it in a quiet color, as far as there is room |
| `note`, `icons` | At the right end: something short such as a date, and small icons before it |
| `strong` | `true` for something new: bold, with a dot |
| `marked` | `true` for one that is chosen together with others |
| `hint` | A suggestion, as a small dotted button |

`rows` can be a part of the list. Then `first` is the position of the first of them, and `total` is the
length of the whole list. Without the two, `rows` is all there is. When somebody scrolls to rows that are not
there, the feed shows bars in their place and asks for them once. Give it at least those, and keep
some of the others.

| What the person does | Sends |
| :-- | :-- |
| A click, or the arrow keys, ++page-up++, ++page-down++, ++home++ and ++end++ | `msg.index` |
| A double click, or ++enter++ | `msg.index` and `msg.open == true` |
| A click on the box at the start of a row, ++ctrl++ and a click, or ++space++. ++shift++ and a click sends one message for each row up to there | `msg.index` and `msg.mark == true` |
| A click on the hint, or ++tab++ when the chosen row has one | `msg.index` and `msg.accept == true` |
| A right click on a row that is not `marked`, when the window has a [menu](#right-click) for the feed | `msg.index` and `msg.selected`, a list with only this row |
| A letter, a digit, a sign such as `/`, or ++delete++ | `msg.key`: the character as typed, such as `"U"` with ++shift++, or `"delete"` |
| Scrolls to rows that are not there | `msg.first` and `msg.count` |

- In a window with a feed, the keyboard is on it from the start, unless there is a text editor. Letters
  are always for the feed and never jump to an input. But an input that appears later gets the keyboard, so
  showing one is how an app answers `/` with a search field, or `r` with an editor.
- A row that is chosen by the app is scrolled into view once, when `selected_index` changes.
- What a person reads stays in its place when rows are added or removed above it. A feed knows its rows by
  their texts.
- Give each list an `id` of its own, such as `letters:inbox` and `letters:sent`. Then each one keeps its
  place, and the name arrives as `msg.arg`.

### `Document(id, path, look)`

A text file, for reading and writing. It fills its place. SalmOS shows the lines, takes what the person types, saves it, and knows how to
undo it, also when the file is long and when an agent works in it at the same time.

```lua
app = { id = "editor", title = "Editor", capabilities = { "fs_read", "fs_write" },
        messages = { "files_changed", "document" } }

function init() return { path = "main.rs" } end

function update(m, msg)
  if msg.type == "document" then m.about = msg end
  if msg.type == "files_changed" and not m.about then return m, { cmd.open_document(m.path) } end
  return m
end

function view(m)
  return Window("Editor", { w = 760, h = 520, flush = true, Document("text", m.path) })
end
```

- The file has to be open: [`cmd.open_document`](commands.md#documents) asks for it. Without `fs_write` nobody can type in it.
- When an agent wrote or changed the code of the app, SalmOS asks before the first letter. With **Always for this file** it asks only
  once, and otherwise before each letter.
- `look` is `"code"`, with numbers and colors, `"page"`, for prose, or `"table"`, for the cells of a CSV or Excel file. `"code"` without it.
- A page shows a Markdown file as it is meant: titles, lists, quotes, code, bold, italics and links. The signs, such as `**`, show only in
  the line where the person writes. Ctrl+B and Ctrl+I style the selected words, Enter goes on with a list, and Tab moves a line of
  a list in. The file stays plain Markdown.
- A page of a Word file has no signs. Ctrl+U underlines too, Tab goes through the cells of a table, and Shift+Enter begins a new line in the same paragraph.
- In a table, `letter` means the column: `show = { from = { line = 3, letter = 2 } }` goes to B3. A row has the number of its line in the
  file. A cell that changes is written into its line, and all others stay as they were. A cell that starts with `=` shows the
  result of its formula, and the person clicks on cells to put their names into one.
- `sheet = "Prices"` shows this sheet of an Excel file, and without it the first one. The lines of `show` are the rows of this sheet then.
- `show = { from = { line = 3, letter = 1 }, to = { line = 3, letter = 5 } }` goes there and selects four letters, once each time that it
  changes. Without `to` it only places the caret. Lines and letters count from 1.
- `against = "old.txt"` shows what is different from this other file: new lines are green, and those that are gone stand in red where
  they were. Open both files. It is always about the text of now, also while somebody writes.
- `spelling = "es"` marks the words that are spelled wrong in this language: `en`, `es`, `fr`, `it`, `de`, `pt` or `gl`. A right click has suggestions,
  and lets the person call a word right for all documents. [`cmd.dictionary`](commands.md#documents) says whether there is a dictionary. Without
  one, nothing is marked. It is not for tables.
- `find = "milk"` marks these words wherever they are. In a table it marks the cells that have them.
- The same widget can show one file after the other. For each it remembers where the person was.
- It sends nothing by itself. The message `document` says what is new about the file.

### `Part(id, app, show)`

A live part of another app. It fills its place, and the person uses it as in its own app.

```lua
app = { title = "Call", capabilities = { "show_mail", "fs_read", "show_apps" } }

function view(m)
  return Window("Call", { w = 1100, h = 680, SplitPane {
    Part("letters", "mail", "from:ana contract"),
    Column { Part("plan", "viewer", m.file), Part { id = "shop", app = "cloud-status", show = "checkout" } },
  } })
end
```

| App | What `show` means | Needs |
| :-- | :-- | :-- |
| `mail` | A [search in Mail](../get-started/mail.md), and `""` is the inbox. A single conversation opens by itself | `show_mail` |
| `viewer` | The path of a photo, another picture or a PDF | `fs_read`, and the file is in your [`folders`](rules.md#the-app-table) |
| Any app that [offers parts](rules.md#parts-for-other-windows) | What that app says | `show_apps` |

- When `show` changes, the part follows. `part` says which one you want, for an app that has several.
- Your app says what shows, and gets nothing back: no message, no text, and not even whether something is there.
- The part has what its app [remembers](rules.md#what-an-app-remembers), and changes nothing of it.
- Agents use it like a window of that app, with the id of the window and of the part: `call/letters`.
- The `id` has only letters, digits, `-` and `_`. A window has four parts at most, and a part can't have a `Part` or a `Document` in it.
- While somebody only tries your app, there is a note instead. Guests see a part and can't use it. Of a private app such as Mail they only see a note.
- When the app isn't there, the window says which one it needs.

## Content

### `Text(content, style)`

`style` is `"normal"`, `"heading"`, `"strong"`, `"dim"`, `"mono"`, `"error"` or `"badge"`, a word in a small box. `tone` is its
[color](#colors-that-mean-something). `align = "right"` puts the text at the
right end of its space, for a number or a short note.

### `Icon(id, name, label)`

`name` is one of `folder`, `file`, `notes`, `terminal`, `globe`, `gear`, `trash`, `computer`, `agent`,
`info`, `warning`, `question`, `calculator`, `todo`, `clock`, `home`, `star`, `search`, `save`, `pencil`,
`check`, `copy`, `menu`, `picture`, `shapes`, `palette`, `bell`, `lock`, `play`, `pause`, `sun`, `moon`, `plus`, `up`, `undo`,
`redo`, `target`, `stop`, `close`, `back`, `forward`, `reload`, `chart`, `pulse`,
`calendar`, `apps`, `zoom_in`, `zoom_out`, `fit`, `import`, `export`, `tag`,
`key`, `keyboard`, `mail`, `inbox`, `send`, `reply`, `reply_all`, `archive`, `attach`, `snooze`,
`users`, `chat`, `hash`, `share`, `laptop`, `person`, `store`, `link`, `cast`, `table`, `feather`, `skill`, `bold`, `italic`, `struck`, `bullets`, `numbers`, `quote`, `contents` and `salmos`. `label` is optional. A click sends the message without fields.

### `Progress(value, max)`

A bar. Both numbers are required. `tone` colors it.

### `Chart(kind, values)`

A small chart, as wide as its place. Zero is at the bottom, or above it when there are values below zero. The mouse shows
the numbers of the place where it is.

- `kind`: `"line"` for how something goes on, `"bars"` to compare a few numbers.
- `values`: a list of numbers.
- `series`: several rows of numbers instead of `values`, each with a `label`, its `values` and maybe a `tone`. Their names are above the chart. More
  than four are hard to tell apart.
- `labels`: texts below the chart, spread over its width. Give one for each bar, or a few for a line, such as the start and the end. Optional.
- `max`: the value at the top edge. Without it that is the largest value. Optional.
- `limit`: a dashed line at this value, such as a budget. Optional.
- `h`: the height of the drawing, when the usual one doesn't fit. Optional.
- `id`: with it, a click on a bar or a point sends `msg.index` and `msg.series`, both from 1. Optional.

```lua
Chart { kind = "bars", values = { 3, 5, 4 }, labels = { "Mon", "Tue", "Wed" }, limit = 4.5 }

Chart { id = "month", kind = "line", labels = { "May", "Jun", "Jul" }, series = {
  { label = "Income", values = { 2100, 2300, 2250 } },
  { label = "Costs", values = { 1900, 1700, 2350 } },
} }
```

### `Diff { lines = ... }`

What a text was and what it becomes: side by side where there is room, otherwise one below the other.
It is as high as its content, so put it in a `Scroll`. A line is a table with these fields:

- `kind`: `"same"`, `"added"`, `"removed"`, `"skipped"` for lines that are left out, or `"file"` for the heading of the next file.
- `text`: the line, without its line break. For `"skipped"` something like `12 lines`, for `"file"` the path.
- `number`: the line number, for `"removed"` in the old file and for the others in the new one. Optional.

### `Separator()`

A thin line.

### `BitmapBox(w, h, pixels)`

A picture, for content that no widget can show. `pixels` is a list of `w * h` numbers like
`0xff8800`, row by row. Agents don't get the pixels, so don't put anything important there.

It has its own size, unless `fit` says something else: `page` makes all of it fit into the space that is
there, and `width` makes it as wide as the space.

### `Preview(id, theme, label)`

A small picture of a desktop in another theme, with `label` below. `theme` is the id of the theme. `selected`
draws a frame around it. A click sends the message without fields, so put the theme into the id:

```lua
Grid(3, {
  Preview { id = "theme:win95", theme = "win95", label = "Windows 95" },
  Preview { id = "theme:manga", theme = "manga", label = "Manga", selected = true },
})
```

The picture is as wide as its space, and half as high. The arrow keys move from one preview to the next.

## Ready-made parts

These are made of the widgets on this page, in `crates/os-engine/src/lua/parts.lua`. They belong to SalmOS and are not copied into an app,
so all apps look alike, and get better together.

| Part | |
| :-- | :-- |
| `StatCard(label, value)` | A number with its name. `note` is a short text below. `tone` colors the note, or the value when there is no note. Children go below, such as a `Chart`. Put several in a `Grid` with `least` |
| `FormField(label, { control })` | The name above a control. `problem` says below it what is wrong, and `note` helps while nothing is |
| `Badge(label, tone)` | A word in a small box, such as how far an order is |
| `FindBar(find)` | Finds and replaces words in a `Document`. See below |

```lua
Grid { cols = 3, least = 160,
  StatCard { label = "Open bills", value = "3", note = "1 is late", tone = "bad" },
  StatCard { label = "Paid", value = "1,240 €" },
}
FormField { label = "Email", problem = m.problem, Input { id = "email", value = m.email } }
```

### Find and replace

Code, Sheets and Write all have the same bar. An app needs a part of its model for it, and one call at the start of `update`:

```lua
function init() return { path = "main.rs", find = {} } end

function update(m, msg)
  local commands = update_find(m.find, msg, m.path, m.selection)
  if commands then return m, commands end
  if msg.type == "document" then m.selection = msg.selection end
  return m
end

function view(m)
  return Window { title = "Editor", flush = true,
    Row { Button { id = "find", icon = "search", tip = "Find" } },
    FindBar { find = m.find },
    Document { id = "text", path = m.path, find = m.find.marks, show = m.find.place },
  }
end
```

- A button or an item of a menu with the id `find` or `replace` opens it. `find_next` and `find_previous` go on, and `find_close` closes it.
- `update_find` returns commands when the message was for the bar, and otherwise nothing.
- `read_only = true` is for a document that can't be changed.

## Controls

| Widget | Fields | Sends |
| :-- | :-- | :-- |
| `Button(id, label)` | `kind`: `"normal"`, `"primary"`, `"ghost"` or `"fix"`. `disabled`. `icon`: a name, as in `Icon`. `tip`. `tone`: `"bad"` for what can't be taken back | No fields |
| `Link(id, label)` | `style`, as in `Text`. Words to click, usually in a `Flow` | No fields |
| `Input(id, value)` | `placeholder`. `rows`: more than 1 makes it a text editor. `plain`: without a box. `style`: `"heading"` has large letters. `select_all`: the first click selects all of it, such as an address. When the input appears in an open window, it gets the keyboard at once, and ++escape++ presses the button with the id `cancel`. `keys`: for the line below a [conversation](#a-conversation). `own`: in a [shared](../sharing.md) window everybody types their own text, and the app hears that of a guest only with ++enter++ | `msg.value` with each change. ++enter++ in a single line, or ++ctrl+enter++ in a text editor, adds `msg.submit == true` |
| `DateInput(id, value)` | A day such as `"2027-03-01"`, or `""`. `placeholder`. `min` and `max`: the first and the last day that can be chosen. A click opens a calendar, and people can also type a day, such as `24/12/1990` or `24 Dec`. ++enter++, ++tab++ or a click elsewhere takes it | `msg.value`, always a real day in the same form, or `""` |
| `Terminal(id)` | `lines`, `prompt`, `value`, `busy`. See [below](#a-terminal) | `msg.value` with each change, and `msg.submit == true` with ++enter++. For other keys only `msg.key` |
| `Checkbox(id, label)` | `checked`. `done_style`: when checked, the label is dim and struck through | `msg.checked`, the new value |
| `Slider(id, value)` | `min`, `max` and `step`: 0, 100 and 1 without them | `msg.value`, a number, when it is let go |
| `Radio(id, options)` | `selected_index` | `msg.index` |
| `Select(id, options)` | `selected_index` | `msg.index` |
| `Menu(id, label, items)` | The item `"-"` is a dividing line. `icons`: one name for each item, also for the lines | `msg.index`. Lines count too |
| `List(id, items)` | `selected_index`. `selected` and `drops`: see [below](#several-rows). `icons`: one name for each item. `notes`: a short text at the right for each item, such as `"3"`. `depths`: see [below](#a-tree). `tones`: one [color](#colors-that-mean-something) for each item, on its note when it has one | `msg.index`. A double click adds `msg.open == true` |
| `ChatLog(id, lines)` | See [below](#a-conversation) | A click on a name sends `msg.who` |
| `Table(id, headers, rows)` | `selected_index`. `rows` is a list of lists of texts. `icons`: one name for each row. `tones`: one [color](#colors-that-mean-something) for each row. `tone_column`: the column that shows it as a badge, and without it the whole row has the color | Like `List` |

The fields in the brackets are required, except `value` of `Input`.

- A `Button` whose id starts with `record_keys:` waits for a combination of keys after a click, and sends it as
  `keys`, such as `"ctrl+shift+d"`. Its label has the keys that it stands for now.
- `Button { ..., ghost = true }` is short for `kind = "ghost"`. A ghost button is dotted, for
  something that the app only suggests. `fix` is the badge that SalmOS shows next to an error.
- `tip` is a short text that appears below the button when the mouse rests on it for a moment. A button can
  have an `icon` and no `label`. Then say in the `tip` what it does.
- Three more kinds: `accent` has a colored label, as the operators of the calculator. `plain` has no frame,
  for something that is not often needed. `quiet` shows only while the mouse is in its `Row` or the
  keyboard is on it, for something that every row of a list can do.
- A button with an `icon` and without a `label` is for toolbars. `active = true` shows that something is switched on.
- ++enter++ presses the first `primary` button of the window, unless the keyboard is on a widget that needs
  the key itself. So give a window at most one.
- In a window without an input, typing the label of a button presses it, and ++backspace++ presses the one
  with the id `back`. That is how the calculator gets its keys.
- The last column of a `Table` is at the right when it holds only numbers, also with a unit such as `2 KB`.
  With `icons`, the first column then takes the free space.
- A `Slider` has no label. Put it in a `Row` with a `Text`.
- `List`, `Table`, `Feed`, `Document`, `Scroll`, `SplitPane` and text editors take the free height of a window, and shrink
  when there is not enough. A `Grid` with buttons takes the free height too, and so
  does a `Group` with a `Document` or a `Part` in it.

## Several rows

A `List` or `Table` with `selected` lets people select several rows with ++ctrl++, ++shift++ and ++ctrl+a++. It
is a list of positions, and an empty one when nothing is selected. The app keeps it, like everything else:

```lua
List { id = "mail", items = m.titles, selected = m.chosen, drops = m.folders }

-- in update
if msg.type == "mail" then
  if msg.dropped then return m, move(m.chosen, msg.index) end
  m.chosen = msg.selected or { msg.index }
end
```

- `msg.selected` has all selected rows, and `msg.index` the one that was clicked. It is missing after a click beside the
  rows. An agent may send only `index`.
- `drops` lists the rows that take something, such as folders. When a person drags the selected rows of a list in the
  same window onto one, `msg.dropped` is the id of that list, and `msg.index` the row that took them.

## Rows for another window

People can [drag or copy rows](../get-started/files.md#from-one-app-to-another) of a `List`, a `Table` or a `Feed` to another window, and tasks: a `Checkbox` with
`done_style`. An app does nothing for that. A table gives its cells with the `headers` as names.

`gives` says it better, when a row has more than what shows, with one table for each row:

```lua
List { id = "bills", items = m.lines, gives = m.bills } -- { { shop = "Ruiz", amount = "3.50" }, ... }
```

- Choose names that others would choose too. `text` is how the row reads in one line, for a window that wants only a text.
- Give only what the person can see in your window or expects in it.

When you draw each entry as a `Row`, give the row its values. Then the person can drag it wherever nothing in it can be pressed:

```lua
Row { gives = bill, Text(bill.shop), Text("Due " .. bill.day, "dim"), Button { id = "paid:" .. i, label = "Paid" } }
```

And your app gets rows without a line of code, when it has a message `add` and says in `app.fields` what belongs into it:

```lua
app = { title = "Claims", fields = { add = { shop = "the name", amount = "such as 12.50" } } }
```

- Each row is an `add` of its own, as if somebody had typed it. All of them are one step for undo.
- Columns with these names go there as they are, also when one is written `Due date` and the other `due_date`. Without them, a model says what goes
  where. A message with one field gets the whole row as a text.
- With another name than `add`, use `takes = { { id = "new_bill", entries = true } }`.

## A tree

`depths` has a number for each item of a `List`, from 0, and moves the item that far to the right. So a list can show folders with
what is in them. The app leaves out what is in a closed folder.

```lua
List { id = "tree", items = { "src", "main.rs", "README.md" }, depths = { 0, 1, 0 } }
```

In such a list one click opens, and sends `msg.open == true`. The arrow keys only choose an item.

## Right click

`menus` of the window says what a right click offers:

```lua
Window { title = "Mail",
  List { id = "mail", items = m.titles, selected = m.chosen },
  menus = {
    { of = "mail", items = {
      { id = "archive", label = "Archive", icon = "archive", keys = "ctrl+e" },
      { label = "-" },
      { id = "delete", label = "Delete", icon = "trash", keys = "delete backspace", disabled = #m.chosen == 0 },
    } },
    { items = { { id = "new", label = "New mail", icon = "plus" } } },
  },
}
```

- `of` is the `id` of a widget. A menu without it is for the free space of the window.
- An item sends its `id`, like a button. The items of a list are about the selected rows: a right click selects
  the row under the mouse first.
- `keys` does the same without the menu, while the list has the keyboard. Several are possible, with spaces between them.
  Mac laptops have no ++delete++ key, so add `backspace`. The label `"-"` is a line.
- While somebody writes in a text, only keys with ++ctrl++ or ++alt++, ++f1++ to ++f12++ and ++escape++ reach the items.
- Texts have **Cut**, **Copy** and **Paste** without your help, and SalmOS adds **Ask the agent about this**.
- Not everybody tries a right click. Give what is important a button too.

## Files from outside

People drag files from their computer onto a window, or paste them with ++ctrl+v++. `takes` says what yours does with them:

```lua
Window { title = "Claims",
  takes = {
    { id = "add_receipts", label = "Add the receipts", endings = { "pdf", "jpg", "png" } },
  },
  List { id = "pick", items = m.receipts },
}
```

```lua
if msg.type == "add_receipts" then
  for _, path in ipairs(msg.paths) do table.insert(m.receipts, path) end
end
```

- SalmOS copies the files into the workspace first. `msg.paths` are the copies, so `cmd.read_file` and the others work with them. An
  app with `folders` gets them in the first of these.
- `label` is what the person reads while they hold the files.
- `endings` says which files you want, and `{ "*" }` is every file. The first entry counts that **all** the files fit. Without one, SalmOS
  opens them in another app.
- `takes` is a part of the view, so it can change: leave it out while nothing in your window can use a file.
- As in a button, `id` can have more behind a colon: `add_receipts:7` gives you `msg.arg == "7"`. Use this to know what was open when they
  let go, because a large copy takes a moment.

An app that collects things can leave the reading to SalmOS. The `add` in `app.fields` [above](#rows-for-another-window) is enough,
as long as the window has no `takes` of its own.

- The agent of the person [reads the files](../get-started/files.md#files-that-become-entries), and your app gets an `add` for each entry that is in them, with what
  `app.fields.add` says. Describe the fields well, because the model learns from it what you want.
- It is for PDFs, pictures, tables and texts. For other `endings`, or a message with another name:
  `takes = { { id = "new_bill", entries = true, endings = { "pdf" } } }`. It needs no `label`.
- Your app gets no `paths`. When it wants the files themselves, leave `entries` out.

## From edge to edge

`flush = true` is for apps that are mostly one list or one page, such as Notes and Files:

```lua
Window { title = "Letters", w = 620, h = 400, flush = true,
  Row { Button { id = "new", icon = "plus", tip = "New letter" } },
  SplitPane { ratio = 0.3,
    List { id = "pick", items = m.names },
    Input { id = "body", value = m.body, plain = true, rows = 8 },
  },
  Text(#m.names .. " letters", "dim"),
}
```

- The widgets touch each other and the edges of the window. A `Row` at the top is the toolbar, and a `Text`
  at the end is the line at the bottom that says how things are.
- `List`, `Table`, `Feed`, `Scroll` and a `plain` input have no box.
- A `List` at the left of a `SplitPane` is a sidebar, never wider than 220 pixels. What stands beside a `Table`
  is left out while there is less than 560 pixels for both.
- Any other widget gets the usual space around it.

### A terminal

`Terminal` shows output and takes commands in one place, in letters of the same width. Give it a window
of its own: `Window { title = "Build", flush = true, Terminal { ... } }`.

```lua
Terminal {
  id = "line", prompt = "$", value = m.draft, busy = m.running,
  lines = {
    { text = "$ make", style = "command" },
    { text = "no rule to make target", style = "error" },
    { text = "failed with code 2", style = "dim" },
  },
}
```

- `lines` is the output, oldest first. The styles are `"output"`, `"command"`, `"error"` and `"dim"`.
  Without one it is `"output"`. Long lines go on in the next row. Keep only the last few hundred.
- `value` is what the person has typed. Store `msg.value` in the model, as with `Input`. When
  `msg.submit` is true, add the command to `lines` and make `value` empty.
- `busy` means that a command runs. The prompt is hidden, and the person can already write the next line.
- `msg.key` is `"up"` or `"down"` for an earlier or a later command, `"clear"` for ++ctrl+l++ and
  `"stop"` for ++ctrl+c++.
- The value can have several lines, when a person pasted them. They arrive together, with one ++enter++.
- `program` and `cursor` are for the app Terminal: they say that a program in the window gets the keys.
- When your app reports an error with `cmd.error`, SalmOS puts the **Fix** button behind the last line.

### A conversation

`ChatLog` shows what people say to each other. It stays at the end while new lines come, until somebody scrolls up.

```lua
ChatLog {
  id = "log",
  lines = {
    { text = "Today", kind = "divider" },
    { time = "14:02", who = "ana", tone = 3, text = "Is the salmon ready?" },
    { time = "14:03", who = "dani", tone = 8, text = "Yes!", own = true },
    { time = "14:04", text = "bea came", kind = "news" },
  },
},
Input { id = "say", value = m.draft, keys = true },
```

- `kind` is `"said"` when there is none. `"did"` is for what somebody does, `"notice"` for the words of a program,
  `"news"` for who came and went, `"problem"` for what is wrong, and `"divider"` for a line with words in it.
- `tone` is a number that picks the color of the name. Give each person the same one every time.
- `calls` marks a line that is for the person at the computer.
- An `Input` with `keys` has the keyboard when nothing else has it. ++up++, ++down++ and ++tab++ come as `msg.key`,
  and ++tab++ only when something is written.

## What SalmOS adds

SalmOS draws the frame around your window, the taskbar with its **Ask** button, the agent box,
errors with their **Fix** button, and the permission question. An app can't create any of these.
