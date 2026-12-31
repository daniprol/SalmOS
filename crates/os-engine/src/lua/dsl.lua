-- The language in which apps describe their windows and ask the OS for things.
--
--   Window("Notes", {
--     Input { id = "title", value = m.title },
--     Row {
--       Button { id = "save", label = "Save", kind = "primary" },
--       m.busy and Text("Saving...", "dim"),
--     },
--   })
--
-- WIDGETS
--   * Each one is a function that takes a table of named fields. The other values in the table
--     are its children. `nil` and `false` children are skipped, and a list of widgets counts as
--     its members, so `Column(rows)` and `Column { header, rows }` both work.
--   * Shorthand: leading values fill the first fields, as in `Text("hi", "dim")` or
--     `Group("Size", { ... })`. The first list in each definition below gives the order.
--   * `id` is the name of the message that the widget sends. `delete:3` sends `delete` with
--     `msg.arg == "3"`.
--   * `tone` says what something means: "good", "warning" or "bad". Each theme has a color for it, and
--     there are no other colors. Leave it out for everything else.
--   * Positions count from 1, as always in Lua: `selected_index` here and `index` in messages.
--     `m.items[msg.index]` just works. Leave `selected_index` out when nothing is selected.
--
-- COMMANDS
--   `update` returns the model and a list of these. Results come back as messages.
--     (of a PDF, cmd.read_file gives the words, page by page. A scan or a photo has none: that is an error)
--     cmd.read_file(path)                  -> file_read { path, content }
--     cmd.write_file(path, content)        -> file_written { path }. With "" for a name with .xlsx or .docx it
--                                             makes a new Excel or Word file
--     cmd.open_document(path)              -> document { path, lines, version, saved, problem,
--                                             selection, style }, for a `Document` widget. `lines` is
--                                             how many, `style` has the `kind` of the line and a list
--                                             of `looks`, and `comment` is the id of the one here. With "document" in `app.messages` it comes again
--                                             whenever the text has changed, was saved, or something
--                                             else is selected. `read_only` and `refused` say why
--                                             it can't be changed, or not be saved as it is now. For a
--                                             table it also has `cells`, the name of what is selected,
--                                             `cell` { name, text, shown, looks, comment }, the one with
--                                             the keyboard, and `numbers` { count, sum, average, min, max }
--                                             of those that are selected. For an Excel file it has
--                                             `sheets`, each { name, hidden }, `sheet`, the name of the
--                                             one that shows, and `charts`, those on it, each { name,
--                                             series }, with a `Chart` { kind, name, labels, values }
--                                             for each of `series`
--     cmd.close_document(path)             when no widget shows it any more. What was typed is saved
--     cmd.edit_document(path, steps)       changes it, as in { { at = 3, old = { "b" }, new = { "c" } } }:
--                                             the line 3 is "b" and becomes "c". It fails when the old
--                                             lines are not there. Undo takes it back
--     cmd.edit_document { path = p, replace = { words = "a", with = "b" } }
--                                             does it for all places with these words, or only for
--                                             the one that is selected in `replace.at`
--     cmd.edit_document { path = p, table = { { change = "put", at = "B2", text = "=SUM(B3:B9)" } } }
--                                             changes a CSV or Excel file as a table, and formulas follow the
--                                             cells that move. The changes are put { at, text }, with a
--                                             tab between cells and a line for each row, insert { at }
--                                             and remove { at } for rows "3:4" or columns "B", fill
--                                             { at, from }, which goes on with the cells `from` in those
--                                             of `at`, and sort { by, down, at } by the column of "B2",
--                                             with the rows around it up to an empty one. Only in an
--                                             Excel file: look { at, look, on }, where `look` is "bold",
--                                             "italic", "underlined", "struck" or one of { ink = "#ff8800" },
--                                             { ground = "#ffeeaa" }, { side = "center" } and
--                                             { format = "0.00%" }, and `on = false` takes it away, width
--                                             { at, letters } for columns, merge { at }, unmerge { at },
--                                             add_sheet { name }, rename_sheet { sheet, name } and
--                                             remove_sheet { sheet }, which leaves #REF! in formulas. There
--                                             `at`, `from` and `by` name the first sheet, or another one as
--                                             in "Prices!B2" and "'My prices'!B2", and after add_sheet
--                                             the new one. In a Word file, only insert
--                                             and remove work, for the table where the person is, whose
--                                             first cell is "A1" -> document_styled { path, selection }
--     cmd.read_cells(path, at)             -> cells_read { path, at, rows }, the numbers and texts in
--                                             cells such as "B2:C9", "B:B" or "Prices!B:B", also those that formulas
--                                             give. Each of `rows` is a list, and a day in it is a text
--                                             such as "2026-12-29". The file must be open
--     cmd.insert_picture(path, picture, more) -> picture_inserted { path, selection }
--                                             puts the file `picture` into the open Word file `path`,
--                                             where the person is, and then those in the list `more`
--     cmd.edit_document { path = p, take_back = { against = other } }
--                                             makes the text the same as in this other open document,
--                                             or only the lines that are selected in `take_back.at`
--     cmd.edit_document { path = p, style = { look = "bold" } } -> document_styled { path, selection }
--                                             gives the selected words a style in a Markdown or Word
--                                             file: "bold", "italic", "struck" or "code", or takes it
--                                             away when all of them have it. `style = { kind = "bullet" }`
--                                             is for whole lines: "plain", "bullet", "numbered", "quote"
--                                             or { heading = 1 }. Without `style.at` it is for what the
--                                             person has selected. Give `selection` to `show`. Only a Word
--                                             file has "underlined" and `style = { align = "center" }`, or
--                                             "start", "end" and "both".
--                                             The lines of a Word file have no signs such as "# ". In
--                                             `steps` a new one can say what it is: { text = "Costs",
--                                             kind = { heading = 1 } }. A row of a table is one line with a
--                                             tab between its cells, new ones with kind = "row". Keep names
--                                             such as "[picture 1]": without them the picture is gone
--     cmd.edit_document { path = p, comment = { change = "add", text = "Why?", words = "ten days" } }
--                                             -> document_commented { path, id, selection }
--                                             writes a comment beside the first place with these words in
--                                             a Word file, or without `words` at what the person has
--                                             selected. The others are answer { id, text },
--                                             resolve { id, done = true } and remove { id }, which takes
--                                             all answers along
--     cmd.outline_document(path)           -> document_outline { path, version, words, letters, titles,
--                                             comments }, each title with line, level and text, and each
--                                             comment with id, line, selection, words, done and notes, a
--                                             list of { id, who, when, text } with the answers
--     cmd.export_document(path, new_path)  -> document_exported { path, new_path }, which makes a PDF of an
--                                             open document. When the name is taken, it gets another one
--     cmd.dictionary(language, get)        -> dictionary { language, name, is_here, kilobytes, licence, site },
--                                             for `spelling` of a Document. Without a language it is that of
--                                             the person. `get = true` downloads one that isn't here,
--                                             after a click. Show its size, site and licence before
--     cmd.find_in_document(path, words, from, back) -> document_found { path, words, total, index,
--                                             selection }: the next place after the selection
--                                             `from`, or the one before it when `back` is true. Give
--                                             `selection` to `show`. Without a capital letter in the
--                                             words, large and small letters are the same. With
--                                             `against = other` and no words: the next lines that are
--                                             different from this other open document. In an Excel file
--                                             it looks in all sheets, and `sheet` is the one of the
--                                             place
--     cmd.open(path, line)                 opens a file or folder in the app for it, such as a text in
--                                             Code at this line. With an address, such as
--                                             "https://a.example/b", it opens the page in the Browser,
--                                             after the person said yes to it. Only after somebody
--                                             clicked. Fails when the file isn't there
--     cmd.list_dir(path)                   -> dir_listed { path, entries }, each entry with
--                                             name, is_dir, size and changed, a time such as
--                                             "2026-12-25 19:30"
--     cmd.find_files(words, path)          -> files_found { path, words, found }, files below the
--                                             folder with the words in the name or in a line. Each
--                                             has path, is_dir, line (a number) and text (the line).
--                                             With `every_line = true`: all lines with exactly these
--                                             words, and `letter`, where they begin
--     cmd.delete(path)                     -> path_deleted { path }
--     cmd.rename(path, new_path)           -> path_renamed { path, new_path }
--     cmd.make_folder(path)                -> folder_made { path }
--     cmd.copy(path, new_path)             -> path_copied { path, new_path }. When the name is taken,
--                                             the copy gets another one, such as "plan (2).txt"
--     cmd.shell(command)                   -> shell_done { command, stdout, stderr, code }
--                                             It has no network, unless you write
--                                             cmd.shell { command = "curl ...", network = true }
--     cmd.fetch(address)                   -> fetched { address, data }. Reads from a website over https
--                                             that is in `app.sites`. `data` is a table when the answer
--                                             is JSON. Otherwise there is `text` and no `data`.
--                                             With `sites = { "*" }` the person adds the websites: they
--                                             are asked about each new one, but only right after they did
--                                             something. Then there can be `moved` instead, the address
--                                             on another website where the answer is
--     cmd.ask(prompt, input)               asks the AI agent for help with this window. `input` is
--                                             text that it is about. An app with "agent_done" in
--                                             `app.messages` gets { request, reply, problem }
--     cmd.send(msg_type, payload, window_id)       to this window without `window_id`
--     cmd.schedule(delay_ms, msg_type, payload)    sends a message to this window later. For
--                                             something that moves, 33 is enough. Below 16 is not faster
--     cmd.notify(title, text)              tells the person something while they look at something else, such
--                                             as that a timer is over. Two short lines, and a window has one
--                                             notification at a time. A click on it leads to this window
--     cmd.tell(event, fields)              says that something of `app.tells` happened, such as `cmd.tell("failed",
--                                             { site = "shop" })`. The agent can wait for it. Nobody sees the fields
--     cmd.error(text)                      shows an error with a [Fix] button
--   Named fields work too: `cmd.write_file { path = "a.txt", content = m.body }`.
--
-- LANGUAGES
--   `tr("Save")` and `tr("{done} of {total} done", { done = 1, total = 3 })` translate the texts of
--   the apps that come with SalmOS. In an app of your own, write the texts in the language of the
--   person and without `tr`.
--
-- Mistakes are found right away and explained by `check.lua`, which this file receives.
local check = ...

