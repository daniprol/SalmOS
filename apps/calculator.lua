-- Calculator: a grid of buttons that works like a pocket calculator.
--
-- It shows how one function can handle many buttons. The button `digit:7` sends the message
-- `digit` with `msg.arg == "7"`, so there is no need for ten message types.

app = { id = "calculator", title = "Calculator", icon = "calculator", capabilities = {} }

function init()
  return {
    display = "0",
    typing = false, -- true while the person is typing the number on the display
    stored = "",    -- the number on the left side, waiting for the one on the right
    operator = "",  -- the operator between them
  }
end

-- What each operator does. A patch can add one, plus a key for it in `keys`.
operators = {
  ["+"] = function(a, b) return a + b end,
  ["-"] = function(a, b) return a - b end,
  ["*"] = function(a, b) return a * b end,
  ["/"] = function(a, b) return a / b end,
}

-- Row by row. The label is the one in `key_labels`, or the text after the colon. The keyboard
-- presses the key with the label or the id that is typed, so both `*` and `×` multiply.
keys = {
  "clear", "sign", "percent", "operator:/",
  "digit:7", "digit:8", "digit:9", "operator:*",
  "digit:4", "digit:5", "digit:6", "operator:-",
  "digit:1", "digit:2", "digit:3", "operator:+",
  "digit:0", "digit:.", "back", "equals:=",
}

key_labels = {
  clear = "C", sign = "±", percent = "%",
  ["operator:/"] = "÷", ["operator:*"] = "×", ["operator:-"] = "−",
}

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
  m.display = finite and string.format("%.10g", result) or tr("Error")
end

function view(m)
  return Window(tr("Calculator"), {
    w = 280, h = 390,
    Group("", { -- without a label it is a box
      Row { Text(waiting(m), "dim"), Text { m.display, "heading", align = "right" } },
    }),
    Grid { cols = 4, gap = 6, key_buttons(m) },
  })
end

-- The first number and the operator, such as "642.25 ×", while the second one is on the display.
function waiting(m)
  return m.operator == "" and "" or m.stored .. " " .. sign_of("operator:" .. m.operator)
end

function sign_of(key)
  local group, sign = key:match("^(%a+):?(.*)")
  return key_labels[key] or key_labels[group] or sign
end

function key_buttons(m)
  local buttons = {}
  for i, id in ipairs(keys) do
    local group, sign = id:match("^(%a+):?(.*)")
    buttons[i] = Button {
      id = id,
      label = id ~= "back" and sign_of(id) or nil,
      icon = id == "back" and "back" or nil,
      tip = id == "back" and tr("Delete the last digit") or nil,
      kind = group == "operator" and "accent" or group == "equals" and "primary" or "normal",
      -- The operator that waits for the next number stays down.
      active = group == "operator" and sign == m.operator and not m.typing,
    }
  end
  return buttons
end
