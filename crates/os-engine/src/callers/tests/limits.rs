//! What a caller can't do, and how the person ends it.

use super::*;

#[test]
fn it_reaches_only_its_window() {
    let (mut desk, _line) = desk();
    desk.let_in(1);
    let patch = |window_id: &str, new_window| ToolCall::PatchWindow {
        window_id: window_id.into(),
        lua: "x = 1".into(),
        new_window,
        old: String::new(),
    };
    let refused = [
        look("one"),
        look("letters"),
        send("one", "add", json!({})),
        send("desktop", "os.open", json!({ "app": "two" })),
        send("desktop", "os.setting", json!({ "key": "outside", "value": true })),
        send("pad", "os.close", json!({})),
        send("pad", "os.permit", json!({ "arg": "1" })),
        patch("one", false),
        patch("fresh", true),
        ToolCall::RunCommand { command: "ls".into(), network: false },
    ];
    for call in refused {
        let result = desk.result_of(1, call.clone());
        assert!(!result.ok, "{call:?} gave {result:?}");
    }
    assert_eq!(desk.question(), None, "none of it bothers the person");
    assert!(desk.result_of(1, patch("pad", false)).ok);
}

#[test]
fn all_windows_are_those_that_reach_no_further() {
    let (mut desk, _line) = desk();
    desk.open("weak");
    desk.call(1, look(""));
    desk.answer("os.permit", json!({ "always": true }));
    let mine = desk.result_of(1, look("")).output;
    let ids: Vec<&str> =
        mine["windows"].as_array().unwrap().iter().map(|it| it["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["pad", "weak"], "`one` can use a shell, and `letters` is private");
    assert!(!desk.result_of(1, send("one", "add", json!({}))).ok);

    let more = json!({ "app": "pad", "message": { "type": "body", "value": "x" } });
    let opened = desk.result_of(1, send("desktop", "os.open", more));
    assert!(opened.ok, "{opened:?}");
    let opened = opened.output["opened"].as_str().unwrap().to_string();
    assert_eq!(desk.model(&opened)["body"], "", "no first message");
}

#[test]
fn what_changes_files_asks_with_its_name() {
    let (mut desk, _line) = desk();
    desk.write("a.txt", "mine");
    desk.let_in(1);
    let call = desk.call(1, send("pad", "trash", json!({})));
    let question = desk.os.desktop().questions.remove(0);
    let UiNode::Permission { action, trust, lasting, .. } = question else { panic!() };
    assert!(action.contains("Toy 1"), "{action}");
    assert_eq!((trust.as_str(), lasting.as_str()), ("", ""), "there is no yes for later");
    assert_eq!(desk.read("a.txt").as_deref(), Some("mine"));
    desk.answer("os.deny", json!({}));
    assert!(call.lock().unwrap().take().is_some());
    assert_eq!(desk.read("a.txt").as_deref(), Some("mine"));
}

#[test]
fn a_yes_can_last_for_one_file_until_the_visit_ends() {
    const SAVES: &str = r#"
app = { title = "Saver", capabilities = { "fs_write" } }
function init() return { body = "" } end
function update(m, msg)
  if msg.type == "body" then
    m.body = msg.value
    return m, { cmd.write_file(msg.path, msg.value) }
  end
  return m
end
function view(m) return Window("Saver", { Input { id = "body", value = m.body } }) end"#;
    let (mut desk, _line) = desk();
    desk.os.open_app_from_source(Actor::Human, "saver", SAVES).unwrap();
    desk.write("a.txt", "mine");
    let save =
        |path: &str, value: &str| send("saver", "body", json!({ "path": path, "value": value }));
    desk.call(1, look("saver"));
    desk.answer("os.permit", json!({}));
    desk.call(1, save("a.txt", "1"));
    desk.answer("os.permit", json!({ "always": true }));
    // Whatever it reads in between: the person knew that it can.
    for text in ["2", "3"] {
        assert!(desk.result_of(1, look("saver")).ok);
        assert!(desk.result_of(1, save("a.txt", text)).ok);
        assert_eq!(desk.read("a.txt").as_deref(), Some(text));
    }
    desk.result_of(1, ToolCall::Reply { text: "Done.".into() });
    assert!(is_waiting(&desk.call(1, save("a.txt", "4"))), "the next visit asks again");
    desk.answer("os.permit", json!({ "always": true }));
    assert!(is_waiting(&desk.call(1, save("b.txt", "5"))), "and another file does");
}

#[test]
fn the_person_ends_it() {
    // In the settings, by stopping what it does, or by closing the window.
    let ends: [fn(&mut TestDesk); 3] = [
        |desk| {
            let id = desk.callers().remove(0);
            desk.person("desktop", "os.end_caller", json!({ "arg": id }));
        },
        |desk| {
            let id = desk.visits().pop().unwrap().id;
            desk.person("desktop", "os.cancel", json!({ "id": id }));
        },
        |desk| desk.person("pad", "os.close", json!({})),
    ];
    for end in ends {
        let (mut desk, _line) = desk();
        desk.let_in(1);
        desk.result_of(1, write("a"));
        end(&mut desk);
        desk.rest();
        desk.open("pad");
        assert_eq!(desk.result_of(1, look("pad")), ToolResult::error(OVER));
        assert_eq!(desk.question(), None);
        assert!(desk.os.outside().unwrap().callers[0].is_over);
    }
}

#[test]
fn one_question_at_a_time_and_not_too_many_callers() {
    let (mut desk, _line) = desk();
    desk.call(1, look("pad"));
    let second = desk.result_of(2, look("pad"));
    assert!(second.output.to_string().contains("another agent waits"), "{second:?}");
    // Nobody has to answer who is not there any more.
    desk.os.hear_caller(CallerNews::Left { caller: 1 });
    assert_eq!(desk.question(), None);
    desk.let_in(1);
    for caller in 2..=MAX_CALLERS as u64 {
        desk.let_in(caller);
    }
    assert!(desk.result_of(99, look("pad")).output.to_string().contains("too many"));
    // Who leaves makes room.
    desk.os.hear_caller(CallerNews::Left { caller: 1 });
    desk.call(99, look("pad"));
    assert!(desk.question().is_some());
}

#[test]
fn only_the_person_opens_the_door_and_ends_a_visit() {
    let (mut desk, _line) = desk();
    set(&mut desk, false);
    let open = json!({ "key": "outside", "value": true });
    for actor in [Actor::Agent("m".into()), Actor::System, Actor::Device("d".into())] {
        assert!(desk.send(actor, "desktop", "os.setting", open.clone()).is_err());
    }

    set(&mut desk, true);
    desk.let_in(1);
    let id = json!({ "arg": desk.callers()[0] });
    for actor in [Actor::Agent("m".into()), Actor::Remote("ana".into())] {
        assert!(desk.send(actor, "desktop", "os.end_caller", id.clone()).is_err());
    }
}