-- Apps may use names like `next` for their own functions, so this file keeps its own copies.
local error, ipairs, type, describe = error, ipairs, type, check.describe

local widget_definitions = {} -- by `type`, as in `{ type = "button", ... }`
local command_definitions = {} -- by `cmd`

local function define_widget(name, tag, order, needs, may, finish)
  local definition = {
    name = name, tag_field = "type", tag = tag,
    order = order, needs = needs, may = may, finish = finish,
  }
  widget_definitions[tag] = definition
  _G[name] = check.define(definition)
end

cmd = {}
local function define_command(name, tag, order, needs, may, finish)
  local definition = {
    name = "cmd." .. name, tag_field = "cmd", tag = tag,
    order = order, needs = needs, may = may, finish = finish,
  }
  command_definitions[tag] = definition
  cmd[name] = check.define(definition)
end

---------------------------------------------------------------------------------------------------
-- Definitions: the name, the tag, the order of values without a name, the required fields and
-- the optional fields.
---------------------------------------------------------------------------------------------------

local text, number, flag, fields = check.text, check.number, check.flag, check.fields
local widget, widgets = check.widget, check.widgets
local one_of, list_of = check.one_of, check.list_of
local tone, day = one_of { "neutral", "good", "warning", "bad" }, check.day
local texts, whole, size, position = list_of(text), check.whole(), check.whole(0), check.whole(1)

