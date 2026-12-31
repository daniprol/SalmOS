-- Notes: a list of text files on the left, a page to write on at the right.
--
-- Every app has the same three parts. `init` returns the first model, `update` changes the model
-- when a message arrives, and `view` describes the window for a model. The OS calls them; the
-- app never draws and never touches a file itself. It returns commands, and their results come
-- back as messages: cmd.read_file(path) is answered by `file_read`.
--
-- The functions are global on purpose. A live patch can then replace or extend each of them, for
-- example `toolbar` to add a button.
--
-- There is no Save button: a note saves itself one second after the last key, when another note
-- opens, and when the window closes.

app = {
  id = "notes",
  title = "Notes",
  icon = "notes",
  -- The most this app may ever do. Patches can't add to it.
  capabilities = { "fs_read", "fs_write", "fs_delete", "ask_agent" },
  -- Messages that no widget sends. An app that lists `files_changed` gets it when it opens and
  -- whenever anybody changes a file. One that lists `closing` gets it before its window closes.
  -- `write` makes a new note, and `save` saves at once.
  messages = { "files_changed", "closing", "open_file", "write", "save" },
  -- What belongs into them, for agents.
  fields = {
    open_file = { path = "a text file, such as `notes/ideas.txt`" },
    write = { title = "the name of the new note", body = "its text" },
  },
}

function init()
  return {
    files = {},      -- the names in the notes folder, such as "ideas.txt"
    loaded = false,  -- true when `files` is known
    path = "",       -- the file on the page, or "" for a new note
    again = nil,     -- the last file that was read once more, because files changed
    title = "",
    body = "",
    changed = false, -- true while the page has something that is not saved
    edits = 0,       -- counts up with every change, so that an old timer can be told apart
    status = "",     -- the words in the toolbar: one of the texts below, or nothing
    saving = nil,    -- what is being written: { path, title, body }
    next = nil,      -- where to go after that: { path }, { title, body } or {} for a new note
  }
end

SAVED, NOT_SAVED, FAILED = "Saved", "Not saved yet", "Could not save"

function update(m, msg)
  if msg.type == "title" or msg.type == "body" then
    m[msg.type] = msg.value
    return m, edited(m, msg)

  elseif msg.type == "save" then
    -- A timer says which change it belongs to. Another one came after it: that has its own timer.
    if msg.edit and msg.edit ~= m.edits then return m end
    return m, save(m)
  elseif msg.type == "closing" then
    return m, save(m)
  elseif msg.type == "file_written" and m.saving and msg.path == m.saving.path then
    return m, saved(m)
  elseif msg.type == "path_renamed" and msg.path == m.path then
    m.path = msg.new_path
    if m.saving and m.path == m.saving.path then return m, saved(m) end
  elseif msg.type == "effect_failed" and (msg.cmd == "write_file" or msg.cmd == "rename_path") then
    -- The disk may be full, or somebody said no. The words stay on the page.
    m.saving, m.next, m.status = nil, nil, FAILED
  elseif msg.type == "hide_saved" and msg.edit == m.edits and m.status == SAVED then
    m.status = ""

  elseif msg.type == "new" then
    return m, leave_for(m, {})
  elseif msg.type == "pick" then
    return m, leave_for(m, { path = "notes/" .. m.files[msg.index] })
  elseif msg.type == "open_file" then
    -- Sent by the file manager, for any text file.
    return m, leave_for(m, { path = msg.path })
  elseif msg.type == "write" then
    local note = { title = msg.title or "", body = msg.body or "" }
    -- Which names are free? A window that just opened waits in line until it knows.
    if not m.loaded then return m, { cmd.send("write", note) } end
    return m, leave_for(m, note)
  elseif msg.type == "file_read" and msg.path == m.again and msg.path ~= m.path then
    -- Another file came on the page in the meantime.
  elseif msg.type == "file_read" and not m.changed then
    if msg.path ~= m.path then m.title, m.status = title_of(msg.path), "" end
    m.path, m.body = msg.path, msg.content

  elseif msg.type == "delete" and m.path ~= "" then
    -- The OS asks the person first. The file is gone only when `path_deleted` arrives.
    return m, { cmd.delete(m.path) }
  elseif msg.type == "path_deleted" then
    if msg.path == m.path then clear(m) end
    return m, { cmd.list_dir("notes") }

  elseif msg.type == "files_changed" then
    -- The notes folder may not exist yet, so look for it first.
    return m, { cmd.list_dir(".") }
  elseif msg.type == "dir_listed" then
    return m, show_folder(m, msg)
  elseif msg.type == "effect_failed" and msg.cmd == "list_dir" then
    m.loaded = true
  end
  return m
end

