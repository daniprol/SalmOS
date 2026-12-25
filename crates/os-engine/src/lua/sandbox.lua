-- Runs once in every new sandbox, before any app code. It receives `still_running`, a Rust
-- function that raises the "ran too long" error once the time is up and otherwise returns its
-- arguments.
local still_running = ...

-- Everything an app may use. All other globals are removed: `load` and friends run unchecked
-- code, `print` would write into the OS's own output, and coroutines and metatables can hide
-- code from the instruction limit.
local allowed = {
  assert = true, error = true, ipairs = true, next = true, pairs = true, pcall = true,
  rawequal = true, rawget = true, rawlen = true, rawset = true, select = true,
  tonumber = true, tostring = true, type = true, _G = true, _VERSION = true,
  string = true, table = true, math = true, utf8 = true,
}
for name in pairs(_G) do
  if not allowed[name] then _G[name] = nil end
end
string.dump = nil

-- These two can loop for hours inside C, where the instruction limit can't reach.
table.move = nil
local rep = string.rep
function string.rep(text, count, separator)
  if #text == 0 and #(separator or "") == 0 then return "" end
  return rep(text, count, separator)
end

-- An app may catch its own errors, but not the "ran too long" error.
local original_pcall = pcall
function pcall(action, ...)
  return still_running(original_pcall(action, ...))
end
