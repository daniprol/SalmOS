-- Runs once in every new sandbox, before any app code. It receives `after_pcall`, a Rust
-- function that raises the "ran too long" error once the limit is used up. Otherwise it returns
-- its arguments, with errors from Rust turned into text.
local after_pcall = ...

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
local date, time = os.date, os.time
os = { time = time }
-- The original works through a format inside C, where the limits can't reach.
function os.date(format, ...)
  if #tostring(format or "") > 1000 then error("the format of os.date is too long", 2) end
  return date(format, ...)
end
string.dump = nil
table.move = nil -- it can loop for hours inside C, where the limits can't reach

-- An app may catch its own errors, but not the "ran too long" error.
local original_pcall = pcall
function pcall(action, ...)
  return after_pcall(original_pcall(action, ...))
end

-- Without a function, the original compares inside C, which takes hours for many huge texts.
local sort, error, type = table.sort, error, type
local function is_less(a, b) return a < b end
function table.sort(list, comes_first)
  if type(list) ~= "table" then
    error("bad argument #1 to 'sort' (table expected, got " .. type(list) .. ")", 2)
  end
  sort(list, comes_first or is_less)
end
