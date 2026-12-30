//! What `tests.lua` can do, tried with an app that only remembers the last message.

use super::{assert_starts, checked, small};

/// What is wrong with this test of an app that does nothing but remember.
#[track_caller]
fn failure(test: &str) -> String {
    let code = "function init() return { list = { 'a', 'b' }, on = false } end
        function update(m, msg)
          if msg.type == 'shell' then return m, { cmd.shell('date') } end
          if msg.type == 'ask' then return m, { cmd.ask('Where?') } end
          if msg.type == 'issues' then return m, { cmd.use_service('github.list_issues') } end
          if msg.type == 'merge' then return m, { cmd.use_service('github.merge_pull_request') } end
          if msg.type == 'made_up' then return m, { cmd.use_service('github.make_up') } end
          if msg.type == 'fail' then return m, { cmd.error('no luck') } end
          if msg.type == 'tick' then m.ticks = (m.ticks or 0) + 1 end
          if msg.type == 'timer' or msg.type == 'tick' then
            return m, { cmd.schedule(1000, 'tick') }
          end
          m.last = msg
        end
        function view(m)
          return Window('Small', {
            Button { id = 'off', label = 'Off', disabled = true }, Checkbox('on', 'On'),
            List { id = 'list', items = m.list }, Button('remove:2', 'Remove'), Input('text', 'old'),
          })
        end";
    let head = "capabilities = { 'shell', 'ask_agent' }, services = { 'github.list_issues' },
        messages = { 'shell', 'ask', 'issues', 'merge', 'made_up', 'fail', 'timer', 'agent_done' }";
    let head = head.replace('\n', " ");
    let files = small(&head, code, &format!("test('it', function(app)\n{test}\nend)"));
    checked(&files).problems.join("\n")
}

#[test]
fn timers_go_off_when_a_test_waits() {
    assert_eq!(
        failure(
            "local start = os.time()
             app:send('timer') app:wait(999) equals(app.model.ticks, nil)
             app:wait(1) equals(app.model.ticks, 1)
             app:wait(60000) equals(app.model.ticks, 61)
             equals(os.time() - start, 61)"
        ),
        ""
    );
}

#[test]
fn a_test_uses_widgets_as_a_person_does() {
    assert_eq!(
        failure(
            "app:send('on') equals(app.model.last, { type = 'on', actor = 'human', checked = true })
             app:send('list', { index = 2, open = true }) equals(app.model.last.index, 2)
             app:send('remove:2') equals(app.model.last.arg, '2')
             app:send('remove', { arg = '2' }) equals(app.model.last.arg, '2')
             app:send('text', { submit = true }) equals(app.model.last.value, 'old')
             app:send('text', { value = 5 }) equals(app.model.last.value, '5')"
        ),
        ""
    );
    for (test, expected) in [
        (
            "app:send('ad')",
            "tests.lua:2: no widget is called `ad` now. The view has `off`, `on`, `list`",
        ),
        ("app:send('remove:3')", "tests.lua:2: no widget is called `remove:3`"),
        ("app:send('off')", "tests.lua:2: nobody can press `off`"),
        ("app:send('list', { index = 3 })", "tests.lua:2: `list` has 2 entries"),
        ("app:send('list')", "tests.lua:2: `list` has 2 entries"),
    ] {
        assert_starts(&failure(test), &format!("test \"it\": {expected}"));
    }
}

#[test]
fn a_test_uses_a_feed_as_a_person_does() {
    let code = "function init() return {} end
        function update(m, msg) m.last = msg end
        function view()
          return Window('Small', { Feed { id = 'letters:inbox', first = 11, total = 50, rows = {
            { title = 'Anna', hint = 'Archive' }, { title = 'Bo' } } } })
        end";
    let problem_of = |test: &str| {
        let files = small("", code, &format!("test('it', function(app)\n{test}\nend)"));
        checked(&files).problems.join("\n")
    };
    let works = "assert(app:shows('Archive'))
        app:send('letters:inbox', { index = 12 }) equals(app.model.last.index, 12)
        app:send('letters:inbox', { index = 50, open = true }) equals(app.model.last.open, true)
        app:send('letters:inbox', { index = 12, mark = true }) equals(app.model.last.mark, true)
        app:send('letters:inbox', { index = 11, accept = true }) equals(app.model.last.accept, true)
        app:send('letters:inbox', { key = 'e' }) equals(app.model.last.key, 'e')
        app:send('letters:inbox', { first = 1, count = 10 }) equals(app.model.last.first, 1)
        equals(app.model.last.arg, 'inbox')";
    assert_eq!(problem_of(works), "");
    for (payload, expected) in [
        ("{ index = 51 }", "`letters:inbox` has 50 entries"),
        ("{ index = 12, accept = true }", "nobody can accept a hint in `letters:inbox`"),
    ] {
        let problem = problem_of(&format!("app:send('letters:inbox', {payload})"));
        assert_starts(&problem, &format!("test \"it\": tests.lua:2: {expected}"));
    }
}

#[test]
fn answers_are_prepared() {
    assert_eq!(
        failure(
            "app:answer_shell('date', 'Friday') app:send('shell')
             equals(app.model.last.stdout, 'Friday') equals(app.model.last.code, 0)
             app:answer_shell('date', { stderr = 'no', code = 1 }) app:send('shell')
             equals(app.model.last.stderr, 'no') equals(app.model.last.stdout, '')
             app:answer_agent('Rome') app:send('ask') equals(app.model.last.reply, 'Rome')
             app:send('ask') assert(app.error:find('answer_agent'))
             equals(app.model.last.cmd, 'ask_agent')"
        ),
        ""
    );
    let problem = failure("app:send('shell')");
    assert_starts(&problem, "test \"it\": the app shows an error: run_shell: ");
    assert!(problem.contains("`date`") && problem.contains("app:answer_shell"), "{problem}");
}

