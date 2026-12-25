//! Tests that the library functions of the sandbox do the same as Lua's own. They run the same Lua
//! code in a sandbox and in a normal Lua state and compare the results, including the errors.

use mlua::{Function, Lua, LuaString};

use crate::lua::sandbox::Sandbox;

/// Calls every function with one combination and describes all results and errors in a text.
const TRY_EVERYTHING: &str = r#"
local text, pattern, replacement, init = ...
local results = {}
local function note(...)
  local values = { ... }
  for i = 1, select('#', ...) do values[i] = type(values[i]) .. " " .. tostring(values[i]) end
  results[#results + 1] = table.concat(values, ", ")
end
note(pcall(string.find, text, pattern, init))
note(pcall(string.find, text, pattern, init, true))
note(pcall(string.match, text, pattern, init))
note(pcall(function()
  for a, b, c in text:gmatch(pattern, init) do note(a, b, c) end
end))
note(pcall(string.gsub, text, pattern, replacement))
note(pcall(string.gsub, text, pattern, replacement, init))
note(pcall(string.gsub, text, pattern, { a = "[%1]", b = 1.5, ["1"] = false, [""] = "-", [2] = 7 }))
note(pcall(string.gsub, text, pattern, function(a, b)
  note(a, b)
  if a == "b" then return nil end
  return b or a
end))
return table.concat(results, "\n")
"#;

/// A small random number generator that always gives the same numbers.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % limit
    }

    fn join(&mut self, parts: &[&[u8]], most: usize) -> Vec<u8> {
        (0..self.below(most + 1)).flat_map(|_| parts[self.below(parts.len())].to_vec()).collect()
    }
}

#[test]
fn random_patterns_give_the_same_results_as_the_original() {
    let texts: &[&[u8]] = &[
        b"a", b"a", b"b", b"ab", b"A", b"1", b" ", b"(", b")", b".", b"-", b"%", b"]", b"\0",
        b"\xe9",
    ];
    let patterns: &[&[u8]] = &[
        b"a", b"b", b".", b"%a", b"%w", b"%s", b"%S", b"%d", b"%p", b"%z", b"%.", b"%%", b"%-",
        b"[ab]", b"[^a]", b"[%w_]", b"[a-c1]", b"[^%s%d]", b"[]]", b"[^]]", b"[a-]", b"[%]]", b"[",
        b"*", b"*", b"+", b"+", b"-", b"-", b"?", b"?", b"^", b"$", b"%", b"]", b"\0", b"\xe9",
        b"(", b"(", b"(", b")", b")", b")", b"()", b"(a)", b"(.-)", b"(%w*)", b"%b()", b"%bab",
        b"%b", b"%f[%w]", b"%f[^a]", b"%f", b"%1", b"%2", b"%0",
    ];
    let replacements: &[&[u8]] =
        &[b"x", b"<", b"%0", b"%0", b"%1", b"%1", b"%2", b"%%", b"%", b"%x", b"\0"];

    let original = Lua::new();
    let original_try: Function =
        original.load(TRY_EVERYTHING).set_name("=test").into_function().unwrap();
    let sandbox = Sandbox::new().unwrap();
    let ours: Function =
        sandbox.lua().load(TRY_EVERYTHING).set_name("=test").into_function().unwrap();

    let mut random = Random(1);
    for _ in 0..4000 {
        let text_bytes = random.join(texts, 10);
        let pattern = random.join(patterns, 6);
        let replacement = random.join(replacements, 3);
        let init = random.below(16) as i64 - 6;
        let case = format!(
            "text {:?}, pattern {:?}, replacement {:?}, init {init}",
            String::from_utf8_lossy(&text_bytes),
            String::from_utf8_lossy(&pattern),
            String::from_utf8_lossy(&replacement),
        );
        let arguments = |lua: &Lua| {
            let text = |bytes: &[u8]| lua.create_string(bytes).unwrap();
            (text(&text_bytes), text(&pattern), text(&replacement), init)
        };
        let found: LuaString = sandbox.call(&ours, arguments(sandbox.lua())).unwrap();
        let expected: LuaString = original_try.call(arguments(&original)).unwrap();
        assert!(
            found.as_bytes() == expected.as_bytes(),
            "{case}\n  got: {found:?}\n  original: {expected:?}"
        );
    }
}

/// Runs `return <expression>` in both and compares the text of all results or of the error.
fn assert_same(expression: &str) {
    let source = format!(
        "local results = table.pack(pcall(function()
           return {expression}
         end))
         for i = 1, results.n do results[i] = tostring(results[i]) end
         return table.concat(results, ', ')"
    );
    let expected: String = Lua::new().load(&source).set_name("=test").eval().unwrap();
    let found: String = Sandbox::new().unwrap().run("test", &source, ()).unwrap();
    assert_eq!(found, expected, "{expression}");
}

