//! Tabs and bookmarks.

use super::*;

fn labels(window: &UiNode) -> Option<Vec<String>> {
    match window.find("tab")? {
        UiNode::Tabs { labels, .. } => Some(labels.clone()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_window_has_several_tabs() {
    let mut desk = desk();
    assert_eq!(labels(&desk.window()), None, "one needs no strip");
    desk.act("field:3", Interaction::Type("Bea".into()));
    desk.act("new_tab", Interaction::Click);
    let window = desk.window();
    assert_eq!(labels(&window).unwrap(), ["Shop", "New tab"]);
    assert!(window.find("link:2").is_none(), "it is empty");
    assert!(
        matches!(window.find("address"), Some(UiNode::Input { value, .. }) if value.is_empty())
    );

    desk.act("tab", Interaction::Pick(0));
    let window = desk.window();
    assert!(matches!(window.find("field:3"), Some(UiNode::Input { value, .. }) if value == "Bea"));
    desk.act("close_tab", Interaction::Click);
    assert_eq!(labels(&desk.window()), None);
    desk.send(Actor::Human, "tab", json!({ "index": 9 }));
    let expected =
        [PageAction::NewTab, PageAction::SelectTab { index: 0 }, PageAction::CloseTab { index: 0 }];
    assert_eq!(desk.actions(), expected);
}

#[test]
fn an_agent_gets_no_names_of_tabs_and_closes_none() {
    let mut desk = desk_with(MockBrain::default());
    desk.submit("address", "shop.example");
    desk.send(agent(), "new_tab", json!({}));
    desk.send(agent(), "tab", json!({ "index": 0 }));
    let model = desk.model();
    assert_eq!((&model["tabs"], &model["tab"]), (&json!(2), &json!(0)));
    assert!(model["page"].get("tabs").is_none());
    let app = desk.os.app(BROWSER_ID).unwrap();
    assert_eq!(labels(&app.view_for_agent()).unwrap(), ["1", "2"]);

    desk.actions();
    desk.send(agent(), "close_tab", json!({}));
    let actions = desk.actions();
    assert!(!actions.iter().any(|it| matches!(it, PageAction::CloseTab { .. })), "{actions:?}");
    assert!(actions.contains(&PageAction::Look { wait: false }), "the person sees the page again");
}

#[test]
fn the_star_keeps_the_address_of_a_page() {
    let mut desk = desk();
    let bookmarks = |desk: &Desk| desk.os.settings.bookmarks.clone();
    desk.send(agent(), "star", json!({}));
    assert!(bookmarks(&desk).is_empty(), "the settings belong to the person");
    desk.act("star", Interaction::Click);
    assert_eq!(bookmarks(&desk), ["https://shop.example/"]);
    assert!(matches!(desk.window().find("star"), Some(UiNode::Button { active: true, .. })));

    desk.act("new_tab", Interaction::Click);
    assert!(matches!(desk.window().find("bookmark:0"),
        Some(UiNode::Link { label, .. }) if label == "shop.example"));
    desk.actions();
    desk.act("bookmark:0", Interaction::Click);
    assert_eq!(desk.actions()[0], PageAction::Open { url: "https://shop.example/".into() });
    desk.act("star", Interaction::Click);
    assert!(bookmarks(&desk).is_empty());
}
