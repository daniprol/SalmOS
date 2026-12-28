-- Write: documents with titles, lists and styles, for letters, reports and plans.
--
-- A document is a Markdown file, which every other program and every agent can read, or a Word file. There is
-- no code here for typing, styles, saving or undo: the widget `Document` and the OS do all of that. The app only says
-- which document shows, and which style a button stands for.
--
-- `update` looks for a function in `on` with the name of the message. To change what one of them does, a
-- live patch replaces it, such as `function on.find(m) ... end`.

app = {
  id = "write",
  title = "Write",
  icon = "feather",
  capabilities = { "fs_read", "fs_write", "fs_delete" },
  messages = { "files_changed", "document", "open_file", "new_document", "find", "insert_picture",
    "add_comment", "answer_comment", "resolve_comment", "delete_comment" },
  fields = {
    open_file = { path = "a Markdown or Word file, such as `documents/Plan.md`", line = "where to go, from 1" },
    new_document = { title = "its name", text = "what is in it, in Markdown",
      word = "true for a Word file, which begins empty" },
    insert_picture = { path = "a picture of the workspace, for where the person is in the open Word file" },
    find = { value = "words to find in the open document" },
    add_comment = { text = "a comment for the open Word file",
      words = "what it is about, as it is in the document. Without them it is for what the person has selected" },
    answer_comment = { id = "that of the comment", text = "the answer" },
    resolve_comment = { id = "that of the comment", done = "false when it is open again" },
    delete_comment = { id = "that of a comment, which goes with its answers, or of one answer" },
  },
  -- The model says only what shows. So undo is about what is in the documents, and never closes one.
  undo = false,
  remember = { "path", "others", "contents", "margin", "languages", "refused" },
}

FOLDER = "documents"

-- The endings of files that can go into a document.
PICTURES = { "png", "jpg", "jpeg", "gif", "webp", "bmp" }

-- The languages with a dictionary, as their speakers write them.
LANGUAGES = {
  { code = "de", name = "Deutsch" }, { code = "en", name = "English" }, { code = "es", name = "Español" },
  { code = "fr", name = "Français" }, { code = "gl", name = "Galego" }, { code = "it", name = "Italiano" },
  { code = "pt", name = "Português" },
}

-- What a line can be, as the box in the toolbar has it.
function kinds()
  return {
    { kind = "plain", label = tr("Text") },
    { kind = { heading = 1 }, label = tr("Heading {number}", { number = 1 }) },
    { kind = { heading = 2 }, label = tr("Heading {number}", { number = 2 }) },
    { kind = { heading = 3 }, label = tr("Heading {number}", { number = 3 }) },
    { kind = "bullet", label = tr("List") },
    { kind = "numbered", label = tr("Numbered list") },
    { kind = "quote", label = tr("Quote") },
  }
end

function init()
  return {
    files = {},      -- the paths of the documents in the folder
    loaded = false,  -- true when `files` is known
    others = {},     -- the paths of documents elsewhere that were open before
    picked = "",     -- the one that is selected in the list
    path = "",       -- the open document, or "" for the list
    about = nil,     -- what the OS says about it
    contents = true, -- whether its titles show at the left
    outline = nil,   -- { version, words, letters, titles, comments }
    looks = 0,       -- counts up, so that an old timer can be told apart
    show = nil,      -- where to go in it: { from, to }
    goes_to = nil,   -- the line to go to when the document has changed
    made = "",       -- the PDF that was just made
    bar = nil,       -- the line above it: { does = "find" }, { does = "replace" }, { does = "rename" }
                     -- { does = "table" }, { does = "picture", found = paths } or { does = "spelling" }
    bars = 0,        -- counts them, so that each one gets the keyboard
    words = "",      -- to find, and what replaces them
    with = "",
    found = nil,     -- { total, index, selection }
    languages = {},  -- by path: the language that the person chose for a document, or "off"
    dictionary = nil, -- what the OS says about the one for the open document
    refused = {},    -- by language: true when the person doesn't want its dictionary
    getting = false, -- true while it is downloaded
    margin = true,   -- whether the comments show at the right
    with_done = false, -- also those that are done
    picked_comment = nil, -- { id, selection }: the one that the person clicked, while they are still there
    writing = nil,   -- { value }, a new comment, or { value, id }, an answer to this one
  }
end

on = {}

function update(m, msg)
  local does = on[msg.type]
  return m, does and does(m, msg) or {}
end

---------------------------------------------------------------------------------------------------
-- The list of documents
---------------------------------------------------------------------------------------------------

function on.files_changed(m)
  -- The folder may not exist yet, so look for it first.
  local commands = { cmd.list_dir(".") }
  -- A window that has just opened shows its document again.
  if m.path ~= "" and not m.about then
    table.insert(commands, cmd.open_document(m.path))
    table.insert(commands, look_up(m))
  end
  return commands
end