local icons = {
  "folder", "file", "notes", "terminal", "globe", "gear",
  "trash", "computer", "agent", "info", "warning", "question", "calculator", "todo",
  "clock", "plus", "up", "undo", "redo", "target", "stop", "close", "back", "forward", "reload",
  "home", "star", "search", "save", "pencil", "check", "copy", "cut", "paste", "pin", "new_folder", "menu", "picture", "shapes",
  "palette", "bell", "lock", "play", "pause", "sun", "moon", "chart", "pulse",
  "calendar", "apps", "zoom_in", "zoom_out", "fit", "import", "export", "tag", "key",
  "keyboard",
  "mail",
  "inbox",
  "send",
  "reply",
  "reply_all",
  "archive",
  "attach",
  "snooze",
  "users",
  "chat",
  "hash",
  "share",
  "laptop",
  "person",
  "store",
  "link",
  "cast",
  "table",
  "feather", "skill", "bold", "italic", "underlined", "struck", "align_start", "align_center",
  "align_end", "bullets", "numbers", "quote", "contents",
  "salmos",
}

local takes_entries = check.record({ id = text, entries = flag }, { label = text, endings = texts })
local takes_files = check.record({ id = text, label = text, endings = texts }, { entries = flag })
local function takes(value)
  if type(value) == "table" and value.entries then return takes_entries(value) end
  return takes_files(value)
