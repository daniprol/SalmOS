use os_core::page::PageLink;
use os_core::{PageAction, ShellMode};
use serde_json::{Value, json};

use super::*;

const EVERYTHING: [Capability; 7] = [
    Capability::FsRead,
    Capability::FsWrite,
    Capability::FsDelete,
    Capability::Shell,
    Capability::AskAgent,
    Capability::Desktop,
    Capability::Web,
];

fn attempt<'a>(actor: &'a Actor, command: &'a Command) -> Attempt<'a> {
    Attempt {
        actor,
        window_id: "notes",
        command,
        capabilities: &EVERYTHING,
        code_was_patched: false,
        overwrites: false,
        mode: Mode::Ask,
        has_foreign: false,
        is_for_person: *actor == Actor::Human,
        reach: Reach::default(),
        limits: Limits::default(),
        stays_on_copy: false,
        is_expected: false,
        access: Access::default(),
    }
}

fn send(window_id: Option<&str>, msg_type: &str) -> Command {
    Command::Send {
        window_id: window_id.map(String::from),
        msg_type: msg_type.into(),
        payload: Value::Null,
    }
}

#[test]
fn deleting_asks_everybody_but_the_person_in_original_code() {
    let delete = Command::DeletePath { path: "a.txt".into() };
    let human = attempt(&Actor::Human, &delete);
    assert_eq!(check(&human), Verdict::Allow);
    assert_eq!(
        check(&Attempt { code_was_patched: true, is_for_person: false, ..human }),
        Verdict::Ask
    );
    for actor in [Actor::System, agent(), Actor::Agent("w".into()), Actor::Remote("ana".into())] {
        assert_eq!(check(&attempt(&actor, &delete)), Verdict::Ask, "{actor:?}");
    }
}

#[test]
fn the_shell_is_free_only_for_a_person_in_original_code() {
    let shell = Command::RunShell {
        command: "ls".into(),
        ask_first: false,
        network: false,
        mode: ShellMode::Quick,
    };
    let human = attempt(&Actor::Human, &shell);
    assert_eq!(check(&human), Verdict::Allow);
    assert_eq!(
        check(&Attempt { code_was_patched: true, is_for_person: false, ..human }),
        Verdict::Ask
    );
    let foreign = Command::RunShell {
        command: "ls".into(),
        ask_first: true,
        network: false,
        mode: ShellMode::Quick,
    };
    assert_eq!(check(&attempt(&Actor::Human, &foreign)), Verdict::Ask);
    for actor in [Actor::System, Actor::Agent("claude".into()), Actor::Remote("dani".into())] {
        assert_eq!(check(&attempt(&actor, &shell)), Verdict::Ask);
    }
}

#[test]
fn an_agent_may_create_a_file_but_asks_to_overwrite_one() {
    let write = Command::WriteFile { path: "a.txt".into(), content: String::new() };
    let agent = Actor::Agent("claude".into());
    let creates = attempt(&agent, &write);
    assert_eq!(check(&creates), Verdict::Allow);
    assert_eq!(check(&Attempt { overwrites: true, ..creates }), Verdict::Ask);
    let human = Attempt { overwrites: true, ..attempt(&Actor::Human, &write) };
    assert_eq!(check(&human), Verdict::Allow);
    assert_eq!(
        check(&Attempt { code_was_patched: true, is_for_person: false, ..human }),
        Verdict::Ask
    );
}

#[test]
fn only_a_person_in_original_code_renames_without_a_question() {
    let rename = Command::RenamePath { path: "a.txt".into(), new_path: "b.txt".into() };
    let human = attempt(&Actor::Human, &rename);
    assert_eq!(check(&human), Verdict::Allow);
    assert_eq!(
        check(&Attempt { code_was_patched: true, is_for_person: false, ..human }),
        Verdict::Ask
    );
    for actor in [Actor::System, agent(), Actor::Remote("ana".into())] {
        assert_eq!(check(&attempt(&actor, &rename)), Verdict::Ask);
    }
    let verdict = check(&Attempt { capabilities: &[], ..human });
    assert!(matches!(verdict, Verdict::Deny(reason) if reason.contains("fs_write")));
}

