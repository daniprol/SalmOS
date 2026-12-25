//! A person changes shortcuts in the settings.

use super::*;

fn page() -> Desk {
    let mut desk = desk(&[]);
    desk.choose(BAR_ID, "salmos", "Keyboard shortcuts");
    desk
}

impl Desk {
    fn records(&mut self, action: &str, keys: &str) {
        let keys = Interaction::Keys(keys.into());
        self.act("settings", &format!("record_keys:{action}"), keys);
    }

    /// The keys on the page. They have to be the ones that work.
    #[track_caller]
    fn keys_of(&mut self, action: &str) -> String {
        let page = self.window("settings");
        let label = match page.find(&format!("record_keys:{action}")) {
            Some(UiNode::Button { label, .. }) => label.clone(),
            other => panic!("no keys for {action}: {other:?}"),
        };
        let desktop = self.os.desktop();
        let in_use = desktop.shortcuts.keys_of(action).iter().map(|keys| keys.to_string());
        let in_use = in_use.collect::<Vec<_>>().join(" ");
        assert_eq!(label, if in_use.is_empty() { "Add keys" } else { &in_use });
        label
    }

    fn has(&mut self, widget: &str) -> bool {
        self.window("settings").find(widget).is_some()
    }

    fn says(&mut self, words: &str) -> bool {
        format!("{:?}", self.window("settings")).contains(words)
    }
}

#[test]
fn new_keys_work_at_once_and_go_back_to_the_usual_ones() {
    let mut desk = page();
    assert!(!desk.has("reset_keys:close"));
    desk.records("close", "alt+x");
    assert_eq!(desk.keys_of("close"), "alt+x");
    desk.records("close", "");
    assert_eq!(desk.keys_of("close"), "Add keys");
    desk.click("settings", "reset_keys:close");
    assert_eq!(desk.keys_of("close"), "ctrl+w");
    assert!(!desk.has("reset_keys:close"));
}

#[test]
fn keys_that_are_taken_say_by_what_and_can_be_used_anyway() {
    let mut desk = page();
    desk.records("close", "ctrl+tab");
    assert_eq!(desk.keys_of("close"), "ctrl+w");
    assert!(desk.says("is taken by \\\"Switch windows\\\""));
    desk.click("settings", "use_here");
    assert_eq!(desk.keys_of("close"), "ctrl+tab");
    assert_eq!(desk.keys_of("switch"), "alt+tab f6", "the others stay");
    assert!(!desk.has("use_here"));

    desk.records("close", "a");
    assert!(desk.says("is for typing"));
    assert!(!desk.has("use_here"), "nothing can have these keys");
    desk.records("close", "ctrl+c");
    assert!(desk.says("is always for this"));
    assert_eq!(desk.keys_of("close"), "ctrl+tab");
}

#[test]
fn any_app_can_have_keys() {
    let mut desk = page();
    let page = desk.window("settings");
    let Some(UiNode::Select { options, .. }) = page.find("new_app") else { panic!("{page:?}") };
    assert!(!options.contains(&"Open Files".into()), "it has a row of its own");
    let notes = options.iter().position(|name| name == "Open Notes").unwrap();
    desk.act("settings", "new_app", Interaction::Pick(notes));
    desk.records("new_app", "alt+n");
    assert_eq!(desk.keys_of("open:notes"), "alt+n");
    desk.click("settings", "reset_keys:open:notes");
    assert!(!desk.has("record_keys:open:notes"));
}

#[test]
fn a_request_of_the_persons_own_can_have_keys() {
    let mut desk = page();
    let is_off = |desk: &mut Desk| {
        let page = desk.window("settings");
        matches!(page.find("record_keys:new_request"), Some(UiNode::Button { disabled: true, .. }))
    };
    assert!(is_off(&mut desk));
    desk.write("settings", "new_request", "tidy up: files, v1.2 ");
    assert!(!is_off(&mut desk));
    desk.records("new_request", "ctrl+w");
    assert!(desk.says("is taken by"));
    desk.records("new_request", "alt+t");
    assert_eq!(desk.keys_of("ask:tidy up: files, v1.2"), "alt+t");
    assert!(is_off(&mut desk), "the next one starts empty");
}

#[test]
fn everything_goes_back_only_after_a_second_click() {
    let mut desk = page();
    desk.records("close", "alt+x");
    desk.write("settings", "new_request", "tidy up");
    desk.records("new_request", "alt+t");
    desk.click("settings", "reset_all");
    assert_eq!(desk.keys_of("close"), "alt+x");
    desk.click("settings", "keep_keys");
    assert!(!desk.has("reset_all_now"));
    desk.click("settings", "reset_all");
    desk.click("settings", "reset_all_now");
    assert_eq!(desk.keys_of("close"), "ctrl+w");
    assert!(!desk.has("record_keys:ask:tidy up"));
}