end

-- Containers
define_widget("Window", "window", { "title" }, { title = text }, {
  id = text, x = whole, y = whole, w = size, h = size, modal = flag, children = widgets,
  menus = list_of(check.record({ items = list_of(check.record({ label = text },
    { id = text, icon = one_of(icons), keys = text, disabled = flag })) }, { of = text })),
                -- what a right click offers on the widget with the id `of`, or beside all widgets
                -- without it. An item sends its `id` like a button, and its `keys`, such as "f2",
                -- "delete" or "ctrl+d", do the same. The label "-" is a line. A right click on a
                -- row of a List or Table selects it first, so the items are about what is selected
  takes = list_of(takes),
                -- files that the person drops on the window or pastes, such as { id = "add_photos",
                -- label = "Add the photos", endings = { "png", "jpg" } }, or { "*" } for every file. The
                -- app gets the message `id` with `msg.paths`, which are copies that it can use. The first one
                -- that all files fit counts, and without one SalmOS opens them in another app.
                -- `{ id = "add", entries = true }` is for a window that collects things: SalmOS reads the files
                -- (invoices, photos of receipts, a CSV) and sends one `add` for each entry, with what
                -- `app.fields.add` says. The app does nothing for it, and with `entries` needs no label and no
                -- `endings`. Rows that people drag or paste from another window come as the same `add`
  flush = flag, -- the content reaches the edges. A `Row` at the top is then a toolbar, a `Text`
                -- at the bottom a status line, and a `List` at the left of a `SplitPane` a sidebar
})
define_widget("Row", "row", {}, {}, { gap = size, children = widgets, gives = fields })
-- `gives` is for a row about one thing, such as a bill with its buttons: the values that it has, by name, as in
-- `Row { gives = bill, Text(bill.shop), Text(bill.amount), Button { ... } }`. Then people can drag it to another window
define_widget("Column", "column", {}, {}, { gap = size, children = widgets })
define_widget("Flow", "flow", {}, {}, { children = widgets }) -- wraps, like words on a page
define_widget("SplitPane", "split_pane", { "left", "right" }, { left = widget, right = widget },
  { ratio = number, id = text }, -- the person can drag the line. With an `id` it sends the new ratio
  -- as `msg.value`, to keep it in the model
  function(pane) pane.ratio = pane.ratio or 0.5 end)
define_widget("Grid", "grid", { "cols" }, { cols = position },
  { gap = size, least = size, children = widgets }) -- equal cells that fill the width. With `least`, such
-- as 160, there are fewer than `cols` columns where the cells would be narrower than that
define_widget("Group", "group", { "label" }, { label = text }, { children = widgets })
define_widget("Scroll", "scroll", { "id" }, { id = text },
  { follow = flag, children = widgets }) -- `follow = true` starts at the end, for logs
define_widget("Tabs", "tabs", { "id" }, { id = text, labels = texts },
  { selected_index = position, closable = flag, children = widgets }) -- with `closable` each tab has a
-- cross, and `msg.close` is the position of the one to close. Then there is no `msg.index`

-- Content
define_widget("Text", "text", { "content", "style" }, { content = text },
  { style = one_of { "normal", "heading", "strong", "dim", "mono", "error", "badge" },
    align = one_of { "left", "right" }, tone = tone })
define_widget("Icon", "icon", { "id", "name", "label" }, { id = text, name = one_of(icons) },
  { label = text })