#[test]
fn only_the_persons_own_hands_send_something_to_a_website() {
    let browse = |action, ask_first| Command::Browse { action, ask_first };
    let link = PageLink { node: 1, url: "https://a.example/".into() };
    let others = [Actor::System, agent(), Actor::Remote("ana".into())];
    let look = PageAction::Look { wait: false };
    for looks in
        [PageAction::Back, look, PageAction::Follow { visit: "v".into(), link, click: false }]
    {
        for actor in others.iter().chain([&Actor::Human]) {
            let command = browse(looks.clone(), true);
            assert_eq!(check(&attempt(actor, &command)), Verdict::Allow, "{looks:?}");
        }
    }
    let touch = browse(PageAction::Touch { touches: Vec::new() }, false);
    for actor in others.iter().chain([&Actor::Human]) {
        // It never comes from an app. The hands of the person are `os.touch`.
        assert!(matches!(check(&attempt(actor, &touch)), Verdict::Deny(_)));
        assert_eq!(may_send(actor, "os.touch"), *actor == Actor::Human);
    }
    // The logins of the person are in the other browser, and a tab can have a form in it.
    for action in [PageAction::OpenOutside, PageAction::CloseTab { index: 0 }] {
        let action = browse(action, false);
        assert_eq!(check(&attempt(&Actor::Human, &action)), Verdict::Allow);
        for actor in &others {
            assert!(matches!(check(&attempt(actor, &action)), Verdict::Deny(_)));
        }
    }
    let open = PageAction::Open { url: "https://a.example/?q=secret".into() };
    let (visit, site) = (String::from("v"), String::from("a.example"));
    let fill = PageAction::Fill {
        visit: visit.clone(),
        site: site.clone(),
        fields: Vec::new(),
        button: None,
        enter: None,
    };
    let tool = PageAction::UseTool { visit, site, name: "buy".into(), input: Value::Null };
    for sends in [open, fill, tool] {
        let command = browse(sends.clone(), false);
        let human = attempt(&Actor::Human, &command);
        assert_eq!(check(&human), Verdict::Allow);
        assert_eq!(
            check(&Attempt { code_was_patched: true, is_for_person: false, ..human }),
            Verdict::Ask
        );
        for actor in &others {
            assert_eq!(check(&attempt(actor, &command)), Verdict::Ask, "{sends:?} {actor}");
        }
        let foreign = browse(sends, true);
        assert_eq!(check(&attempt(&Actor::Human, &foreign)), Verdict::Ask);
    }
}

#[test]
fn a_missing_capability_is_named() {
    let read = Command::ReadFile { path: "a.txt".into(), lines: None };
    let verdict = check(&Attempt { capabilities: &[], ..attempt(&Actor::Human, &read) });
    assert!(matches!(verdict, Verdict::Deny(reason) if reason.contains("fs_read")));
}

#[test]
fn only_the_desktop_capability_reaches_other_windows() {
    let allowed = |command: &Command| {
        let bare = Attempt { capabilities: &[], ..attempt(&Actor::Human, command) };
        check(&bare) == Verdict::Allow
    };
    assert!(allowed(&send(None, "save")));
    assert!(allowed(&send(Some("notes"), "save")));
    assert!(!allowed(&send(Some("terminal"), "line")));
    assert!(!allowed(&send(None, "os.close")));
}

#[test]
fn no_app_can_answer_a_question_now_or_later() {
    for msg_type in ["os.permit", "os.deny", "os.suggest", "os.accept_idea"] {
        let later =
            Command::Schedule { delay_ms: 1, msg_type: msg_type.into(), payload: Value::Null };
        for command in [send(None, msg_type), later] {
            let verdict = check(&attempt(&Actor::Human, &command));
            assert!(matches!(verdict, Verdict::Deny(_)));
        }
    }
    assert!(may_send(&Actor::Human, "os.permit"));
    assert!(!may_send(&Actor::Remote("dani".into()), "os.permit"));
    assert!(!may_send(&Actor::System, "os.permit"));
}

