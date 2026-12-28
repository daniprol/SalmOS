//! The shelf Connections of the app drawer, only through what is on the screen.

use os_core::{ButtonKind, SignInPage, Source, Tone};

use super::*;
use crate::harness::agent;
use crate::runtime::Agents;
use crate::services::tests::added::connect_added;
use crate::services::tests::{Heard, connect_with, signs_in_with};

const PATIENCE: Duration = Duration::from_secs(20);
const DRAWER: &str = "drawer";

/// A desk without any keys, with the shelf open.
fn desk_with_shelf(is_added: bool) -> (Desk, Heard) {
    let mut desk = desk(&[]);
    let heard =
        if is_added { connect_added(&mut desk.os).0 } else { connect_with(&mut desk.os, &[]) };
    desk.os.agents = Some(Agents { providers: Vec::new(), connect: Box::new(|_| None) });
    desk.open(DRAWER);
    let shelves = desk.items(DRAWER, "shelf");
    let place = shelves.iter().position(|name| name == "Connections").unwrap();
    desk.act(DRAWER, "shelf", Interaction::Pick(place));
    (desk, heard)
}

impl Desk {
    fn shows(&mut self, widget: &str) -> bool {
        self.window(DRAWER).find(widget).is_some()
    }

    fn settle(&mut self) {
        assert!(self.os.run_until_idle(PATIENCE));
    }

    /// Enters a key and waits until it is kept and tried.
    fn enter_key(&mut self, widget: &str, key: &str) {
        self.act(DRAWER, widget, Interaction::Submit(key.into()));
        self.settle();
    }

