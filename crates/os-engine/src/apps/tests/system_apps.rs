//! Settings and History: what the OS says about itself.

use os_core::{
    AgentRequest, App, BouncerDecision, EventRecord, IconName, OsError, SystemInfo, ToolCall,
};

use super::*;
use crate::harness::MockBrain;
use crate::lua::local_time;

/// The rows of the first page of History.
#[track_caller]
fn lines(desk: &mut Desk) -> Vec<Vec<String>> {
    match desk.window("history").find("travel") {
        Some(UiNode::Table { rows, .. }) => rows.clone(),
        other => panic!("no table: {other:?}"),
    }
}

/// What happened, without the time and the names.
#[track_caller]
fn steps(desk: &mut Desk) -> Vec<String> {
    lines(desk).into_iter().map(|line| line[2].clone()).collect()
}

/// The ids of all previews in Settings, with a star on the chosen one.
fn previews(node: &UiNode) -> Vec<String> {
    match node {
        UiNode::Preview { theme, selected, .. } => {
            vec![format!("{theme}{}", if *selected { "*" } else { "" })]
        }
        _ => node.children().into_iter().flat_map(previews).collect(),
    }
}

#[test]
fn a_click_on_a_picture_changes_the_theme() {
    let mut desk = desk(&[]);
    desk.open("settings");
    assert_eq!(previews(&desk.window("settings")), ["salmon", "studio", "win95"]);
    desk.click("settings", "theme:win95");
    assert_eq!(desk.os.desktop().theme, "win95");
    assert_eq!(previews(&desk.window("settings")), ["salmon", "studio", "win95*"]);
    assert!(!desk.text("settings").contains("Your own"));
}

#[test]
fn themes_of_the_person_have_their_own_group() {
    let mut settings = super::super::settings::Settings::default();
    let themes = [("ocean", "Ocean"), ("dos", "DOS"), ("aurora", "Aurora")];
    let themes = themes.map(|(id, name)| (id.into(), name.into())).to_vec();
    settings.observe(&SystemInfo { themes, ..SystemInfo::default() });
    let view = settings.view();
    assert_eq!(previews(&view), ["aurora", "dos", "ocean"], "modern first");
    let view = serde_json::to_string(&view).unwrap();
    assert!(view.contains("Your own") && view.contains("The 80s and 90s"));
}

/// Opens the page like the button in the agent box does.
fn open_agent_page(desk: &mut Desk) {
    let message = json!({ "msg_type": "tab", "payload": { "index": 1 } });
    desk.os("os.open", json!({ "app": "settings", "reuse": true, "message": message }));
}

#[test]
fn the_agent_page_says_how_to_connect_one() {
    let mut desk = desk(&[]);
    desk.open("settings");
    open_agent_page(&mut desk);
    assert_eq!(desk.os.desktop().windows.len(), 1, "it is the same window");
    let page = desk.text("settings");
    assert!(page.contains("No agent is connected"), "{page}");
    for way in ["--brain demo", "ANTHROPIC_API_KEY", "--brain http", "SALMOS_BRAIN_URL"] {
        assert!(page.contains(way), "{way}");
    }
}

#[test]
fn the_agent_page_names_the_brain() {
    struct Named(MockBrain);
    impl Brain for Named {
        fn classify_event(&mut self, event: &EventRecord, state: &Value) -> BouncerDecision {
            self.0.classify_event(event, state)
        }
        fn reason(&mut self, request: &AgentRequest) -> Result<Vec<ToolCall>, OsError> {
            self.0.reason(request)
        }
        fn name(&self) -> String {
            "claude-opus-5-6".into()
        }
    }
    let mut desk = desk_with(&[], Some(Box::new(Named(MockBrain::new(Vec::new())))));
    open_agent_page(&mut desk);
    let page = desk.text("settings");
    assert!(page.contains("The agent is ready") && page.contains("It is claude-opus-5-6."));
}

#[test]
fn the_history_says_when_and_who() {
    let mut desk = desk(&[]);
    desk.open("todo");
    desk.open("history");
    let day = 24 * 60 * 60 * 1000;
    let mut expected = vec![["", "", "The beginning"].map(String::from).to_vec()];
    let actors = [
        (Actor::Human, "You"),
        (Actor::Agent("salmos".into()), "Agent"),
        (Actor::Remote("ana".into()), "ana"),
    ];
    for (days_ago, (actor, name)) in [2, 1, 0].into_iter().zip(actors) {
        desk.now.set((1000 - days_ago) * day);
        let typed = json!({ "value": name });
        desk.os.dispatch(Message::new(actor, "todo", "draft", typed)).unwrap();
        // `Friday 2026-12-25 19:30`
        let time = local_time(desk.now.get()).unwrap();
        let time = time.split_once('-').unwrap().1;
        let shown = if days_ago == 0 { &time["12-25 ".len()..] } else { time };
        expected.insert(0, vec![shown.into(), name.into(), "To-do: typed in draft".into()]);
    }
    assert_eq!(lines(&mut desk), expected);
}

#[test]
fn a_tip_names_whoever_else_did_it() {
    let mut desk = desk(&[]);
    desk.open("todo");
    let typed = json!({ "value": "milk" });
    desk.os.dispatch(Message::new(Actor::Remote("ana".into()), "todo", "draft", typed)).unwrap();
    let bar = desk.window(BAR_ID);
    let Some(UiNode::Button { tip, icon, .. }) = bar.find("undo") else { panic!("no undo") };
    assert_eq!((tip.as_str(), *icon), ("Undo To-do: typed in draft (ana)", Some(IconName::Undo)));
}

#[test]
fn looking_at_the_history_never_changes_it() {
    let mut desk = desk(&[]);
    desk.open("todo");
    for task in ["one", "two"] {
        desk.act("todo", "draft", Interaction::Submit(task.into()));
    }
    desk.open("history");
    let (one, two) = ("To-do: entered one, created todo.txt", "To-do: entered two, saved todo.txt");
    let expected = [two, one, "The beginning"];
    assert_eq!(steps(&mut desk), expected);

    desk.act("history", "travel", Interaction::Pick(1));
    assert_eq!(desk.file("todo.txt").unwrap(), "[ ] one\n");
    desk.act("history", "tab", Interaction::Pick(1));
    desk.act("history", "event", Interaction::Pick(3));
    desk.open("settings");
    desk.act("settings", "tab", Interaction::Pick(1));
    desk.act("settings", "tab", Interaction::Pick(0));
    desk.click("settings", "theme:studio");
    desk.open("files");
    desk.act("files", "pick", Interaction::Pick(0));
    assert_eq!(desk.os.desktop().theme, "studio");

    desk.act("history", "tab", Interaction::Pick(0));
    let undone = format!("{two} (undone)");
    let expected = [undone.as_str(), one, "The beginning"];
    assert_eq!(steps(&mut desk), expected, "the undone future is still there");
    desk.act("history", "travel", Interaction::Pick(0));
    assert_eq!(desk.file("todo.txt").unwrap(), "[ ] one\n[ ] two\n");
    desk.act("history", "travel", Interaction::Pick(2));
    assert_eq!(desk.file("todo.txt"), None);
}