#[test]
fn agents_leave_the_history_of_a_person_alone() {
    for msg_type in ["os.undo", "os.redo", "os.travel"] {
        assert!(may_send(&Actor::Human, msg_type));
        assert!(may_send(&Actor::Remote("dani".into()), msg_type));
        assert!(!may_send(&Actor::Agent("hint".into()), msg_type));
        assert!(!may_send(&Actor::System, msg_type));
    }
}

#[test]
fn only_the_person_here_changes_the_drawer() {
    for msg_type in [
        "os.save_app",
        "os.tag_app",
        "os.export_app",
        "os.import_app",
        "os.try_app",
        "os.remove_app",
        "os.keep_changes",
        "os.remove_changes",
    ] {
        assert!(may_send(&Actor::Human, msg_type));
        for actor in [Actor::Remote("dani".into()), Actor::Agent("hint".into()), agent()] {
            assert!(!may_send(&actor, msg_type), "{actor} {msg_type}");
        }
        let command = send(Some("desktop"), msg_type);
        let original = attempt(&Actor::Human, &command);
        assert_eq!(check(&original), Verdict::Allow);
        assert_eq!(
            check(&Attempt { code_was_patched: true, is_for_person: false, ..original }),
            Verdict::Ask
        );
    }
}

#[test]
fn only_people_stop_a_running_command() {
    assert!(may_send(&Actor::Human, "os.stop"));
    assert!(may_send(&Actor::Remote("dani".into()), "os.stop"));
    assert!(!may_send(&agent(), "os.stop"));
}

#[test]
fn code_of_an_agent_and_apps_by_themselves_ask_before_they_disturb_other_work() {
    for (command, verdict) in [
        (send(Some("desktop"), "os.undo"), Verdict::Ask),
        (send(None, "os.travel"), Verdict::Ask),
        (send(None, "os.stop"), Verdict::Ask),
        (send(None, "os.pause_agent"), Verdict::Ask),
        (send(None, "os.resume_agent"), Verdict::Ask),
        (send(Some("todo"), "os.close"), Verdict::Ask),
        (send(Some("notes"), "os.close"), Verdict::Allow),
        (send(Some("desktop"), "os.theme"), Verdict::Allow),
        (send(Some("desktop"), "os.schedule"), Verdict::Ask),
        (send(None, "os.run_scheduled"), Verdict::Ask),
    ] {
        let original = attempt(&Actor::Human, &command);
        assert_eq!(check(&original), Verdict::Allow);
        assert_eq!(check(&Attempt { actor: &Actor::System, ..original }), verdict);
        for actor in [Actor::Human, Actor::System, Actor::Remote("ana".into()), agent()] {
            let patched = Attempt { actor: &actor, code_was_patched: true, ..original };
            assert_eq!(check(&patched), verdict, "{actor}");
        }
    }
}

#[test]
fn the_agent_cannot_ask_itself() {
    let ask = Command::AskAgent { prompt: "again".into(), input: None };
    let salmos = agent();
    assert!(matches!(check(&attempt(&salmos, &ask)), Verdict::Deny(_)));
    assert!(!may_send(&salmos, "os.ask"));
    let hint = Actor::Agent("hint".into());
    assert!(may_send(&hint, "os.ask"), "a person accepted a hint");
    for person in [Actor::Human, Actor::Remote("ana".into()), hint] {
        let original = attempt(&person, &ask);
        assert_eq!(check(&original), Verdict::Allow);
        assert_eq!(
            check(&Attempt { code_was_patched: true, is_for_person: false, ..original }),
            Verdict::Allow
        );
    }
    // Code of an agent acts under the name of its window, or goes on after a result.
    let code = Actor::Agent("clock".into());
    assert!(!may_send(&code, "os.ask"));
    assert!(matches!(check(&attempt(&code, &ask)), Verdict::Deny(_)));
    let result =
        Attempt { code_was_patched: true, is_for_person: false, ..attempt(&Actor::System, &ask) };
    assert!(matches!(check(&result), Verdict::Deny(_)));
}