function on.dir_listed(m, msg)
  if msg.path == "." then
    for _, entry in ipairs(msg.entries) do
      if entry.name == FOLDER and entry.is_dir then return { cmd.list_dir(FOLDER) } end
    end
    m.files, m.loaded = {}, true
    return
  end
  m.files, m.loaded = {}, true
  for _, entry in ipairs(msg.entries) do
    if not entry.is_dir and is_document(entry.name) then
      table.insert(m.files, msg.path .. "/" .. entry.name)
    end
  end
  table.sort(m.files, function(a, b) return a:lower() < b:lower() end)
end

function is_word(name) return name:lower():match("%.doc[xm]$") ~= nil end
function is_document(name) return is_word(name) or name:lower():match("%.md$") ~= nil end

-- "documents/Plan.md" becomes "Plan".
function title_of(path) return (path:match("[^/]*$"):gsub("%.%w+$", "")) end

function folder_of(path) return path:match("^(.*)/[^/]*$") or "" end

-- All that the list has: first the folder, then what is elsewhere.
function listed(m)
  local all = {}
  for _, path in ipairs(m.files) do table.insert(all, path) end
  for _, path in ipairs(m.others) do table.insert(all, path) end
  return all
end

function on.pick(m, msg)
  local path = listed(m)[msg.index]
  if not path then return end
  m.picked = path
  if msg.open then return open(m, path) end
end

function on.new_document(m, msg)
  -- Which names are free? A window that just opened waits in line until it knows.
  if not m.loaded then
    return { cmd.send("new_document", { title = msg.title, text = msg.text, word = msg.word }) }
  end
  local title = (msg.title or ""):gsub("[/\\%c]", " "):match("^[%s%.]*(.-)%s*$")
  if title == "" then title = tr("Untitled") end
  local name, number = title, 1
  while is_taken(m, name) do
    number = number + 1
    name = title .. " " .. number
  end
  if msg.word then return { cmd.write_file(FOLDER .. "/" .. name .. ".docx", "") } end
  return { cmd.write_file(FOLDER .. "/" .. name .. ".md", msg.text or "") }
end

function on.new_word_file(m) return on.new_document(m, { word = true }) end

function is_taken(m, title)
  for _, path in ipairs(m.files) do
    if title_of(path):lower() == title:lower() then return true end
  end
  return false
end

function on.file_written(m, msg) return open(m, msg.path) end

function on.delete(m)
  local path = current(m)
  if path ~= "" then return { cmd.delete(path) } end
end

-- The open document, or the one that is selected in the list.
function current(m) return m.path ~= "" and m.path or m.picked end

function on.path_deleted(m, msg)
  if m.picked == msg.path then m.picked = "" end
  forget(m, msg.path)
  m.languages[msg.path] = nil
  if m.path == msg.path then return on.all_documents(m) end
end

function on.path_renamed(m, msg)
  forget(m, msg.path)
  if m.picked == msg.path then m.picked = msg.new_path end
  m.languages[msg.new_path], m.languages[msg.path] = m.languages[msg.path], nil
  if m.path == msg.path then return open(m, msg.new_path) end
end

function forget(m, path)
  for at, other in ipairs(m.others) do
    if other == path then return table.remove(m.others, at) end
  end
end

---------------------------------------------------------------------------------------------------
-- The open document
---------------------------------------------------------------------------------------------------

function on.open_file(m, msg) return open(m, msg.path, msg.line) end

function open(m, path, line)
  local commands = path ~= m.path and leave(m) or {}
  if path ~= m.path then m.about, m.outline, m.found, m.bar, m.made = nil, nil, nil, nil, "" end
  if path ~= m.path then m.dictionary, m.writing = nil, nil end
  m.path, m.picked = path, path
  m.show = line and { from = { line = line, letter = 1 }, to = { line = line, letter = 1 } }
  forget(m, path)
  if folder_of(path) ~= FOLDER then
    table.insert(m.others, 1, path)
    m.others[11] = nil
  end
  table.insert(commands, cmd.open_document(path))
  table.insert(commands, look_up(m))
  return commands
end

-- The OS holds only what a window shows.
function leave(m) return m.path ~= "" and { cmd.close_document(m.path) } or {} end

function on.all_documents(m)
  local commands = leave(m)
  m.path, m.about, m.outline, m.show, m.bar, m.found, m.made = "", nil, nil, nil, nil, nil, ""
  m.writing = nil
  return commands
end

function on.effect_failed(m, msg)
  if msg.cmd == "dictionary" then m.getting = false end
  if msg.cmd == "open_document" and not m.about then return on.all_documents(m) end
end

