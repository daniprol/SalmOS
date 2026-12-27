-- Sheets: tables with formulas, in the CSV files of the workspace.
--
-- There is no code here for cells, formulas, copying, saving or undo: the widget `Document` and the OS do
-- all of that. The app has what is around the table: the line for formulas, buttons, a chart, and what the
-- selected numbers come to.
--
-- `update` looks for a function in `on` with the name of the message. To change what one of them does, a
-- live patch replaces it, such as `function on.chart(m) ... end`.

app = {
  id = "sheets",
  title = "Sheets",
  icon = "table",
  capabilities = { "fs_read", "fs_write" },
  messages = { "files_changed", "document", "open_file", "change", "show_chart" },
  fields = {
    open_file = { path = "a CSV file, such as `budget.csv`" },
    change = {
      changes = "a list as in `cmd.edit_document`, such as `{ change = \"put\", at = \"B2\", text = \"=SUM(B3:B9)\" }`",
    },
    show_chart = { at = "the cells with the numbers, such as `B2:B9`" },
  },
  -- The model says only which file shows. So undo is about what is in it.
  undo = false,
  -- The next window starts with the same file.
  remember = { "path", "chart" },
}

function init()
  return {
    path = "",      -- the file that shows, or "" for the list of files
    files = {},     -- the paths of all CSV files
    about = nil,    -- what the OS says about the file: saved, problem, cells, cell, numbers
    chart = nil,    -- { at, kind, columns, labels }, each column with a name and its values
    bars = 0,       -- counts up, so that the line for a name gets the keyboard
    name = nil,     -- the name of a new table, while the person types it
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

local function find_tables() return cmd.find_files(".csv") end

function on.files_changed(m)
  if m.path == "" then return { find_tables() } end
  -- A window that has just opened shows its file again.
  if not m.about then return { cmd.open_document(m.path) } end
end

function on.files_found(m, msg)
  m.files = {}
  for _, hit in ipairs(msg.found) do
    if not hit.is_dir and not hit.line and hit.path:lower():match("%.csv$") then
      table.insert(m.files, hit.path)
    end
  end
  table.sort(m.files)
end

function on.open_file(m, msg) return open(m, msg.path) end

function open(m, path)
  m.path, m.about, m.chart, m.name = path, nil, nil, nil
  return { cmd.open_document(path) }
end

function on.file(m, msg)
  if msg.open and m.files[msg.index] then return open(m, m.files[msg.index]) end
end

function on.all_files(m)
  m.path, m.about, m.chart = "", nil, nil
  return { find_tables() }
end

function on.new(m)
  m.bars, m.name = m.bars + 1, tr("Table") .. ".csv"
end

function on.cancel(m) m.name = nil end

function on.name(m, msg)
  m.name = msg.value
  if msg.submit then return on.create(m) end
end

function on.create(m)
  if not m.name or problem_with(m, m.name) then return end
  local path = m.name:match("^%s*(.-)%s*$")
  if not path:lower():match("%.csv$") then path = path .. ".csv" end
  m.name = nil
  return { cmd.write_file(path, "") }
end

-- A new table must never take the place of another file.
function problem_with(m, name)
  name = name:match("^%s*(.-)%s*$"):lower()
  if name == "" or name:match("^%.") or name:find("\\") then return tr("Not a name for a file") end
  if not name:match("%.csv$") then name = name .. ".csv" end
  for _, path in ipairs(m.files) do
    if path:lower() == name then return tr("There is already something with this name") end
  end
end

function on.file_written(m, msg) return open(m, msg.path) end

---------------------------------------------------------------------------------------------------
-- The table
---------------------------------------------------------------------------------------------------

function change(m, changes) return { cmd.edit_document { path = m.path, table = changes } } end

-- For agents, with the same words as in `cmd.edit_document`.
function on.change(m, msg)
  if m.path ~= "" and msg.changes then return change(m, msg.changes) end
end

function on.document(m, msg)
  if msg.path ~= m.path then return end
  m.about = {
    saved = msg.saved, problem = msg.problem, cells = msg.cells, cell = msg.cell or { name = "A1" },
    numbers = msg.numbers,
  }
  if m.chart then return { read_chart(m) } end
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
  if m.path ~= "" and msg.at then return start_chart(m, msg.at) end
end

function start_chart(m, at)
  m.chart = { at = at:upper():gsub("%$", ""), kind = "bars", columns = {}, labels = {} }
  return { read_chart(m) }
end

-- The first column is always read too, for its texts.
function read_chart(m)
  local at = m.chart.at
  local top, last = at:match("^%a+(%d*):?(.*)$")
  if not top then return cmd.read_cells(m.path, at) end
  return cmd.read_cells(m.path, "A" .. top .. ":" .. (last == "" and at or last))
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
  local document = Document { id = "table", path = m.path, look = "table" }
  return Window(m.path:match("[^/]*$"), {
    w = 900, h = 560, flush = true,
    toolbar(m),
    formula_line(m),
    m.chart and SplitPane { ratio = 0.62, document, chart(m) } or document,
    Text(status(m), "dim"),
    menus = menus(m),
  })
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
    problem and Text(problem, "dim"),
    #m.files > 0 and List { id = "file", items = m.files, icons = icons }
      or Text(tr("There are no tables yet. Every CSV file in the workspace shows here."), "dim"),
  })
end

function toolbar(m)
  local has = m.about ~= nil and not m.about.problem
  return Row {
    gap = 2,
    Button { id = "all_files", icon = "back", tip = tr("All tables") },
    Button { id = "sum", label = "Σ", tip = tr("Sum"), disabled = not has },
    Button { id = "sort_up", label = "A→Z", tip = tr("Sort, the smallest first"), disabled = not has },
    Button { id = "sort_down", label = "Z→A", tip = tr("Sort, the largest first"), disabled = not has },
    Menu { id = "insert", label = tr("Insert"), items = {
      tr("Row above"), tr("Row below"), tr("Column on the left"), tr("Column on the right"),
    } },
    Menu { id = "remove", label = tr("Delete"), items = { tr("Rows"), tr("Columns") } },
    Button { id = "chart", icon = "chart", tip = tr("Chart of what is selected"), disabled = not has,
      active = m.chart ~= nil },
    Text { content = m.about and m.about.cells or "", style = "dim", align = "right" },
  }
end

function on.insert(m, msg)
  local does = { on.row_above, on.row_below, on.column_left, on.column_right }
  return does[msg.index] and does[msg.index](m)
end

function on.remove(m, msg)
  if msg.index == 1 then return on.delete_rows(m) end
  return on.delete_columns(m)
end

function formula_line(m)
  local cell = m.about and m.about.cell or {}
  return Row {
    Input { id = "formula", value = cell.text or "",
      placeholder = tr("A number, a text, or a formula such as =SUM(A1:A9)") },
  }
end

function chart(m)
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
  return Scroll { id = "charts", Column(parts) }
end

function status(m)
  local about = m.about
  if not about then return m.path end
  if about.problem then return about.problem end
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
  local has = m.about ~= nil and not m.about.problem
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
  return { { of = "table", items = for_table }, { items = for_table } }
end
