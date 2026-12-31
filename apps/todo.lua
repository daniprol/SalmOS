-- To-do: a checklist that is kept in the text file `todo.txt`.
--
-- The file has one line per task, `[ ] buy milk` or `[x] buy milk`. Anyone can edit it: when it
-- changes, the OS sends `files_changed` and the list is read again.

app = {
  id = "todo",
  title = "To-do",
  icon = "todo",
  capabilities = { "fs_read", "fs_write" },
  -- `files_changed` is also sent when the app opens. `add` is for agents, who learn from `fields` what
  -- belongs into it.
  messages = { "files_changed", "add" },
  fields = { add = { value = "the text of the new task. For a bill or a letter it is what to do about it, such as `Pay Ruiz 12.50 by 3 May`" } },
  -- For a second window on the same tasks, and for the talk of a workspace.
  views = { "Board", "Card" }, -- people read tr("Board") and tr("Card")
}

function init()
  return {
    tasks = {}, -- each one is { text = "buy milk", done = false }
    draft = "", -- what the person is typing
  }
end

function update(m, msg)
  if msg.type == "files_changed" then
    return m, { cmd.list_dir(".") }
  elseif msg.type == "dir_listed" then
    -- Read the file only if it exists: an empty list may have none.
    for _, entry in ipairs(msg.entries) do
      if entry.name == "todo.txt" then return m, { cmd.read_file("todo.txt") } end
    end
    m.tasks = {}
  elseif msg.type == "file_read" then
    m.tasks = read_tasks(msg.content)

  elseif msg.type == "draft" then
    m.draft = msg.value
    if msg.submit then return add(m, m.draft) end -- Enter was pressed
  elseif msg.type == "add" then
    return add(m, msg.value or m.draft)

  elseif msg.type == "toggle" or msg.type == "remove" then
    -- The checkbox `toggle:3` sends `toggle` with `arg = "3"`, which is text.
    local position = tonumber(msg.arg)
    local task = m.tasks[position]
    if not task then return m end
    if msg.type == "toggle" then
      task.done = msg.checked
    else
      table.remove(m.tasks, position)
    end
    return save(m)
  elseif msg.type == "clear_done" then
    m.tasks = open_tasks(m)
    return save(m)
  end
  return m
end

function add(m, text)
  text = text:gsub("%s+", " "):gsub("^ ", ""):gsub(" $", "")
  if text == "" then return m end
  table.insert(m.tasks, { text = text, done = false })
  m.draft = ""
  return save(m)
end

function save(m)
  local lines = {}
  for i, task in ipairs(m.tasks) do
    lines[i] = (task.done and "[x] " or "[ ] ") .. task.text .. "\n"
  end
  return m, { cmd.write_file("todo.txt", table.concat(lines)) }
end

function read_tasks(content)
  local tasks = {}
  for line in content:gmatch("[^\r\n]+") do
    local mark, text = line:match("^%[(.)%] (.*)")
    if line:find("%S") then
      table.insert(tasks, { text = text or line, done = mark == "x" })
    end
  end
  return tasks
end

function open_tasks(m)
  local open = {}
  for _, task in ipairs(m.tasks) do
    if not task.done then table.insert(open, task) end
  end
  return open
end

function view(m, name)
  if name == "Board" then return board(m) end
  if name == "Card" then return card(m) end
  local done = #m.tasks - #open_tasks(m)
  local summary = #m.tasks == 0 and tr("Nothing to do")
    or tr("{done} of {total} done", { done = done, total = #m.tasks })
  return Window(tr("To-do"), {
    w = 330, h = 390, flush = true, takes = { { id = "add", entries = true } },
    Input { id = "draft", value = m.draft, placeholder = tr("Add a task") }, -- Enter adds it
    Scroll { id = "tasks", Column { gap = 2, task_rows(m) } },
    Row {
      Text(summary, "dim"),
      Button { id = "clear_done", label = tr("Clear done"), kind = "plain", disabled = done == 0 },
    },
  })
end

-- The tasks side by side: what is open, and what is done.
function board(m)
  local open, done = {}, {}
  for i, task in ipairs(m.tasks) do
    table.insert(task.done and done or open, task_row(i, task))
  end
  return Window(tr("To-do"), {
    w = 520, h = 340,
    Row {
      Column { Text(tr("To do") .. " · " .. #open, "heading"), Column { gap = 2, open } },
      Column { Text(tr("Done") .. " · " .. #done, "heading"), Column { gap = 2, done } },
    },
  })
end

-- A few tasks between the messages of a talk.
function card(m)
  local rows = task_rows(m)
  local more = #rows - 6
  return Window(tr("To-do"), {
    Column { gap = 2, table.unpack(rows, 1, 6) },
    more > 0 and Text("+" .. more, "dim"),
    Input { id = "draft", value = m.draft, placeholder = tr("Add a task"), own = true },
  })
end

function task_rows(m)
  local rows = {}
  for i, task in ipairs(m.tasks) do rows[i] = task_row(i, task) end
  return rows
end

function task_row(i, task)
  return Row {
    gap = 0,
    Checkbox { id = "toggle:" .. i, label = task.text, checked = task.done, done_style = true },
    Text(""), -- a text takes all the free space, so the button is at the right
    -- A quiet button shows only while the mouse is on its row.
    Button { id = "remove:" .. i, icon = "close", tip = tr("Remove"), kind = "quiet" },
  }
end
