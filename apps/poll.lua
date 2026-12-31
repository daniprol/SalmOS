-- Poll: a question with a few answers. In the talk of a workspace, everybody votes in its card.

app = {
  id = "poll",
  title = "Poll",
  icon = "todo",
  capabilities = {},
  messages = { "new_poll", "add_answer" }, -- for agents
  fields = {
    new_poll = { question = "what people should answer. It takes the place of the poll that is there, with its votes",
      answers = "a list of texts, one for each answer" },
    add_answer = { value = "one more answer" },
  },
  views = { "Card" }, -- what the talk of a workspace shows. People read tr("Card")
}

function init()
  return {
    question = "",
    answers = {}, -- each one is { text = "Pizza", votes = { "human", "remote:Marta" } }
    draft = "",   -- the answer that somebody is typing
  }
end

function update(m, msg)
  if msg.type == "question" then
    m.question = msg.value
  elseif msg.type == "answer" then
    m.draft = msg.value
    if msg.submit and add_answer(m, m.draft) then m.draft = "" end
  elseif msg.type == "add_answer" then
    add_answer(m, msg.value)
  elseif msg.type == "new_poll" then
    m.question, m.answers = msg.question or "", {}
    for _, text in ipairs(msg.answers or {}) do add_answer(m, text) end
  elseif msg.type == "remove" then
    table.remove(m.answers, tonumber(msg.arg))
  elseif msg.type == "vote" then
    vote(m.answers[tonumber(msg.arg)], msg.actor)
  end
  return m
end

function add_answer(m, text)
  if type(text) ~= "string" or not text:find("%S") then return false end
  table.insert(m.answers, { text = text, votes = {} })
  return true
end

-- A second click takes the vote back.
function vote(answer, who)
  if not answer then return end
  for i, voter in ipairs(answer.votes) do
    if voter == who then return table.remove(answer.votes, i) end
  end
  table.insert(answer.votes, who)
end

function view(m, name)
  local is_card = name == "Card"
  local most = 1
  for _, answer in ipairs(m.answers) do most = math.max(most, #answer.votes) end
  local rows = {}
  for i, answer in ipairs(m.answers) do
    rows[i] = Row {
      Button { id = "vote:" .. i, label = answer.text },
      Progress { #answer.votes, most },
      Text { tostring(#answer.votes), style = "dim", align = "right" },
      not is_card and Button { id = "remove:" .. i, icon = "close", tip = tr("Remove"), kind = "quiet" },
    }
  end
  return Window(tr("Poll"), {
    w = 400, h = 360,
    Input { id = "question", value = m.question, placeholder = tr("What do you want to know?") },
    #rows > 0 and Column { gap = 6, rows },
    Input { id = "answer", value = m.draft, placeholder = tr("Add an answer"), own = true },
  })
end