function on.document(m, msg)
  if msg.path ~= m.path then return end
  local is_other = not m.about or m.about.version ~= msg.version
  local is_first = not m.outline or m.about and m.about.problem
  m.about = { lines = msg.lines, version = msg.version, saved = msg.saved, problem = msg.problem,
    read_only = msg.read_only, refused = msg.refused, selection = msg.selection, style = msg.style,
    cells = msg.cells, comment = msg.comment }
  -- The person went on from there, so the same place can be shown again.
  if msg.selection and not is_same(m.show, msg.selection) then m.show = nil end
  if not is_other then return end
  if m.goes_to then
    local at = { line = m.goes_to, letter = 1 }
    m.show, m.goes_to = { from = at, to = at }, nil
  end
  m.looks, m.made = m.looks + 1, ""
  -- Not after every letter: a document can be long.
  return { cmd.schedule(is_first and 0 or 400, "look_again", { count = m.looks }) }
end

function on.look_again(m, msg)
  if msg.count == m.looks and m.path ~= "" then return { cmd.outline_document(m.path) } end
end

function on.document_outline(m, msg)
  if msg.path ~= m.path then return end
  m.outline = { version = msg.version, words = msg.words, letters = msg.letters, titles = msg.titles,
    comments = msg.comments }
end

function is_same(a, b)
  if not a or not b then return false end
  return a.from.line == b.from.line and a.from.letter == b.from.letter
    and a.to.line == b.to.line and a.to.letter == b.to.letter
end

function selection(m)
  local start = { line = 1, letter = 1 }
  return m.show or m.about and m.about.selection or { from = start, to = start }
end

function on.contents(m) m.contents = not m.contents end

function on.title(m, msg)
  local title = m.outline and m.outline.titles[msg.index]
  if not title then return end
  local at = { line = title.line, letter = 1 }
  m.show = { from = at, to = at }
end

function on.make_pdf(m)
  if m.path == "" then return end
  return { cmd.export_document(m.path, m.path:gsub("%.%w+$", "") .. ".pdf") }
end

function on.document_exported(m, msg) m.made = msg.new_path end

function on.open_pdf(m) return { cmd.open(m.made) } end

---------------------------------------------------------------------------------------------------
-- Styles
---------------------------------------------------------------------------------------------------

function on.look(m, msg) return style(m, { look = msg.arg }) end

function on.kind(m, msg)
  local wanted = kinds()[msg.index]
  if wanted and msg.index ~= kind_here(m) then return style(m, { kind = wanted.kind }) end
end

function on.side(m, msg) return style(m, { align = msg.arg }) end

-- A button and a key take it away again when the line has it already.
function on.line(m, msg) return style(m, { kind = kinds()[tonumber(msg.arg)].kind }) end

function style(m, wanted)
  if has_styles(m) then return { cmd.edit_document { path = m.path, style = wanted } } end
end

-- Only Word files have tables. The rows go below the line of the person, and the first cell gets the keyboard.
function on.table(m)
  if side_here(m) then start(m, "table") end
end


function on.columns(m, msg)
  if not side_here(m) then return end
  m.bar = nil
  local at = selection(m).to.line + 1
  local row = { text = ("\t"):rep(tonumber(msg.arg) - 1), kind = "row" }
  local new = { row, row, row }
  -- There has to be a line to go on below it.
  if at > m.about.lines then table.insert(new, "") end
  m.goes_to = at
  return { cmd.edit_document(m.path, { { at = at, old = {}, new = new } }) }
end

-- What is selected in the table of the person, as in a spreadsheet: "B2:C3". `nil` when they are in none.
function in_table(m) return has_styles(m) and m.about.cells or nil end

-- The first row or column of what is selected, and how many there are.
function rows(m)
  local top, bottom = in_table(m):match("^%u+(%d+):?%u*(%d*)$")
  top, bottom = tonumber(top), tonumber(bottom) or tonumber(top)
  return top, bottom - top + 1
end

function columns(m)
  local left, right = in_table(m):match("^(%u+)%d+:?(%u*)%d*$")
  left, right = number_of(left), right ~= "" and number_of(right) or number_of(left)
  return left, right - left + 1
end

-- "A" is 1 and "AB" is 28, and the other way around.
function number_of(column)
  local number = 0
  for letter in column:gmatch(".") do number = number * 26 + letter:byte() - 64 end
  return number
end

function column_name(number)
  local name = ""
  while number > 0 do
    name = string.char(65 + (number - 1) % 26) .. name
    number = (number - 1) // 26
  end
  return name
end

-- `after` of them stay before the place where something happens.
function change_table(m, change, of, after)
  if not in_table(m) then return end
  local first, count = of(m)
  local from = first + (after and count or 0)
  local to = from + count - 1
  local at = of == rows and from .. ":" .. to or column_name(from) .. ":" .. column_name(to)
  return { cmd.edit_document { path = m.path, table = { { change = change, at = at } } } }
end

