-- What it is called, and what it may use. Write the same capabilities in `may` in salmos.json.
app = { title = "TITLE", icon = "todo", remember = { "entries" } }

-- The first model. All that the app knows is in here.
function init()
  return { entries = {}, new = "" }
end

-- Something happened: a click, a key, or an answer. Changes the model.
function update(m, msg)
  if msg.type == "new" then
    m.new = msg.value
    if msg.submit then msg.type = "add" end
  end
  if msg.type == "add" and m.new ~= "" then
    table.insert(m.entries, m.new)
    m.new = ""
  end
  return m
end

-- What the person sees for this model.
function view(m)
  return Window("TITLE", {
    Row({ Input { id = "new", value = m.new, placeholder = "Something to remember" }, Button("add", "Add") }),
    List("entries", m.entries),
  })
end
