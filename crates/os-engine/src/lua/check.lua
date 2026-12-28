-- Checks what an app wrote against the definition of a widget or command, and explains mistakes
-- in words that a person or an LLM can act on. The definitions are in `dsl.lua`.
--
-- Receives `constructor` from `script.rs`, which adds the line of the app to a mistake.
local constructor = ...

-- Apps may use names like `next` for their own functions, so this file keeps its own copies.
local error, ipairs, pairs, pcall, select = error, ipairs, pairs, pcall, select
local tostring, tonumber, type, floor, math_type = tostring, tonumber, type, math.floor, math.type
local concat, insert, sort, format = table.concat, table.insert, table.sort, string.format

---------------------------------------------------------------------------------------------------
-- Kinds of fields. Each takes what the app wrote and returns what to store, or nil and what is
-- wrong with it.
---------------------------------------------------------------------------------------------------

local function describe(value)
  if value == nil then return "nothing (nil)" end
  if type(value) == "function" then return "a function (are the brackets missing?)" end
  if type(value) == "string" then return format("the text %q", value:sub(1, 40)) end
  if type(value) == "table" then return "a table" end
  return tostring(value)
end

local function is_whole(value)
  return type(value) == "number" and value == floor(value) and value > -2 ^ 53 and value < 2 ^ 53
end

local function text(value)
  if type(value) == "string" then return value end
  if is_whole(value) then return format("%d", value) end
  if type(value) == "number" then return tostring(value) end
  return nil, "must be text, not " .. describe(value)
end

local function number(value)
  if type(value) == "number" then return value end
  return nil, "must be a number, not " .. describe(value)
end

local function whole(least)
  return function(value)
    if is_whole(value) and (not least or value >= least) then return value end
    local range = least and (" from " .. least .. " up") or ""
    return nil, "must be a whole number" .. range .. ", not " .. describe(value)
  end
end

local function flag(value)
  if type(value) == "boolean" then return value end
  return nil, "must be true or false, not " .. describe(value)
end

-- A day such as "2027-03-01", or "" for none.
local function day(value)
  if value == "" then return value end
  local month, last = tostring(value):match("^%d%d%d%d%-(%d%d)%-(%d%d)$")
  month, last = tonumber(month), tonumber(last)
  if month and month >= 1 and month <= 12 and last >= 1 and last <= 31 then return value end
  return nil, 'must be a day such as "2027-03-01", or "" for none, not ' .. describe(value)
end

local function one_of(choices)
  return function(value)
    for _, choice in ipairs(choices) do
      if value == choice then return value end
    end
    return nil, "must be one of " .. concat(choices, ", ") .. ", not " .. describe(value)
  end
end

local function list(value)
  if type(value) == "table" then return value end
  return nil, "must be a list, not " .. describe(value)
end

-- Too many to look at each. Large pictures of the OS are one text.
local function pixels(value)
  if type(value) == "string" then return value end
  return list(value)
end

local function list_of(kind)
  return function(value)
    if type(value) ~= "table" then return list(value) end
    local items = {}
    for position = 1, #value do
      local item, problem = kind(value[position])
      if problem then return nil, "has a wrong item " .. position .. ": it " .. problem end
      items[position] = item
    end
    return items
  end
end

local function fields(value)
  if type(value) == "table" then return value end
  return nil, "must be a table of named fields, not " .. describe(value)
end

-- A table with these named fields, such as an item of `Steps`.
local function record(needs, may)
  return function(value)
    if type(value) ~= "table" then return fields(value) end
    local result = {}
    for field, content in pairs(value) do
      local kind = needs[field] or may[field]
      if not kind then return nil, "has no field `" .. tostring(field) .. "`" end
      local checked, problem = kind(content)
      if problem then return nil, "has the field `" .. field .. "`, which " .. problem end
      result[field] = checked
    end
    for field in pairs(needs) do
      if result[field] == nil then return nil, "needs the field `" .. field .. "`" end
    end
    return result
  end
end

local function is_widget(value)
  return type(value) == "table" and value.type ~= nil
end

local function widget(value)
  if is_widget(value) then return value end
  return nil, "must be a widget, not " .. describe(value)
end

