-- Sheets: tables with formulas, in the Excel and CSV files of the workspace.
--
-- There is no code here for cells, formulas, copying, saving or undo: the widget `Document` and the OS do
-- all of that. The app has what is around the table: the line for formulas, buttons, a chart, the sheets
-- of an Excel file, and what the selected numbers come to.
--
-- `update` looks for a function in `on` with the name of the message. To change what one of them does, a
-- live patch replaces it, such as `function on.chart(m) ... end`.

app = {
  id = "sheets",
  title = "Sheets",
  icon = "table",
  capabilities = { "fs_read", "fs_write" },
  messages = { "files_changed", "document", "open_file", "change", "show_chart", "show_sheet", "find" },
  fields = {
    open_file = { path = "an Excel or CSV file, such as `budget.xlsx`" },
    change = {
      changes = "a list as in `cmd.edit_document`, such as `{ change = \"put\", at = \"B2\", text = \"=SUM(B3:B9)\" }`. "
        .. "Without the name of a sheet, as in `Prices!B2`, it is about the one that shows. What follows from other cells is a formula, such as a "
        .. "sum, so that it is right after the next change too",
    },
    show_chart = { at = "the cells with the numbers, such as `B2:B9`", kind = "`bars` or `line`, else `bars`" },
    show_sheet = { name = "a sheet of the Excel file" },
    find = { value = "words to find in the cells of all sheets" },
  },
  -- The model says only which file and sheet show. So undo is about what is in it.
  undo = false,
  -- The next window starts with the same file.
  remember = { "path", "sheet", "chart" },
}

function init()
  return {
    path = "",      -- the file that shows, or "" for the list of files
    files = {},     -- the paths of all tables
    hits = {},      -- the same for each ending that was looked for
    sheet = 1,      -- the number of the sheet that shows
    about = nil,    -- what the OS says about the file: saved, problem, cells, cell, numbers, sheets
    chart = nil,    -- { at, kind, columns, labels }, each column with a name and its values
    slides = nil,   -- { at, sheet, min, max, step, sign }, the cell whose number a slider changes
    no_charts = nil, -- true when the person has closed the charts of the file
    bars = 0,       -- counts up, so that the line for a name gets the keyboard
    name = nil,     -- the name of a new table, while the person types it
    renames = nil,  -- the new name of the sheet, while the person types it
    bar = nil,      -- "find" or "replace", while the line for it is open
    words = "",     -- to find, and what replaces them
    with = "",
    found = nil,    -- { total, index, selection }, how many cells have the words
    starts = nil,   -- what was selected before the first letter to find
    show = nil,     -- the cell to go to
  }
end

on = {}

function update(m, msg)
  local does = on[msg.type]
  return m, does and does(m, msg) or {}
end

---------------------------------------------------------------------------------------------------
-- Files
---------------------------------------------------------------------------------------------------

local ENDINGS = { "csv", "xlsx", "xlsm" }

local function find_tables()
  local searches = {}
  for _, ending in ipairs(ENDINGS) do table.insert(searches, cmd.find_files("." .. ending)) end
  return searches
end

function is_table(path)
  local ending = path:lower():match("%.(%a+)$")
  for _, known in ipairs(ENDINGS) do
    if ending == known then return true end
  end
  return false
end

function on.files_changed(m)
  if m.path == "" then return find_tables() end
  -- A window that has just opened shows its file again.
  if not m.about then return { cmd.open_document(m.path) } end
end