/// Each command, and the answers to the agent in the modes Ask, Auto and YOLO.
#[test]
fn a_mode_decides_what_the_agent_may_do_without_a_question() {
    use Verdict::{Allow, Ask};
    let usual = Reach::default();
    let hidden = Reach { is_hidden: true, ..usual };
    let private = Reach { is_private: true, ..usual };
    let only_reads = Reach { only_reads: true, ..usual };
    let page = Command::Browse { action: PageAction::Back, ask_first: true };
    let link = Command::ReadPackage { address: "a.example/x.lua".into() };
    let address = PageAction::Open { url: "https://a.example/".into() };
    let address = Command::Browse { action: address, ask_first: false };
    for (command, overwrites, reach, plain, foreign) in [
        (read(), false, usual, [Allow, Allow, Allow], [Allow, Allow, Allow]),
        (read(), false, private, [Ask, Ask, Ask], [Ask, Ask, Ask]),
        (write(), false, usual, [Allow, Allow, Allow], [Ask, Ask, Ask]),
        (write(), false, hidden, [Ask, Ask, Allow], [Ask, Ask, Ask]),
        (write(), true, usual, [Ask, Allow, Allow], [Ask, Ask, Ask]),
        (write(), true, hidden, [Ask, Ask, Allow], [Ask, Ask, Ask]),
        (write(), true, private, [Ask, Ask, Ask], [Ask, Ask, Ask]),
        (rename(), false, usual, [Ask, Allow, Allow], [Ask, Ask, Ask]),
        (delete(), false, usual, [Ask, Ask, Allow], [Ask, Ask, Ask]),
        (shell(), false, usual, [Ask, Ask, Allow], [Ask, Ask, Ask]),
        (shell(), false, only_reads, [Ask, Allow, Allow], [Ask, Allow, Allow]),
        (shell(), false, private, [Ask, Ask, Ask], [Ask, Ask, Ask]),
        (page, false, usual, [Allow, Allow, Allow], [Allow, Allow, Allow]),
        (address, false, usual, [Ask, Ask, Allow], [Ask, Ask, Ask]),
        (link, false, usual, [Ask, Ask, Ask], [Ask, Ask, Ask]),
        (send(None, "os.theme"), false, usual, [Allow, Allow, Allow], [Allow, Allow, Allow]),
        (send(None, "os.schedule"), false, usual, [Ask, Ask, Ask], [Ask, Ask, Ask]),
    ] {
        for (has_foreign, verdicts) in [(false, plain), (true, foreign)] {
            for (mode, verdict) in Mode::ALL.into_iter().zip(verdicts) {
                let actor = agent();
                let attempt =
                    Attempt { overwrites, mode, has_foreign, reach, ..attempt(&actor, &command) };
                assert_eq!(check(&attempt), verdict, "{command:?} {mode:?} {has_foreign}");
            }
        }
    }
}

/// Only the agent itself has a mode. Everybody else has to ask as always, also when somebody forgets
/// to look who it is.
#[test]
fn a_mode_is_not_for_apps_guests_and_code() {
    let window = Actor::Agent("clock".into());
    let hint = Actor::Agent(HINT_NAME.into());
    for command in [delete(), rename(), shell()] {
        for mode in Mode::ALL {
            for actor in [&Actor::System, &Actor::Remote("ana".into()), &window, &hint] {
                let attempt = Attempt { mode, ..attempt(actor, &command) };
                assert_eq!(check(&attempt), Verdict::Ask, "{actor} {mode:?}");
            }
            for actor in [agent(), Actor::Human] {
                let attempt = Attempt { mode, code_was_patched: true, ..attempt(&actor, &command) };
                assert_eq!(check(&attempt), Verdict::Ask, "{actor} {mode:?}");
            }
        }
    }
}

#[test]
fn a_mode_gives_no_capability() {
    let (actor, command) = (agent(), shell());
    let attempt = Attempt { capabilities: &[], mode: Mode::Yolo, ..attempt(&actor, &command) };
    assert!(matches!(check(&attempt), Verdict::Deny(_)));
}

