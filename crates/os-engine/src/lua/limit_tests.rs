//! Tests that no app can freeze the OS with a library function. Without the limits, most of
//! these cases would run for hours, so a failure may also show as a test that doesn't end.

use std::time::{Duration, Instant};

use os_core::{Actor, App, Command, Message, UiNode};
use serde_json::json;

use super::app::load;
use super::hooks::LuaHooks;
use super::sandbox::Sandbox;

/// Needs billions of steps to find out that there is no `b`.
const FREEZE: &str = "('a'):rep(400):find(('.-'):rep(4) .. 'b')";
/// A few items, but `#t` is about 2^62.
const FULL_OF_HOLES: &str = "local t = {} for i = 1, 40 do t[i] = i end
    for i = 6, 62 do t[1 << i] = 1; t[(1 << i) + 1] = 1 end ";

/// Runs each source, which must end soon with this error, or with this result.
fn assert_ends_with(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        let sandbox = Sandbox::new().unwrap();
        let started = Instant::now();
        let outcome = match sandbox.run::<mlua::Value>("test", source, ()) {
            Ok(value) => value.to_string().unwrap(),
            Err(error) => error.to_string(),
        };
        assert!(outcome.contains(expected), "{source}\n  got: {outcome:.200}");
        // Far more than it needs, because other programs may keep the computer busy.
        assert!(started.elapsed() < Duration::from_secs(10), "{source}");
    }
}

#[test]
fn slow_patterns_are_stopped() {
    assert_ends_with(&[
        (&format!("return {FREEZE}"), "ran too long"),
        (&format!("while true do pcall(function() {FREEZE} end) end"), "ran too long"),
        ("for i = 1, 1e9 do ('a'):rep(400):match('.-.-b') end", "ran too long"),
        ("for _ in ('a'):rep(400):gmatch(('.-'):rep(4) .. 'b') do end", "ran too long"),
        ("return ('a'):rep(400):gsub(('.-'):rep(4) .. 'b', '')", "ran too long"),
    ]);
}

#[test]
fn slow_searches_in_long_texts_are_stopped() {
    assert_ends_with(&[
        ("return ('('):rep(1e6):gsub('%b()', '')", "ran too long"),
        ("return ('b'):rep(1e6):find('[' .. ('a'):rep(1e6) .. ']')", "ran too long"),
        ("return ('a'):rep(3e7):find(('a'):rep(1.5e7) .. 'b', 1, true)", "ran too long"),
    ]);
}

#[test]
fn replacements_can_not_run_long_or_grow_huge() {
    assert_ends_with(&[
        ("return ('a'):rep(1e6):gsub('', ('%1'):rep(1e6))", "ran too long"),
        // Used too much memory. On a very busy computer the clock is faster, and it ran too long.
        ("return ('a'):rep(1e6):gsub('.', ('x'):rep(1e6))", " too "),
        ("return ('a'):rep(1e6):gsub('.', { a = ('x'):rep(1e6) })", " too "),
        ("local function again() return ('x'):gsub('x', again) end again()", "stack overflow"),
    ]);
}

#[test]
fn lists_with_holes_are_refused() {
    let with_holes = |call: &str| format!("{FULL_OF_HOLES} return {call}");
    assert_ends_with(&[
        (&with_holes("#t > 1 << 60"), "true"),
        (&with_holes("table.insert(t, 1, 'x')"), "test:2: bad argument #1 to 'insert'"),
        (&with_holes("table.remove(t, 1)"), "test:2: bad argument #1 to 'remove'"),
        (&with_holes("table.sort(t)"), "array too big"),
        (&with_holes("table.concat(t)"), "invalid value (nil) at index 41"),
        (&with_holes("table.unpack(t)"), "too many results"),
    ]);
}

#[test]
fn slow_sorting_is_stopped() {
    assert_ends_with(&[
        // Each comparison looks at 10 MB.
        (
            "local a, b = ('x'):rep(1e7), ('x'):rep(1e7)
             local t = {} for i = 1, 1e5, 2 do t[i] = a; t[i + 1] = b end table.sort(t)",
            "ran too long",
        ),
        (
            "local t = {} for i = 1, 1000 do t[i] = i end
             table.sort(t, function() return true end)",
            "invalid order function",
        ),
    ]);
}

/// `math.ult` and `string.upper` are C functions: no Lua instruction runs until the end.
#[test]
fn library_functions_that_only_call_each_other_are_stopped() {
    assert_ends_with(&[
        ("local t = {} for i = 1, 1e6 do t[i] = i end table.sort(t, math.ult)", "ran too long"),
        ("return ('a'):rep(2e7):gsub('.', string.upper)", "ran too long"),
    ]);
}