define_widget("Progress", "progress", { "value", "max" }, { value = number, max = number },
  { tone = tone })
define_widget("Chart", "chart", { "kind", "values" }, { kind = one_of { "line", "bars" } },
  { values = list_of(number), labels = texts, max = number, limit = number, tone = tone, h = size, id = text,
    series = list_of(check.record({ label = text, values = list_of(number) }, { tone = tone })) },
  function(chart)
    if not chart.values and not chart.series then error("Chart needs the field `values` or `series`", 0) end
    chart.values = chart.values or {}
  end) -- `series` are several rows of numbers with a name, instead of `values`. The pointer shows the numbers.
-- `limit` is a dashed line, such as a budget, and `h` the height. With an `id`, a click on a bar or a point
-- sends `msg.index`, and `msg.series` says in which of the series
define_widget("Diff", "diff", {}, { lines = check.list }, {}) -- what a text was and what
-- it becomes, in a `Scroll`. A line is `{ kind = "added", text = "a", number = 3 }`, or the kind
-- "same", "removed", "skipped" (the text says how many) or "file" (the text is the path)
define_widget("Separator", "separator", {}, {}, {})
define_widget("BitmapBox", "bitmap_box", { "w", "h", "pixels" },
  { w = size, h = size, pixels = check.pixels }, -- a list of numbers such as 0xff8800
  { fit = one_of { "none", "page", "width" }, id = text }) -- "page" shows all of it in the space that
-- there is, "width" makes it as wide as the space, for a `Scroll`. Only the OS sets `id`

define_widget("Preview", "preview", { "id", "theme", "label" }, { id = text, theme = text },
  { label = text, selected = flag }) -- a small picture of a theme

-- Controls
define_widget("Link", "link", { "id", "label", "style" }, { id = text, label = text },
  { style = one_of { "normal", "heading", "strong", "dim", "mono", "error" } }) -- words to click, in a Flow
define_widget("Button", "button", { "id", "label" }, { id = text },
  { label = text, kind = one_of { "normal", "primary", "ghost", "fix", "plain", "accent",
      "quiet" }, ghost = flag, disabled = flag, icon = one_of(icons), tip = text, active = flag, tone = tone },
  -- "primary" is for the most important button, "plain" has no frame, and "quiet" shows only
  -- while the pointer is on its row. `tone = "bad"` is for what can't be taken back. "ghost" is dotted, for a step that the app only suggests, and "fix" is an offer of the agent to repair
  function(button) -- `ghost = true` is short for `kind = "ghost"`
    if button.ghost then button.kind = "ghost" end
    button.ghost = nil
    button.label = button.label or ""
    if button.label == "" and not button.icon then
      error(("Button %q needs the field `label` or `icon`"):format(button.id), 0)
    end
  end) -- only an icon makes a toolbar button. Say what it does in `tip`
define_widget("Input", "input", { "id", "value" }, { id = text },
  { value = text, placeholder = text, rows = position,
    plain = flag, style = one_of { "normal", "heading" }, select_all = flag, keys = flag,
    own = flag })
-- `plain` has no box, and with `select_all` a click selects the whole text, such as an address. With
-- `keys`, for the line below a ChatLog, `msg.key` is "up", "down" or "tab". With `own`, guests type
-- their own text and you only hear it with `msg.submit`. Then `msg.actor` says who it was
define_widget("Terminal", "terminal", { "id" }, { id = text },
  { lines = check.list, prompt = text, value = text, busy = flag,
    program = flag, cursor = fields, fix = flag }) -- fills a `flush` window. A line is
-- `{ text = "a", style = "output" }`, or the style "command", "error" or "dim". Only the OS sets
-- `program` and `cursor`, for a program that gets the keys, and `fix`
define_widget("Checkbox", "checkbox", { "id", "label" }, { id = text, label = text },
  { checked = flag, done_style = flag }) -- `done_style` strikes a finished task through
define_widget("Slider", "slider", { "id", "value" }, { id = text, value = number },
  { min = number, max = number, step = number }) -- 0, 100 and 1 without them
define_widget("Radio", "radio", { "id", "options" }, { id = text, options = texts },
  { selected_index = position })
