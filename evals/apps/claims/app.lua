-- An app for the tasks that bring something in. It knows nothing of files, and has one line for them.
app = {
  title = "Claims",
  icon = "table",
  fields = { add = { payee = "who gets the money", amount = "such as 1234.50", due = "a day such as 2026-12-31" } },
}

function init() return { claims = {} } end

function update(m, msg)
  if msg.type == "add" then
    table.insert(m.claims, { msg.payee or "", msg.amount or "", msg.due or "" })
  end
  return m
end

function view(m)
  return Window { title = "Claims", w = 460, h = 340, takes = { { id = "add", entries = true } },
    Table { id = "claims", headers = { "Payee", "Amount", "Due" }, rows = m.claims },
    Text(#m.claims .. " claims", "dim"),
  }
end