-- "notes/ideas.txt" becomes "ideas".
function title_of(path)
  local name = path:match("[^/]*$")
  return name:sub(1, #name - #ending_of(name))
end

-- The endings that a title leaves out.
function ending_of(path)
  return path:match("%.txt$") or path:match("%.md$") or ""
end

function clear(m)
  m.path, m.title, m.body, m.changed, m.status = "", "", "", false, ""
end

-- Takes in the listing of the workspace or of the notes folder. Returns the next commands.
function show_folder(m, msg)
  local folder = msg.path == "." and "" or msg.path .. "/"
  local commands = {}
  m.files, m.loaded = {}, true
  for _, entry in ipairs(msg.entries) do
    local path = folder .. entry.name
    if path == "notes" and entry.is_dir then
      m.loaded = false
      table.insert(commands, cmd.list_dir("notes"))
    elseif folder == "notes/" and not entry.is_dir then
      table.insert(m.files, entry.name)
    end
    -- Somebody else may have changed the open file. What the person wrote is never replaced.
    if path == m.path and not m.changed then
      m.again = path
      table.insert(commands, cmd.read_file(path))
    end
  end
  return commands
end

---------------------------------------------------------------------------------------------------
-- Saving
---------------------------------------------------------------------------------------------------

-- What the person writes is saved after a pause of one second. For the words of an agent or a
-- guest the OS would ask the person each time, so those wait for the button. After a failure
-- everything does. It returns the commands for that, so use it like this: `return m, edited(m, msg)`.
function edited(m, msg)
  m.changed, m.edits = true, m.edits + 1
  if m.status == FAILED then return {} end
  if msg.actor ~= "human" then
    m.status = NOT_SAVED
    return {}
  end
  m.status = ""
  return { cmd.schedule(1000, "save", { edit = m.edits }) }
end

-- The note counts as saved only when the OS says that everything is written.
function save(m)
  local is_empty = m.path == "" and not (m.title .. m.body):find("%S")
  if is_empty or not m.changed then
    m.changed = false
    return go_on(m)
  end
  local path = path_to_save(m)
  m.saving = { path = path, title = m.title, body = m.body }
  if m.path == "" or m.path == path then return { cmd.write_file(path, m.body) } end
  return { cmd.write_file(m.path, m.body), cmd.rename(m.path, path) }
end

function saved(m)
  local done = m.saving
  m.saving, m.path = nil, done.path
  local name = done.path:match("^notes/(.*)")
  if name and not position_of(m.files, name) then table.insert(m.files, name) end
  -- The person may have gone on writing while the OS asked whether this may be saved.
  if m.title ~= done.title or m.body ~= done.body then return {} end
  m.changed, m.status = false, SAVED
  local commands = go_on(m)
  table.insert(commands, cmd.schedule(2000, "hide_saved", { edit = m.edits }))
  return commands
end

-- The file is called like the note, or like its first line when it has no title. Another title
-- gives the file another name.
function path_to_save(m)
  local is_new = m.path == ""
  local ending = is_new and ".txt" or ending_of(m.path)
  local has_title = m.title:find("%S")
  if not is_new and (m.title == title_of(m.path) or not has_title and ending == "") then
    return m.path
  end
  local name = has_title and m.title or m.body:match("%S[^\n]*") or ""
  name = name:sub(1, (utf8.offset(name, 61) or 0) - 1) -- at most 60 characters
  name = name:gsub("[/\\:*?\"<>|%c]", "-"):gsub("^[%s.]+", ""):gsub("%s+$", "")
  if name == "" then
    if not is_new then return m.path end
    name = tr("Untitled")
  end
  local folder = is_new and "notes/" or m.path:match("^.*/") or ""
  local path, number = folder .. name .. ending, 2
  while path ~= m.path and folder == "notes/" and position_of(m.files, path:sub(7)) do
    path, number = folder .. name .. " " .. number .. ending, number + 1
  end
  return path
end

function position_of(list, wanted)
  for position, value in ipairs(list) do
    if value == wanted then return position end
  end
end

-- Shows another note. This one is saved first: if that fails, the person stays where they are.
function leave_for(m, next)
  m.next = next
  return save(m)
end

function go_on(m)
  local next = m.next
  m.next = nil
  if not next then return {} end
  if next.path == m.again then m.again = nil end
  if next.path then return { cmd.read_file(next.path) } end
  clear(m)
  if not next.body then return {} end
  m.title, m.body, m.changed = next.title, next.body, true
  return save(m)
end

---------------------------------------------------------------------------------------------------
-- The window
---------------------------------------------------------------------------------------------------

function view(m)
  return Window(m.title ~= "" and m.title or tr("Notes"), {
    w = 620, h = 400, flush = true,
    toolbar(m),
    SplitPane { ratio = 0.3, note_list(m), page(m) },
    menus = {
      { of = "pick", items = {
        { id = "delete", label = tr("Delete note"), icon = "trash", keys = "delete backspace",
          disabled = m.path == "" },
      } },
      { items = { { id = "new", label = tr("New note"), icon = "plus" } } },
    },
  })
end

function toolbar(m)
  return Row {
    gap = 2,
    Button { id = "new", icon = "plus", tip = tr("New note") },
    Button { id = "delete", icon = "trash", tip = tr("Delete note"), disabled = m.path == "" },
    Text { status_text(m), "dim", align = "right" },
    (m.status == NOT_SAVED or m.status == FAILED)
      and Button { id = "save", label = tr("Save now") },
  }
end

-- The model has the English words, so that patches can compare them.
function status_text(m)
  local texts = {
    [SAVED] = tr("Saved"), [NOT_SAVED] = tr("Not saved yet"), [FAILED] = tr("Could not save"),
  }
  return texts[m.status] or m.status
end

function note_list(m)
  local titles, icons, selected = {}, {}, nil
  for i, name in ipairs(m.files) do
    titles[i], icons[i] = title_of(name), "file"
    if m.path == "notes/" .. name then selected = i end
  end
  return List { id = "pick", items = titles, icons = icons, selected_index = selected }
end

function page(m)
  return Column {
    Input { id = "title", value = m.title, placeholder = tr("Title"), plain = true,
      style = "heading" },
    Input { id = "body", value = m.body, placeholder = tr("Write here"), plain = true, rows = 8 },
  }
end
