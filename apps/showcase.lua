-- Showcase: every widget in one window, to judge a theme and to copy from.
--
-- Each tab is a function that returns its widgets. The line at the bottom shows the last message,
-- because everything a person does with a widget is a message to `update`.

app = { id = "showcase", title = "Showcase", icon = "shapes", capabilities = {} }

function init()
  return {
    tab = 1,
    last = tr("Try something"),
    clicks = 0,
    name = "Ada",
    story = tr("Two lines\nof text"),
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
    email = "ada@",
    birthday = "",
    share = 0.35, -- of the left side of the lists
    open = { "~", "~/notes", "~/photos" }, -- the tabs of the terminal
    folder = 1,
    month = nil, -- the bar that was clicked
  }
end

-- Functions, because the person can change the language while the window is open.
function sizes() return { tr("Small"), tr("Medium"), tr("Large") } end
function colors() return { tr("Red"), tr("Green"), tr("Blue") } end
function fruits()
  return { tr("Apple"), tr("Banana"), tr("Cherry"), tr("Fig"), tr("Grape"), tr("Kiwi"), tr("Lemon"),
    tr("Mango") }
end
function files()
  return { { "photos", tr("Folder") }, { "budget.csv", "12 KB" }, { "ideas.txt", "2 KB" } }
end
people = { { "Ada", "1815" }, { "Grace", "1906" }, { "Alan", "1912" } }
function bills()
  return { { tr("Rent"), tr("Paid"), "700" }, { tr("Power"), tr("Due soon"), "80" }, { tr("Internet"), tr("Late"), "30" } }
end
function months() return { tr("Jan"), tr("Feb"), tr("Mar"), tr("Apr"), tr("May"), tr("Jun") } end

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
  elseif msg.type == "email" then m.email = msg.value
  elseif msg.type == "birthday" then m.birthday = msg.value
  elseif msg.type == "share" then m.share = msg.value
  elseif msg.type == "folder" and msg.close then table.remove(m.open, msg.close)
  elseif msg.type == "folder" then m.folder = msg.index
  elseif msg.type == "month" then m.month = msg.index
  elseif msg.type == "dialog" then m.asking = true
  elseif msg.type == "cancel" then m.asking = false
  elseif msg.type == "reset" or msg.type == "menu" and msg.index == 4 then return init()
  end
  return m
end

function describe(msg)
  local text = tr("Message: {type}", { type = msg.type })
  for _, field in ipairs { "arg", "index", "series", "close", "checked", "value" } do
    if msg[field] ~= nil then text = text .. ", " .. field .. " = " .. tostring(msg[field]) end
  end
  return text
end

function tabs()
  return { tr("Buttons"), tr("Fields"), tr("Lists"), tr("Text"), tr("Grids"), tr("Terminal"),
    tr("Pictures"), tr("Charts"), tr("Changes"), tr("Steps") }
end

function view(m)
  if m.asking then return dialog() end
  local pages = {
    buttons_page, fields_page, lists_page, text_page, grids_page, terminal_page, pictures_page,
    charts_page, changes_page, steps_page,
  }
  return Window(tr("Showcase"), {
    w = 600, h = 530,
    Row { -- a row that starts with a menu is a menu bar
      Menu { id = "menu", label = tr("File"), items = { tr("New"), tr("Open"), "-", tr("Reset") } },
      Menu { id = "help", label = tr("Help"), items = { tr("About") } },
    },
    Tabs { id = "tab", labels = tabs(), selected_index = m.tab, pages[m.tab](m) },
    Text(m.last, "dim"),
  })
end

-- A modal window dims everything behind it. Enter presses its primary button, and Escape the one
-- with the id `cancel`.
function dialog()
  return Window(tr("Showcase"), {
    w = 600, h = 530, modal = true,
    Text(tr("Start again?"), "heading"),
    Text(tr("Everything that you changed in this window goes back to how it was.")),
    Row {
      Button { id = "reset", label = tr("Start again"), kind = "primary" },
      Button { id = "cancel", label = tr("Cancel") },
    },
  })
end

function buttons_page(m)
  return {
    Row {
      Button { id = "press:normal", label = tr("Normal") },
      Button { id = "press:primary", label = tr("Primary"), kind = "primary" },
      Button { id = "press:accent", label = tr("Accent"), kind = "accent" },
      Button { id = "press:off", label = tr("Disabled"), disabled = true },
    },
    Row {
      Button { id = "press:ghost", label = tr("Suggestion"), ghost = true },
      Button { id = "press:fix", label = tr("Fix"), kind = "fix" },
      Button { id = "press:plain", label = tr("Plain"), kind = "plain" },
      Button { id = "press:delete", label = tr("Delete"), tone = "bad" }, -- for what can't be taken back
    },
    Row { -- a button with only an icon needs a tip. The quiet one shows when the mouse is here
      gap = 2,
      Button { id = "press:plus", icon = "plus", tip = tr("Add") },
      Button { id = "press:undo", icon = "undo", tip = tr("Undo"), disabled = true },
      Button { id = "press:target", icon = "target", tip = tr("Point"), active = true },
      Text(tr("Icons for toolbars"), "dim"),
      Button { id = "press:close", icon = "close", tip = tr("Remove"), kind = "quiet" },
    },
    Button { id = "dialog", label = tr("Open a dialog") },
    Separator(),
    Row {
      Text(tr("Pressed {count} times", { count = m.clicks })),
      Text { tr("{done} of {total}", { done = m.clicks % 11, total = 10 }), "dim",
        align = "right" },
    },
    Progress { value = m.clicks % 11, max = 10 },
  }
end

