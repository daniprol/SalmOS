//! Checks small apps the way a build does, and reads what the report says about them.

mod in_lua;

use std::sync::Arc;

use os_core::{FitCheck, UiNode};
use serde_json::json;

use super::*;
use crate::wasm::tests::counter;

/// A list of trips that is kept in a file, with a second screen.
const TRIPS: &str = r#"
app = {
  title = "Trips", icon = "globe",
  capabilities = { "fs_read", "fs_write" },
  messages = { "files_changed" },
}
function init() return { trips = {}, name = "" } end
function update(m, msg)
  if msg.type == "files_changed" then return m, { cmd.list_dir(".") }
  elseif msg.type == "dir_listed" then
    for _, entry in ipairs(msg.entries) do
      if entry.name == "trips.txt" then return m, { cmd.read_file("trips.txt") } end
    end
  elseif msg.type == "file_read" then
    m.trips = {}
    for line in msg.content:gmatch("[^\n]+") do table.insert(m.trips, { name = line }) end
  elseif msg.type == "name" then m.name = msg.value
  elseif msg.type == "add" and m.name ~= "" then
    table.insert(m.trips, { name = m.name })
    m.name = ""
    return m, { cmd.write_file("trips.txt", text_of(m)) }
  elseif msg.type == "trips" then m.open = msg.index
  elseif msg.type == "back" then m.open = nil
  end
  return m
end
function view(m)
  if m.open then return trip_view(m, m.trips[m.open]) end
  local names = {}
  for i, trip in ipairs(m.trips) do names[i] = trip.name end
  return Window("Trips", {
    Input { id = "name", value = m.name }, Button { id = "add", label = "Add" },
    List { id = "trips", items = names },
  })
end
"#;
const VIEWS: &str = r#"
local function title(trip) return "Trip to " .. trip.name end
function trip_view(m, trip)
  return Window(title(trip), { Button("back", "Back"), Text(trip.name, "heading") })
end
function text_of(m)
  local lines = {}
  for i, trip in ipairs(m.trips) do lines[i] = trip.name .. "\n" end
  return table.concat(lines)
end -- the end"#;
const TESTS: &str = r#"
test("adds a trip", function(app)
  app:send("name", { value = "Rome" })
  app:send("add")
  assert(app.model.trips[2].name == "Rome")
  assert(app:shows("Rome"), "the list has no Rome")
  equals(app:file("trips.txt"), "Oslo\nRome\n")
  equals(app:file("nothing.txt"), nil)
  app:send("name", { value = "Paris" })
  app:reopen()
  equals(app.model, { trips = { { name = "Oslo" }, { name = "Rome" } }, name = "" })
end)
test("starts again", function(app)
  equals(app.model.trips, { { name = "Oslo" } })
  app:send("trips", { index = 1 })
  assert(app:shows("Trip to Oslo"))
  print(app.model.open, app.model.trips)
end)
"#;

fn trips(changes: &[(&str, &str)]) -> Files {
    let all = [
        ("main.lua", TRIPS),
        ("views.lua", VIEWS),
        ("tests.lua", TESTS),
        ("samples/trips.txt", "Oslo\n"),
    ];
    let all = all.iter().chain(changes);
    all.map(|(path, text)| (path.to_string(), text.to_string())).collect()
}

/// An app with one file, whose functions are in `code`, and with these tests.
fn small(head: &str, code: &str, tests: &str) -> Files {
    let main = format!("app = {{ title = 'Small', {head} }}\n{code}");
    [("main.lua".into(), main), ("tests.lua".into(), tests.into())].into()
}

fn checked(files: &Files) -> Report {
    let folder = tempfile::tempdir().unwrap();
    let room = folder.path().join("room");
    let report = check_app("trips", files, &room, None);
    assert!(!room.exists(), "the folder stays");
    report
}

/// The only problem of these files.
#[track_caller]
fn problem(files: &Files) -> String {
    let problems = checked(files).problems;
    assert_eq!(problems.len(), 1, "{problems:#?}");
    problems[0].clone()
}

#[track_caller]
fn assert_starts(text: &str, expected: &str) {
    assert!(text.starts_with(expected), "{text}\n  expected: {expected}");
}