define_widget("Select", "select", { "id", "options" }, { id = text, options = texts },
  { selected_index = position })
define_widget("DateInput", "date_input", { "id", "value" }, { id = text },
  { value = day, placeholder = text, min = day, max = day }) -- a field for a day, with a calendar that
-- opens. The day is a text such as "2027-03-01", or "" for none, and comes as `msg.value`
define_widget("Menu", "menu", { "id", "label", "items" },
  { id = text, label = text, items = texts },
  { icons = list_of(one_of(icons)) }) -- the item "-" is a dividing line, and needs an icon too
define_widget("List", "list", { "id", "items" }, { id = text, items = texts },
  { icons = list_of(one_of(icons)), notes = texts, depths = list_of(size), tones = list_of(tone), selected_index = position,
    selected = list_of(position), drops = list_of(position), gives = list_of(fields) }) -- `notes` are short texts
-- at the right, one for each item, such as how many messages are new. `depths` move items to the right, one number from 0
-- for each, such as the files in an open folder. `tones` color the notes, or the items when there are none,
-- with "neutral" for those without a color.
-- With `selected`, also when it is empty, people can select several rows, and `msg.selected` has all of
-- them. `msg.index` is the row of the click, and nil for a click beside the rows. They can also drag the
-- selected rows onto those in `drops` of the same or another List or Table. Then that one sends
-- `msg.index` and `msg.dropped`, the id of the widget that they come from.
-- People can also drag or copy rows to another window, with no work for the app. `gives` says for each row what goes
-- along when it is more than what shows, by name: `{ { text = "Buy milk", date = "2027-03-01" }, ... }`
define_widget("Table", "table", { "id", "headers", "rows" },
  { id = text, headers = texts, rows = list_of(texts) },
  { icons = list_of(one_of(icons)), tones = list_of(tone), tone_column = position, selected_index = position,
    selected = list_of(position), drops = list_of(position), gives = list_of(fields) }) -- like those of a List,
-- but a row gives its cells by the names in `headers` without `gives`. `tones` has one for each
-- row, and `tone_column` is the column that shows it as a colored label, such as "Paid". Without it the whole
-- row has the color
-- Lines with a sign for how far each one is: the steps of an agent, or a plan. `detail` is short
-- and at the right, such as "12 s". `depth` puts a line below another one. `follow = true` shows the end
define_widget("Steps", "steps", { "id", "items" },
  { id = text, items = list_of(check.record(
    { label = text, stage = one_of { "waiting", "working", "paused", "asking", "done", "stopped",
      "failed" } },
    { detail = text, depth = size })) },
  { selected_index = position, follow = flag })
-- What people say to each other, the newest at the end. `tone` is a number that picks the color of the
-- name, and `calls` marks a line that is for the person. The kinds are for what somebody does, for a
-- program, for who came and went, for what is wrong, and for a date between the lines. A click on a
-- name sends `msg.who`
define_widget("ChatLog", "chat_log", { "id", "lines" },
  { id = text, lines = list_of(check.record({ text = text },
    { time = text, who = text, tone = size, own = flag, calls = flag,
      kind = one_of { "said", "did", "notice", "news", "problem", "divider" } })) }, {})

-- A long list with a few words about each entry, such as a mailbox. `rows` are those around what shows,
-- and `first` is the position of the first of them. When it needs others it sends `first` and `count`
define_widget("Feed", "feed", { "id", "rows" },
  { id = text, rows = list_of(check.record({ title = text },
    { line = text, start = text, note = text, icons = list_of(one_of(icons)), strong = flag,
      marked = flag, hint = text, gives = fields })) }, -- `strong` is new, and `hint` a suggestion that Tab
  -- accepts. `gives` is like that of a List
  { first = position, total = size, selected_index = position },
  function(feed)
    feed.first = feed.first or 1
    feed.total = feed.total or feed.first - 1 + #(feed.rows or {})
  end)