function on.row_above(m) return change_table(m, "insert", rows) end
function on.row_below(m) return change_table(m, "insert", rows, true) end
function on.column_left(m) return change_table(m, "insert", columns) end
function on.column_right(m) return change_table(m, "insert", columns, true) end
function on.delete_rows(m) return change_table(m, "remove", rows) end
function on.delete_columns(m) return change_table(m, "remove", columns) end

-- What the menu in the toolbar has for a table, and the menu at the mouse.
function in_table_items()
  return {
    { id = "row_above", label = tr("Insert row above") },
    { id = "row_below", label = tr("Insert row below") },
    { id = "column_left", label = tr("Insert column on the left") },
    { id = "column_right", label = tr("Insert column on the right") },
    { id = "delete_rows", label = tr("Delete rows"), icon = "trash" },
    { id = "delete_columns", label = tr("Delete columns") },
  }
end

function on.in_table(m, msg)
  local one = in_table_items()[msg.index]
  return one and on[one.id](m)
end

---------------------------------------------------------------------------------------------------
-- Pictures
---------------------------------------------------------------------------------------------------

-- Only Word files have them. The bar shows those of the workspace, and one of them goes where the person is.
function on.picture(m)
  if not side_here(m) then return end
  start(m, "picture")
  m.bar.found = {}
  return look_for_pictures("")
end

function look_for_pictures(words)
  if words ~= "" then return { cmd.find_files(words) } end
  local commands = {}
  for _, ending in ipairs(PICTURES) do table.insert(commands, cmd.find_files("." .. ending)) end
  return commands
end

function on.picture_name(m, msg)
  if not m.bar or m.bar.does ~= "picture" then return end
  if msg.submit then return on.pick_picture(m, { index = 1 }) end
  m.bar.value, m.bar.found = msg.value, {}
  return look_for_pictures(msg.value:match("^%s*(.-)%s*$"))
end

function on.files_found(m, msg)
  if not m.bar or m.bar.does ~= "picture" then return end
  local wanted = m.bar.value:match("^%s*(.-)%s*$")
  if msg.words ~= wanted and not (wanted == "" and msg.words:sub(1, 1) == ".") then return end
  local known = {}
  for _, path in ipairs(m.bar.found) do known[path] = true end
  for _, hit in ipairs(msg.found) do
    local ending = hit.path:lower():match("%.(%w+)$")
    for _, one in ipairs(PICTURES) do
      if ending == one and not hit.is_dir and not hit.line and not known[hit.path] then
        table.insert(m.bar.found, hit.path)
      end
    end
  end
  m.bar.has_looked = true
  if wanted == "" then table.sort(m.bar.found, function(a, b) return a:lower() < b:lower() end) end
end

function on.pick_picture(m, msg)
  local picture = m.bar and m.bar.found and m.bar.found[msg.index]
  if not picture then return end
  m.bar = nil
  return on.insert_picture(m, { path = picture })
end

function on.insert_picture(m, msg)
  if m.path ~= "" and msg.path then return { cmd.insert_picture(m.path, msg.path) } end
end

function on.picture_inserted(m, msg)
  if msg.path == m.path then m.show = msg.selection end
end

function on.document_styled(m, msg)
  -- The keyboard goes back to the document, and what was selected still is.
  if msg.path == m.path then m.show = msg.selection end
end

function has_styles(m) return m.about ~= nil and m.about.style ~= nil and not m.about.read_only end

-- The side of the page that the line is on, in a file that has a place for it.
function side_here(m) return has_styles(m) and m.about.style.align or false end

-- Which of `kinds` the line of the person is.
function kind_here(m)
  local kind = has_styles(m) and m.about.style.kind
  for index, one in ipairs(kinds()) do
    if type(kind) == "table" and type(one.kind) == "table" then
      if one.kind.heading == kind.heading then return index end
    elseif one.kind == kind then
      return index
    end
  end
end

function has_look(m, look)
  for _, one in ipairs(has_styles(m) and m.about.style.looks or {}) do
    if one == look then return true end
  end
  return false
end

---------------------------------------------------------------------------------------------------
-- Comments: they are in the Word file, and the OS knows who writes
---------------------------------------------------------------------------------------------------

function change_comment(m, change)
  if side_here(m) then return { cmd.edit_document { path = m.path, comment = change } } end
end

function on.add_comment(m, msg)
  return change_comment(m, { change = "add", text = msg.text, words = msg.words })
end

function on.answer_comment(m, msg)
  return change_comment(m, { change = "answer", id = msg.id, text = msg.text })
end

function on.resolve_comment(m, msg)
  return change_comment(m, { change = "resolve", id = tonumber(msg.arg or msg.id), done = msg.done ~= false })
end

function on.reopen_comment(m, msg) return on.resolve_comment(m, { id = msg.arg, done = false }) end

function on.delete_comment(m, msg)
  return change_comment(m, { change = "remove", id = tonumber(msg.arg or msg.id) })
end