#[test]
fn services_answer_only_what_a_test_prepares() {
    assert_eq!(
        failure(
            "app:answer_service('github.list_issues', { issues = { 'a' } }) app:send('issues')
             equals(app.model.last.answer.issues, { 'a' })
             equals(app.model.last.type, 'service_answered')"
        ),
        ""
    );
    for (message, expected) in [
        ("issues", "app:answer_service"),
        ("merge", "needs `github.merge_pull_request` in `app.services`"),
        ("made_up", "there is no tool `github.make_up`"),
    ] {
        let problem = failure(&format!("app:send('{message}')"));
        assert!(problem.contains(expected), "{problem}");
    }
}

#[test]
fn an_error_of_the_app_fails_a_test_that_does_not_read_it() {
    assert_eq!(failure("app:send('fail') equals(app.error, 'no luck') app:send('on')"), "");
    for test in ["app:send('fail')", "app:send('fail') app:send('on')"] {
        assert!(failure(test).contains("the app shows an error: no luck"), "{test}");
    }
}

#[test]
fn failures_say_what_was_there_instead() {
    let problem = failure("assert(#app.model.list == 3)");
    assert_eq!(
        problem,
        "test \"it\": tests.lua:2: this is not true\n  assert(#app.model.list == 3)\n\
         The model then: {\"list\":[\"a\",\"b\"],\"on\":false}\n\
         The view then:\nwindow Small\nbutton `off` Off (disabled)\ncheckbox `on` On\n\
         list `list` a | b\nbutton `remove:2` Remove\ninput `text` old"
    );
    for (test, expected) in [
        ("assert(false, 'no Rome')", "tests.lua:2: no Rome"),
        ("equals(#app.model.list, 3)", "tests.lua:2: it is 2, and not 3"),
        (
            "equals(app.model, { list = { 'a', 'c' }, on = false })",
            "tests.lua:2: at `.list[2]`: it is \"b\", and not \"c\"",
        ),
        ("equals(app.model.nothing, 'x')", "tests.lua:2: it is nil, and not \"x\""),
        ("local x = app.model.a.b", "tests.lua:2: attempt to index a nil value (field 'a')"),
        ("app:press('on')", "tests.lua:2: attempt to call a nil value (method 'press')"),
    ] {
        assert_starts(&failure(test), &format!("test \"it\": {expected}"));
    }
}

/// They are not in the sandbox, so its limit doesn't count them.
#[test]
fn prepared_answers_are_not_endless() {
    for answer in ["app:answer_agent(big)", "app:answer_shell('date', big)"] {
        let problem =
            failure(&format!("local big = ('x'):rep(600000) {answer} app:answer_agent(big)"));
        assert_starts(&problem, "test \"it\": tests.lua:2: the prepared answers");
    }
}

#[test]
fn what_is_outside_of_the_model_is_gone_when_the_window_opens_again() {
    let code = "local names = {}
        function init() return {} end
        function update(m, msg) table.insert(names, 'Rome') return m end
        function view(m) return Window('Small', { Text(#names .. ' names'), Button('add', 'Add') }) end";
    let tests = "test('a', function(app)
          app:send('add') assert(app:shows('1 names'))
          app:reopen() assert(app:shows('0 names')) app:send('add')
        end)
        test('b', function(app) assert(app:shows('0 names')) end)";
    assert_eq!(checked(&small("", code, tests)).problems, [""; 0]);
}

#[test]
fn a_wrong_date_is_a_mistake_of_whoever_asked() {
    let problem = failure("local t = os.time({ day = 1 })");
    assert_starts(&problem, "test \"it\": tests.lua:2: field 'year' missing");
}

#[test]
fn a_test_can_look_at_a_part_of_the_app() {
    let code = "function init() return { city = '', count = 0 } end
        function update(m, msg)
          if msg.type == 'part' then m.city = msg.show end
          if msg.type == 'more' then m.count = m.count + 1 end
          return m
        end
        function view(m, name)
          if name ~= 'city' then return Window('All', { Text('All cities'), Button('more', 'More') }) end
          return Window('City', { Text(m.city .. ' ' .. m.count), Button('more', 'More') })
        end";
    let head = "parts = { city = 'the name of a city' }";
    let test = "test('it', function(app)
        app:show_part('city', 'Rome') app:send('more') app:show_part('city', 'Oslo')
        assert(app:shows('Oslo 1') and not app:shows('All cities'), app:tree())
        app:reopen() assert(app:shows('All cities'))
        app:show_part('town', '')
      end)";
    let problems = checked(&small(head, code, test)).problems;
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("`app.parts` has no `town`"), "{problems:?}");
}

#[test]
fn an_app_hears_that_its_window_opened() {
    let code = "function init() return { times = 0 } end
        function update(m, msg) if msg.type == 'opened' then m.times = m.times + 1 end end
        function view(m) return Window('Small', { Text('Hi') }) end";
    let head = "messages = { 'opened' }, remember = { 'times' }";
    let test = "test('it', function(app)
        equals(app.model.times, 1) app:reopen() equals(app.model.times, 2)
      end)";
    assert_eq!(checked(&small(head, code, test)).problems.join("\n"), "");
}