#[test]
fn a_new_website_asks_everybody_in_every_mode() {
    let command = Command::Fetch { address: "https://a.example/".into() };
    let limits = Limits { from_new_site: true, is_agreed: true, ..Limits::default() };
    for actor in [Actor::Human, agent(), Actor::System, Actor::Remote("ana".into())] {
        for mode in [Mode::Ask, Mode::Auto, Mode::Yolo] {
            let attempt = Attempt { mode, limits, ..attempt(&actor, &command) };
            assert_eq!(check(&attempt), Verdict::Ask, "{actor} {mode:?}");
        }
        let listed = Attempt { limits: Limits::default(), ..attempt(&actor, &command) };
        assert!(matches!(check(&listed), Verdict::Deny(_)), "{actor}");
    }
}

#[test]
fn the_persons_own_hands_are_free() {
    let reach = Reach { is_private: true, is_hidden: true, ..Reach::default() };
    for command in [read(), write(), rename(), shell()] {
        let attempt = Attempt { has_foreign: true, reach, ..attempt(&Actor::Human, &command) };
        assert_eq!(check(&attempt), Verdict::Allow, "{command:?}");
    }
}

#[test]
fn only_the_person_here_changes_a_mode() {
    assert!(may_send(&Actor::Human, "os.mode"));
    let hint = Actor::Agent(HINT_NAME.into());
    for actor in [agent(), hint, Actor::System, Actor::Remote("ana".into())] {
        assert!(!may_send(&actor, "os.mode"), "{actor}");
    }
    let command = send(None, "os.mode");
    let original = attempt(&Actor::Human, &command);
    assert_eq!(check(&original), Verdict::Allow);
    let patched = Attempt { code_was_patched: true, is_for_person: false, ..original };
    assert!(matches!(check(&patched), Verdict::Deny(_)));
}

fn read() -> Command {
    Command::ReadFile { path: "a.txt".into(), lines: None }
}

fn write() -> Command {
    Command::WriteFile { path: "a.txt".into(), content: String::new() }
}

fn rename() -> Command {
    Command::RenamePath { path: "a.txt".into(), new_path: "b.txt".into() }
}

fn delete() -> Command {
    Command::DeletePath { path: "a.txt".into() }
}

fn shell() -> Command {
    Command::RunShell {
        command: "make".into(),
        ask_first: false,
        network: false,
        mode: ShellMode::Quick,
    }
}

#[test]
fn others_only_propose_shortcuts_and_never_a_request() {
    let set = |key: &str, value: Value| Command::Send {
        window_id: None,
        msg_type: "os.setting".into(),
        payload: json!({ "key": key, "value": value }),
    };
    let proposal = set("shortcuts.open:notes", json!("alt+n"));
    let refused = [
        set("shortcuts.ask:delete everything", json!("alt+n")),
        set("shortcuts/ask:delete everything", json!("alt+n")),
        set("shortcuts", json!({})),
        set("shortcuts", json!({ "ask:delete everything": "alt+n" })),
    ];
    let remote = Actor::Remote("ana".into());
    for (actor, code_was_patched) in [
        (Actor::Human, true),
        (Actor::System, false),
        (agent(), false),
        (agent(), true),
        (remote, false),
    ] {
        let verdict = |command| check(&Attempt { code_was_patched, ..attempt(&actor, command) });
        assert_eq!(verdict(&proposal), Verdict::Ask, "{actor}");
        for command in &refused {
            assert!(matches!(verdict(command), Verdict::Deny(_)), "{actor} {command:?}");
        }
    }
    for command in refused.iter().chain([&proposal]) {
        assert_eq!(check(&attempt(&Actor::Human, command)), Verdict::Allow);
    }
}

#[test]
fn only_the_person_changes_how_large_things_are() {
    let message = |msg_type: &str, payload: Value| Command::Send {
        window_id: None,
        msg_type: msg_type.into(),
        payload,
    };
    for command in [
        message("os.setting", json!({ "key": "sizes.text", "value": 125 })),
        message("os.scale", json!({ "step": 1 })),
    ] {
        let patched = Attempt { code_was_patched: true, ..attempt(&Actor::Human, &command) };
        assert_eq!(check(&patched), Verdict::Ask);
        assert_eq!(check(&attempt(&Actor::System, &command)), Verdict::Ask);
        assert_eq!(check(&attempt(&Actor::Human, &command)), Verdict::Allow);
    }
    for actor in [agent(), Actor::Remote("ana".into()), Actor::System] {
        assert!(!may_send(&actor, "os.scale") && !may_send(&actor, "os.setting"));
    }
}