function on.document_commented(m, msg)
  if msg.path ~= m.path then return end
  if msg.selection then
    m.show, m.picked_comment = msg.selection, { id = msg.id, selection = msg.selection }
  end
  return { cmd.outline_document(m.path) }
end

function on.new_comment(m)
  if not side_here(m) then return end
  m.bars, m.bar, m.margin = m.bars + 1, nil, true
  m.writing = { value = "" }
end

function on.answer(m, msg)
  m.bars, m.bar = m.bars + 1, nil
  m.writing = { value = "", id = tonumber(msg.arg) }
end

function on.note(m, msg)
  if not m.writing then return end
  m.writing.value = msg.value
  if msg.submit then return on.write_note(m) end
end

function on.write_note(m)
  local it = m.writing
  if not it or it.value:match("^%s*$") then return end
  m.writing = nil
  if it.id then return on.answer_comment(m, { id = it.id, text = it.value }) end
  return on.add_comment(m, { text = it.value })
end

function on.comment(m, msg)
  for _, it in ipairs(m.outline and m.outline.comments or {}) do
    if it.id == tonumber(msg.arg) then
      m.show, m.picked_comment = it.selection, { id = it.id, selection = it.selection }
    end
  end
end

function on.margin(m) m.margin = not m.margin end
function on.with_done(m) m.margin, m.with_done = true, not m.with_done end

-- The comment where the person is. When several are about the same words, it is the one that they clicked.
function comment_here(m)
  local picked = m.picked_comment
  if picked and is_same(picked.selection, selection(m)) then return picked.id end
  return m.about and m.about.comment
end

-- Those that show, and how many are done.
function comments_here(m)
  local shown, done = {}, 0
  for _, it in ipairs(m.outline and m.outline.comments or {}) do
    if it.done then done = done + 1 end
    if m.with_done or not it.done then table.insert(shown, it) end
  end
  return shown, done
end

---------------------------------------------------------------------------------------------------
-- Spelling: the widget marks the words, and the app says in which language
---------------------------------------------------------------------------------------------------

-- Asks for the dictionary of the open document. Without a choice it is that of the person's language.
function look_up(m)
  if m.languages[m.path] ~= "off" then return cmd.dictionary(m.languages[m.path]) end
end

function on.dictionary(m, msg)
  local wanted = m.languages[m.path]
  m.getting = false
  if wanted and wanted ~= msg.language then return end
  m.dictionary = { language = msg.language, name = msg.name, is_here = msg.is_here, kilobytes = msg.kilobytes,
    licence = msg.licence, site = msg.site }
end

function on.spelling(m)
  if m.path ~= "" then start(m, "spelling") end
end

function on.language(m, msg)
  local chosen = LANGUAGES[msg.index - 1]
  m.languages[m.path], m.dictionary = chosen and chosen.code or "off", nil
  if chosen then
    m.refused[chosen.code] = nil
    return { look_up(m) }
  end
end

function on.get_dictionary(m)
  if not m.dictionary or m.getting then return end
  m.getting = true
  return { cmd.dictionary(m.dictionary.language, true) }
end

function on.no_dictionary(m)
  if m.dictionary then m.refused[m.dictionary.language] = true end
end

-- Whether to offer the dictionary: it isn't here, somebody can give it, and there is something to check.
function offers_dictionary(m)
  local it = m.dictionary
  return it ~= nil and not it.is_here and it.licence ~= nil and not m.refused[it.language]
    and m.outline ~= nil and m.outline.words > 0
end

---------------------------------------------------------------------------------------------------
-- The line above the document: find, replace and rename
---------------------------------------------------------------------------------------------------

function start(m, does, value)
  m.bars = m.bars + 1
  m.bar = { does = does, value = value or "" }
end

function on.cancel(m) m.bar, m.found, m.writing = nil, nil, nil end

function on.find(m, msg)
  if m.path == "" then return end
  start(m, "find")
  if msg.value then m.words = msg.value end
  return find_here(m)
end

function on.replace(m)
  if m.path == "" then return end
  start(m, "replace")
  return find_here(m)
end

function on.words(m, msg)
  m.words = msg.value
  if msg.submit then return on.next(m) end
  return find_here(m)
end

-- The next place can be the same one, now that there are more letters.
function find_here(m)
  local from = selection(m).from
  return find(m, { from = from, to = from })
end

function on.next(m) return find(m, selection(m)) end
function on.previous(m) return find(m, selection(m), true) end

function find(m, from, back)
  m.found = nil
  if m.path == "" or m.words == "" then return end
  return { cmd.find_in_document(m.path, m.words, from or selection(m), back) }
end

function on.document_found(m, msg)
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

function on.rename(m)
  local path = current(m)
  if path ~= "" then start(m, "rename", title_of(path)) end
end

function on.value(m, msg)
  if not m.bar then return end
  m.bar.value = msg.value
  if msg.submit then return on.done(m) end
end

