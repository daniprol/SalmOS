-- Calculator: a grid of buttons that works like a pocket calculator.
--
-- It shows how one function can handle many buttons. The button `digit:7` sends the message
-- `digit` with `msg.arg == "7"`, so there is no need for ten message types.

app = { id = "calculator", title = "Calculator", icon = "computer", capabilities = {} }

function init()
  return {
    display = "0",
    typing = false, -- true while the person is typing the number on the display
    stored = "",    -- the number on the left side, waiting for the one on the right
    operator = "",  -- the operator between them
  }
end

-- What each operator does. A patch can add one, plus a button for it in `keys`.
operators = {
  ["+"] = function(a, b) return a + b end,
  ["-"] = function(a, b) return a - b end,
  ["*"] = function(a, b) return a * b end,
  ["/"] = function(a, b) return a / b end,
}

keys = {
  { "clear", "sign", "percent", "operator:/" },
  { "digit:7", "digit:8", "digit:9", "operator:*" },
  { "digit:4", "digit:5", "digit:6", "operator:-" },
  { "digit:1", "digit:2", "digit:3", "operator:+" },
  { "digit:0", "digit:.", "back", "equals:=" },
}

-- The other keys show the text after the colon.
key_labels = { clear = " C ", sign = "+/-", percent = " % ", back = "Del" }

function update(m, msg)
  if msg.type == "clear" then
    return init()
  elseif msg.type == "digit" then
    press_digit(m, msg.arg)
  elseif msg.type == "back" and m.typing then
    m.display = m.display:sub(1, -2)
    if m.display == "" or m.display == "-" then m.display = "0" end
  elseif msg.type == "sign" and tonumber(m.display) then
    m.display = m.display:find("^-") and m.display:sub(2) or "-" .. m.display
  elseif msg.type == "percent" and tonumber(m.display) then
    m.display, m.typing = string.format("%.10g", tonumber(m.display) / 100), true
  elseif msg.type == "operator" then
    -- `2 + 3 +` shows 5 before it asks for the next number.
    if m.typing or m.operator == "" then calculate(m) end
    m.stored, m.operator = m.display, msg.arg
  elseif msg.type == "equals" then
    calculate(m)
    m.stored, m.operator = "", ""
  end
  return m
end

function press_digit(m, digit)
  if not m.typing then
    m.display, m.typing = "0", true
  end
  if digit == "." and m.display:find(".", 1, true) then return end
  if #m.display >= 15 then return end
  if m.display == "0" and digit ~= "." then m.display = "" end
  m.display = m.display .. digit
end

-- Replaces the display with the result of the waiting operation, if there is one.
function calculate(m)
  m.typing = false
  local left, right = tonumber(m.stored), tonumber(m.display)
  local operation = operators[m.operator]
  if not (left and right and operation) then return end
  local result = operation(left, right)
  local finite = result == result and math.abs(result) < math.huge
  m.display = finite and string.format("%.10g", result) or "Error"
end

function view(m)
  local waiting = m.operator ~= "" and m.stored .. " " .. m.operator or " "
  local rows = {}
  for i, row in ipairs(keys) do
    local buttons = {}
    for j, id in ipairs(row) do
      local label = key_labels[id] or " " .. id:match(":(.*)") .. " "
      local kind = id:find("^equals") and "primary" or "normal"
      buttons[j] = Button { id = id, label = label, kind = kind }
    end
    rows[i] = Row(buttons)
  end
  return Window("Calculator", {
    w = 200, h = 260,
    Text(waiting, "dim"),
    Text(m.display, "heading"),
    rows, -- a list of widgets counts as its members
  })
end
