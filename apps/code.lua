-- Code: a folder on the left, and its files in tabs on the right.
--
-- There is no code here for typing, colors, saving or undo: the widget `Document` and the OS do all of
-- that, also for long files, and while an agent works in the same file. The app only says which file
-- shows, and where in it.
--
-- `update` looks for a function in `on` with the name of the message. To change what one of them does, a
-- live patch replaces it, such as `function on.find(m) ... end`.

app = {
  id = "code",
  title = "Code",
  icon = "pencil",
  capabilities = { "fs_read", "fs_write", "fs_delete" },
  messages = { "files_changed", "document", "open_file", "find", "find_in_files" },
  fields = {
    open_file = { path = "a text file, such as `src/main.rs`", line = "where to go, from 1",
      against = "another file, to see what is different from it" },
    find = { value = "words to find in the open file" },
    find_in_files = { value = "words to find in all files of the folder" },
  },
  -- The model says only which files show. So undo is about what is in them, and never closes one.
  undo = false,
  -- The next window starts with the same folder and files.
  remember = { "root", "opened", "tabs", "path", "looks", "against" },
}

function init()
  return {
    root = "",       -- the folder at the top, or "" for the whole workspace
    opened = {},     -- the paths of the folders that show what is in them
    entries = {},    -- what is in a folder, by its path: a list of { name, is_dir }
    picked = "",     -- the file or folder that is selected in the tree
    tabs = {},       -- the paths of the open files
    path = "",       -- the one that shows
    about = {},      -- what the OS says about each of them, by path
    looks = {},      -- "page" or "table", by path. All others show as code
    against = {},    -- the older version of a file, by path, when it shows what is different
    change = nil,    -- { total, index } of the change that shows
    show = nil,      -- where to go in the file: { from, to }
    bar = nil,       -- the line above the file: { does = "find" }, { does = "line" } and so on
    bars = 0,        -- counts them, so that each one gets the keyboard
    words = "",      -- to find in the file, and what replaces them
    with = "",
    found = nil,     -- { total, index, selection }
    search = "",     -- to find in all files
    searches = 0,    -- counts up, so that an old timer can be told apart
    hits = nil,      -- the places in all files, while there is something to find
    hit = nil,       -- the number of the one that shows
  }
end

on = {}

function update(m, msg)
  local does = on[msg.type]
  return m, does and does(m, msg) or {}
end

---------------------------------------------------------------------------------------------------
-- The files
---------------------------------------------------------------------------------------------------

function on.files_changed(m)
  local commands = { cmd.list_dir(m.root == "" and "." or m.root) }
  for _, folder in ipairs(m.opened) do table.insert(commands, cmd.list_dir(folder)) end
  -- A window that has just opened shows its files again.
  for _, path in ipairs(m.tabs) do
    for _, one in ipairs { m.against[path] or path, path } do
      if not m.about[one] then table.insert(commands, cmd.open_document(one)) end
    end
  end
  return commands
end

function on.dir_listed(m, msg)
  local entries = {}
  for _, entry in ipairs(msg.entries) do
    if entry.name ~= ".git" then
      table.insert(entries, { name = entry.name, is_dir = entry.is_dir })
    end
  end
  table.sort(entries, function(a, b)
    if a.is_dir ~= b.is_dir then return a.is_dir end
    return a.name:lower() < b.name:lower()
  end)
  m.entries[msg.path == "." and "" or msg.path] = entries
end

function on.effect_failed(m, msg)
  -- A folder is gone, or was renamed.
  if msg.cmd ~= "list_dir" then return end
  local kept = {}
  for _, folder in ipairs(m.opened) do
    if m.entries[folder] then table.insert(kept, folder) end
  end
  if m.root ~= "" and not m.entries[m.root] then m.root = "" end
  m.opened = kept
end

-- The rows of the tree: { path, name, is_dir, depth }.
function rows(m)
  local all = {}
  local function add(folder, depth)
    for _, entry in ipairs(m.entries[folder] or {}) do
      local path = folder == "" and entry.name or folder .. "/" .. entry.name
      table.insert(all, { path = path, name = entry.name, is_dir = entry.is_dir, depth = depth })
      if entry.is_dir and position_of(m.opened, path) then add(path, depth + 1) end
    end
  end
  add(m.root, 0)
  return all