-- A text file, for reading and writing. It must be open, see `cmd.open_document`. The OS shows its lines,
-- takes what the person types, and saves it, so the app does nothing for that. "code" has numbers and
-- colors, "page" is for prose, and "table" shows a CSV or Excel file as cells. `sheet` is the name of
-- the sheet of an Excel file, or the first one shows. When `show` changes, it goes there, as in
-- `show = { from = { line = 3, letter = 1 }, to = { line = 3, letter = 5 } }`, which selects four letters.
-- In a table `letter` is the column, so B3 is `{ line = 3, letter = 2 }`. `find` marks these words.
-- `against = "old.txt"` shows what is different from this other open file. `spelling = "es"` marks words that
-- are spelled wrong in this language, and a right click on them has suggestions, see `cmd.dictionary`
local languages = { "en", "es", "fr", "it", "de", "pt", "gl" }
local spot = check.record({ line = position }, { letter = position })
local selection = check.record({ from = spot }, { to = spot })
local level, simple_kind = check.whole(1), one_of { "plain", "bullet", "numbered", "quote" }
local heading = check.record({ heading = level }, {})
local function line_kind(value)
  if type(value) == "table" then return heading(value) end
  return simple_kind(value)
end
local side = one_of { "start", "center", "end", "both" }
local whole_line = check.record({ text = text }, { align = side, kind = function(value)
  if type(value) == "table" then return heading(value) end
  return one_of { "plain", "bullet", "numbered", "quote", "code", "row" }(value)
end })
-- A line of a document: its text, or in a Word file also what it is.
local function document_line(value)
  if type(value) == "table" then return whole_line(value) end
  return text(value)
end
local plain_look = one_of { "bold", "italic", "underlined", "struck" }
local one_look = check.record({}, { ink = text, ground = text, format = text,
  side = one_of { "left", "center", "right" } })
-- One look of cells, such as "bold" or `{ ground = "#ffeeaa" }`.
local function cell_look(value)
  if type(value) == "table" then return one_look(value) end
  return plain_look(value)
end
-- Without its second end, it is a place where nothing is selected.
local function with_end(it)
  if it then it.to = it.to or { line = it.from.line, letter = it.from.letter } end
end
define_widget("Document", "document", { "id", "path", "look" }, { id = text, path = text },
  { look = one_of { "code", "page", "table" }, sheet = text, show = selection, find = text,
    against = text, spelling = one_of(languages) },
  function(document) with_end(document.show) end)

-- A live part of another app: letters of "mail", a picture or PDF in "viewer", or what an app in the drawer
-- offers in its `app.parts`. `show` says what it is about, in the words of that app: a search in Mail, such as
-- "from:ana contract", or a path for Viewer. `part` is the name of the part, for an app that has several. The
-- app around it needs "show_mail" in `app.capabilities` for Mail, "fs_read" for Viewer and "show_apps" for all
-- others. It gets nothing of what is in the part, not even a message
define_widget("Part", "part", { "id", "app", "show" },
  { id = text, app = text, show = text }, { part = text })

-- Commands
define_command("read_file", "read_file", { "path" }, { path = text }, {})
define_command("write_file", "write_file", { "path", "content" },
  { path = text, content = text }, {})
define_command("open_document", "open_document", { "path" }, { path = text }, {})
define_command("close_document", "close_document", { "path" }, { path = text }, {})
define_command("open", "open_path", { "path", "line" }, { path = text }, { line = position })
define_command("edit_document", "edit_document", { "path", "steps" }, { path = text }, {
  steps = list_of(check.record({ at = position },
    { old = list_of(document_line), new = list_of(document_line), step = one_of { "lines" } })),
  replace = check.record({ words = text, with = text }, { at = selection }),
  table = list_of(check.record(
    { change = one_of { "put", "insert", "remove", "fill", "sort", "look", "width", "merge",
      "unmerge", "add_sheet", "rename_sheet", "remove_sheet" } },
    { at = text, text = text, from = text, by = text, down = flag, look = cell_look, on = flag,
      letters = position, sheet = text, name = text })),
  take_back = check.record({ against = text }, { at = selection }),
  style = check.record({}, { at = selection, align = side,
    look = one_of { "bold", "italic", "underlined", "struck", "code" }, kind = line_kind }),
  comment = check.record({ change = one_of { "add", "answer", "resolve", "remove" } },
    { text = text, words = text, at = selection, id = whole, done = flag }) },
  function(command)
    for _, step in ipairs(command.steps or {}) do step.step = "lines" end
    if command.replace then with_end(command.replace.at) end
    if command.take_back then with_end(command.take_back.at) end
    if command.style then with_end(command.style.at) end
    if command.comment then with_end(command.comment.at) end
  end)