function on.done(m)
  local path, name = current(m), m.bar.value:match("^%s*(.-)%s*$")
  if problem_with(m, name) then return end
  m.bar = nil
  if name == title_of(path) then return end
  local folder, ending = path:match("^.*/") or "", path:match("%.%w+$") or ""
  return { cmd.rename(path, folder .. name .. ending) }
end

-- Why a document can't have this name.
function problem_with(m, name)
  if name == "" or name:find("[/\\]") or name:match("^%.") then return tr("Not a name for a file") end
  local path = current(m)
  local is_itself = name:lower() == title_of(path):lower()
  if not is_itself and folder_of(path) == FOLDER and is_taken(m, name) then
    return tr("There is already something with this name")
  end
end

---------------------------------------------------------------------------------------------------
-- The window
---------------------------------------------------------------------------------------------------

function view(m)
  if m.path == "" then
    return Window(tr("Write"), { w = 900, h = 620, flush = true, documents(m), menus = menus(m) })
  end
  local text = Column { gap = 0, bar(m), offer(m), page(m) }
  if m.writing or m.margin and #comments_here(m) > 0 then
    text = SplitPane { ratio = 0.68, text, margin(m) }
  end
  local shows_contents = m.contents and m.outline and #m.outline.titles > 0
  return Window(title_of(m.path), {
    w = 900, h = 620, flush = true,
    toolbar(m),
    shows_contents and SplitPane { ratio = 0.24, contents(m), text } or text,
    Text(status(m), "dim"),
    menus = menus(m),
  })
end

function documents(m)
  local items, icons, notes, selected = {}, {}, {}, nil
  for index, path in ipairs(listed(m)) do
    local folder = folder_of(path)
    items[index], icons[index] = title_of(path), "file"
    notes[index] = folder ~= FOLDER and (folder == "" and path or folder) or is_word(path) and "Word" or ""
    if path == m.picked then selected = index end
  end
  return Column {
    Row {
      gap = 2,
      Button { id = "new_document", icon = "plus", label = tr("New document"), kind = "primary" },
      Button { id = "new_word_file", label = tr("New Word file") },
    },
    bar(m),
    #items > 0 and List { id = "pick", items = items, icons = icons, notes = notes, selected_index = selected }
      or Text(tr("Your documents will be here."), "dim"),
  }
end

function toolbar(m)
  local labels = {}
  for index, one in ipairs(kinds()) do labels[index] = one.label end
  local table_labels = {}
  for index, one in ipairs(in_table_items()) do table_labels[index] = one.label end
  local off = not has_styles(m)
  local here = kind_here(m)
  local function look(name, icon, tip)
    return Button { id = "look:" .. name, icon = icon, tip = tip, active = has_look(m, name), disabled = off }
  end
  local function line(index, icon)
    return Button { id = "line:" .. index, icon = icon, tip = labels[index], active = here == index,
      disabled = off }
  end
  local function side(name, tip)
    return Button { id = "side:" .. name, icon = "align_" .. name, tip = tip, active = side_here(m) == name }
  end
  return Row {
    gap = 2,
    Button { id = "all_documents", icon = "back", tip = tr("All documents") },
    Select { id = "kind", options = labels, selected_index = here },
    look("bold", "bold", tr("Bold")),
    look("italic", "italic", tr("Italic")),
    side_here(m) and look("underlined", "underlined", tr("Underlined")),
    look("struck", "struck", tr("Struck through")),
    line(5, "bullets"),
    line(6, "numbers"),
    line(7, "quote"),
    side_here(m) and not in_table(m) and Button { id = "table", icon = "table", tip = tr("Table") },
    in_table(m) and Menu { id = "in_table", label = tr("Table"), items = table_labels },
    side_here(m) and Button { id = "picture", icon = "picture", tip = tr("Insert a picture") },
    side_here(m) and side("start", tr("Left")),
    side_here(m) and side("center", tr("Centered")),
    side_here(m) and side("end", tr("Right")),
    side_here(m) and Button { id = "new_comment", icon = "chat", tip = tr("Write a comment") },
    Button { id = "find", icon = "search", tip = tr("Find") },
    Button { id = "contents", icon = "contents", tip = tr("Contents"), active = m.contents },
    Button { id = "make_pdf", icon = "export", label = "PDF", tip = tr("Save as PDF") },
    m.made ~= "" and Button { id = "open_pdf", label = tr("Open") },
  }
end

function contents(m)
  local items, depths, selected = {}, {}, nil
  local least = math.huge
  for _, title in ipairs(m.outline.titles) do least = math.min(least, title.level) end
  local line = selection(m).to.line
  for index, title in ipairs(m.outline.titles) do
    items[index], depths[index] = title.text, title.level - least
    if title.line <= line then selected = index end
  end
  return List { id = "title", items = items, depths = depths, selected_index = selected }
end