/// Every rule of `permissions/services.rs`, for each mode.
#[test]
fn tools_of_services_follow_their_own_rules_in_every_mode() {
    let command = Command::UseService { tool: "github.x".into(), arguments: Value::Null };
    let (human, guest, system) = (Actor::Human, Actor::Remote("ana".into()), Actor::System);
    let hint = Actor::Agent(HINT_NAME.into());
    let own_code = Actor::Agent("notes".into());
    let me = agent();
    for mode in Mode::ALL {
        let with = |actor, access| Attempt { access, mode, ..attempt(actor, &command) };
        for actor in [&human, &guest, &system, &hint, &own_code, &me] {
            for access in [Access::Unknown, Access::Off, Access::NotListed] {
                let verdict = check(&with(actor, access));
                assert!(matches!(verdict, Verdict::Deny(_)), "{actor} {access:?}");
            }
            assert_eq!(check(&with(actor, Access::Changes)), Verdict::Ask, "{actor}");
            let reads = check(&with(actor, Access::Reads));
            let is_free = actor == &human || actor == &me;
            assert_eq!(reads == Verdict::Allow, is_free, "{actor}");
            let foreign = Attempt { has_foreign: true, ..with(actor, Access::Reads) };
            assert_eq!(check(&foreign), Verdict::Ask, "{actor}");
            let patched = Attempt {
                code_was_patched: true,
                is_for_person: false,
                ..with(actor, Access::Reads)
            };
            assert_eq!(check(&patched), Verdict::Ask, "{actor}");
        }
        let result = Attempt { is_for_person: true, ..with(&system, Access::Reads) };
        assert_eq!(check(&result), Verdict::Allow, "an original app goes on for the person");
    }
}

#[test]
fn nobody_but_the_person_switches_on_a_tool_or_connects_a_service() {
    for (msg_type, payload) in [
        ("os.sign_in", serde_json::json!({ "arg": "github" })),
        ("os.setting", serde_json::json!({ "key": "tools", "value": {} })),
        ("os.setting", serde_json::json!({ "arg": "tools", "value": {} })),
        ("os.setting", serde_json::json!({ "key": "outside", "value": true })),
    ] {
        let command = Command::Send { window_id: None, msg_type: msg_type.into(), payload };
        let person = attempt(&Actor::Human, &command);
        assert_eq!(check(&person), Verdict::Allow);
        let patched = Attempt { code_was_patched: true, is_for_person: false, ..person };
        assert!(matches!(check(&patched), Verdict::Deny(_)), "{msg_type}");
        assert!(matches!(check(&attempt(&Actor::System, &command)), Verdict::Deny(_)));
        for actor in [agent(), Actor::System, Actor::Remote("ana".into())] {
            assert!(!may_send(&actor, msg_type));
        }
    }
}

#[test]
fn only_a_run_asks_for_windows_and_nobody_gets_them_without_the_person() {
    let command = Command::LetIn {
        caller: "1".into(),
        name: "Toy".into(),
        window: None,
        space: None,
        all: true,
    };
    for actor in [Actor::Human, Actor::System, Actor::Remote("ana".into())] {
        assert!(matches!(check(&attempt(&actor, &command)), Verdict::Deny(_)), "{actor}");
    }
    let actor = agent();
    for mode in [Mode::Ask, Mode::Auto, Mode::Yolo] {
        let ask = Attempt { mode, ..attempt(&actor, &command) };
        assert_eq!(check(&ask), Verdict::Ask, "{mode:?}");
    }
}