-- The numbered values of a table in order, without the `nil` and `false` ones.
local function numbered(source)
  local positions = {}
  for key, value in pairs(source) do
    if math_type(key) == "integer" and value then positions[#positions + 1] = key end
  end
  sort(positions)
  local values = {}
  for i, position in ipairs(positions) do values[i] = source[position] end
  return values
end

local function widgets(value)
  if is_widget(value) then return { value } end
  if type(value) ~= "table" then return nil, "must be widgets, not " .. describe(value) end
  local found = {}
  for key in pairs(value) do
    if type(key) == "string" then
      return nil, "must be widgets, not a table with the field `" .. key .. "`"
    end
  end
  for _, child in ipairs(numbered(value)) do
    local members, problem = widgets(child)
    if problem then return nil, problem end
    for _, member in ipairs(members) do insert(found, member) end
  end
  return found
end

---------------------------------------------------------------------------------------------------
-- A definition is a table with
--   name             what error messages call it, such as `Button`
--   tag_field, tag   the field that marks the result, such as `type = "button"`
--   order            the fields that values without a name fill, in this order
--   needs, may       the required and the optional fields, each with its kind
--   finish           optional: a last step that fills in fields
--   build            optional: makes the result from other widgets, for the parts in `parts.lua`
---------------------------------------------------------------------------------------------------

-- Turns what the app wrote into a clean table, or raises an error without a position.
local function check(definition, source)
  local label = definition.name
  if type(source.id) == "string" then label = format("%s %q", label, source.id) end
  local result = {}
  local function store(field, value)
    local kind = definition.needs[field] or definition.may[field]
    if not kind then
      local known = concat(definition.fields, ", ")
      error(format("%s has no field `%s`. Its fields are: %s", label, field, known), 0)
    end
    local checked, problem = kind(value)
    if problem then error(format("%s is wrong: `%s` %s", label, field, problem), 0) end
    result[field] = checked
  end

  for field, value in pairs(source) do
    if type(field) == "string" and field ~= definition.tag_field then store(field, value) end
  end
  local unnamed = numbered(source)
  if definition.may.children then
    local children = result.children or {}
    local more, problem = widgets(unnamed)
    if problem then error(label .. " is wrong: its children " .. problem, 0) end
    for _, child in ipairs(more) do insert(children, child) end
    result.children = children
  else
    for i, value in ipairs(unnamed) do
      local field = definition.order[i]
      if not field then error(label .. " can't contain " .. describe(value), 0) end
      store(field, value)
    end
  end

  if definition.finish then definition.finish(result) end
  for _, field in ipairs(definition.fields) do
    if definition.needs[field] and result[field] == nil then
      error(label .. " needs the field `" .. field .. "`", 0)
    end
  end
  result[definition.tag_field] = definition.tag
  return result
end

-- Turns the arguments of `Name { ... }`, `Name("a", "b")` or `Name("a", { ... })` into one table.
local function collect(definition, ...)
  local first, second = ...
  if definition.tag_field == "type" and is_widget(first) then return { ... } end
  if type(first) == "table" then return first end
  local source = {}
  if definition.may.children and type(second) == "table" then
    if is_widget(second) then second = { second } end
    for key, value in pairs(second) do source[key] = value end
    source[definition.order[1] or 0] = first
    return source
  end
  if select("#", ...) > #definition.order then
    local most = #definition.order
    error(format("%s takes at most %d values without a name", definition.name, most), 0)
  end
  local arguments = { ... }
  for i, field in ipairs(definition.order) do source[field] = arguments[i] end
  return source
end

local function construct(definition, ...)
  local result = check(definition, collect(definition, ...))
  if definition.build then return definition.build(result) end
  return result
end

-- Returns the function that apps call, such as `Button`.
local function define(definition)
  definition.fields = {}
  for field in pairs(definition.needs) do insert(definition.fields, field) end
  for field in pairs(definition.may) do insert(definition.fields, field) end
  sort(definition.fields)
  return constructor(function(...) return pcall(construct, definition, ...) end)
end

return {
  text = text, number = number, whole = whole, flag = flag, day = day, one_of = one_of, list = list,
  pixels = pixels,
  list_of = list_of, fields = fields, record = record, widget = widget, widgets = widgets,
  define = define, check = check, describe = describe, numbered = numbered, is_widget = is_widget,
}
