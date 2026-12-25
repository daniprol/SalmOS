-- What a line of Lua in the terminal can use, on top of the widgets in `dsl.lua`:
--
--   input            the output of the stage before, as in `ls | : input:upper()`
--   lines()          its lines
--   json()           its value, when it is JSON
--   rows()           a list of tables, one for each line. The first line has the names, as in
--                    `ps aux | : rows()`. `rows(",")` cuts at each comma instead of at spaces
--   ui.table(data)   a window with a table of `data`, which is `json()`, `rows()` or `lines()` if
--                    you leave it out
--   os.windows()     the open windows
--
-- Everything only looks. A line that wants to change something goes on to the agent, `| ?`.
--
-- Receives what it needs from `console.rs`, and returns the function that looks at the result.
local from_json, to_json, windows, check_view = ...

local error, ipairs, next, pairs, pcall = error, ipairs, next, pairs, pcall
local max, min, tostring, type = math.max, math.min, tostring, type
local concat, insert, sort, find = table.concat, table.insert, table.sort, string.find
local Table, Window = Table, Window

local MOST_ROWS = 1000

function os.windows() return windows end

function lines()
  local found = {}
  for line in (input .. "\n"):gmatch("(.-)\r?\n") do insert(found, line) end
  while found[#found] == "" do found[#found] = nil end
  return found
end

function json(text) return from_json(text or input) end

-- Cuts at spaces, or at each `separator`. With spaces the last of the `most` cells takes the rest.
local function cells(line, separator, most)
  local found, from = {}, 1
  if not separator then from = find(line, "%S") or #line + 1 end
  while from <= #line + (separator and 1 or 0) do
    local first, last
    if separator then
      first, last = find(line, separator, from, true)
    elseif #found + 1 ~= most then
      first, last = find(line, "%s+", from)
    end
    insert(found, line:sub(from, (first or #line + 1) - 1))
    from = (last or #line + 1) + 1
  end
  return found
end

function rows(separator)
  local found, names = {}, nil
  for _, line in ipairs(lines()) do
    if not names then
      names = cells(line, separator)
    else
      local row = {}
      for i, cell in ipairs(cells(line, separator, #names)) do row[names[i] or i] = cell end
      insert(found, row)
    end
  end
  return found
end

local function as_text(value)
  if type(value) == "string" then return (value:gsub("%s+", " ")) end
  if value == nil then return "" end
  if type(value) == "table" then return to_json(value) end
  return tostring(value)
end

-- The field names in the order in which `input` has them, because a Lua table has no order.
local function names_of(list)
  local names, place = {}, {}
  for _, row in ipairs(list) do
    for name in pairs(type(row) == "table" and row or {}) do
      if not place[name] then
        insert(names, name)
        place[name] = type(name) == "number" and name or find(input, name, 1, true) or #input + 1
      end
    end
  end
  sort(names, function(a, b)
    if place[a] ~= place[b] then return place[a] < place[b] end
    return tostring(a) < tostring(b)
  end)
  return names
end

-- The headers and the rows of any table. One that is no list has a row for each field.
local function grid(data)
  local list = data
  if #data == 0 and next(data) ~= nil then
    list = {}
    for i, name in ipairs(names_of({ data })) do list[i] = { name = name, value = data[name] } end
  end
  local names, headers, found = names_of(list), {}, {}
  if list ~= data then names = { "name", "value" } end
  for i, name in ipairs(names) do headers[i] = tostring(name) end
  if #names == 0 then headers = { "value" } end
  for i = 1, min(#list, MOST_ROWS) do
    local row = list[i]
    found[i] = type(row) == "table" and {} or { as_text(row) }
    for column = #found[i] + 1, #headers do
      found[i][column] = type(row) == "table" and as_text(row[names[column]]) or ""
    end
  end
  return headers, found
end

ui = {}
function ui.table(data)
  if data == nil then
    local is_json, value = pcall(json)
    data = is_json and type(value) == "table" and value or rows()
    if #data == 0 and next(data) == nil then data = lines() end
  end
  if type(data) ~= "table" then data = { data } end
  local headers, found = grid(data)
  return Table { id = "table", headers = headers, rows = found }
end

-- The columns below each other, for the terminal.
local function table_text(data)
  local headers, found = grid(data)
  insert(found, 1, headers)
  local widths = {}
  for _, row in ipairs(found) do
    for i, cell in ipairs(row) do
      widths[i] = max(widths[i] or 0, min(utf8.len(cell) or #cell, 60))
    end
  end
  local texts = {}
  for number, row in ipairs(found) do
    local parts = {}
    for i, cell in ipairs(row) do
      local padding = widths[i] - (utf8.len(cell) or #cell)
      parts[i] = cell .. (i < #row and padding > 0 and (" "):rep(padding) or "")
    end
    texts[number] = concat(parts, "  ")
  end
  return concat(texts, "\n")
end

-- Returns the kind of result, the text for the terminal, and for a table its data or the window.
return function(value)
  if value == nil then return "text", "" end
  if type(value) == "function" then error("this is a function. Are the brackets missing?", 0) end
  if type(value) ~= "table" then return "text", tostring(value) end
  if type(value.type) == "string" then
    local is_whole = value.type == "table" or value.type == "list"
    local window = value.type == "window" and value
      or Window("Output", { value, flush = is_whole })
    local is_right, checked = pcall(check_view, window)
    if is_right then return "window", "", checked end
  end
  if next(value) == nil then return "text", "(nothing)" end
  if type(value[1]) == "table" or #value == 0 then return "data", table_text(value), value end
  local texts = {}
  for i, item in ipairs(value) do texts[i] = as_text(item) end
  return "data", concat(texts, "\n"), value
end
