-- Showcase: every widget in one window, to judge a theme and to copy from.
--
-- Each tab is a function that returns its widgets. The line at the bottom shows the last message,
-- because everything a person does with a widget is a message to `update`.

app = { id = "showcase", title = "Showcase", icon = "shapes", capabilities = {} }

function init()
  return {
    tab = 1,
    last = "Try something",
    clicks = 0,
    name = "Ada",
    story = "Two lines\nof text",
    sound = true,
    volume = 40,
    asking = false, -- true while the dialog is open
    size = 2,
    color = 1,
    fruit = 1,
    row = 2,
    file = 1,
    step = 2,
    task = true,
    line = "",
  }
end

sizes = { "Small", "Medium", "Large" }
colors = { "Red", "Green", "Blue" }
fruits = { "Apple", "Banana", "Cherry", "Fig", "Grape", "Kiwi", "Lemon", "Mango" }
files = { { "photos", "Folder" }, { "budget.csv", "12 KB" }, { "ideas.txt", "2 KB" } }
people = { { "Ada", "1815" }, { "Grace", "1906" }, { "Alan", "1912" } }

function update(m, msg)
  m.last = describe(msg)
  if msg.type == "tab" then m.tab = msg.index
  elseif msg.type == "press" then m.clicks = m.clicks + 1
  elseif msg.type == "name" then m.name = msg.value
  elseif msg.type == "story" then m.story = msg.value
  elseif msg.type == "sound" then m.sound = msg.checked
  elseif msg.type == "volume" then m.volume = msg.value
  elseif msg.type == "size" then m.size = msg.index
  elseif msg.type == "color" then m.color = msg.index
  elseif msg.type == "fruit" then m.fruit = msg.index
  elseif msg.type == "row" then m.row = msg.index
  elseif msg.type == "file" then m.file = msg.index
  elseif msg.type == "step" then m.step = msg.index
  elseif msg.type == "task" then m.task = msg.checked
  elseif msg.type == "line" and msg.value then m.line = msg.submit and "" or msg.value
  elseif msg.type == "dialog" then m.asking = true
  elseif msg.type == "cancel" then m.asking = false
  elseif msg.type == "reset" or msg.type == "menu" and msg.index == 4 then return init()
  end
  return m
end

function describe(msg)
  local text = "Message: " .. msg.type
  for _, field in ipairs { "arg", "index", "checked", "value" } do
    if msg[field] ~= nil then text = text .. ", " .. field .. " = " .. tostring(msg[field]) end
  end
  return text
end

tabs = { "Buttons", "Fields", "Lists", "Text", "Grids", "Terminal", "Pictures", "Charts", "Changes",
  "Steps" }

function view(m)
  if m.asking then return dialog() end
  local pages = {
    buttons_page, fields_page, lists_page, text_page, grids_page, terminal_page, pictures_page,
    charts_page, changes_page, steps_page,
  }
  return Window("Showcase", {
    w = 600, h = 530,
    Row { -- a row that starts with a menu is a menu bar
      Menu { id = "menu", label = "File", items = { "New", "Open", "-", "Reset" } },
      Menu { id = "help", label = "Help", items = { "About" } },
    },
    Tabs { id = "tab", labels = tabs, selected_index = m.tab, pages[m.tab](m) },
    Text(m.last, "dim"),
  })
end

-- A modal window dims everything behind it. Enter presses its primary button, and Escape the one
-- with the id `cancel`.
function dialog()
  return Window("Showcase", {
    w = 600, h = 530, modal = true,
    Text("Start again?", "heading"),
    Text("Everything that you changed in this window goes back to how it was."),
    Row {
      Button { id = "reset", label = "Start again", kind = "primary" },
      Button { id = "cancel", label = "Cancel" },
    },
  })
end

function buttons_page(m)
  return {
    Row {
      Button { id = "press:normal", label = "Normal" },
      Button { id = "press:primary", label = "Primary", kind = "primary" },
      Button { id = "press:accent", label = "Accent", kind = "accent" },
      Button { id = "press:off", label = "Disabled", disabled = true },
    },
    Row {
      Button { id = "press:ghost", label = "Suggestion", ghost = true },
      Button { id = "press:fix", label = "Fix", kind = "fix" },
      Button { id = "press:plain", label = "Plain", kind = "plain" },
    },
    Row { -- a button with only an icon needs a tip. The quiet one shows when the mouse is here
      gap = 2,
      Button { id = "press:plus", icon = "plus", tip = "Add" },
      Button { id = "press:undo", icon = "undo", tip = "Undo", disabled = true },
      Button { id = "press:target", icon = "target", tip = "Point", active = true },
      Text("Icons for toolbars", "dim"),
      Button { id = "press:close", icon = "close", tip = "Remove", kind = "quiet" },
    },
    Button { id = "dialog", label = "Open a dialog" },
    Separator(),
    Row {
      Text("Pressed " .. m.clicks .. " times"),
      Text { m.clicks % 11 .. " of 10", "dim", align = "right" },
    },
    Progress { value = m.clicks % 11, max = 10 },
  }
end

