-- Parts that are made of the widgets above. Use them for what they are for, so that all apps look alike.
--   StatCard { label = "Income", value = "1,240 €", note = "12 % more than in May", tone = "good" }
--                         a number with its name. `tone` colors the note, or the value when there is no
--                         note. Children go below, such as a Chart. Several belong in a Grid with `least`
--   FormField { label = "Email", problem = m.problems.email, Input { id = "email", value = m.email } }
--                         the name above a control, and below it the `problem`, or a `note` that helps
--   Badge("Paid", "good")
--                         a word in a small box, with a tone. In a Table use `tones` and `tone_column`
--   FindBar { find = m.find }
--                         finds and replaces words in an open Document. `m.find` starts as {}. Begin `update`
--                         with `local commands = update_find(m.find, msg, m.path, selection)` and return when
--                         there are any. `selection` is the one in the message `document`. A button with
--                         the id "find" or "replace" opens it, and
--                         `Document { find = m.find.marks, show = m.find.place }` shows the places. With
--                         `read_only = true` nothing can be replaced
--
-- `dsl.lua` runs this after its own definitions, and gives it `check` and the kinds of fields.
local check, tone = ...

-- Apps may use these names for their own functions, so this file keeps its own copies.
local Group, Column, Row, Text, Input, Button = Group, Column, Row, Text, Input, Button
local cmd, tr, utf8 = cmd, tr, utf8
local text, flag, widgets, fields = check.text, check.flag, check.widgets, check.fields

local function define_part(name, order, needs, may, build)
  _G[name] = check.define {
    name = name, tag_field = "type", tag = name, order = order, needs = needs, may = may, build = build,
  }
end

local function some(words) return words and words ~= "" and words or nil end

define_part("StatCard", { "label", "value" }, { label = text, value = text },
  { note = text, tone = tone, children = widgets }, function(card)
    local note = some(card.note)
    return Group("", {
      Column {
        gap = 2,
        Text(card.label, "dim"),
        Text { card.value, "heading", tone = not note and card.tone or nil },
        note and Text { note, not card.tone and "dim" or nil, tone = card.tone },
      },
      card.children,
    })
  end)

define_part("FormField", { "label" }, { label = text },
  { note = text, problem = text, children = widgets }, function(field)
    local problem, note = some(field.problem), some(field.note)
    return Column {
      gap = 4,
      Text(field.label, "strong"),
      field.children,
      problem and Text { problem, tone = "bad" } or note and Text(note, "dim"),
    }
  end)

define_part("Badge", { "label", "tone" }, { label = text }, { tone = tone }, function(badge)
  return Text { badge.label, "badge", tone = badge.tone }
end)

---------------------------------------------------------------------------------------------------
-- Finding words in an open document, and putting others in their place
--
-- `find` is a part of the app's model: `does` is "find" or "replace" while the bar is open, `words` and
-- `with` are what was typed, `marks` the words to mark, `total` and `index` say how many there are, and
-- `place` is the one that shows.
---------------------------------------------------------------------------------------------------

local function same(a, b)
  return a.from.line == b.from.line and a.from.letter == b.from.letter
    and a.to.line == b.to.line and a.to.letter == b.to.letter
end

local function look(find, path, from, back)
  find.total, find.index = nil, nil
  if path == "" or (find.words or "") == "" then return {} end
  return { cmd.find_in_document(path, find.words, from, back) }
end

local does = {}

local function open(find, msg, path, selection, what)
  if path == "" then return {} end
  find.does, find.times = what, (find.times or 0) + 1
  if msg.value then find.words = msg.value end
  find.words, find.with = find.words or "", find.with or ""
  find.marks = find.words
  -- With each letter it looks again from where the person was.
  find.start = { from = selection.from, to = selection.from }
  return look(find, path, find.start)
end

function does.find(find, msg, path, selection) return open(find, msg, path, selection, "find") end
function does.replace(find, msg, path, selection) return open(find, msg, path, selection, "replace") end

function does.find_words(find, msg, path, selection)
  find.words, find.marks = msg.value, msg.value
  if msg.submit then return does.find_next(find, msg, path, selection) end
  return look(find, path, find.start)
end

function does.find_next(find, _, path, selection)
  find.start = { from = selection.from, to = selection.from }
  return look(find, path, selection)
end

function does.find_previous(find, _, path, selection) return look(find, path, selection, true) end

function does.find_with(find, msg, path, selection)
  find.with = msg.value
  if msg.submit then return does.replace_one(find, msg, path, selection) end
  return {}
end

function does.replace_one(find, msg, path, selection)
  local at = find.total and find.place
  if not at or not same(at, selection) then return does.find_next(find, msg, path, selection) end
  local after = at
  -- A cell has no letters, and is only looked at once.
  if not same(at, { from = at.from, to = at.from }) then
    local spot = { line = at.from.line, letter = at.from.letter + utf8.len(find.with) }
    after = { from = spot, to = spot }
  end
  return {
    cmd.edit_document { path = path, replace = { words = find.words, with = find.with, at = at } },
    cmd.find_in_document(path, find.words, after),
  }
end

function does.replace_all(find, _, path, selection)
  return {
    cmd.edit_document { path = path, replace = { words = find.words, with = find.with } },
    cmd.find_in_document(path, find.words, selection),
  }
end

function does.find_close(find)
  find.does, find.marks, find.total, find.index = nil, nil, nil, nil
  return {}
end

function does.document_found(find, msg, path)
  if msg.against or msg.path ~= path or msg.words ~= find.words then return nil end
  find.total, find.index = msg.total, msg.index
  find.place = msg.selection or find.place
  return {}
end

-- Commands when the message was for the bar, and nil when it was not.
function update_find(find, msg, path, selection)
  path = path or ""
  if find.path ~= path then find.path, find.total, find.index, find.place = path, nil, nil, nil end
  if msg.type == "document" and msg.path == path and msg.selection and find.place then
    -- The person went on from there, so the same place can be shown again.
    if not same(find.place, msg.selection) then find.place = nil end
  end
  local act = does[msg.type]
  local first = { line = 1, letter = 1 }
  return act and act(find, msg, path, selection or { from = first, to = first })
end

define_part("FindBar", { "find" }, { find = fields }, { read_only = flag }, function(bar)
  local find = bar.find
  if not find.does then return nil end
  local none = (find.total or 0) == 0
  local count = ""
  if find.words ~= "" and find.total then
    count = none and tr("Nothing found") or tr("{number} of {total}", { number = find.index, total = find.total })
  end
  return Column {
    gap = 4,
    Row {
      Input { id = "find_words:" .. find.times, value = find.words, placeholder = tr("Find"), select_all = true },
      Text(count, "dim"),
      Button { id = "find_previous", icon = "up", tip = tr("Previous"), disabled = none },
      Button { id = "find_next", label = tr("Next"), disabled = none },
      Button { id = "find_close", icon = "close", tip = tr("Close") },
    },
    find.does == "replace" and Row {
      Input { id = "find_with", value = find.with, placeholder = tr("Replace with"), select_all = true },
      Button { id = "replace_one", label = tr("Replace"), disabled = none or bar.read_only },
      Button { id = "replace_all", label = tr("Replace all"), disabled = none or bar.read_only },
    },
  }
end)