#[test]
fn an_app_with_several_files_passes() {
    let report = checked(&trips(&[]));
    assert_eq!((report.passed, report.problems), (2, Vec::new()));
    assert_eq!(report.printed, [r#"starts again: 1 [{"name":"Oslo"}]"#]);
    let about = report.about.unwrap();
    assert_eq!((about.title.as_str(), about.icon), ("Trips", IconName::Globe));
    assert_eq!(about.may.capabilities, [Capability::FsRead, Capability::FsWrite]);
    assert!(shown::shows(&about.view, "Oslo"), "the samples are there");
}

#[test]
fn a_program_is_tested_like_an_app_in_lua() {
    let read = json!([{ "cmd": "read_file", "path": "a.txt" }]);
    let program = |may| counter(may, json!([]));
    let test = "test('adds', function(app)
          app:send('add:1')
          equals(app.model.count, 1)
          app:reopen()
          equals(app.model.count, 1)
          app:send('reset')
          assert(app:shows('Add'))
        end)
        test('starts again', function(app) equals(app.model.count, 0) end)";
    let files =
        Files::from([("tests.lua".into(), test.into()), ("samples/a.txt".into(), "a".into())]);
    let folder = tempfile::tempdir().unwrap();
    let run = |program: &[u8]| check_program("counter", program, &files, folder.path(), None);
    let report = run(&program(json!(["fs_read"])));
    assert_eq!((report.passed, report.problems), (2, Vec::new()));
    assert_eq!(report.about.unwrap().may.capabilities, [Capability::FsRead]);

    let problems = run(&counter(json!([]), read)).problems.join("\n");
    assert!(problems.contains("needs the `fs_read` capability"), "{problems}");
    assert!(run(b"no program").problems.join("").contains("the program of this app"));
}

#[test]
fn the_walk_finds_nothing_wrong_with_the_bundled_apps() {
    let apps = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/");
    // The showcase shows how suggestions look, so it is not here.
    for app in ["todo", "calculator", "notes"] {
        let main = fs::read_to_string(format!("{apps}{app}.lua")).unwrap();
        let tests = "test('opens', function(app) assert(app:tree() ~= '') end)";
        let files = [("main.lua".into(), main), ("tests.lua".into(), tests.into())].into();
        let report = checked(&files);
        assert_eq!((report.passed, report.problems), (1, Vec::new()), "{app}");
    }
}

#[test]
fn mistakes_have_the_file_and_line_of_their_part() {
    let problem_in_views = |code: &str| problem(&trips(&[("views.lua", code)]));
    assert_starts(&problem_in_views("function text_of(m)\n  if m then\nend"), "views.lua:3: 'end'");
    assert_starts(
        &problem_in_views("\nlocal x = nil + 1"),
        "When the app opens: views.lua:2: attempt to perform arithmetic",
    );
    let missing = trips(&[("main.lua", "app = {}\nfunction view() end")]);
    assert_starts(&problem(&missing), "When the app opens: the app has no function `update`");
}

#[test]
fn a_crash_behind_the_second_screen_is_found() {
    let views = VIEWS.replace(
        "Text(trip.name, \"heading\")",
        "Button(\"map\", \"Map\"), m.map and Text(trip.place.name)",
    );
    let main =
        TRIPS.replace("  return m\nend", "  if msg.type == 'map' then m.map = true end\nend");
    let problems = checked(&trips(&[("views.lua", &views), ("main.lua", &main)])).problems;
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert_starts(&problems[0], "Pressing `map` after ");
    assert!(problems[0].contains("views.lua:4: attempt to index a nil value (field 'place')"));
}

#[test]
fn what_the_app_may_not_do_is_a_problem() {
    let code = "function update(m, msg)
          if msg.type == 'save' then return m, { cmd.write_file('a', 'b') } end
        end
        function view(m) return Window('Small', { Button('save', 'Save') }) end";
    let test = "test('nothing', function(app) end)";
    let problem = problem(&small("", code, test));
    let expected = "Pressing `save` in the first view: write_file: not allowed: `trips` needs the \
                    `fs_write` capability";
    assert_starts(&problem, expected);

    let report = checked(&small("capabilities = { 'desktop' }", code, test));
    assert_starts(&report.problems[0], "the capability `desktop` is not possible");
    assert!(report.about.is_some());
}

#[test]
fn a_file_that_is_missing_the_first_time_is_a_problem() {
    let main = TRIPS.replace("{ cmd.list_dir(\".\") }", "{ cmd.read_file(\"trips.txt\") }");
    let problem = problem(&trips(&[("main.lua", &main)]));
    let expected = "When the app opens and there are no files yet: read_file: file error: \
                    `trips.txt` does not exist";
    assert_starts(&problem, expected);
}

#[test]
fn every_widget_is_also_used_without_the_samples() {
    let main = TRIPS.replace("m.name ~= \"\" then", "m.name ~= m.trips[1].name then");
    let problems = checked(&trips(&[("main.lua", &main)])).problems;
    assert_eq!(problems.len(), 1, "{problems:#?}");
    let expected = "Pressing `add` in the first view, without any files: main.lua:18: attempt to";
    assert_starts(&problems[0], expected);
}

#[test]
fn an_app_without_tests_is_not_finished() {
    let mut files = trips(&[]);
    files.remove("tests.lua");
    assert_starts(&problem(&files), "there are no tests. Write some in `tests.lua`");
    assert_starts(&problem(&trips(&[("tests.lua", "")])), "`tests.lua` has no test");
}

#[test]
fn what_the_app_remembers_is_there_in_a_new_window() {
    let code = "function init() return { trips = {}, open = false } end
        function update(m) table.insert(m.trips, 'Rome'); m.open = true; return m end
        function view(m) return Window('Small', { Text(#m.trips .. ' trips'), Button('go', 'Go') }) end";
    let tests = "test('remembers', function(app)
          assert(app:shows('1 trips'), 'the practice data are missing')
          app:send('go')
          app:reopen()
          equals(app.model, { trips = { 'Oslo', 'Rome' }, open = false })
        end)
        test('the next test starts again', function(app) equals(#app.model.trips, 1) end)";
    let mut files = small("remember = { 'trips' }", code, tests);
    files.insert("samples/remembered.json".into(), r#"{ "trips": ["Oslo"], "open": true }"#.into());
    let report = checked(&files);
    assert_eq!((report.passed, report.problems), (2, Vec::new()));

    files.insert("samples/remembered.json".into(), "{".into());
    assert!(checked(&files).problems[0].contains("samples/remembered.json: EOF"));
    let expected =
        "When the app opens: `app.remember` has `places`, and `init` returns no such field";
    assert_eq!(problem(&small("remember = { 'places' }", code, tests)), expected);
}

#[test]
fn a_button_that_looks_like_a_suggestion_is_a_problem() {
    let view = "function update(m) end
        function view(m) return Window('Small', { Button { id = 'go', label = 'Go', kind = 'ghost' } }) end";
    let files = small("", view, "test('nothing', function(app) end)");
    assert!(problem(&files).contains("the button `go` looks like a suggestion of the agent"));
}

#[test]
fn buttons_that_stand_for_tabs_are_a_problem() {
    let view = "function init() return { page = 'trips' } end
        function update(m, msg) if msg.type == 'page' then m.page = msg.arg end return m end
        function view(m)
          local bar = {}
          for _, name in ipairs { 'trips', 'costs' } do
            table.insert(bar, Button { id = 'page:' .. name, label = name, active = m.page == name })
          end
          return Window('Small', { Row(bar), Text((1 / 3) .. ' nights') })
        end";
    let report = checked(&small("", view, "test('nothing', function(app) end)"));
    let expected = [
        "When the app opens: the text \"0.33333333333333 nights\" shows `0.33333333333333`. Round it",
        "Pressing `page:costs` in the first view: one of the buttons `page:trips`, `page:costs` is always",
    ];
    assert_eq!(report.problems.len(), 2, "{:?}", report.problems);
    report.problems.iter().zip(expected).for_each(|(it, expected)| assert_starts(it, expected));
}

#[test]
fn what_never_ends_is_stopped() {
    let view = "function view(m) return Window('Small', { Button('go', 'Go') }) end";
    let nothing = "test('nothing', function(app) end)";
    let endless = small("", &format!("function update(m) while true do end end\n{view}"), nothing);
    let expected = "Pressing `go` in the first view: main.lua:2: stopped because it ran too long";
    assert_starts(&problem(&endless), expected);

    let code = format!("function update(m) return m, {{ cmd.send('go') }} end\n{view}");
    let expected = "Pressing `go` in the first view: stopped after 100 messages";
    assert_starts(&problem(&small("", &code, nothing)), expected);

    let quiet = format!("function update(m) end\n{view}");
    let test = "test('endless', function(app) while true do end end)";
    let expected = "test \"endless\": tests.lua:1: stopped because it ran too long";
    assert_starts(&problem(&small("", &quiet, test)), expected);
    let test = "test('endless', function(app) while true do app:send('go') end end)";
    let expected = "test \"endless\": tests.lua:1: this takes too long";
    assert_starts(&problem(&small("", &quiet, test)), expected);
}

#[test]
fn what_is_cut_off_is_told_once() {
    let fits: FitCheck = Arc::new(|view: &UiNode| {
        let is_cut = view.find("back").is_some();
        is_cut.then(|| "the button \"Back\" is cut off".to_string()).into_iter().collect()
    });
    let folder = tempfile::tempdir().unwrap();
    let report = check_app("trips", &trips(&[]), folder.path(), Some(&fits));
    assert_eq!(report.passed, 2);
    let expected = "Choosing item 1 of `trips` in the first view: the button \"Back\" is cut off";
    assert_eq!(report.problems, [expected]);
}

#[test]
fn a_report_is_not_endless() {
    let rows = "function update(m, msg) error('no ' .. msg.type) end
        function view(m)
          local rows = {}
          for i = 1, 20 do rows[i] = Button('b' .. i, 'x') end
          return Window('Small', rows)
        end";
    let problems = checked(&small("", rows, "test('x', function(app) app:wait(1) end)")).problems;
    assert_eq!(problems.len(), MAX_CRASHES, "{problems:#?}");
}

#[test]
fn a_test_prepares_what_a_website_gives() {
    let head = "capabilities = {}, sites = { 'a.example' }, folders = { 'Trips' }";
    let code = "function init() return { degrees = 0 } end
        function update(m, msg)
          if msg.type == 'load' then return m, { cmd.fetch('https://a.example/today') } end
          if msg.type == 'fetched' then m.degrees = msg.data.degrees end
          return m
        end
        function view(m) return Window('Small', { Button('load', 'Load'), Text(m.degrees) }) end";
    let test = "test('loads', function(app)
          app:answer_fetch('https://a.example/today', { degrees = 21 })
          app:send('load')
          assert(app:shows('21'))
        end)";
    let report = checked(&small(head, code, test));
    assert_eq!((report.passed, report.problems), (1, Vec::new()));
    let may = report.about.unwrap().may;
    assert_eq!(may.words(), ["folder:Trips", "site:a.example"]);

    let elsewhere = code.replace("//a.example", "//b.example");
    let report = checked(&small(head, &elsewhere, "test('x', function(app) app:send('load') end)"));
    assert!(report.problems.iter().any(|it| it.contains("only over https")), "{report:?}");
}

#[test]
fn a_test_can_add_websites_that_move() {
    let head = "capabilities = {}, sites = { '*' }";
    let code = "function init() return { text = '' } end
        function update(m, msg)
          if msg.type == 'load' then return m, { cmd.fetch('https://old.example/') } end
          if msg.moved then return m, { cmd.fetch(msg.moved) } end
          m.text = msg.text or ''
          return m
        end
        function view(m) return Window('Small', { Button('load', 'Load'), Text(m.text) }) end";
    let test = "test('follows', function(app)
          app:answer_moved('https://old.example/', 'https://new.example/')
          app:answer_fetch('https://new.example/', 'news')
          app:send('load')
          assert(app:shows('news'))
        end)";
    let report = checked(&small(head, code, test));
    assert_eq!((report.passed, report.problems), (1, Vec::new()));
}

#[test]
fn a_test_sees_what_opens_in_another_app() {
    let code = "function update(m, msg)
        if msg.type == 'go' then return m, { cmd.open('a.txt', 3) } end
        if msg.type == 'away' then return m, { cmd.open('b.txt') } end
        end
        function view(m) return Window('Opener', { Button('go', 'Go'), Button('away', 'Away') }) end";
    let test = "test('opens', function(app)
        equals(app.opened, nil)
        app:send('go')
        equals(app.opened, { path = 'a.txt', line = 3 })
        app:send('away')
        equals(app.opened, { path = 'b.txt' })
        assert(app.error:find('b.txt is not there'), app.error)
    end)";
    let mut files = small("capabilities = { 'fs_read' }", code, test);
    files.insert("samples/a.txt".into(), "one\ntwo\nthree\n".into());
    let report = checked(&files);
    assert_eq!((report.passed, report.problems), (1, vec![]));
}