end

-- The arrow keys only choose a row. A click and Enter open it.
function on.tree(m, msg)
  local row = rows(m)[msg.index]
  if not row then return end
  m.picked = row.path
  if not msg.open then return end
  if not row.is_dir then return open(m, row.path) end
  local at = position_of(m.opened, row.path)
  if at then
    table.remove(m.opened, at)
  else
    table.insert(m.opened, row.path)
    return { cmd.list_dir(row.path) }
  end
end

function on.only_folder(m)
  m.root = folder_of(m, m.picked)
  return { cmd.list_dir(m.root) }
end

function on.all_folders(m)
  m.root = ""
  return { cmd.list_dir(".") }
end

-- The folder at a path, or the one that a file is in.
function folder_of(m, path)
  for _, row in ipairs(rows(m)) do
    if row.path == path and row.is_dir then return path end
  end
  return path:match("^(.*)/[^/]*$") or ""
end

function name_of(path) return path:match("[^/]*$") end

function position_of(list, wanted)
  for position, value in ipairs(list) do
    if value == wanted then return position end
  end
end

---------------------------------------------------------------------------------------------------
-- The open files
---------------------------------------------------------------------------------------------------

function on.open_file(m, msg)
  m.against[msg.path], m.looks[msg.path] = msg.against, nil
  local commands = open(m, msg.path, msg.line)
  if not msg.against then return commands end
  -- From the end of the file, the next change is the first one.
  local last = { line = 1000000000, letter = 1 }
  table.insert(commands, find_change(m, { from = last, to = last }))
  return commands
end

-- An agent's copy of a file has a path such as `copy-3:/src/main.rs`.
function is_in_copy(path) return path:match("^copy%-%d+:/") ~= nil end

function open(m, path, line)
  if not position_of(m.tabs, path) then
    table.insert(m.tabs, path)
    local is_table = path:lower():match("%.csv$") or path:lower():match("%.tsv$")
    if is_table and not m.against[path] then m.looks[path] = "table" end
  end
  m.path, m.found, m.change = path, nil, nil
  m.picked = is_in_copy(path) and "" or path
  m.show = line and { from = { line = line, letter = 1 }, to = { line = line, letter = 1 } }
  return { m.against[path] and cmd.open_document(m.against[path]), cmd.open_document(path) }
end

function on.document(m, msg)
  local known = m.about[msg.path]
  -- What is different is counted again at the next look.
  if msg.path == m.path and known and known.version ~= msg.version then m.change = nil end
  m.about[msg.path] = {
    lines = msg.lines, version = msg.version, saved = msg.saved, problem = msg.problem, selection = msg.selection,
  }
  -- The person went on from there, so the same place can be shown again.
  if msg.path == m.path and msg.selection and not is_same(m.show, msg.selection) then m.show = nil end
end

function is_same(a, b)
  if not a or not b then return false end
  return a.from.line == b.from.line and a.from.letter == b.from.letter
    and a.to.line == b.to.line and a.to.letter == b.to.letter
end

function on.tab(m, msg)
  if m.tabs[msg.index] then return open(m, m.tabs[msg.index]) end
end

function on.close_tab(m)
  local at = position_of(m.tabs, m.path)
  if not at then return end
  local commands = forget(m, m.path)
  table.remove(m.tabs, at)
  m.path, m.show, m.found, m.change = m.tabs[at] or m.tabs[at - 1] or "", nil, nil, nil
  return commands
end