define_command("outline_document", "outline_document", { "path" }, { path = text }, {})
define_command("export_document", "export_document", { "path", "new_path" },
  { path = text, new_path = text }, {})
define_command("insert_picture", "insert_picture", { "path", "picture", "more" },
  { path = text, picture = text }, { more = texts })
define_command("dictionary", "dictionary", { "language", "get" }, {},
  { language = one_of(languages), get = flag })
define_command("find_in_document", "find_in_document", { "path", "words", "from", "back" },
  { path = text }, { words = text, against = text, from = selection, back = flag },
  function(command) with_end(command.from) end)
define_command("read_cells", "read_cells", { "path", "at" }, { path = text, at = text }, {})
define_command("list_dir", "list_dir", { "path" }, { path = text }, {})
define_command("find_files", "find_files", { "words", "path" }, { words = text },
  { path = text, every_line = flag })
define_command("delete", "delete_path", { "path" }, { path = text }, {})
define_command("rename", "rename_path", { "path", "new_path" },
  { path = text, new_path = text }, {})
define_command("make_folder", "make_folder", { "path" }, { path = text }, {})
define_command("copy", "copy_path", { "path", "new_path" }, { path = text, new_path = text }, {})
define_command("shell", "run_shell", { "command", "network" }, { command = text }, { network = flag })
define_command("fetch", "fetch", { "address" }, { address = text }, {})
define_command("ask", "ask_agent", { "prompt", "input" }, { prompt = text }, { input = text })
define_command("send", "send", { "msg_type", "payload", "window_id" }, { msg_type = text },
  { window_id = text, payload = fields })
define_command("schedule", "schedule", { "delay_ms", "msg_type", "payload" },
  { delay_ms = size, msg_type = text }, { payload = fields })
-- A tool of an outside service, such as `cmd.use_service("github.list_issues", { owner = "a", repo = "b" })`.
-- Its name must be in `app.services`. The answer comes as the message `service_answered` with `tool`,
-- `arguments` and `answer`, and a problem as `effect_failed` with `cmd` and `error`
define_command("use_service", "use_service", { "tool", "arguments" }, { tool = text },
  { arguments = fields })
define_command("notify", "notify", { "title", "text" }, { title = text }, { text = text })
define_command("tell", "tell", { "event", "fields" }, { event = text }, { fields = fields })
define_command("error", "report_error", { "error" }, { error = text }, {})

---------------------------------------------------------------------------------------------------
-- The OS calls these two on what `view` and `update` return. A patch may have built or changed
-- widgets by hand, as in `tree.children[1].label = "New"`, so everything is checked again.
---------------------------------------------------------------------------------------------------

local function check_view(node, inside)
  if not check.is_widget(node) then
    error("`view` must return a widget such as Window(...), not " .. describe(node), 0)
  end
  local definition = widget_definitions[node.type]
  if not definition then error("there is no widget of type " .. describe(node.type), 0) end
  if inside and node.type == "window" then
    error("a Window can't be inside another widget. To add to an older view, insert into its "
      .. "`children`", 0)
  end
  local result = check.check(definition, node)
  for i, child in ipairs(result.children or {}) do result.children[i] = check_view(child, true) end
  if result.left then result.left = check_view(result.left, true) end
  if result.right then result.right = check_view(result.right, true) end
  return result
end

local function check_commands(commands)
  if not commands then return {} end
  if type(commands) ~= "table" or commands.cmd then commands = { commands } end
  local result = {}
  for i, command in ipairs(check.numbered(commands)) do
    local definition = type(command) == "table" and command_definitions[command.cmd]
    if not definition then
      error("`update` must return commands such as cmd.read_file(path), not "
        .. describe(command), 0)
    end
    result[i] = check.check(definition, command)
  end
  return result
end

return check_view, check_commands, tone