function margin(m)
  local shown, done = comments_here(m)
  local list = {}
  if m.writing and not m.writing.id then
    table.insert(list, Group { label = tr("New comment"), note_input(m) })
  end
  for _, it in ipairs(shown) do table.insert(list, comment(m, it)) end
  return Column {
    Row {
      Text(tr("Comments"), "strong"),
      done > 0 and Button { id = "with_done", active = m.with_done, kind = "ghost",
        label = tr("{count} done", { count = done }) },
      Button { id = "margin", icon = "close", tip = tr("Close") },
    },
    Scroll { id = "comments", children = list },
  }
end

function comment(m, it)
  local is_here, can_write = it.id == comment_here(m), side_here(m)
  local all = { gap = 10, Link { id = "comment:" .. it.id, label = "“" .. short(it.words) .. "”", style = "dim" } }
  for _, note in ipairs(it.notes) do
    local delete = is_here and can_write and Button { id = "delete_comment:" .. note.id, icon = "trash",
      kind = "quiet", tip = note.id == it.id and tr("Delete the comment") or tr("Delete the answer") }
    table.insert(all, Column {
      gap = 2,
      Row { Text(note.who, "strong"), delete },
      note.when ~= "" and Text(note.when, "dim"),
      Text(note.text),
    })
  end
  if m.writing and m.writing.id == it.id then
    table.insert(all, note_input(m, tr("Answer")))
  elseif is_here and can_write then
    table.insert(all, Row {
      Button { id = "answer:" .. it.id, label = tr("Answer") },
      it.done and Button { id = "reopen_comment:" .. it.id, label = tr("Open again") }
        or Button { id = "resolve_comment:" .. it.id, label = tr("Done") },
    })
  end
  return Group { label = it.done and tr("Done") or "", Column(all) }
end

function note_input(m, placeholder)
  return Column {
    Input { id = "note:" .. m.bars, value = m.writing.value, rows = 3, placeholder = placeholder,
      select_all = true },
    Row {
      Button { id = "write_note", label = "OK", kind = "primary", disabled = m.writing.value:match("^%s*$") ~= nil },
      Button { id = "cancel", label = tr("Cancel") },
    },
  }
end

function short(words)
  if utf8.len(words) <= 60 then return words end
  return words:sub(1, utf8.offset(words, 58) - 1) .. "…"
end

function page(m)
  local finds = m.bar and (m.bar.does == "find" or m.bar.does == "replace")
  local language = m.dictionary and m.dictionary.is_here and m.dictionary.language or nil
  return Document { id = "text", path = m.path, look = "page", show = m.show, find = finds and m.words or nil,
    spelling = language }
end

function offer(m)
  if not offers_dictionary(m) then return nil end
  local it = m.dictionary
  return Row {
    Text(tr("Check the spelling in {language}? The dictionary has {size} KB, from {site}, licence {licence}",
      { language = it.name, size = it.kilobytes, site = it.site, licence = it.licence }), "dim"),
    Button { id = "get_dictionary", label = m.getting and tr("Downloading…") or tr("Download"),
      disabled = m.getting },
    Button { id = "no_dictionary", icon = "close", tip = tr("Not now") },
  }
end

function bar(m)
  if not m.bar then return nil end
  if m.bar.does == "rename" then
    local problem = m.bar.value ~= "" and problem_with(m, m.bar.value) or nil
    return Row {
      Input { id = "value:" .. m.bars, value = m.bar.value, placeholder = tr("New name"), select_all = true },
      problem and Text(problem, "dim"),
      Button { id = "done", label = "OK", disabled = m.bar.value == "" or problem ~= nil },
      Button { id = "cancel", icon = "close", tip = tr("Close") },
    }
  end
  if m.bar.does == "table" then
    local row = Row { Text(tr("Columns"), "dim") }
    for count = 2, 6 do table.insert(row, Button { id = "columns:" .. count, label = tostring(count) }) end
    table.insert(row, Button { id = "cancel", icon = "close", tip = tr("Close") })
    return row
  end
  if m.bar.does == "picture" then
    local icons, notes, names = {}, {}, {}
    for index, path in ipairs(m.bar.found) do
      names[index], icons[index], notes[index] = path:match("[^/]*$"), "picture", folder_of(path)
    end
    return Column {
      gap = 4,
      Row {
        Input { id = "picture_name:" .. m.bars, value = m.bar.value, placeholder = tr("Name of the picture") },
        Button { id = "cancel", icon = "close", tip = tr("Close") },
      },
      #names > 0 and List { id = "pick_picture", items = names, icons = icons, notes = notes }
        or m.bar.has_looked and Text(tr("There is no such picture in the workspace."), "dim"),
    }
  end
  if m.bar.does == "spelling" then
    local names, here = { tr("Off") }, m.languages[m.path] == "off" and 1 or nil
    for index, one in ipairs(LANGUAGES) do
      names[index + 1] = one.name
      if m.dictionary and m.dictionary.language == one.code then here = index + 1 end
    end
    return Row {
      Text(tr("Spelling"), "dim"),
      Select { id = "language", options = names, selected_index = here },
      Button { id = "cancel", icon = "close", tip = tr("Close") },
    }
  end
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
    m.bar.does == "replace" and Row {
      Input { id = "with", value = m.with, placeholder = tr("Replace with"), select_all = true },
      Button { id = "replace_one", label = tr("Replace"), disabled = none },
      Button { id = "replace_all", label = tr("Replace all"), disabled = none },
    },
  }