function fields_page(m)
  return {
    Input { id = "name", value = m.name, placeholder = tr("Your name"), plain = true,
      style = "heading" },
    Input { id = "story", value = m.story, rows = 2 },
    Grid { -- as many columns as there is room for
      cols = 2, least = 200,
      FormField { label = tr("Email"), problem = not m.email:find("@.+%.") and tr("Something is missing after the @") or nil,
        Input { id = "email", value = m.email } },
      FormField { label = tr("Birthday"), note = tr("Click for a calendar, or type it"),
        DateInput { id = "birthday", value = m.birthday, max = os.date("%Y-%m-%d") } },
    },
    Row {
      Checkbox { id = "sound", label = tr("Sound"), checked = m.sound },
      Slider { id = "volume", value = m.volume, step = 5 },
      Text(m.volume .. "%", "dim"),
    },
    Checkbox { id = "task", label = tr("A task, struck through when it is done"), checked = m.task,
      done_style = true },
    Row {
      Group(tr("Size"), { Radio { id = "size", options = sizes(), selected_index = m.size } }),
      Column {
        Text(tr("Color"), "dim"),
        Select { id = "color", options = colors(), selected_index = m.color },
      },
    },
  }
end

-- The person can drag the line in the middle. The last column of a table is at the right when it holds
-- numbers, or when the rows have icons.
function lists_page(m)
  return SplitPane {
    id = "share", ratio = m.share,
    List { id = "fruit", items = fruits(), selected_index = m.fruit },
    Column {
      Table { id = "row", headers = { tr("Name"), tr("Born") }, rows = people,
        selected_index = m.row },
      Table { id = "file", headers = { tr("File"), tr("Size") }, rows = files(),
        icons = { "folder", "file", "notes" }, selected_index = m.file },
      Table { id = "bill", headers = { tr("Bill"), tr("State"), "€" }, rows = bills(),
        tones = { "good", "warning", "bad" }, tone_column = 2 },
    },
  }
end

function text_page()
  return Scroll {
    id = "styles",
    Text(tr("Heading"), "heading"),
    Text(tr("Normal text, long enough to need a second line in a window of this size.")),
    Flow {
      Text(tr("A text can have ")), Link { id = "press:link", label = tr("a link in it") },
      Text(tr(", and goes on after the link in the same line.")),
    },
    Text(tr("Dim text for hints"), "dim"),
    Text { tr("Text at the right"), align = "right" },
    Text(tr("Mono text: 0123456789"), "mono"),
    Text(tr("Error text"), "error"),
    Row { Badge(tr("New")), Badge(tr("Paid"), "good"), Badge(tr("Due soon"), "warning"), Badge(tr("Late"), "bad") },
    Row {
      Text { "+12 %", tone = "good" }, Text { "-3 %", tone = "warning" }, Text { "-20 %", tone = "bad" },
      Progress { value = 9, max = 10, tone = "warning" },
    },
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
    { kind = "skipped", text = tr("3 lines") },
    { kind = "same", number = 4, text = tr("Bread") },
    { kind = "removed", number = 5, text = tr("2 apples") },
    { kind = "added", number = 5, text = tr("6 apples") },
    { kind = "added", number = 6, text = tr("Cinnamon") },
    { kind = "same", number = 7, text = tr("Butter") },
  }
  return {
    Text(tr("What a text was and what it becomes"), "strong"),
    Scroll { id = "changes", Diff { lines = lines } },
  }
end

-- What an agent does. A line with a `depth` is below the one before it.
function steps_page(m)
  local items = {
    { stage = "done", label = tr("Read notes/recipes.txt"), detail = "2 s" },
    { stage = "working", label = tr("Make the app Recipes"), detail = "1:24" },
    { stage = "done", label = tr("Draw the list"), detail = tr("240 lines"), depth = 1 },
    { stage = "asking", label = tr("Read the folder Pictures"), depth = 1 },
    { stage = "failed", label = tr("Test the search"), detail = "8 s", depth = 1 },
    { stage = "paused", label = tr("Write the help"), depth = 1 },
    { stage = "stopped", label = tr("Look for more recipes") },
    { stage = "waiting", label = tr("Install it") },
  }
  return Steps { id = "step", items = items, selected_index = m.step }
end

function terminal_page(m)
  local lines = {
    { style = "command", text = "~ $ ls" },
    { style = "output", text = "notes  todo.txt" },
    { style = "error", text = tr("An error") },
  }
  return {
    #m.open > 0 and Tabs { id = "folder", labels = m.open, closable = true, selected_index = math.min(m.folder, #m.open) },
    Terminal { id = "line", lines = lines, prompt = "~ $", value = m.line },
  }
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

function charts_page(m)
  local load = {}
  for i = 1, 60 do load[i] = 45 + 30 * math.sin(i / 6) + 12 * math.sin(i * 1.7) end
  local income, costs = { 2100, 2300, 2250, 2600, 2400, 2900 }, { 1900, 1700, 2350, 1800, 1650, 2000 }
  local month = m.month or #income
  return {
    Grid { -- a number with its name. `least` makes fewer columns when the window is narrow
      cols = 3, least = 150,
      StatCard { label = tr("Income"), value = income[month] .. " €", note = months()[month] },
      StatCard { label = tr("Costs"), value = costs[month] .. " €", note = months()[month] },
      StatCard { label = tr("Left over"), value = income[month] - costs[month] .. " €",
        tone = income[month] < costs[month] and "bad" or "good" },
    },
    Chart { id = "month", kind = "bars", labels = months(),
      series = { { label = tr("Income"), values = income }, { label = tr("Costs"), values = costs } } },
    Text(tr("A line shows how something goes on"), "strong"),
    Chart { kind = "line", values = load, max = 100, limit = 80, h = 60, labels = { tr("1 minute ago"), tr("now") } },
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