function on.close_others(m)
  local tabs, commands = m.tabs, {}
  m.tabs = { m.path }
  for _, path in ipairs(tabs) do
    if path ~= m.path then table.move(forget(m, path), 1, 2, #commands + 1, commands) end
  end
  return commands
end

-- A file that has no tab any more. The OS lets go of its text, and of the one that it was compared with, unless
-- another tab needs them.
function forget(m, path)
  local other, commands = m.against[path], {}
  m.about[path], m.looks[path], m.against[path] = nil, nil, nil
  if not is_compared(m, path) then table.insert(commands, cmd.close_document(path)) end
  if other and not position_of(m.tabs, other) and not is_compared(m, other) then
    table.insert(commands, cmd.close_document(other))
  end
  return commands
end

function is_compared(m, path)
  for _, other in pairs(m.against) do
    if other == path then return true end
  end
  return false
end

function on.path_renamed(m, msg)
  local at = position_of(m.tabs, msg.path)
  if not at then return end
  local look = m.looks[msg.path]
  local commands = forget(m, msg.path)
  m.tabs[at], m.looks[msg.new_path] = msg.new_path, look
  if m.path == msg.path then open(m, msg.new_path) end
  table.insert(commands, cmd.open_document(msg.new_path))
  return commands
end

-- The other look that a file can have, besides code.
function other_look(path)
  local ending = path:lower():match("%.(%w+)$")
  return ({ md = "page", csv = "table", tsv = "table" })[ending]
end

function on.look(m)
  m.looks[m.path] = not m.looks[m.path] and other_look(m.path) or nil
end

---------------------------------------------------------------------------------------------------
-- The line above the file: find, replace, go to a line, and names for files
---------------------------------------------------------------------------------------------------

function on.find(m, msg)
  start(m, "find")
  if msg.value then m.words = msg.value end
  return find(m)
end

function on.replace(m)
  start(m, "replace")
  return find(m)
end

function on.go_to_line(m) start(m, "line") end
function on.new_file(m) start(m, "new_file") end
function on.new_folder(m) start(m, "new_folder") end

function on.rename(m)
  if m.picked == "" then return end
  start(m, "rename")
  m.bar.value = name_of(m.picked)
end

function start(m, does)
  m.bars = m.bars + 1
  m.bar = { does = does, value = "" }
end

function on.cancel(m) m.bar, m.found = nil, nil end

function on.words(m, msg)
  m.words = msg.value
  if msg.submit then return on.next(m) end
  -- The next place can be the same one, now that there are more letters.
  local from = selection(m).from
  return find(m, { from = from, to = from })
end

function on.next(m) return find(m, selection(m)) end
function on.previous(m) return find(m, selection(m), true) end

function selection(m)
  local about = m.about[m.path]
  local start = { line = 1, letter = 1 }
  return m.show or about and about.selection or { from = start, to = start }
end

function find(m, from, back)
  m.found = nil
  if m.path == "" or m.words == "" then return end
  -- A table counts columns, and not letters.
  if m.looks[m.path] == "table" then m.looks[m.path] = nil end
  return { cmd.find_in_document(m.path, m.words, from or selection(m), back) }
end

function on.document_found(m, msg)
  if msg.against then
    if msg.path ~= m.path then return end
    m.change = { total = msg.total, index = msg.index }
    -- Nothing is selected, so that the colors of the change show.
    m.show = msg.selection and { from = msg.selection.from, to = msg.selection.from }
    return
  end
  if msg.path ~= m.path or msg.words ~= m.words then return end
  m.found = { total = msg.total, index = msg.index, selection = msg.selection }
  if msg.selection then m.show = msg.selection end
end

function on.with(m, msg)
  m.with = msg.value
  if msg.submit then return on.replace_one(m) end
end

function on.replace_one(m)
  local at = m.found and m.found.selection
  if not at or not is_same(at, selection(m)) then return on.next(m) end
  local after = { line = at.from.line, letter = at.from.letter + utf8.len(m.with) }
  return {
    cmd.edit_document { path = m.path, replace = { words = m.words, with = m.with, at = at } },
    cmd.find_in_document(m.path, m.words, { from = after, to = after }),
  }
end

function on.replace_all(m)
  return {
    cmd.edit_document { path = m.path, replace = { words = m.words, with = m.with } },
    cmd.find_in_document(m.path, m.words),
  }
end

---------------------------------------------------------------------------------------------------
-- What is different from an older version, such as what an agent changed in its copy
---------------------------------------------------------------------------------------------------

function on.next_change(m) return { find_change(m, selection(m)) } end
function on.previous_change(m) return { find_change(m, selection(m), true) } end

function find_change(m, from, back)
  return cmd.find_in_document { path = m.path, against = m.against[m.path], from = from, back = back }
end

function on.take_back(m)
  local at = selection(m)
  return {
    cmd.edit_document { path = m.path, take_back = { against = m.against[m.path], at = at } },
    find_change(m, { from = at.from, to = at.from }),
  }
end

-- A line, or the name of a file.
function on.value(m, msg)
  if not m.bar then return end
  m.bar.value = msg.value
  if msg.submit then return on.done(m) end
end

function on.done(m)
  local bar, value = m.bar, m.bar.value:match("^%s*(.-)%s*$")
  if bar.does == "line" then
    m.bar = nil
    return tonumber(value) and m.path ~= "" and open(m, m.path, math.max(1, tonumber(value) // 1))
  end
  if problem_with(m, value) then return end
  m.bar = nil
  if bar.does == "rename" then
    local folder = m.picked:match("^.*/") or ""
    return value ~= name_of(m.picked) and { cmd.rename(m.picked, folder .. value) }
  end
  local folder = folder_of(m, m.picked)
  if folder ~= "" and not position_of(m.opened, folder) then table.insert(m.opened, folder) end
  local path = folder == "" and value or folder .. "/" .. value
  if bar.does == "new_folder" then return { cmd.make_folder(path) } end
  return { cmd.write_file(path, "") }
end

-- Why there can't be a file with this name. A new file must never take the place of another one.
function problem_with(m, name)
  if name == "" or name:find("[/\\]") or name:match("^%.+$") then return tr("Not a name for a file") end
  local folder = folder_of(m, m.picked)
  if m.bar.does == "rename" then folder = m.picked:match("^(.*)/[^/]*$") or "" end
  if not m.entries[folder] then return tr("Open the folder first") end
  for _, entry in ipairs(m.entries[folder]) do
    local is_itself = m.bar.does == "rename" and entry.name == name_of(m.picked)
    if entry.name:lower() == name:lower() and not is_itself then
      return tr("There is already something with this name")
    end
  end
end

function on.file_written(m, msg) return open(m, msg.path, 1) end

function on.delete(m)
  if m.picked ~= "" then return { cmd.delete(m.picked) } end
end

function on.path_deleted(m, msg)
  local shown, commands = m.path, {}
  for at = #m.tabs, 1, -1 do
    local path = m.tabs[at]
    if path == msg.path or path:sub(1, #msg.path + 1) == msg.path .. "/" then
      m.path = path
      for _, command in ipairs(on.close_tab(m)) do table.insert(commands, command) end
    end
  end
  if position_of(m.tabs, shown) then m.path = shown end
  m.picked = ""
  return commands
end

---------------------------------------------------------------------------------------------------
-- Words in all files
---------------------------------------------------------------------------------------------------

function on.search(m, msg)
  m.search, m.searches = msg.value, m.searches + 1
  if msg.value == "" then m.hits = nil end
  -- Not for every letter: there can be thousands of files.
  return { cmd.schedule(msg.submit and 0 or 300, "search_now", { count = m.searches }) }
end

function on.find_in_files(m, msg)
  m.search = msg.value or ""
  return on.search_now(m, { count = m.searches })
end

function on.search_now(m, msg)
  if msg.count ~= m.searches or not m.search:find("%S") then return end
  local folder = m.root == "" and "." or m.root
  return { cmd.find_files { words = m.search, path = folder, every_line = true } }
end

function on.files_found(m, msg)
  if msg.words ~= m.search then return end
  m.hits, m.hit = {}, nil
  -- A row for each file, and its lines below it.
  local path
  for _, hit in ipairs(msg.found) do
    if hit.path ~= path then table.insert(m.hits, { path = hit.path }) end
    path = hit.path
    table.insert(m.hits, { path = path, line = hit.line, letter = hit.letter, text = hit.text })
  end
end

function on.hit(m, msg)
  local hit = m.hits and m.hits[msg.index]
  if not hit then return end
  m.hit = msg.index
  if not hit.line and not msg.open then return end
  local commands = open(m, hit.path, hit.line)
  if hit.line then
    m.show = { from = { line = hit.line, letter = hit.letter },
      to = { line = hit.line, letter = hit.letter + utf8.len(m.search) } }
  end
  return commands
end

function on.end_search(m) m.search, m.hits = "", nil end

---------------------------------------------------------------------------------------------------
-- The window
---------------------------------------------------------------------------------------------------

function view(m)
  return Window(m.path ~= "" and label_of(m.path) or tr("Code"), {
    w = 900, h = 560, flush = true,
    toolbar(m),
    SplitPane { ratio = 0.25, side(m), page(m) },
    Text(status(m), "dim"),
    menus = menus(m),
  })
end

function label_of(path)
  return is_in_copy(path) and tr("{name} (copy)", { name = name_of(path) }) or name_of(path)
end

function toolbar(m)
  local other = other_look(m.path)
  local is_code = not m.looks[m.path]
  local as_other = other == "table" and tr("Show as table") or tr("Show as page")
  return Row {
    gap = 2,
    Button { id = "new_file", icon = "plus", tip = tr("New file") },
    Button { id = "new_folder", icon = "new_folder", tip = tr("New folder") },
    Button { id = "find", icon = "search", tip = tr("Find in this file"), disabled = m.path == "" },
    other and Button { id = "look", label = is_code and as_other or tr("Show as text") },
  }
end

function side(m)
  return Column {
    gap = 0,
    Input { id = "search", value = m.search, placeholder = tr("Find in all files") },
    m.hits and hits(m) or tree(m),
  }
end

function tree(m)
  local items, icons, depths, selected = {}, {}, {}, nil
  for i, row in ipairs(rows(m)) do
    items[i], depths[i] = row.name, row.depth
    icons[i] = row.is_dir and "folder" or "file"
    if row.path == m.picked then selected = i end
  end
  return List { id = "tree", items = items, icons = icons, depths = depths, selected_index = selected }
end

function hits(m)
  local items, depths = {}, {}
  for i, hit in ipairs(m.hits) do
    items[i] = hit.line and hit.line .. "  " .. hit.text or hit.path
    depths[i] = hit.line and 1 or 0
  end
  if #items == 0 then return Text(tr("Nothing found"), "dim") end
  return List { id = "hit", items = items, depths = depths, selected_index = m.hit }
end

function page(m)
  if m.path == "" then
    return Column { bar(m), Text(tr("Choose a file on the left."), "dim") }
  end
  local names = {}
  for i, path in ipairs(m.tabs) do names[i] = label_of(path) end
  return Column {
    gap = 0,
    Row {
      Tabs { id = "tab", labels = names, selected_index = position_of(m.tabs, m.path) },
      Button { id = "close_tab", icon = "close", tip = tr("Close this file"), kind = "plain" },
    },
    bar(m),
    m.against[m.path] and changes(m),
    Document { id = "text", path = m.path, look = m.looks[m.path] or "code", show = m.show, against = m.against[m.path],
      find = m.bar and (m.bar.does == "find" or m.bar.does == "replace") and m.words or m.search },
  }
end

function bar(m)
  if not m.bar then return nil end
  local does = m.bar.does
  if does == "find" or does == "replace" then
    local none = not m.found or m.found.total == 0
    return Column {
      gap = 4,
      Row {
        Input { id = "words:" .. m.bars, value = m.words, placeholder = tr("Find"), select_all = true },
        Text(count_text(m), "dim"),
        Button { id = "previous", icon = "up", tip = tr("Previous"), disabled = none },
        Button { id = "next", label = tr("Next"), disabled = none },
        Button { id = "cancel", icon = "close", tip = tr("Close") },
      },
      does == "replace" and Row {
        Input { id = "with", value = m.with, placeholder = tr("Replace with"), select_all = true },
        Button { id = "replace_one", label = tr("Replace"), disabled = none },
        Button { id = "replace_all", label = tr("Replace all"), disabled = none },
      },
    }
  end
  local hints = {
    line = tr("Go to line"), new_file = tr("Name of the new file"),
    new_folder = tr("Name of the new folder"), rename = tr("New name"),
  }
  local is_empty = m.bar.value == ""
  local problem = does ~= "line" and not is_empty and problem_with(m, m.bar.value) or nil
  return Row {
    Input { id = "value:" .. m.bars, value = m.bar.value, placeholder = hints[does], select_all = true },
    problem and Text(problem, "dim"),
    Button { id = "done", label = "OK", disabled = is_empty or problem ~= nil },
    Button { id = "cancel", icon = "close", tip = tr("Close") },
  }
end

-- The person goes from change to change. What is different can be written over like all other text.
function changes(m)
  local change = m.change
  local none = change and change.total == 0
  local text = ""
  if none then
    text = tr("Nothing is different")
  elseif change and change.index then
    text = tr("Change {number} of {total}", { number = change.index, total = change.total })
  end
  return Row {
    Text(text, "dim"),
    Button { id = "previous_change", icon = "up", tip = tr("Previous"), disabled = none },
    Button { id = "next_change", label = tr("Next"), disabled = none },
    Button { id = "take_back", label = tr("Take this change back"), disabled = none },
  }
end

function count_text(m)
  if m.words == "" or not m.found then return "" end
  if m.found.total == 0 then return tr("Nothing found") end
  return tr("{number} of {total}", { number = m.found.index, total = m.found.total })
end

function status(m)
  local about = m.about[m.path]
  if m.path == "" or not about then return m.root == "" and tr("The whole workspace") or m.root end
  local parts = { (m.path:gsub("^copy%-%d+:/", "")) }
  if about.selection and not about.problem then
    local at = about.selection.to
    local is_table = m.looks[m.path] == "table"
    table.insert(parts, is_table and column_name(at.letter) .. at.line
      or tr("Line {line}, column {column}", { line = at.line, column = at.letter }))
  end
  if not about.problem then table.insert(parts, about.saved and tr("Saved") or tr("Not saved yet")) end
  return table.concat(parts, "  ·  ")
end

-- As in every spreadsheet: A to Z, and then AA.
function column_name(number)
  local name = ""
  while number > 0 do
    name = string.char(65 + (number - 1) % 26) .. name
    number = (number - 1) // 26
  end
  return name
end

function menus(m)
  local has_file, has_picked = m.path ~= "", m.picked ~= ""
  local in_file = {
    { id = "find", label = tr("Find…"), icon = "search", keys = "ctrl+f", disabled = not has_file },
    { id = "next", label = tr("Next"), keys = "f3", disabled = not has_file },
    { id = "previous", label = tr("Previous"), keys = "shift+f3", disabled = not has_file },
    { id = "replace", label = tr("Replace…"), keys = "ctrl+h", disabled = not has_file },
    { id = "go_to_line", label = tr("Go to line…"), keys = "ctrl+g", disabled = not has_file },
    m.bar and { id = "cancel", label = tr("Cancel"), keys = "escape" },
  }
  local for_tabs = {
    { id = "close_tab", label = tr("Close this file"), icon = "close", keys = "alt+w",
      disabled = not has_file },
    { id = "close_others", label = tr("Close the others"), disabled = #m.tabs < 2 },
  }
  local for_tree = {
    { id = "new_file", label = tr("New file"), icon = "plus", keys = "ctrl+n" },
    { id = "new_folder", label = tr("New folder"), icon = "new_folder" },
    { id = "rename", label = tr("Rename"), icon = "pencil", keys = "f2", disabled = not has_picked },
    { id = "delete", label = tr("Delete"), icon = "trash", keys = "delete backspace",
      disabled = not has_picked },
    { label = "-" },
    m.root == "" and { id = "only_folder", label = tr("Show only this folder"),
      disabled = not has_picked } or { id = "all_folders", label = tr("Show all folders") },
  }
  local for_window = { for_tree[1] }
  for _, item in ipairs(in_file) do table.insert(for_window, item) end
  table.insert(for_window, for_tabs[1])
  return {
    { of = "text", items = in_file },
    { of = "tab", items = for_tabs },
    { of = "tree", items = for_tree },
    { items = for_window },
  }
end