#[test]
fn huge_requests_to_the_other_functions_end_soon() {
    assert_ends_with(&[
        ("return ('x'):rep(1e18)", "too much memory"),
        ("return ('x'):rep(1e18, 'y')", "too much memory"),
        ("return ('%99999d'):format(1)", "invalid conversion"),
        ("return #('%99.99f'):format(1e308)", "409"),
        ("return ('%.99f'):rep(1e5):format(table.unpack({}, 1, 1e5))", "number expected"),
        ("return #('%q'):format(('\\0'):rep(1e6))", "2000002"),
        ("return table.unpack({}, 1, 1e9)", "too many results"),
        ("return table.unpack({}, 1, math.maxinteger)", "too many results"),
        ("return ('x'):rep(3e7):byte(1, -1)", "string slice too long"),
        ("return utf8.codepoint(('x'):rep(3e7), 1, -1)", "string slice too long"),
        ("return utf8.len(('x'):rep(3e7))", "30000000"),
        ("return utf8.offset(('x'):rep(3e7), -3e7)", "1"),
        ("return #utf8.char(table.unpack({ 1, 2, 3 }, 1, 1e6))", "too many results"),
        ("return table.concat({ 'a', 'b', 'c' }, ('x'):rep(3e7))", "too much memory"),
        ("return table.concat({}, 'x', 1, 1e18)", "invalid value (nil) at index 1"),
        ("return #string.pack('c2000000000', 'x')", "too much memory"),
        ("return tonumber(('1'):rep(3e7))", "inf"),
        ("return ('1'):rep(3e7) + 1", "inf"),
        ("return tostring(('x'):rep(1e7)) == ('x'):rep(1e7) .. 'y'", "false"),
    ]);
}

#[test]
fn a_loop_of_slow_calls_is_stopped() {
    assert_ends_with(&[(
        "local text = ('x'):rep(1e7) while true do text:upper() text:upper() text:upper() end",
        "ran too long",
    )]);
}

fn message(msg_type: &str) -> Message {
    Message::new(Actor::Human, "w", msg_type, json!({}))
}

fn assert_ran_too_long(outcome: &impl std::fmt::Debug) {
    assert!(format!("{outcome:?}").contains("ran too long"), "{outcome:?}");
}

#[test]
fn an_app_with_a_slow_pattern_does_not_load() {
    let source = format!(
        "app = {{}} function update() end
         function view() {FREEZE} return Window('T', {{}}) end"
    );
    assert_ran_too_long(&load("slow", &source).map(|_| ()).unwrap_err());
}

#[test]
fn a_running_app_survives_slow_patterns() {
    let source = format!(
        "app = {{}}
         function init() return {{ slow = false }} end
         function update(m, msg)
           if msg.type == 'freeze' then {FREEZE} end
           m.slow = msg.type == 'slow'
         end
         function view(m)
           if m.slow then {FREEZE} end
           return Window('T', {{}})
         end"
    );
    let mut app = load("app", &source).unwrap();
    let good_view = app.view();

    let commands = app.update(message("freeze"));
    assert!(matches!(&commands[..], [Command::ReportError { .. }]));
    assert_ran_too_long(&commands);
    assert_eq!(app.view(), good_view);

    let patch = format!("function view(m) pcall(function() {FREEZE} end) end");
    assert_ran_too_long(&app.apply_lua_patch(&patch).unwrap_err());
    assert_eq!(app.view(), good_view);

    app.update(message("slow"));
    assert_ran_too_long(&app.view());
    app.update(message("fast"));
    assert_eq!(app.view(), good_view);
}

#[test]
fn hooks_of_a_rust_app_survive_slow_patterns() {
    let window: UiNode =
        serde_json::from_value(json!({ "type": "window", "title": "T", "children": [] })).unwrap();
    let mut hooks = LuaHooks::new();
    let bad = format!("function view(m, default) {FREEZE} return default end");
    assert_ran_too_long(&hooks.apply(&bad, &json!({}), &window).unwrap_err());
    assert_eq!(hooks.view(&json!({}), window.clone()), window);

    let slow_update = format!("function update(m, msg) {FREEZE} end");
    hooks.apply(&slow_update, &json!({}), &window).unwrap();
    assert_ran_too_long(&hooks.update(&json!({}), &message("any")));
}