function on.files_found(m, msg)
  m.hits[msg.words] = {}
  for _, hit in ipairs(msg.found) do
    -- A name such as `a.csv.xlsx` is found twice.
    if not hit.is_dir and not hit.line and hit.path:lower():sub(-#msg.words) == msg.words then
      table.insert(m.hits[msg.words], hit.path)
    end
  end
  m.files = {}
  for _, paths in pairs(m.hits) do
    for _, path in ipairs(paths) do table.insert(m.files, path) end
  end
  table.sort(m.files)
end

function on.open_file(m, msg) return open(m, msg.path) end

function open(m, path)
  local old = m.path
  m.path, m.about, m.chart, m.name, m.sheet, m.renames = path, nil, nil, nil, 1, nil
  m.bar, m.found, m.show, m.no_charts, m.slides = nil, nil, nil, nil, nil
  local commands = { cmd.open_document(path) }
  if old ~= "" and old ~= path then table.insert(commands, cmd.close_document(old)) end
  return commands
end

function on.file(m, msg)
  if msg.open and m.files[msg.index] then return open(m, m.files[msg.index]) end
end

function on.all_files(m)
  local commands = find_tables()
  table.insert(commands, cmd.close_document(m.path))
  m.path, m.about, m.chart = "", nil, nil
  return commands
end

function on.new(m)
  m.bars, m.name = m.bars + 1, tr("Table") .. ".xlsx"
end

function on.cancel(m) m.name = nil end

function on.name(m, msg)
  m.name = msg.value
  if msg.submit then return on.create(m) end
end

function on.create(m)
  if not m.name or problem_with(m, m.name) then return end
  local path = m.name:match("^%s*(.-)%s*$")
  if not is_table(path) then path = path .. ".xlsx" end
  m.name = nil
  return { cmd.write_file(path, "") }
end

-- A new table must never take the place of another file.
function problem_with(m, name)
  name = name:match("^%s*(.-)%s*$"):lower()
  if name == "" or name:match("^%.") or name:find("\\") then return tr("Not a name for a file") end
  if not is_table(name) then name = name .. ".xlsx" end
  for _, path in ipairs(m.files) do
    if path:lower() == name then return tr("There is already something with this name") end
  end
end

function on.file_written(m, msg) return open(m, msg.path) end

---------------------------------------------------------------------------------------------------
-- The table
---------------------------------------------------------------------------------------------------

-- The name of cells in the sheet that shows, such as `'Prices'!B2`.
function here(m, cells)
  local sheet = sheet_name(m)
  if sheet == "" or not cells or cells:find("!") then return cells end
  return "'" .. sheet:gsub("'", "''") .. "'!" .. cells
end

function change(m, changes)
  for _, it in ipairs(changes) do
    it.from, it.by = here(m, it.from), here(m, it.by)
    if it.at then it.at = here(m, it.at) end
  end
  return { cmd.edit_document { path = m.path, table = changes } }
end

-- For agents, with the same words as in `cmd.edit_document`.
function on.change(m, msg)
  if m.path ~= "" and msg.changes then return change(m, msg.changes) end
end

function on.document(m, msg)
  if msg.path ~= m.path then return end
  m.about = {
    saved = msg.saved, problem = msg.problem, cells = msg.cells, cell = msg.cell or { name = "A1" },
    numbers = msg.numbers, sheets = msg.sheets, charts = msg.charts, selection = msg.selection, stuck = msg.read_only or msg.refused,
    read_only = msg.read_only ~= nil,
  }
  -- The person went on from there, so the same cell can be shown again.
  if msg.selection and not is_same(m.show, msg.selection) then m.show = nil end
  if msg.sheets then m.sheet = math.max(1, math.min(m.sheet, #msg.sheets)) end
  if m.chart and not msg.problem then return { read_chart(m) } end
end

-- One cell, also when there is a tab in it.
function quoted(text)
  if not text:find('[\t\n"]') then return text end
  return '"' .. text:gsub('"', '""') .. '"'
end

-- Every letter goes into the cell at once, as if it was typed there. So nothing gets lost when the person
-- goes elsewhere, and Undo takes back all that was typed without a pause.
function on.formula(m, msg)
  if not m.about or msg.value == (m.about.cell.text or "") then return end
  return change(m, { { change = "put", at = m.about.cell.name, text = quoted(msg.value) } })
end

-- To try numbers, and all formulas and charts follow. It goes from nothing to twice the number.
function on.slider(m)
  local number, sign = number_in(m)
  if slides(m) or not number then
    m.slides = nil
    return
  end
  local far = number == 0 and 100 or number * 2
  -- Two digits, and whole numbers stay whole.
  local step = 10 ^ (math.floor(math.log(math.abs(far), 10)) - 2)
  if number % 1 == 0 then step = math.max(1, step) end
  m.slides = { at = m.about.cell.name, sheet = m.sheet, min = math.min(0, far), max = math.max(0, far),
    step = step, sign = sign }
end

function on.number(m, msg)
  if not slides(m) then return end
  local text = string.format("%.10g", msg.value) .. m.slides.sign
  if text ~= m.about.cell.text then
    return change(m, { { change = "put", at = m.slides.at, text = text } })
  end
end

-- The number that is typed in the cell, and "%" if that is behind it. A formula has none.
function number_in(m)
  local text = m.about and m.about.cell.text or ""
  local number, sign = text:match("^(%-?[%d.]+)(%%?)$")
  return number and tonumber(number), sign
end

-- Another cell has no slider, until the person wants one.
function slides(m)
  return m.slides ~= nil and number_in(m) ~= nil and m.slides.at == m.about.cell.name and m.slides.sheet == m.sheet
end

-- The first and the last row and column of what is selected, as in "B" and 2.
function corners(m)
  local cells = m.about and m.about.cells or "A1"
  local left, top, right, bottom = cells:match("^(%a+)(%d+):(%a+)(%d+)$")
  if not left then
    left, top = cells:match("^(%a+)(%d+)$")
    right, bottom = left, top
  end
  return left, tonumber(top), right, tonumber(bottom)
end

function rows(m)
  local _, top, _, bottom = corners(m)
  return top .. ":" .. bottom, bottom - top + 1, top, bottom
end

function columns(m)
  local left, _, right = corners(m)
  return left .. ":" .. right, number_of(right) - number_of(left) + 1, number_of(left), number_of(right)
end

-- 1 for "A", and 27 for "AA".
function number_of(column)
  local number = 0
  for letter in column:gmatch(".") do number = number * 26 + letter:byte() - 64 end
  return number
end

function column_name(number)
  local name = ""
  while number > 0 do
    name = string.char(65 + (number - 1) % 26) .. name
    number = (number - 1) // 26
  end
  return name
end

function on.row_above(m) return change(m, { { change = "insert", at = rows(m) } }) end

function on.row_below(m)
  local _, count, _, bottom = rows(m)
  return change(m, { { change = "insert", at = bottom + 1 .. ":" .. bottom + count } })
end

function on.column_left(m) return change(m, { { change = "insert", at = columns(m) } }) end

function on.column_right(m)
  local _, count, _, last = columns(m)
  local at = column_name(last + 1) .. ":" .. column_name(last + count)
  return change(m, { { change = "insert", at = at } })
end

function on.delete_rows(m) return change(m, { { change = "remove", at = rows(m) } }) end
function on.delete_columns(m) return change(m, { { change = "remove", at = columns(m) } }) end

function on.sort_up(m) return sort(m, false) end
function on.sort_down(m) return sort(m, true) end

-- One column or cell means all rows up to the next empty one. Of a larger part, only these rows change their places.
function sort(m, down)
  local left, top, right, bottom = corners(m)
  local at = left ~= right and top ~= bottom and m.about.cells or nil
  return change(m, { { change = "sort", by = left .. top, down = down, at = at } })
end

-- The sum of the selected numbers, below or beside them. Of one cell, the sum of the numbers above it.
function on.sum(m)
  local left, top, right, bottom = corners(m)
  local changes = {}
  if left == right and top == bottom then
    if top == 1 then return end
    table.insert(changes, { change = "put", at = left .. top, text = formula(left, 1, left, top - 1) })
  elseif top == bottom then
    local at = column_name(number_of(right) + 1) .. top
    table.insert(changes, { change = "put", at = at, text = formula(left, top, right, top) })
  else
    for column = number_of(left), number_of(right) do
      local name = column_name(column)
      local text = formula(name, top, name, bottom)
      table.insert(changes, { change = "put", at = name .. bottom + 1, text = text })
    end
  end
  return change(m, changes)
end

function formula(left, top, right, bottom)
  return "=SUM(" .. left .. top .. ":" .. right .. bottom .. ")"
end

---------------------------------------------------------------------------------------------------
-- The sheets of an Excel file, and what cells look like. A CSV file has no place for that.
---------------------------------------------------------------------------------------------------

function sheet_name(m)
  local sheets = m.about and m.about.sheets
  return sheets and sheets[m.sheet] and sheets[m.sheet].name or ""
end

-- Hidden sheets have no tab. The second list has the number of the sheet for each tab.
function tabs(m)
  local names, numbers = {}, {}
  for i, sheet in ipairs(m.about and m.about.sheets or {}) do
    if not sheet.hidden or i == m.sheet then
      table.insert(names, sheet.name)
      table.insert(numbers, i)
    end
  end
  return names, numbers
end

function on.sheets(m, msg)
  local _, numbers = tabs(m)
  return show_sheet(m, numbers[msg.index] or m.sheet)
end

-- Asks again what is selected, because that is something else in each sheet.
function show_sheet(m, number)
  m.sheet, m.renames = number, nil
  return { cmd.open_document(m.path) }
end

function on.show_sheet(m, msg)
  for i, sheet in ipairs(m.about and m.about.sheets or {}) do
    if sheet.name:lower() == tostring(msg.name):lower() then return show_sheet(m, i) end
  end
end

function on.new_sheet(m)
  local taken, number = {}, #m.about.sheets + 1
  for _, sheet in ipairs(m.about.sheets) do taken[sheet.name:lower()] = true end
  while taken[(tr("Sheet") .. number):lower()] do number = number + 1 end
  m.sheet = #m.about.sheets + 1
  return change(m, { { change = "add_sheet", name = tr("Sheet") .. number } })
end

-- Undo brings it back.
function on.delete_sheet(m)
  local name = sheet_name(m)
  m.sheet = math.max(1, m.sheet - 1)
  return change(m, { { change = "remove_sheet", sheet = name } })
end

function on.rename_sheet(m) m.bars, m.renames = m.bars + 1, sheet_name(m) end
function on.keep_name(m) m.renames = nil end

function on.sheet_name(m, msg)
  m.renames = msg.value
  if msg.submit then return on.use_name(m) end
end

function on.use_name(m)
  local old, new = sheet_name(m), m.renames
  m.renames = nil
  if new and new ~= old then
    return change(m, { { change = "rename_sheet", sheet = old, name = new } })
  end
end

local GROUNDS = { "#fff2b3", "#cdeccd", "#cfe2ff", "#f8d0d0", "#e4e4e7" }
local INKS = { "#c62828", "#2e7d32", "#1565c0", "#757575" }
local FORMATS = { "#,##0.00", "0%", "0.00%", '#,##0.00 "€"', "$#,##0.00", "yyyy-mm-dd" }

-- Whether the cell with the keyboard has it.
function has_look(m, look)
  for _, has in ipairs(m.about and m.about.cell.looks or {}) do
    if has == look then return true end
  end
  return false
end

function give_look(m, look, on)
  return change(m, { { change = "look", at = m.about.cells, look = look, on = on } })
end

function on.bold(m) return give_look(m, "bold", not has_look(m, "bold")) end
function on.italic(m) return give_look(m, "italic", not has_look(m, "italic")) end
function on.underlined(m) return give_look(m, "underlined", not has_look(m, "underlined")) end

-- The last item of these menus takes the look away.
function on.ground(m, msg)
  local color = GROUNDS[msg.index]
  return give_look(m, { ground = color or GROUNDS[1] }, color ~= nil)
end

function on.ink(m, msg)
  local color = INKS[msg.index]
  return give_look(m, { ink = color or INKS[1] }, color ~= nil)
end

function on.format(m, msg)
  local format = FORMATS[msg.index]
  return give_look(m, { format = format or FORMATS[1] }, format ~= nil)
end

function on.cells(m, msg)
  local side = ({ "left", "center", "right" })[msg.index]
  if side then return give_look(m, { side = side }, true) end
  local does = msg.index == 5 and "merge" or "unmerge"
  return change(m, { { change = does, at = m.about.cells } })
end

---------------------------------------------------------------------------------------------------
-- Finding words in cells, and putting others in their place
---------------------------------------------------------------------------------------------------

function is_same(a, b)
  if not a or not b then return false end
  return a.from.line == b.from.line and a.from.letter == b.from.letter
    and a.to.line == b.to.line and a.to.letter == b.to.letter
end

function on.find(m, msg)
  open_bar(m, "find")
  if msg.value then
    m.words = msg.value
    return find(m, m.starts)
  end
end

function on.replace(m) open_bar(m, "replace") end

function open_bar(m, does)
  m.bars, m.bar, m.found, m.starts = m.bars + 1, does, nil, selection(m)
end

function on.close_bar(m) m.bar, m.found = nil, nil end

function selection(m)
  local start = { line = 1, letter = 1 }
  return m.show or m.about and m.about.selection or { from = start, to = start }
end

function on.words(m, msg)
  m.words = msg.value
  -- With each letter it looks again from where the person was.
  return find(m, msg.submit and selection(m) or m.starts)
end

function on.next(m) return find(m, selection(m)) end
function on.previous(m) return find(m, selection(m), true) end

function find(m, from, back)
  m.found = nil
  if m.path == "" or m.words == "" then return end
  return { cmd.find_in_document(m.path, m.words, from, back) }
end

function on.document_found(m, msg)
  if msg.path ~= m.path or msg.words ~= m.words then return end
  m.found = { total = msg.total, index = msg.index, selection = msg.selection }
  if not msg.selection then return end
  m.show = msg.selection
  for i, sheet in ipairs(m.about and m.about.sheets or {}) do
    if sheet.name == msg.sheet then m.sheet = i end
  end
end

function on.with(m, msg)
  m.with = msg.value
  if msg.submit then return on.replace_one(m) end
end

-- What a formula shows can be found, but only what is typed in a cell can be replaced.
function on.replace_one(m)
  local at = selection(m)
  if not m.found or not is_same(m.found.selection, at) then return on.next(m) end
  return {
    cmd.edit_document { path = m.path, replace = { words = m.words, with = m.with, at = at } },
    cmd.find_in_document(m.path, m.words, at),
  }
end

function on.replace_all(m)
  return {
    cmd.edit_document { path = m.path, replace = { words = m.words, with = m.with } },
    cmd.find_in_document(m.path, m.words, selection(m)),
  }
end

function find_bar(m)
  if not m.bar then return nil end
  local none = not m.found or m.found.total == 0
  local count = ""
  if m.words ~= "" and m.found then
    count = none and tr("Nothing found")
      or tr("{number} of {total}", { number = m.found.index, total = m.found.total })
  end
  return Column {
    gap = 4,
    Row {
      Input { id = "words:" .. m.bars, value = m.words, placeholder = tr("Find"), select_all = true },
      Text(count, "dim"),
      Button { id = "previous", icon = "up", tip = tr("Previous"), disabled = none },
      Button { id = "next", label = tr("Next"), disabled = none },
      Button { id = "close_bar", icon = "close", tip = tr("Close") },
    },
    m.bar == "replace" and Row {
      Input { id = "with", value = m.with, placeholder = tr("Replace with"), select_all = true },
      Button { id = "replace_one", label = tr("Replace"), disabled = none or not can_change(m) },
      Button { id = "replace_all", label = tr("Replace all"), disabled = none or not can_change(m) },
    },
  }
end

---------------------------------------------------------------------------------------------------
-- The chart: one picture for each column with numbers, with the texts of the first column below it
---------------------------------------------------------------------------------------------------

local MOST_CHARTS, MOST_BARS = 4, 200

function on.chart(m)
  if m.chart then
    m.chart = nil
    return
  end
  local left, top, right, bottom = corners(m)
  -- One row is no chart, so then it is about all of them.
  return start_chart(m, top == bottom and left .. ":" .. right or m.about.cells)
end

function on.show_chart(m, msg)
  if m.path ~= "" and msg.at then return start_chart(m, msg.at, msg.kind) end
end

function start_chart(m, at, kind)
  local sheet, cells = at:match("^(.*!)(.*)$")
  sheet, cells = sheet or here(m, "A1"):match("^.*!") or "", (cells or at):upper():gsub("%$", "")
  m.chart = { sheet = sheet, at = cells, kind = kind == "line" and "line" or "bars", columns = {}, labels = {} }
  return { read_chart(m) }
end

-- The first column is always read too, for its texts.
function read_chart(m)
  local at, sheet = m.chart.at, m.chart.sheet or ""
  local top, last = at:match("^%a+(%d*):?(.*)$")
  if not top then return cmd.read_cells(m.path, sheet .. at) end
  return cmd.read_cells(m.path, sheet .. "A" .. top .. ":" .. (last == "" and at or last))
end

function on.cells_read(m, msg)
  if not m.chart then return end
  local first = m.chart.at:match("^%a+")
  first = first and number_of(first) or 1
  local rows, title = {}, {}
  for _, row in ipairs(msg.rows) do
    local numbers = 0
    for i = first, #row do
      if type(row[i]) == "number" then numbers = numbers + 1 end
    end
    -- Names of columns and empty rows have no number.
    if numbers > 0 and #rows < MOST_BARS then
      table.insert(rows, row)
    elseif numbers == 0 and #rows == 0 then
      title = row
    end
  end
  m.chart.labels, m.chart.columns = {}, {}
  for _, row in ipairs(rows) do
    table.insert(m.chart.labels, type(row[1]) == "string" and row[1] or "")
  end
  for i = first, rows[1] and #rows[1] or 0 do
    local values, has_number = {}, false
    for _, row in ipairs(rows) do
      has_number = has_number or type(row[i]) == "number"
      table.insert(values, type(row[i]) == "number" and row[i] or 0)
    end
    if has_number and #m.chart.columns < MOST_CHARTS then
      local name = title[i] and title[i] ~= "" and tostring(title[i]) or column_name(i)
      table.insert(m.chart.columns, { name = name, values = values })
    end
  end
end

function on.kind(m, msg)
  if m.chart then m.chart.kind = msg.index == 2 and "line" or "bars" end
end

---------------------------------------------------------------------------------------------------
-- The window
---------------------------------------------------------------------------------------------------

function view(m)
  if m.path == "" then return start(m) end
  local document = Document { id = "table", path = m.path, look = "table", sheet = sheet_name(m),
    show = m.show, find = m.bar and m.words or nil }
  local names, numbers = tabs(m)
  return Window(m.path:match("[^/]*$"), {
    w = 900, h = 560, flush = true,
    toolbar(m),
    find_bar(m),
    m.renames and rename_line(m) or formula_line(m),
    #names > 1 and Tabs { id = "sheets", labels = names, selected_index = place_of(numbers, m.sheet) },
    (m.chart or shows_charts(m)) and SplitPane { ratio = 0.62, document, charts(m) } or document,
    m.about and m.about.cell.comment and Text(tr("Comment") .. ": " .. m.about.cell.comment),
    Text(status(m), "dim"),
    menus = menus(m),
  })
end

function is_book(m) return m.about ~= nil and m.about.sheets ~= nil end

function place_of(numbers, sheet)
  for i, number in ipairs(numbers) do
    if number == sheet then return i end
  end
end

-- Without a file: all tables that are there.
function start(m)
  local icons = {}
  for i in ipairs(m.files) do icons[i] = "table" end
  local problem = m.name and problem_with(m, m.name)
  return Window(tr("Sheets"), {
    w = 620, h = 440,
    m.name and Row {
      Input { id = "name:" .. m.bars, value = m.name, placeholder = tr("Name of the new table"),
        select_all = true },
      Button { id = "create", label = tr("Create"), kind = "primary", disabled = problem ~= nil },
      Button { id = "cancel", icon = "close", tip = tr("Cancel") },
    } or Row { Button { id = "new", label = tr("New table"), icon = "plus", kind = "primary" } },
    m.name and Text(problem or tr("With .csv at the end it is a CSV file, which has no looks and only one sheet."), "dim"),
    #m.files > 0 and List { id = "file", items = m.files, icons = icons }
      or Text(tr("There are no tables yet. Every Excel and CSV file in the workspace shows here."), "dim"),
  })
end

function toolbar(m)
  local has = can_change(m)
  local insert = {
    tr("Row above"), tr("Row below"), tr("Column on the left"), tr("Column on the right"),
  }
  if is_book(m) then table.insert(insert, tr("Sheet")) end
  local delete = { tr("Rows"), tr("Columns") }
  if is_book(m) then table.insert(delete, tr("Sheet")) end
  local bar = Row {
    gap = 2,
    Button { id = "all_files", icon = "back", tip = tr("All tables") },
    Button { id = "sum", label = "Σ", tip = tr("Sum"), disabled = not has },
    Button { id = "sort_up", label = "A→Z", tip = tr("Sort, the smallest first"), disabled = not has },
    Button { id = "sort_down", label = "Z→A", tip = tr("Sort, the largest first"), disabled = not has },
    Menu { id = "insert", label = tr("Insert"), items = insert },
    Menu { id = "remove", label = tr("Delete"), items = delete },
    Button { id = "chart", icon = "chart", tip = tr("Chart of what is selected"), disabled = not has,
      active = m.chart ~= nil },
    Button { id = "find", icon = "search", tip = tr("Find in this file") },
  }
  if is_book(m) then add_looks(m, bar.children) end
  table.insert(bar.children, Text { content = m.about and m.about.cells or "", style = "dim", align = "right" })
  return bar
end

function can_change(m)
  return m.about ~= nil and not m.about.problem and not m.about.read_only
end

-- What cells look like, for Excel files.
function add_looks(m, bar)
  local has = can_change(m)
  for _, it in ipairs {
    { "bold", "B", tr("Bold") }, { "italic", "I", tr("Italic") }, { "underlined", "U", tr("Underlined") },
  } do
    table.insert(bar, Button { id = it[1], label = it[2], tip = it[3], disabled = not has,
      active = has_look(m, it[1]) })
  end
  table.insert(bar, Menu { id = "ground", label = tr("Fill"), items = {
    tr("Yellow"), tr("Green"), tr("Blue"), tr("Red"), tr("Gray"), tr("No color"),
  } })
  table.insert(bar, Menu { id = "ink", label = tr("Letters"), items = {
    tr("Red"), tr("Green"), tr("Blue"), tr("Gray"), tr("No color"),
  } })
  table.insert(bar, Menu { id = "format", label = tr("Numbers"), items = {
    "1,234.50", "12%", "12.34%", "1,234.50 €", "$1,234.50", "2027-01-31", tr("As they are"),
  } })
  table.insert(bar, Menu { id = "cells", label = tr("Cells"), items = {
    tr("Left"), tr("Center"), tr("Right"), "-", tr("Make one cell"), tr("Make single cells"),
  } })
end

function rename_line(m)
  return Row {
    Input { id = "sheet_name:" .. m.bars, value = m.renames, placeholder = tr("Name of the sheet"),
      select_all = true },
    Button { id = "use_name", label = tr("Rename"), kind = "primary" },
    Button { id = "keep_name", icon = "close", tip = tr("Cancel") },
  }
end

function on.insert(m, msg)
  local does = { on.row_above, on.row_below, on.column_left, on.column_right, on.new_sheet }
  return does[msg.index] and does[msg.index](m)
end

function on.remove(m, msg)
  if msg.index == 1 then return on.delete_rows(m) end
  if msg.index == 2 then return on.delete_columns(m) end
  return on.delete_sheet(m)
end

function formula_line(m)
  local cell = m.about and m.about.cell or {}
  local number, about = number_in(m), slides(m) and m.slides
  return Row {
    Input { id = "formula", value = cell.text or "",
      placeholder = tr("A number, a text, or a formula such as =SUM(A1:A9)") },
    about and Slider { id = "number", value = math.max(about.min, math.min(number, about.max)),
      min = about.min, max = about.max, step = about.step },
    Button { id = "slider", icon = "target", tip = tr("Try numbers with a slider"), active = about and true,
      disabled = not number or not can_change(m) },
  }
end

-- The charts that an Excel file has come with what the OS says about it, with the numbers of now.
function shows_charts(m)
  return m.about ~= nil and m.about.charts ~= nil and not m.no_charts
end

function on.file_charts(m) m.no_charts = not m.no_charts or nil end

function charts(m)
  local parts = m.chart and own_chart(m) or {}
  if shows_charts(m) then
    table.insert(parts, Row {
      Text(tr("Charts in this file"), "dim"),
      Button { id = "file_charts", icon = "close", tip = tr("Close") },
    })
    for _, it in ipairs(m.about.charts) do add_chart(parts, it) end
  end
  return Scroll { id = "charts", Column(parts) }
end

-- All series of a chart have the same scale, so that they can be compared below each other.
function add_chart(parts, it)
  local most = 0
  for _, series in ipairs(it.series) do most = math.max(most, table.unpack(series.values)) end
  table.insert(parts, Text(it.name, "strong"))
  for _, series in ipairs(it.series) do
    if series.name ~= "" and series.name ~= it.name then table.insert(parts, Text(series.name, "dim")) end
    table.insert(parts, Chart { series.kind, series.values, labels = series.labels, max = most > 0 and most or nil })
  end
end

function own_chart(m)
  local about = m.chart
  local parts = { Select { id = "kind", options = { tr("Bar chart"), tr("Line chart") },
    selected_index = about.kind == "line" and 2 or 1 } }
  for _, column in ipairs(about.columns) do
    table.insert(parts, Text(column.name, "strong"))
    table.insert(parts, Chart { about.kind, column.values, labels = about.labels })
  end
  if #about.columns == 0 then
    table.insert(parts, Text(tr("Select cells with numbers for a chart."), "dim"))
  end
  return parts
end

function status(m)
  local about = m.about
  if not about then return m.path end
  if about.problem or about.stuck then return about.problem or about.stuck end
  local parts = { about.saved and tr("Saved") or tr("Not saved yet") }
  local numbers = about.numbers
  if numbers and numbers.count > 1 then
    for _, part in ipairs {
      { tr("Sum"), numbers.sum }, { tr("Average"), numbers.average }, { tr("Count"), numbers.count },
      { tr("Smallest"), numbers.min }, { tr("Largest"), numbers.max },
    } do
      table.insert(parts, part[1] .. ": " .. short(part[2]))
    end
  end
  return table.concat(parts, "  ·  ")
end

-- 0.3 and not 0.30000000000000004.
function short(number)
  local text = ("%.10g"):format(number)
  return text
end

function menus(m)
  local has = can_change(m)
  local for_table = {
    { id = "row_above", label = tr("Insert row above"), icon = "plus", disabled = not has },
    { id = "row_below", label = tr("Insert row below"), disabled = not has },
    { id = "column_left", label = tr("Insert column on the left"), disabled = not has },
    { id = "column_right", label = tr("Insert column on the right"), disabled = not has },
    { label = "-" },
    { id = "delete_rows", label = tr("Delete rows"), icon = "trash", disabled = not has },
    { id = "delete_columns", label = tr("Delete columns"), disabled = not has },
    { label = "-" },
    { id = "sort_up", label = tr("Sort, the smallest first"), disabled = not has },
    { id = "sort_down", label = tr("Sort, the largest first"), disabled = not has },
    { id = "sum", label = tr("Sum"), keys = "alt+=", disabled = not has },
    { id = "chart", label = tr("Chart of what is selected"), icon = "chart", disabled = not has },
  }
  local for_sheets = {
    { id = "rename_sheet", label = tr("Rename"), icon = "pencil", disabled = not has },
    { id = "new_sheet", label = tr("New sheet"), icon = "plus", disabled = not has },
    { id = "delete_sheet", label = tr("Delete sheet"), icon = "trash", disabled = not has or #tabs(m) < 2 },
  }
  for _, item in ipairs {
    { label = "-" },
    { id = "find", label = tr("Find…"), icon = "search", keys = "ctrl+f" },
    { id = "next", label = tr("Next"), keys = "f3", disabled = m.words == "" },
    { id = "previous", label = tr("Previous"), keys = "shift+f3", disabled = m.words == "" },
    { id = "replace", label = tr("Replace…"), keys = "ctrl+h", disabled = not has },
    m.bar and { id = "close_bar", label = tr("Cancel"), keys = "escape" } or nil,
  } do table.insert(for_table, item) end
  if m.about and m.about.charts then
    table.insert(for_table, { id = "file_charts", icon = "chart",
      label = m.no_charts and tr("Show the charts in this file") or tr("Hide the charts in this file") })
  end
  if is_book(m) then
    table.insert(for_table, { label = "-" })
    for _, item in ipairs(for_sheets) do table.insert(for_table, item) end
  end
  return {
    { of = "table", items = for_table }, { of = "sheets", items = for_sheets }, { items = for_table },
  }
end
