-- An app for the tasks that change an installed app. It has a mistake: an amount with a comma counts as 0.
app = { title = "Expenses", icon = "table", remember = { "entries" } }

KINDS = { "Food", "Travel", "Fun" }

function init()
  return { entries = {}, what = "", amount = "", kind = 1 }
end

local function add(m)
  if m.what == "" then return end
  table.insert(m.entries, { what = m.what, amount = m.amount, kind = KINDS[m.kind] })
  m.what, m.amount = "", ""
end

function update(m, msg)
  if msg.type == "what" then
    m.what = msg.value
  elseif msg.type == "amount" then
    m.amount = msg.value
    if msg.submit then add(m) end
  elseif msg.type == "kind" then
    m.kind = msg.index
  elseif msg.type == "add" then
    add(m)
  elseif msg.type == "remove" then
    table.remove(m.entries, tonumber(msg.arg))
  end
  return m
end

local function total(entries)
  local sum = 0
  for _, entry in ipairs(entries) do sum = sum + (tonumber(entry.amount) or 0) end
  return string.format("%.2f", sum)
end

function view(m)
  local rows = {}
  for i, entry in ipairs(m.entries) do rows[i] = { entry.what, entry.kind, entry.amount } end
  return Window("Expenses", {
    w = 480,
    Row {
      Input { id = "what", value = m.what, placeholder = "What" },
      Input { id = "amount", value = m.amount, placeholder = "Amount" },
      Select { id = "kind", options = KINDS, selected_index = m.kind },
      Button { id = "add", label = "Add", kind = "primary" },
    },
    Table { id = "entries", headers = { "What", "Kind", "Amount" }, rows = rows },
    Text("Total: " .. total(m.entries), "strong"),
  })
end
