//! Desktops with things that no SalmOS has yet.

use super::*;

/// What a host could send today.
fn desktop() -> Value {
    json!({
        "theme": "upstream",
        "bar": { "type": "row", "children": [
            { "type": "menu", "id": "start", "label": "Dani", "items": ["Notes"], "icons": ["notes"] },
        ] },
        "icons": [{ "type": "icon", "id": "os.open:notes", "label": "Notes", "name": "notes" }],
        "windows": [
            { "type": "window", "id": "notes", "title": "Notes", "x": 5, "y": 6, "w": 300, "h": 200, "children": [
                { "type": "text", "content": "Milk", "style": "strong" },
                { "type": "button", "id": "save", "label": "Save", "icon": "save" },
            ] },
            { "type": "window", "id": "todo", "title": "To-do", "w": 300, "h": 200, "children": [
                { "type": "split_pane", "ratio": 0.5,
                  "left": { "type": "text", "content": "Left" }, "right": { "type": "separator" } },
            ] },
        ],
        "signs": { "notes": { "icon": "share", "text": "Marta can use this window" } },
        "focused": "notes",
        "questions": [question()],
        "agent": { "connected": true, "runs": [
            { "id": "run-1", "request": "Tidy up", "steps": [
                { "kind": "look", "label": "Read a.txt", "state": "done", "at_ms": 1, "took_ms": 2 },
            ] },
        ] },
    })
}

fn question() -> Value {
    json!({ "type": "permission", "id": "permission-1", "actor": "Agent", "action": "Delete a.txt?",
        "detail": "a.txt", "lasting": "Always", "diff": [] })
}

fn read_ok(state: &Value) -> Reading {
    let reading = read(state).unwrap();
    assert!(reading.is_partial);
    reading
}

fn notice() -> UiNode {
    UiNode::text("This part needs a newer SalmOS", TextStyle::Dim)
}

/// The widgets of a window.
fn children(reading: &Reading, index: usize) -> &[UiNode] {
    let UiNode::Window { children, .. } = &reading.desktop.windows[index] else { panic!() };
    children
}

#[test]
fn a_known_desktop_is_read_as_it_is() {
    let mut state = desktop();
    // `diff` is one that the host would leave out, so it isn't there when it is written again.
    state["questions"][0].as_object_mut().unwrap().remove("diff");
    let reading = read(&state).unwrap();
    assert!(!reading.is_partial && reading.partial_windows.is_empty());
    assert_eq!(reading.desktop, Desktop::deserialize(&state).unwrap());
}

#[test]
fn only_the_unknown_widget_is_replaced() {
    let mut state = desktop();
    state["windows"][0]["children"][0] = json!({ "type": "hologram", "id": "x", "depth": 3 });
    let reading = read_ok(&state);
    assert_eq!(reading.partial_windows, ["notes"]);
    assert_eq!(children(&reading, 0)[0], notice());
    let whole = Desktop::deserialize(desktop()).unwrap();
    assert_eq!(reading.desktop.windows[1], whole.windows[1]);
    let UiNode::Window { children: before, .. } = &whole.windows[0] else { panic!() };
    assert_eq!(children(&reading, 0)[1], before[1]);
}

#[test]
fn an_unknown_container_still_shows_what_is_in_it() {
    let mut state = desktop();
    let text = json!({ "type": "text", "content": "Inside" });
    state["windows"][1]["children"][0]["left"] = json!({ "type": "carousel", "children": [text] });
    let reading = read_ok(&state);
    let UiNode::SplitPane { left, right, .. } = &children(&reading, 1)[0] else { panic!() };
    let UiNode::Column { children, .. } = &**left else { panic!("{left:?}") };
    assert_eq!(children, &[UiNode::text("Inside", TextStyle::Normal)]);
    assert_eq!(**right, UiNode::Separator);
}

#[test]
fn an_unknown_word_costs_only_that_word() {
    let mut state = desktop();
    state["windows"][0]["children"][0]["style"] = json!("wavy");
    state["windows"][0]["children"][0]["tone"] = json!("mysterious");
    state["windows"][0]["children"][1]["icon"] = json!("hologram");
    state["windows"][0]["menus"] = json!([
        { "of": "save", "items": [{ "id": "save", "label": "Save", "icon": "hologram" }] },
        { "of": 7, "items": [] },
    ]);
    state["icons"][0]["name"] = json!("hologram");
    state["bar"]["children"][0]["icons"][0] = json!("hologram");
    let reading = read_ok(&state);
    assert_eq!(children(&reading, 0)[0], UiNode::text("Milk", TextStyle::Normal));
    let UiNode::Button { icon, label, .. } = &children(&reading, 0)[1] else { panic!() };
    assert_eq!((*icon, label.as_str()), (Some(IconName::Question), "Save"));
    let UiNode::Window { menus, .. } = &reading.desktop.windows[0] else { panic!() };
    assert_eq!((menus.len(), menus[0].items[0].icon), (1, Some(IconName::Question)));
    assert!(matches!(&reading.desktop.icons[0],
        UiNode::Icon { name: IconName::Question, label, .. } if label == "Notes"));
    let Some(UiNode::Row { children, .. }) = &reading.desktop.bar else { panic!() };
    assert!(matches!(&children[0],
        UiNode::Menu { icons, .. } if icons[..] == [IconName::Question]));
}

