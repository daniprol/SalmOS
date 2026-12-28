-- Runs once in every new sandbox, before any app code. It receives `after_pcall`, a Rust
-- function that raises the "ran too long" error once the limit is used up. Otherwise it returns
-- its arguments, with errors from Rust turned into text. `ask_time` notes that the code wants to know
-- what time it is: a view that does is not kept for the next time.
local after_pcall, ask_time = ...

-- Everything an app may use. All other globals are removed: `load` and friends run unchecked
-- code, `print` would write into the OS's own output, and coroutines and metatables can hide
-- code from the instruction limit.
local allowed = {
  assert = true, error = true, ipairs = true, next = true, pairs = true, pcall = true,
  rawequal = true, rawget = true, rawlen = true, rawset = true, select = true,
  tonumber = true, tostring = true, type = true, _G = true, _VERSION = true,
  string = true, table = true, math = true, utf8 = true, os = true, tr = true,
}
for name in pairs(_G) do
  if not allowed[name] then _G[name] = nil end
end
local date, time, original_pcall, error = os.date, os.time, pcall, error
os = {}
function os.time(at)
  if at == nil then
    ask_time()
    return time()
  end
  local is_right, result = original_pcall(time, at)
  if not is_right then error(result, 2) end -- with the line of the app
  return result
end
-- The original works through a format inside C, where the limits can't reach.
function os.date(format, at)
  if #tostring(format or "") > 1000 then error("the format of os.date is too long", 2) end
  if at == nil then ask_time() end
  return date(format, at)
end
string.dump = nil
table.move = nil -- it can loop for hours inside C, where the limits can't reach

-- An app may catch its own errors, but not the "ran too long" error.
function pcall(action, ...)
  return after_pcall(original_pcall(action, ...))
end

-- `tonumber(text:gsub(",", "."))` is what most people and models write. But `gsub` also returns how often it
-- replaced something, which the original takes for the base of the number and refuses. No base is that small.
local to_number, type = tonumber, type
function tonumber(value, ...)
  local base = ...
  if type(value) == "string" and (base == 0 or base == 1) then return to_number(value) end
  return to_number(value, ...)
end

-- Without a function, the original compares inside C, which takes hours for many huge texts.
local sort = table.sort
local function is_less(a, b) return a < b end
function table.sort(list, comes_first)
  if type(list) ~= "table" then
    error("bad argument #1 to 'sort' (table expected, got " .. type(list) .. ")", 2)
  end
  sort(list, comes_first or is_less)
end