#[test]
fn the_examples_of_the_reference_manual_work() {
    for (expression, expected) in [
        ("(('hello world'):gsub('(%w+)', '%1 %1'))", "hello hello world world"),
        ("(('hello world'):gsub('%w+', '%0 %0', 1))", "hello hello world"),
        ("(('hello world from Lua'):gsub('(%w+)%s*(%w+)', '%2 %1'))", "world hello Lua from"),
        (
            "(('home = $HOME, user = $USER'):gsub('%$(%w+)',
                function(name) return ({ HOME = '/home/roberto', USER = 'roberto' })[name] end))",
            "home = /home/roberto, user = roberto",
        ),
        (
            "(('$name-$version.tar.gz'):gsub('%$(%w+)', { name = 'lua', version = '5.4' }))",
            "lua-5.4.tar.gz",
        ),
        (
            "(function()
               local t = {}
               for k, v in ('from=world, to=Lua'):gmatch('(%w+)=(%w+)') do t[k] = v end
               return t.from .. ' ' .. t.to
             end)()",
            "world Lua",
        ),
        ("table.concat({ ('flaaap'):match('()aa()') }, ' ')", "3 5"),
        ("('THE (quick) fox'):match('%((%a+)%)')", "quick"),
        ("('if (a(b)c) d'):match('%b()')", "(a(b)c)"),
        ("(('THE (quick) fox'):gsub('%f[%a]%a', '<%0>'))", "<T>HE (<q>uick) <f>ox"),
    ] {
        let sandbox = Sandbox::new().unwrap();
        let found: String = sandbox.run("test", &format!("return {expression}"), ()).unwrap();
        assert_eq!(found, expected, "{expression}");
        assert_same(expression);
    }
}

#[test]
fn unusual_arguments_and_mistakes_give_the_same_results_as_the_original() {
    for expression in [
        "string.find()",
        "string.find('a')",
        "string.find(nil, 'a')",
        "string.find({}, 'a')",
        "('a'):find()",
        "('a'):find('a', 'x')",
        "('a'):find('a', 1.5)",
        "('aba'):find('a', '2')",
        "('a.b'):find('.', 1, false)",
        "('a.b'):find('.', 1, 0)",
        "('a'):find('', 2)",
        "('a'):find('', 3)",
        "('a'):find('a', math.mininteger)",
        "('a'):find('a', math.maxinteger)",
        "('a'):match('^b', 5)",
        "string.match(1234, 2)",
        "('a'):gmatch(nil)",
        "('a'):gmatch('(')()",
        "('ab'):gmatch('%w', 5)()",
        "('a'):gsub('a')",
        "('a'):gsub('a', nil)",
        "('a'):gsub('a', true)",
        "('a'):gsub('a', 5)",
        "('a'):gsub('a', 0.5)",
        "('aaa'):gsub('a', 'b', -1)",
        "('aaa'):gsub('a', 'b', '2')",
        "('a'):gsub('a', 'b', {})",
        "('a'):gsub('a', function() return {} end)",
        "('a'):gsub('a', { a = true })",
        "('a'):gsub('a', '%')",
        "('a'):gsub('(a', '%1')",
        "('a'):gsub('a', function() error('oh no') end)",
        "('a'):gsub('a', function() error('oh no', 0) end)",
        "('a'):gsub('a', function() local x = nil; return x.y end)",
        "('a b'):gsub('%a', function(c) return (c:gsub('a', '%0%0')) end)",
        "('a'):rep(199):match(('a?'):rep(199))",
        "('a'):rep(200):match(('a?'):rep(200))",
        "('a'):rep(32):find(('(a)'):rep(32))",
        "('a'):rep(33):find(('(a)'):rep(33))",
        "('ab'):rep(3)",
        "('ab'):rep(3, ', ')",
        "('ab'):rep(1, ', ')",
        "('ab'):rep(0, ', ')",
        "('ab'):rep(-1)",
        "('ab'):rep('2')",
        "('ab'):rep()",
        "string.rep(5, 3)",
        "string.rep(nil, 3)",
    ] {
        assert_same(expression);
    }
}

#[test]
fn lists_change_in_the_same_way_as_with_the_original() {
    for call in [
        "insert(t, 'x')",
        "insert(t, nil)",
        "insert(t, 1, 'x')",
        "insert(t, 3, 'x')",
        "insert(t, 4, 'x')",
        "insert(t, 5, 'x')",
        "insert(t, 0, 'x')",
        "insert(t, 'one', 'x')",
        "insert(t)",
        "insert(t, 1, 'x', 'y')",
        "insert(nil, 'x')",
        "remove(t)",
        "remove(t, 1)",
        "remove(t, 3)",
        "remove(t, 4)",
        "remove(t, 5)",
        "remove(t, 0)",
        "remove({})",
        "remove({}, 0)",
        "remove({ [0] = 'zero' })",
        "remove('t')",
        "sort(t)",
        "sort(t, function(a, b) return a > b end)",
        "sort(t, function(a, b) error('oh no') end)",
        "sort('t')",
    ] {
        assert_same(&format!(
            "(function()
               local t = {{ 'b', 'c', 'a' }}
               local ok, result = pcall(function() local result = table.{call} return result end)
               return ok, result, #t, table.concat(t, ' ')
             end)()"
        ));
    }
}