function fields_page(m)
  return {
    Input { id = "name", value = m.name, placeholder = "Your name", plain = true,
      style = "heading" },
    Input { id = "story", value = m.story, rows = 3 },
    Row {
      Checkbox { id = "sound", label = "Sound", checked = m.sound },
      Slider { id = "volume", value = m.volume, step = 5 },
      Text(m.volume .. "%", "dim"),
    },
    Checkbox { id = "task", label = "A task, struck through when it is done", checked = m.task,
      done_style = true },
    Row {
      Group("Size", { Radio { id = "size", options = sizes, selected_index = m.size } }),
      Column {
        Text("Color", "dim"),
        Select { id = "color", options = colors, selected_index = m.color },
      },
    },
  }
end

-- The last column of a table is at the right when it holds numbers, or when the rows have icons.
function lists_page(m)
  return SplitPane {
    ratio = 0.35,
    List { id = "fruit", items = fruits, selected_index = m.fruit },
    Column {
      Table { id = "row", headers = { "Name", "Born" }, rows = people, selected_index = m.row },
      Table { id = "file", headers = { "File", "Size" }, rows = files,
        icons = { "folder", "file", "notes" }, selected_index = m.file },
    },
  }
end

function text_page()
  return Scroll {
    id = "styles",
    Text("Heading", "heading"),
    Text("Normal text, long enough to need a second line in a window of this size."),
    Flow {
      Text("A text can have "), Link { id = "press:link", label = "a link in it" },
      Text(", and goes on after the link in the same line."),
    },
    Text("Dim text for hints", "dim"),
    Text { "Text at the right", align = "right" },
    Text("Mono text: 0123456789", "mono"),
    Text("Error text", "error"),
  }
end

-- A grid has cells of the same size. Keys fill it, pictures keep their size.
function grids_page(m)
  local buttons = {}
  for i, key in ipairs { "7", "8", "9", "+", "4", "5", "6", "-" } do
    local kind = tonumber(key) and "normal" or "accent"
    buttons[i] = Button { id = "press:" .. key, label = key, kind = kind }
  end
  return {
    Grid { cols = 4, gap = 4, buttons },
    Grid {
      cols = 2,
      Preview { id = "theme:shadcn", theme = "shadcn", label = "shadcn", selected = true },
      Preview { id = "theme:win95", theme = "win95", label = "Windows 95" },
    },
  }
end

function changes_page()
  local lines = {
    { kind = "file", text = "notes/shopping.txt" },
    { kind = "skipped", text = "3 lines" },
    { kind = "same", number = 4, text = "Bread" },
    { kind = "removed", number = 5, text = "2 apples" },
    { kind = "added", number = 5, text = "6 apples" },
    { kind = "added", number = 6, text = "Cinnamon" },
    { kind = "same", number = 7, text = "Butter" },
  }
  return {
    Text("What a text was and what it becomes", "strong"),
    Scroll { id = "changes", Diff { lines = lines } },
  }
end

-- What an agent does. A line with a `depth` is below the one before it.
function steps_page(m)
  local items = {
    { stage = "done", label = "Read notes/recipes.txt", detail = "2 s" },
    { stage = "working", label = "Make the app Recipes", detail = "1:24" },
    { stage = "done", label = "Draw the list", detail = "240 lines", depth = 1 },
    { stage = "asking", label = "Read the folder Pictures", depth = 1 },
    { stage = "failed", label = "Test the search", detail = "8 s", depth = 1 },
    { stage = "paused", label = "Write the help", depth = 1 },
    { stage = "stopped", label = "Look for more recipes" },
    { stage = "waiting", label = "Install it" },
  }
  return Steps { id = "step", items = items, selected_index = m.step }
end

function terminal_page(m)
  local lines = {
    { style = "command", text = "~ $ ls" },
    { style = "output", text = "notes  todo.txt" },
    { style = "error", text = "An error" },
  }
  return Terminal { id = "line", lines = lines, prompt = "~ $", value = m.line }
end

function pictures_page()
  local icons = {}
  for i, name in ipairs {
    "folder", "file", "notes", "terminal", "globe", "gear", "trash", "computer",
    "agent", "info", "warning", "question", "calculator", "todo", "clock", "picture", "shapes",
    "palette", "bell", "chart", "pulse", "calendar", "apps",
  } do
    icons[i] = Icon { id = "icon:" .. name, name = name, label = name }
  end
  return { Grid { cols = 5, icons }, gradient(96, 24) }
end

function charts_page()
  local load = {}
  for i = 1, 60 do load[i] = 45 + 30 * math.sin(i / 6) + 12 * math.sin(i * 1.7) end
  return {
    Text("A line shows how something goes on", "strong"),
    Chart { kind = "line", values = load, max = 100, labels = { "1 minute ago", "now" } },
    Text("Bars compare a few numbers, here with a limit", "strong"),
    Chart { kind = "bars", values = { 3, 5.5, 4, 8, 6, 2, 4.5 }, limit = 7,
      labels = { "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun" } },
  }
end

-- A picture is a list of numbers, one 0xRRGGBB color per pixel, row by row.
function gradient(w, h)
  local pixels = {}
  for y = 0, h - 1 do
    for x = 0, w - 1 do
      pixels[#pixels + 1] = (255 * x // w) << 16 | (255 * y // h) << 8 | 0x80
    end
  end
  return BitmapBox { w = w, h = h, pixels = pixels }
end