    /// The words at the end of each row of a list, with their colors.
    fn notes(&mut self, list: &str) -> Vec<String> {
        match self.window(DRAWER).find(list) {
            Some(UiNode::List { notes, .. }) => notes.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn opens_page(&mut self, id: &str) {
        self.click(DRAWER, "back");
        self.click(DRAWER, &format!("connection:{id}"));
    }
}

#[test]
fn github_needs_a_key_and_each_tool_has_a_switch() {
    let (mut desk, heard) = desk_with_shelf(false);
    assert!(desk.text(DRAWER).contains("No connections yet"));
    desk.click(DRAWER, "connection:github");
    assert!(desk.shows("os.secret:service.github") && !desk.shows("change_values"));
    desk.enter_key("os.secret:service.github", "token");
    assert_eq!(heard.lock().unwrap()[0].0, "github.get_me", "the key is tried at once");
    assert!(desk.shows("change_values") && !desk.shows("os.secret:service.github"));

    // Reading has no question to switch on, and a change has no way without one.
    let tools = |desk: &Desk| desk.os.settings.tools.clone();
    assert!(desk.text(DRAWER).contains("Run without asking"));
    assert!(!desk.text(DRAWER).contains("Ask me each time"));
    desk.act(DRAWER, "tool_may", Interaction::Pick(0));
    assert_eq!(tools(&desk).into_iter().collect::<Vec<_>>(), [("github.get_me".into(), false)]);
    assert_eq!(desk.notes("reads")[0], "off");
    let place = desk.items(DRAWER, "changes").iter().position(|it| it.starts_with("Writes"));
    desk.act(DRAWER, "changes", Interaction::Pick(place.unwrap()));
    assert!(!desk.text(DRAWER).contains("Run without asking"));
    desk.act(DRAWER, "tool_may", Interaction::Pick(1));
    assert!(tools(&desk)["github.add_issue_comment"]);

    desk.click(DRAWER, "remove_connection");
    desk.settle();
    assert!(desk.text(DRAWER).contains("Removed.") && desk.shows("connection:github"));
}

#[test]
fn google_needs_a_client_once_and_then_a_sign_in_for_each_service() {
    let (mut desk, _) = desk_with_shelf(false);
    desk.click(DRAWER, "connection:google_calendar");
    assert!(desk.shows("os.secret:service.google") && !desk.shows("os.sign_in:google_calendar"));
    desk.enter_key("os.secret:service.google", "id secret");
    desk.click(DRAWER, "os.sign_in:google_calendar");
    desk.settle();
    assert!(desk.text(DRAWER).contains("Sign in again") && desk.shows("remove_connection"));
    desk.opens_page("gmail");
    assert!(desk.shows("os.sign_in:gmail") && !desk.shows("remove_connection"));
}

#[test]
fn nothing_can_be_changed_at_cloudflare() {
    let (mut desk, heard) = desk_with_shelf(false);
    desk.click(DRAWER, "connection:cloudflare");
    desk.enter_key("os.secret:service.cloudflare", "token");
    assert_eq!(heard.lock().unwrap()[0].0, "cloudflare.whoami");
    assert!(desk.shows("reads") && !desk.shows("changes"));
}

#[test]
fn a_list_says_what_each_one_needs() {
    let (mut desk, _) = desk_with_shelf(true);
    assert_eq!(desk.items(DRAWER, "mine"), ["GitHub", "Notion", "GitHub 2", "Weather"]);
    assert_eq!(desk.notes("mine")[1..], ["2 tools on", "not started", "needs a value"]);
    let Some(UiNode::List { tones, .. }) = desk.window(DRAWER).find("mine").cloned() else {
        panic!("no list")
    };
    assert_eq!(tones[1..], [Tone::Neutral, Tone::Warning, Tone::Warning]);
    assert!(desk.notes("shelf").contains(&"!".to_string()));
    assert!(desk.text(DRAWER).contains("4 connections, 2 need you"));
    assert!(!desk.shows("connection:notion"), "it is there already");
}

#[test]
fn a_server_is_believed_only_by_the_person_and_only_as_it_is_now() {
    let (mut desk, _) = desk_with_shelf(true);
    desk.act(DRAWER, "mine", Interaction::Pick(1));
    assert!(desk.text(DRAWER).contains("Notion says that 1 of its 2 tools only read"));
    assert_eq!(
        (desk.notes("reads"), desk.notes("changes")),
        (vec!["asks".into()], vec!["asks".into()])
    );
    assert_eq!(desk.os.foreign_in(DRAWER)[0].to_string(), "Notion");
    for msg_type in ["believe_all", "tool_may", "remove_connection", "connect"] {
        let click = Message::new(agent(), DRAWER, msg_type, json!({ "index": 2 }));
        let _ = desk.os.dispatch(click);
    }
    assert!(desk.os.settings.tools_that_read.is_empty() && desk.shows("believe_all"));

    desk.click(DRAWER, "believe_all");
    assert_eq!((desk.notes("reads"), desk.shows("believe_all")), (vec!["runs".into()], false));
    desk.act(DRAWER, "tool_may", Interaction::Pick(1));
    assert_eq!((desk.notes("reads"), desk.shows("believe_all")), (vec!["asks".into()], false));

    let old = [("notion.notion-search".to_string(), "an older one".to_string())];
    desk.os.settings.tools_that_read = old.into();
    desk.os.judge_tools();
    desk.act(DRAWER, "reads", Interaction::Pick(0));
    assert_eq!(desk.notes("reads"), ["changed, asks"]);
    assert!(desk.text(DRAWER).contains("Notion has changed this tool"));
}

#[test]
fn a_program_shows_its_command_and_never_starts_by_accident() {
    let (mut desk, heard) = desk_with_shelf(true);
    desk.act(DRAWER, "mine", Interaction::Pick(2));
    assert!(desk.text(DRAWER).contains("uvx notes"));
    let start = "os.sign_in:notes";
    let Some(UiNode::Button { kind, disabled, .. }) = desk.window(DRAWER).find(start).cloned()
    else {
        panic!("no button")
    };
    assert_eq!((kind, disabled), (ButtonKind::Normal, false));
    desk.click(DRAWER, "back");
    desk.act(DRAWER, "mine", Interaction::Pick(3));
    assert!(desk.shows("os.secret:server.weather.1"));
    let start = desk.window(DRAWER).find("os.sign_in:weather").cloned();
    assert!(matches!(start, Some(UiNode::Button { disabled: true, .. })), "it lacks a value");
    desk.click(DRAWER, "remove_connection");
    assert_eq!(desk.items(DRAWER, "mine").len(), 3);
    assert!(heard.lock().unwrap().is_empty(), "nothing was started or reached");

    assert!(desk.text(DRAWER).contains("Undo brings it back"));
    desk.os("os.undo", json!({}));
    assert_eq!(desk.items(DRAWER, "mine").len(), 4);
    assert!(!desk.text(DRAWER).contains("Undo brings it back"));
    desk.os("os.redo", json!({}));
    assert_eq!(desk.items(DRAWER, "mine").len(), 3);
}

#[test]
fn whoever_has_no_web_browser_gets_the_address_of_the_page() {
    let (mut desk, _) = desk_with_shelf(false);
    let (go_on, wait) = std::sync::mpsc::channel::<()>();
    let wait = std::sync::Mutex::new(wait);
    signs_in_with(&mut desk.os, move |tell| {
        tell(SignInPage { address: "https://a.example/authorize?state=1".into(), is_open: false });
        let _ = wait.lock().unwrap().recv();
    });
    desk.click(DRAWER, "connection:gmail");
    desk.enter_key("os.secret:service.google", "id secret");
    desk.click(DRAWER, "os.sign_in:gmail");
    let has_page =
        |os: &mut Runtime| os.service_infos().iter().any(|it| it.has_open_page.is_some());
    assert!(desk.os.run_until(PATIENCE, has_page));
    assert!(!desk.text(DRAWER).contains("a.example"), "whoever sees the window could use it");
    let copy = |actor| Message::new(actor, "desktop", "os.copy_sign_in", json!({ "arg": "gmail" }));
    assert!(desk.os.dispatch(copy(agent())).is_err());
    assert_eq!(desk.os.text_to_copy(), None);
    desk.click(DRAWER, "copy_address");
    assert_eq!(desk.os.text_to_copy().unwrap(), "https://a.example/authorize?state=1");
    go_on.send(()).unwrap();
    desk.settle();
    assert!(!desk.shows("copy_address"));
}

#[test]
fn what_is_pasted_opens_its_page_or_says_what_is_wrong() {
    let (mut desk, heard) = desk_with_shelf(true);
    desk.click(DRAWER, "add_own");
    desk.enter_key("os.secret:server.new", "bad");
    assert!(desk.text(DRAWER).contains("no server in it") && desk.shows("os.secret:server.new"));
    desk.enter_key("os.secret:server.new", "weather");
    assert!(desk.shows("os.secret:server.weather.1"), "the new one needs this first");
    assert_eq!(heard.lock().unwrap().len(), 2);

    // A well-known one is a click, with its right name.
    desk.click(DRAWER, "back");
    desk.click(DRAWER, "connection:linear");
    desk.click(DRAWER, "connect");
    desk.settle();
    let config = heard.lock().unwrap()[2].1.to_string();
    assert!(config.contains("Linear") && config.contains("https://mcp.linear.app/mcp"), "{config}");
}

#[test]
fn only_plain_words_go_to_the_public_list() {
    let (mut desk, _) = desk_with_shelf(true);
    desk.act(DRAWER, "find", Interaction::Type("not".into()));
    assert_eq!(desk.items(DRAWER, "mine"), ["Notion"]);
    assert!(desk.os.links.adding.words.is_empty(), "typing asks nobody");
    let find = |desk: &mut Desk, words: &str| {
        desk.act(DRAWER, "find", Interaction::Submit(words.into()));
        desk.settle();
        desk.os.links.adding.words.clone()
    };
    for secret in ["{ \"KEY\": \"sk-1\" }", "npx a --key=sk-1", "https://a.example/mcp?key=sk-1"] {
        assert_eq!(find(&mut desk, secret), "", "{secret}");
        assert!(desk.shows("os.secret:server.new"));
    }
    assert_eq!(find(&mut desk, "volcano"), "volcano");
    assert!(desk.text(DRAWER).contains("nobody has checked these"));
    let list = Source::Page { site: "registry.modelcontextprotocol.io".into() };
    assert_eq!(desk.os.foreign_in(DRAWER), [list]);
    desk.click(DRAWER, "found:0");
    assert!(desk.shows("connect"));
}
