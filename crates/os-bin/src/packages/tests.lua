-- Each test gets a new window of the app. `salmos app check` runs them all.
test("an entry is added", function(app)
  app:send("new", { value = "Coffee" })
  app:send("add")
  equals(app.model.entries, { "Coffee" })
  assert(app:shows("Coffee"))
end)

test("nothing is no entry", function(app)
  app:send("add")
  equals(#app.model.entries, 0)
end)