end

function count_text(m)
  if m.words == "" or not m.found then return "" end
  if m.found.total == 0 then return tr("Nothing found") end
  return tr("{number} of {total}", { number = m.found.index, total = m.found.total })
end

function status(m)
  if m.made ~= "" then return tr("Saved as {path}", { path = m.made }) end
  -- A file that can't be saved needs a person who reads this.
  local stuck = m.about and (m.about.read_only or m.about.refused)
  if stuck then return stuck end
  local parts = { m.path }
  if m.outline then
    table.insert(parts, m.outline.words == 1 and tr("1 word") or tr("{count} words", { count = m.outline.words }))
  end
  if m.about and not m.about.problem then
    table.insert(parts, m.about.saved and tr("Saved") or tr("Not saved yet"))
  end
  return table.concat(parts, "  ·  ")
end

function menus(m)
  local new = { id = "new_document", label = tr("New document"), icon = "plus", keys = "ctrl+n" }
  local new_word = { id = "new_word_file", label = tr("New Word file") }
  local rename = { id = "rename", label = tr("Rename"), icon = "pencil", keys = "f2",
    disabled = current(m) == "" }
  local delete = { id = "delete", label = tr("Delete"), icon = "trash", disabled = current(m) == "" }
  local cancel = (m.bar or m.writing) and { id = "cancel", label = tr("Cancel"), keys = "escape" } or nil
  if m.path == "" then
    local in_list = { id = "delete", label = delete.label, icon = "trash", keys = "delete backspace",
      disabled = delete.disabled }
    return { { of = "pick", items = { new, new_word, rename, in_list } },
      { items = { new, new_word, rename, cancel } } }
  end
  local off = not has_styles(m)
  local in_text = {
    { id = "look:bold", label = tr("Bold"), icon = "bold", disabled = off },
    { id = "look:italic", label = tr("Italic"), icon = "italic", disabled = off },
    { id = "look:underlined", label = tr("Underlined"), icon = "underlined", disabled = not side_here(m) },
    { id = "look:struck", label = tr("Struck through"), icon = "struck", disabled = off },
    { id = "look:code", label = tr("Code"), disabled = off },
    { label = "-" },
    { id = "line:2", label = tr("Heading {number}", { number = 1 }), keys = "ctrl+1", disabled = off },
    { id = "line:3", label = tr("Heading {number}", { number = 2 }), keys = "ctrl+2", disabled = off },
    { id = "line:4", label = tr("Heading {number}", { number = 3 }), keys = "ctrl+3", disabled = off },
    { id = "table", label = tr("Table"), icon = "table", disabled = not side_here(m) },
    { id = "picture", label = tr("Insert a picture…"), icon = "picture", disabled = not side_here(m) },
    { id = "new_comment", label = tr("Write a comment…"), icon = "chat", keys = "ctrl+m",
      disabled = not side_here(m) },
    { label = "-" },
    { id = "find", label = tr("Find…"), icon = "search", keys = "ctrl+f" },
    { id = "next", label = tr("Next"), keys = "f3" },
    { id = "previous", label = tr("Previous"), keys = "shift+f3" },
    { id = "replace", label = tr("Replace…"), keys = "ctrl+h" },
    { id = "spelling", label = tr("Spelling…"), keys = "f7" },
    cancel,
  }
  if in_table(m) then
    table.insert(in_text, { label = "-" })
    for _, one in ipairs(in_table_items()) do table.insert(in_text, one) end
  end
  local for_window = {
    new, new_word,
    { id = "all_documents", label = tr("All documents"), icon = "back", keys = "alt+w" },
    rename, delete, { label = "-" },
    { id = "make_pdf", label = tr("Save as PDF"), icon = "export", keys = "ctrl+p" },
  }
  local _, done = comments_here(m)
  if m.outline and #m.outline.comments > 0 then
    local label = m.margin and tr("Hide comments") or tr("Show comments")
    table.insert(for_window, { id = "margin", label = label, icon = "chat" })
  end
  if done > 0 then
    local label = m.with_done and tr("Hide comments that are done") or tr("Show comments that are done")
    table.insert(for_window, { id = "with_done", label = label })
  end
  for _, item in ipairs(in_text) do table.insert(for_window, item) end
  return { { of = "text", items = in_text }, { items = for_window } }
end
