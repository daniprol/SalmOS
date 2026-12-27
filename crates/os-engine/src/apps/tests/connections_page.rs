//! The page in Settings where the person connects services such as GitHub.

use super::*;
use crate::runtime::Agents;
use crate::services::tests::{Heard, connect_with};

const PATIENCE: std::time::Duration = std::time::Duration::from_secs(20);

/// A desk without any keys, with the page open.
fn desk_with_page() -> (Desk, Heard) {
    let mut desk = desk(&[]);
    let heard = connect_with(&mut desk.os, &[]);
    desk.os.agents = Some(Agents { providers: Vec::new(), connect: Box::new(|_| None) });
    let message = json!({ "msg_type": "tab", "payload": { "index": 3 } });
    desk.os("os.open", json!({ "app": "settings", "message": message }));
    (desk, heard)
}

impl Desk {
    fn shows(&mut self, widget: &str) -> bool {
        self.window("settings").find(widget).is_some()
    }

    /// Enters a key and waits until it is kept and tried.
    fn enter_key(&mut self, widget: &str, key: &str) {
        self.act("settings", widget, Interaction::Submit(key.into()));
        assert!(self.os.run_until_idle(PATIENCE));
    }
}

#[test]
fn github_needs_a_key_and_each_tool_has_a_switch() {
    let (mut desk, heard) = desk_with_page();
    assert!(desk.shows("os.secret:service.github") && !desk.shows("os.sign_in:github"));
    desk.enter_key("os.secret:service.github", "token");
    assert_eq!(heard.lock().unwrap()[0].0, "github.get_me", "the key is tried at once");
    assert!(desk.shows("os.sign_in:github") && desk.shows("disconnect:service.github"));

    let is_on = |desk: &mut Desk, id: &str| {
        let widget = format!("tool:{id}");
        match desk.window("settings").find(&widget) {
            Some(UiNode::Checkbox { checked, .. }) => *checked,
            other => panic!("{other:?}"),
        }
    };
    let (read, write) = ("github.list_issues", "github.add_issue_comment");
    assert_eq!((is_on(&mut desk, read), is_on(&mut desk, write)), (true, false));
    desk.act("settings", "tool:github.list_issues", Interaction::Toggle(false));
    desk.act("settings", "tool:github.add_issue_comment", Interaction::Toggle(true));
    assert_eq!((is_on(&mut desk, read), is_on(&mut desk, write)), (false, true));

    desk.click("settings", "disconnect:service.github");
    assert!(desk.os.run_until_idle(PATIENCE));
    assert!(!desk.shows("os.sign_in:github"));
}

#[test]
fn google_needs_a_client_once_and_then_a_sign_in_for_each_service() {
    let (mut desk, _) = desk_with_page();
    desk.act("settings", "service", Interaction::Pick(1));
    assert!(desk.shows("os.secret:service.google") && !desk.shows("os.sign_in:google_calendar"));
    desk.enter_key("os.secret:service.google", "id secret");
    desk.click("settings", "os.sign_in:google_calendar");
    assert!(desk.os.run_until_idle(PATIENCE));
    assert!(desk.shows("disconnect:service.google_calendar"));
    desk.act("settings", "service", Interaction::Pick(2));
    assert!(desk.shows("os.sign_in:gmail") && !desk.shows("disconnect:service.gmail"));
}

#[test]
fn nothing_can_be_changed_at_cloudflare() {
    let (mut desk, heard) = desk_with_page();
    desk.act("settings", "service", Interaction::Pick(3));
    desk.enter_key("os.secret:service.cloudflare", "token");
    assert_eq!(heard.lock().unwrap()[0].0, "cloudflare.whoami");
    let page = format!("{:?}", desk.window("settings"));
    assert!(page.contains("What it may read") && !page.contains("What it may change"), "{page}");
}