#[test]
fn new_folders_and_copies_replace_nothing_so_they_need_no_question() {
    let (path, new_path) = (String::from("a.txt"), String::from("b.txt"));
    let make = Command::MakeFolder { path: path.clone() };
    let copy = Command::CopyPath { path, new_path };
    for command in [&make, &copy] {
        for actor in [Actor::Human, agent(), Actor::Remote("ana".into())] {
            let usual = attempt(&actor, command);
            assert_eq!(check(&usual), Verdict::Allow);
            assert!(matches!(check(&Attempt { capabilities: &[], ..usual }), Verdict::Deny(_)));
        }
        let ai = agent();
        let folder = Reach { is_folder: true, ..Reach::default() };
        let is_copy = matches!(command, Command::CopyPath { .. });
        let expected = if is_copy { Verdict::Ask } else { Verdict::Allow };
        assert_eq!(check(&Attempt { reach: folder, ..attempt(&ai, command) }), expected);
        let human = Attempt { reach: folder, ..attempt(&Actor::Human, command) };
        assert_eq!(check(&human), Verdict::Allow);
        // The copy of a private file has another name, and an agent could read that one.
        let private = Reach { is_private: true, ..Reach::default() };
        for mode in [Mode::Ask, Mode::Auto, Mode::Yolo] {
            assert_eq!(
                check(&Attempt { reach: private, mode, ..attempt(&ai, command) }),
                Verdict::Ask
            );
            assert_eq!(
                check(&Attempt { has_foreign: true, mode, ..attempt(&ai, command) }),
                Verdict::Ask
            );
        }
    }
}

#[test]
fn only_the_person_empties_the_bin_and_always_with_a_question() {
    let empty = Command::EmptyBin { items: vec!["deleted-1-a.txt".into()] };
    let restore = Command::RestorePath { item: "deleted-1-a.txt".into() };
    assert_eq!(check(&attempt(&Actor::Human, &empty)), Verdict::Ask);
    assert_eq!(check(&attempt(&Actor::Human, &restore)), Verdict::Allow);
    for actor in [Actor::System, agent(), Actor::Remote("ana".into())] {
        for mode in [Mode::Ask, Mode::Auto, Mode::Yolo] {
            let verdict = check(&Attempt { mode, ..attempt(&actor, &empty) });
            assert!(matches!(verdict, Verdict::Deny(_)), "{actor:?}");
        }
        assert_eq!(check(&attempt(&actor, &restore)), Verdict::Ask);
    }
    let patched =
        Attempt { code_was_patched: true, is_for_person: false, ..attempt(&Actor::Human, &empty) };
    assert!(matches!(check(&patched), Verdict::Deny(_)));
}

#[test]
fn icons_and_copied_files_belong_to_the_person() {
    for msg_type in ["os.pin", "os.unpin", "os.reset_icons"] {
        for actor in [Actor::System, agent(), Actor::Remote("ana".into())] {
            assert!(!may_send(&actor, msg_type), "{actor:?} {msg_type}");
        }
        assert!(may_send(&Actor::Human, msg_type));
        let command = send(None, msg_type);
        let human = attempt(&Actor::Human, &command);
        assert_eq!(check(&human), Verdict::Allow);
        let patched = Attempt { code_was_patched: true, is_for_person: false, ..human };
        assert_eq!(check(&patched), Verdict::Ask);
    }
    for actor in [Actor::System, agent(), Actor::Agent("w".into()), Actor::Remote("ana".into())] {
        assert!(!may_send(&actor, "os.copy_files"), "{actor:?}");
    }
    assert!(may_send(&Actor::Human, "os.copy_files"));
}

#[test]
fn on_a_copy_only_private_files_ask() {
    let salmos = agent();
    let write = Command::WriteFile { path: "a.txt".into(), content: String::new() };
    let delete = Command::DeletePath { path: "a.txt".into() };
    for command in [&write, &delete] {
        let it = Attempt { overwrites: true, has_foreign: true, ..attempt(&salmos, command) };
        assert_eq!(check(&it), Verdict::Ask);
        let on_copy = Attempt { stays_on_copy: true, ..it };
        assert_eq!(check(&on_copy), Verdict::Allow);
        let reach = Reach { is_private: true, ..Reach::default() };
        assert_eq!(check(&Attempt { reach, ..on_copy }), Verdict::Ask);
        assert!(matches!(check(&Attempt { capabilities: &[], ..on_copy }), Verdict::Deny(_)));
    }
}

