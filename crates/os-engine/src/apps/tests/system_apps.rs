//! Settings and History: what the OS says about itself.

use os_core::{DiffKind, DiffLine, IconName};

use super::*;
use crate::lua::local_time;

/// The rows of the first page of History.
#[track_caller]
fn lines(desk: &mut Desk) -> Vec<Vec<String>> {
    match desk.window("history").find("travel") {
        Some(UiNode::Table { rows, .. }) => rows.clone(),
        other => panic!("no table: {other:?}"),
    }
}

/// What happened, without the time.
#[track_caller]
fn steps(desk: &mut Desk) -> Vec<String> {
    lines(desk).into_iter().map(|line| line[0].clone()).collect()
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
}

#[test]
fn what_is_about_the_whole_os_has_one_window() {
    let mut desk = desk(&[]);
    for app in ["settings", "notes", "settings", "notes"] {
        desk.open(app);
    }
    let desktop = desk.os.desktop();
    let mut windows: Vec<_> = desktop.windows.iter().filter_map(UiNode::id).collect();
    windows.sort_unstable();
    assert_eq!(windows, ["notes", "notes-2", "settings"]);
}

#[test]
fn the_history_says_when_and_who() {
    let mut desk = desk(&[]);
    desk.open("todo");
    desk.open("history");
    let day = 24 * 60 * 60 * 1000;
    let mut expected = vec![["The beginning", ""].map(String::from).to_vec()];
    let actors = [
        (Actor::Human, "", "You did this just now"),
        (Actor::Agent("salmos".into()), "", "The agent did this just now"),
        (Actor::Remote("ana".into()), " (ana)", "ana did this just now"),
    ];
    for (days_ago, (actor, name, story)) in [2, 1, 0].into_iter().zip(actors) {
        desk.now.set((1000 - days_ago) * day);
        let typed = json!({ "value": story });
        desk.os.dispatch(Message::new(actor, "todo", "draft", typed)).unwrap();
        // `Friday 2026-12-25 19:30`
        let time = local_time(desk.now.get()).unwrap();
        let time = time.split_once('-').unwrap().1;
        let shown = if days_ago == 0 { &time["12-25 ".len()..] } else { time };
        assert!(desk.text("history").contains(story));
        expected.insert(0, vec![format!("To-do: typed in draft{name}"), shown.into()]);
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

#[test]
fn a_search_in_the_history_shows_fewer_steps_and_still_goes_to_the_right_one() {
    let mut desk = desk(&[]);
    desk.open("todo");
    for task in ["milk", "bread", "tea"] {
        desk.act("todo", "draft", Interaction::Submit(task.into()));
    }
    desk.open("history");
    desk.click("history", "search");
    desk.write("history", "find", "ENTERED bread");
    assert_eq!(steps(&mut desk), ["To-do: entered bread, saved todo.txt"]);
    desk.act("history", "travel", Interaction::Pick(0));
    assert_eq!(desk.file("todo.txt").unwrap(), "[ ] milk\n[ ] bread\n");
    desk.click("history", "search");
    assert_eq!(steps(&mut desk).len(), 4);
}

/// The lines at the right side of History that are new or gone.
fn changed_lines(desk: &mut Desk) -> Vec<String> {
    fn diff(node: &UiNode) -> Option<&Vec<DiffLine>> {
        match node {
            UiNode::Diff { lines } => Some(lines),
            _ => node.children().into_iter().find_map(diff),
        }
    }
    desk.pause(1);
    let window = desk.window("history");
    let lines = diff(&window).into_iter().flatten();
    let changed = lines.filter(|line| matches!(line.kind, DiffKind::Added | DiffKind::Removed));
    changed.map(|line| line.text.clone()).collect()
}

#[test]
fn the_slider_moves_the_desktop_and_shows_what_each_step_changed() {
    let mut desk = desk(&[]);
    desk.open("history");
    assert_eq!(desk.window("history").find("at"), None, "there is nowhere to go");
    desk.open("todo");
    for task in ["milk", "bread"] {
        desk.act("todo", "draft", Interaction::Submit(task.into()));
    }
    assert!(changed_lines(&mut desk).contains(&"[ ] bread".into()));
    assert_eq!(desk.window("history").find("now"), None);

    desk.act("history", "at", Interaction::Slide(1.0));
    assert_eq!(desk.file("todo.txt").unwrap(), "[ ] milk\n");
    let lines = changed_lines(&mut desk);
    assert!(lines.contains(&"[ ] milk".into()) && !lines.contains(&"[ ] bread".into()));
    desk.act("history", "at", Interaction::Slide(0.0));
    assert_eq!(desk.file("todo.txt"), None);
    assert!(changed_lines(&mut desk).is_empty());
    desk.click("history", "now");
    assert_eq!(desk.file("todo.txt").unwrap(), "[ ] milk\n[ ] bread\n");
}

#[test]
fn a_part_of_the_history_can_be_looked_at_without_going_there() {
    let mut desk = desk(&[]);
    desk.open("todo");
    for task in ["milk", "bread"] {
        desk.act("todo", "draft", Interaction::Submit(task.into()));
    }
    let to = desk.os.system_info().position / 2;
    desk.open("history");
    let show = json!({ "from": 0, "to": to });
    desk.os.dispatch(Message::new(Actor::Human, "history", "show", show)).unwrap();
    assert!(!changed_lines(&mut desk).contains(&"[ ] bread".into()));
    let window = desk.window("history");
    let Some(UiNode::Table { selected_index, .. }) = window.find("travel") else { panic!() };
    assert_eq!(*selected_index, Some(1));
    assert_eq!(desk.file("todo.txt").unwrap(), "[ ] milk\n[ ] bread\n");
}