#[test]
fn a_list_with_unknown_lines_is_replaced_as_a_whole() {
    // A click sends the position of a line, so none can be left out.
    let mut state = desktop();
    state["windows"][0]["children"][0] = json!({ "type": "steps", "id": "steps", "items": [
        { "label": "One", "stage": "done" }, { "label": "Two", "stage": "hologram" },
    ] });
    assert_eq!(children(&read_ok(&state), 0)[0], notice());
}

#[test]
fn a_window_stays_a_window() {
    let mut state = desktop();
    state["windows"][0]["type"] = json!("portal");
    state["windows"][0]["children"] = json!([]);
    let reading = read_ok(&state);
    let UiNode::Window { id, title, x, w, children, .. } = &reading.desktop.windows[0] else {
        panic!()
    };
    assert_eq!((id.as_str(), title.as_str(), *x, *w), ("notes", "Notes", 5, 300));
    assert_eq!(children, &[notice()]);
}

#[test]
fn only_a_question_that_is_understood_can_be_answered() {
    let mut state = desktop();
    state["questions"] = json!([question(), question(), question(), question()]);
    let whole = &mut state["questions"][0];
    whole.as_object_mut().unwrap().remove("diff");
    state["questions"][1]["also_deletes"] = json!("everything");
    state["questions"][2]["words"] = json!({ "allow": "Go", "deny": "No", "warning": "Careful" });
    state["questions"][3] = json!({ "type": "poll", "id": "permission-4", "options": ["Yes"] });
    let reading = read_ok(&state);
    assert!(reading.partial_windows.is_empty());
    let shown: Vec<(&str, &str)> = reading
        .desktop
        .questions
        .iter()
        .map(|question| {
            let UiNode::Permission { id, action, .. } = question else { panic!() };
            (id.as_str(), action.as_str())
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("permission-1", "Delete a.txt?"),
            ("", "Delete a.txt?"),
            ("", "Delete a.txt?"),
            ("", "A question of a newer SalmOS"),
        ]
    );
}

#[test]
fn the_rest_of_the_desktop_keeps_what_it_can() {
    let mut state = desktop();
    state["signs"]["todo"] = json!({ "icon": "share", "words": ["no text"] });
    state["signs"]["notes"]["icon"] = json!("hologram");
    state["notices"] = json!([{ "from": "the future" }]);
    state["sizes"] = json!("huge");
    state["agent"]["mood"] = json!("curious");
    let steps = &mut state["agent"]["runs"][0]["steps"];
    steps.as_array_mut().unwrap().push(json!({ "kind": "dream", "label": "Dreams" }));
    state.as_object_mut().unwrap().remove("theme");
    let Desktop { signs, notices, agent, theme, focused, .. } = read_ok(&state).desktop;
    assert_eq!(signs.keys().collect::<Vec<_>>(), ["notes"]);
    assert!(notices.is_empty() && theme.is_empty() && agent.connected);
    assert_eq!(focused.as_deref(), Some("notes"));
    let steps: Vec<_> = agent.runs.iter().map(|run| (run.id.as_str(), run.steps.len())).collect();
    assert_eq!(steps, [("run-1", 1)]);
}

#[test]
fn something_that_is_no_desktop_is_an_error() {
    for wrong in [json!(null), json!([1]), json!("desktop")] {
        assert_eq!(read(&wrong).unwrap_err(), OsError::OtherVersion);
    }
}

/// From the public 0.6.0, with many apps open. Whoever makes this fail changed what a field means, or took one away. Add
/// a new field with a default instead, see `docs/inside/together.md`.
#[test]
fn a_desktop_of_an_older_version_loses_nothing() {
    let state: Value = serde_json::from_str(include_str!("desktop-0.6.0.json")).unwrap();
    let reading = read(&state).unwrap();
    assert!(!reading.is_partial);
    // As text, because a small float is written in another way there.
    let written = serde_json::to_string(&reading.desktop).unwrap();
    assert!(has_all(&serde_json::from_str(&written).unwrap(), &state));
    assert_eq!(reading.desktop.windows.len(), 17);
}
