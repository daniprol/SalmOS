-- This is Notes as it was when Haiku's answers in this folder were recorded. They change its widgets.
--
-- Notes: a list of text files on the left, an editor on the right.
--
-- Every app has the same three parts. `init` returns the first model, `update` changes the model
-- when a message arrives, and `view` describes the window for a model. The OS calls them; the
-- app never draws and never touches a file itself. It returns commands, and their results come
-- back as messages: cmd.read_file(path) is answered by `file_read`.
--
-- The functions are global on purpose. A live patch can then replace or extend each of them, for
-- example `toolbar` to add a button.

app = {
  id = "notes",
  title = "Notes",
  icon = "notes",
  -- The most this app may ever do. Patches can't add to it.
  capabilities = { "fs_read", "fs_write", "fs_delete", "ask_agent" },
  -- Messages that no widget sends. An app that lists `files_changed` gets it when it opens and
  -- whenever anybody changes a file.
  messages = { "files_changed", "open_file" },
}

function init()
  return {
    files = {},      -- the names in the notes folder, such as "ideas.txt"
    path = "",       -- the file in the editor, or "" for a new note
    title = "",
    body = "",
    changed = false, -- true while the editor has something that is not saved
    saving = nil,    -- what is being written: { path, title, body }
    next = nil,      -- where to go after that: the path of a note, or "" for a new one
  }
end

function update(m, msg)
  if msg.type == "files_changed" then
    -- The notes folder may not exist yet, so look for it first.
    return m, { cmd.list_dir(".") }
  elseif msg.type == "dir_listed" then
    return m, show_folder(m, msg)

  elseif msg.type == "title" then
    -- The title of a note is the name of its file. Another title is for "Save as new note".
    m.title, m.changed = msg.value, m.changed or m.path == ""
  elseif msg.type == "body" then
    m.body, m.changed = msg.value, true

  elseif msg.type == "save" then
    return m, { save(m) }
  elseif msg.type == "file_written" and m.saving and msg.path == m.saving.path then
    return m, { saved(m) }
  elseif msg.type == "effect_failed" and msg.cmd == "write_file" then
    -- The disk may be full. What the person wrote stays in the editor, as not saved.
    m.saving, m.next = nil, nil

  elseif msg.type == "new" then
    return m, { leave_for(m, "") }
  elseif msg.type == "pick" then
    return m, { leave_for(m, "notes/" .. m.files[msg.index]) }
  elseif msg.type == "open_file" then
    -- Sent by the file manager, for any text file.
    return m, { leave_for(m, msg.path) }
  elseif msg.type == "file_read" and not m.changed then
    m.path, m.title, m.body = msg.path, title_of(msg.path), msg.content

  elseif msg.type == "delete" and m.path ~= "" then
    -- The OS asks the person first. The file is gone only when `path_deleted` arrives.
    return m, { cmd.delete(m.path) }
  elseif msg.type == "path_deleted" then
    if msg.path == m.path then clear(m) end
    return m, { cmd.list_dir("notes") }
  end
  return m
end

-- "notes/ideas.txt" becomes "ideas".
function title_of(path)
  return (path:match("[^/]*$"):gsub("%.txt$", ""))
end

function has_new_title(m)
  return m.path ~= "" and m.title ~= title_of(m.path)
end

function clear(m)
  m.path, m.title, m.body, m.changed = "", "", "", false
end

-- Takes in the listing of the workspace or of the notes folder. Returns the next commands.
function show_folder(m, msg)
  local folder = msg.path == "." and "" or msg.path .. "/"
  local commands = {}
  m.files = {}
  for _, entry in ipairs(msg.entries) do
    local path = folder .. entry.name
    if path == "notes" and entry.is_dir then
      table.insert(commands, cmd.list_dir("notes"))
    elseif folder == "notes/" and not entry.is_dir then
      table.insert(m.files, entry.name)
    end
    -- Somebody else may have changed the open file. What the person wrote is never replaced.
    local is_safe = not m.changed and not has_new_title(m)
    if path == m.path and is_safe then table.insert(commands, cmd.read_file(path)) end
  end
  return commands
end

-- Shows another note, or a new one for "". Changes are saved first: if that fails, the person
-- stays where they are. Only the button makes a new note of one that has a file.
function leave_for(m, path)
  m.next = path
  if not m.changed then return go_on(m) end
  if m.path ~= "" then m.title = title_of(m.path) end
  return save(m)
end

function go_on(m)
  local path = m.next
  m.next = nil
  if path == "" then clear(m) end
  if path and path ~= "" then return cmd.read_file(path) end
end

-- The note counts as saved only when `file_written` arrives.
function save(m)
  m.saving = { path = path_to_save(m), title = m.title, body = m.body }
  return cmd.write_file(m.saving.path, m.saving.body)
end

function saved(m)
  local done = m.saving
  m.saving, m.path = nil, done.path
  local name = done.path:match("^notes/(.*)")
  if name and not position_of(m.files, name) then table.insert(m.files, name) end
  -- The person may have gone on writing while the OS asked whether this may be saved.
  if m.title ~= done.title or m.body ~= done.body then return end
  m.title, m.changed = title_of(done.path), false
  return go_on(m)
end

function path_to_save(m)
  if m.path ~= "" and not has_new_title(m) then return m.path end
  local title = m.title:match("%S") and m.title or m.body:match("%S[^\n]*") or ""
  title = title:sub(1, (utf8.offset(title, 41) or 0) - 1) -- at most 40 characters
  title = title:gsub("[/\\:*?\"<>|%c]", "-"):gsub("^[%s.]+", ""):gsub("%s+$", "")
  if title == "" then title = "Untitled" end
  local name, number = title .. ".txt", 2
  while position_of(m.files, name) do
    name, number = title .. " " .. number .. ".txt", number + 1
  end
  return "notes/" .. name
end

function position_of(list, wanted)
  for position, value in ipairs(list) do
    if value == wanted then return position end
  end
end

function view(m)
  return Window("Notes", {
    w = 360, h = 270,
    toolbar(m),
    SplitPane { ratio = 0.35, note_list(m), editor(m) },
    Text(status(m), "dim"),
  })
end

function status(m)
  if has_new_title(m) then return m.path .. " stays as it was" end
  return m.changed and "Not saved yet" or m.path
end

function toolbar(m)
  local label = has_new_title(m) and "Save as new note" or "Save"
  local nothing_to_save = not m.changed and not has_new_title(m)
  return Row {
    Button { id = "new", label = "New" },
    Button { id = "save", label = label, kind = "primary", disabled = nothing_to_save },
    Button { id = "delete", label = "Delete", disabled = m.path == "" },
  }
end

function note_list(m)
  local titles, selected = {}, nil
  for i, name in ipairs(m.files) do
    titles[i] = title_of(name)
    if m.path == "notes/" .. name then selected = i end
  end
  return List { id = "pick", items = titles, selected_index = selected }
end

function editor(m)
  return Column {
    Input { id = "title", value = m.title, placeholder = "Title" },
    Input { id = "body", value = m.body, placeholder = "Write something...", rows = 8 },
  }
end