#[test]
fn only_the_person_decides_about_a_copy() {
    let keep = Command::KeepBranch { branch: "copy-1".into(), leave: vec![], replace: vec![] };
    assert_eq!(check(&attempt(&Actor::Human, &keep)), Verdict::Allow);
    let patched = Attempt { code_was_patched: true, ..attempt(&Actor::Human, &keep) };
    for it in [patched, attempt(&agent(), &keep), attempt(&Actor::System, &keep)] {
        assert!(matches!(check(&it), Verdict::Deny(_)));
    }
    for msg_type in ["os.keep_branch", "os.discard_branch", "os.reopen_branch"] {
        assert!(may_send(&Actor::Human, msg_type) && !may_send(&agent(), msg_type));
        assert!(!may_send(&Actor::Remote("ana".into()), msg_type));
        let send = send(None, msg_type);
        let patched = Attempt { code_was_patched: true, ..attempt(&Actor::Human, &send) };
        assert!(matches!(check(&patched), Verdict::Deny(_)), "{msg_type}");
    }
}

#[test]
fn an_agent_asks_other_people_s_agents_only_when_the_person_meant_it() {
    let ask = Command::AskPeople { people: vec!["@marta".into()], question: "When?".into() };
    let answer =
        Command::AnswerPerson { talk: "1".into(), text: "At 9".into(), sources: Vec::new() };
    let agent = agent();
    for command in [&ask, &answer] {
        let own_idea = attempt(&agent, command);
        assert_eq!(check(&own_idea), Verdict::Ask);
        let expected = Attempt { is_expected: true, ..own_idea };
        assert_eq!(check(&expected), Verdict::Allow);
        assert_eq!(check(&Attempt { has_foreign: true, ..expected }), Verdict::Ask);
        for actor in [Actor::System, Actor::Agent("w".into()), Actor::Remote("ana".into())] {
            let other = Attempt { is_expected: true, ..attempt(&actor, command) };
            assert!(matches!(check(&other), Verdict::Deny(_)), "{actor:?}");
        }
    }
    let say = send(None, "os.say");
    let patched = Attempt { code_was_patched: true, ..attempt(&Actor::Human, &say) };
    assert!(matches!(check(&patched), Verdict::Deny(_)));
    for actor in [agent, Actor::System, Actor::Remote("ana".into())] {
        assert!(!may_send(&actor, "os.say") && !may_send(&actor, "os.send_app"), "{actor:?}");
    }
    assert!(may_send(&Actor::Human, "os.say"));
}

/// It has the network, so a yes for its step is a yes to send something away.
#[test]
fn a_program_of_others_asks_for_its_steps_and_nobody_else_can() {
    let step =
        |is_command| Command::LetProgram { name: "Codex".into(), what: "ls".into(), is_command };
    let (command, page) = (step(true), step(false));
    let agent = agent();
    let only_reads = Reach { only_reads: true, ..Reach::default() };
    for (command, mode, reach, has_foreign, expected) in [
        (&command, Mode::Ask, only_reads, false, Verdict::Ask),
        (&command, Mode::Auto, only_reads, false, Verdict::Allow),
        (&command, Mode::Auto, only_reads, true, Verdict::Allow),
        (&command, Mode::Auto, Reach::default(), false, Verdict::Ask),
        (&page, Mode::Auto, Reach::default(), false, Verdict::Ask),
        (&command, Mode::Yolo, Reach::default(), false, Verdict::Allow),
        (&command, Mode::Yolo, Reach::default(), true, Verdict::Ask),
        (&page, Mode::Yolo, Reach::default(), true, Verdict::Ask),
    ] {
        let tried = Attempt { mode, reach, has_foreign, ..attempt(&agent, command) };
        assert_eq!(check(&tried), expected, "{command:?} in {mode:?}, foreign: {has_foreign}");
        let patched = Attempt { code_was_patched: true, ..tried };
        assert!(matches!(check(&patched), Verdict::Deny(_)), "code of an agent");
    }
    for actor in [Actor::Human, Actor::System, Actor::Remote("ana".into())] {
        let tried = Attempt { mode: Mode::Yolo, ..attempt(&actor, &command) };
        assert!(matches!(check(&tried), Verdict::Deny(_)), "{actor:?}");
    }
}
