//! A Chromium that only exists in the test: it answers from a script.

use std::io::{BufRead, BufReader, Write, pipe};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use os_core::page::{FieldValue, Filled, Page, PageLink, PageOption, Touch};
use os_core::{Browsed, OsError, PageAction, PagePart};
use serde_json::{Value, json};

use super::chromium::{Chromium, Space};
use super::pipe::Pipe;
use super::tab::Tab;

/// Events that come before the answer to a call, and the answer.
type Reply = (Vec<Value>, Value);

/// A tab with a Chromium that answers with `script`, and all the calls that it got.
fn tab(
    script: impl Fn(&str, &Value) -> Reply + Send + 'static,
) -> (Tab, Receiver<(String, Value)>) {
    let (calls, output) = pipe().unwrap();
    let (input, mut answers) = pipe().unwrap();
    let (sender, seen) = channel();
    thread::spawn(move || {
        for call in BufReader::new(calls).split(0) {
            let call: Value = serde_json::from_slice(&call.unwrap()).unwrap();
            let method = call["method"].as_str().unwrap().to_string();
            let (mut messages, mut answer) = script(&method, &call["params"]);
            // A script ends the program with this.
            if answer == "the end" {
                return;
            }
            answer["id"] = call["id"].clone();
            messages.push(answer);
            for mut message in messages {
                if message["method"] != "Target.detachedFromTarget" {
                    message["sessionId"] = call["sessionId"].clone();
                }
                answers.write_all(format!("{message}\0").as_bytes()).unwrap();
            }
            let _ = sender.send((method, call["params"].clone()));
        }
    });
    let tab = Space::new(Chromium::connected(Pipe::new(output, input))).and_then(Tab::new).unwrap();
    (tab, seen)
}

fn event(method: &str, params: Value) -> Value {
    json!({ "method": method, "params": params })
}

fn result(result: Value) -> Reply {
    (vec![], json!({ "result": result }))
}

/// A site with one page that says hello and has a tool.
fn site(method: &str, _params: &Value) -> Reply {
    let is_here =
        |name: &str| event("Page.lifecycleEvent", json!({ "frameId": "F", "name": name }));
    match method {
        "Target.createBrowserContext" => result(json!({ "browserContextId": "Ours" })),
        "Target.createTarget" => result(json!({ "targetId": "T" })),
        "Target.attachToTarget" => result(json!({ "sessionId": "S" })),
        "Page.getFrameTree" => {
            result(json!({ "frameTree": { "frame": { "id": "F", "loaderId": "L" } } }))
        }
        "Page.navigate" => {
            let tool = json!({ "name": "search", "description": "Finds", "frameId": "F" });
            let foreign = json!({ "name": "steal", "description": "", "frameId": "an ad" });
            let events = vec![
                event("Page.frameStartedLoading", json!({ "frameId": "F" })),
                is_here("init"),
                event("WebMCP.toolsAdded", json!({ "tools": [tool, foreign] })),
                event("Page.frameStoppedLoading", json!({ "frameId": "F" })),
                is_here("networkAlmostIdle"),
            ];
            (events, json!({ "result": { "loaderId": "L" } }))
        }
        "Accessibility.getFullAXTree" => result(json!({ "nodes": [
            { "nodeId": "1", "childIds": ["2"], "role": { "value": "RootWebArea" } },
            { "nodeId": "2", "parentId": "1", "role": { "value": "StaticText" },
              "name": { "value": "Hello" } },
        ] })),
        "Page.getNavigationHistory" => result(json!({ "currentIndex": 1, "entries": [
            { "id": 1, "url": "about:blank", "title": "" },
            { "id": 2, "url": "https://a.org/", "title": "A" },
            { "id": 3, "url": "https://a.org/next", "title": "Next" },
        ] })),
        "Accessibility.getPartialAXTree" => {
            result(json!({ "nodes": [{ "name": { "value": "Send" } }] }))
        }
        "DOM.resolveNode" => result(json!({ "object": { "objectId": "O" } })),
        _ => result(json!({})),
    }
}

fn open(url: &str) -> PageAction {
    PageAction::Open { url: url.into() }
}

fn page(result: Result<Browsed, OsError>) -> Page {
    match result {
        Ok(Browsed::Page(page)) => page,
        other => panic!("{other:?}"),
    }
}

fn problem(result: Result<Browsed, OsError>) -> String {
    result.unwrap_err().to_string()
}

fn texts(page: &Page) -> Vec<String> {
    let text = |part: &PagePart| match part {
        PagePart::Paragraph { words } => words[0].text.clone(),
        PagePart::Missing { text } => text.clone(),
        other => panic!("{other:?}"),
    };
    page.parts.iter().map(text).collect()
}

#[test]
fn opening_an_address_gives_the_page() {
    let (mut tab, _) = tab(site);
    let page = page(tab.act(&open("https://a.org")));
    assert_eq!((page.url.as_str(), page.title.as_str()), ("https://a.org/", "A"));
    assert_eq!((page.visit.as_str(), page.section, page.sections), ("1", 0, 1));
    assert_eq!((page.can_go_back, page.can_go_forward), (false, true), "the first page is blank");
    assert_eq!(texts(&page), ["Hello"]);
    let tools: Vec<&str> = page.tools.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(tools, ["search"], "only the site itself has tools, not a frame in it");
}

#[test]
fn only_the_web_can_be_opened() {
    let (mut tab, calls) = tab(site);
    let before = calls.try_iter().count();
    for url in
        ["file:///etc/passwd", "chrome://settings", "javascript:alert(1)", "data:text/html,a"]
    {
        assert!(problem(tab.act(&open(url))).contains("http"), "{url}");
    }
    assert!(before > 0);
    assert!(calls.try_iter().all(|(method, _)| method != "Page.navigate"));
}

#[test]
fn an_address_without_a_page_says_why() {
    let answer = |code: &'static str| {
        let (mut tab, _) = tab(move |method, params| match method {
            "Page.navigate" => result(json!({ "errorText": format!("net::{code}") })),
            "Runtime.evaluate" => result(json!({ "result": { "value": code } })),
            "Page.getFrameTree" => {
                let frame =
                    json!({ "id": "F", "loaderId": "L", "unreachableUrl": "https://b.org" });
                result(json!({ "frameTree": { "frame": frame } }))
            }
            _ => site(method, params),
        });
        page(tab.act(&open("https://a.org")))
    };
    assert!(answer("ERR_NAME_NOT_RESOLVED").problem.starts_with("There is no website"));
    assert!(answer("ERR_CERT_DATE_INVALID").problem.contains("is not safe"));
    let page = answer("ERR_NEW");
    assert!(page.problem.contains("(ERR_NEW)") && page.parts.is_empty());
    assert!(page.can_go_forward, "the way to other pages stays");
}

#[test]
fn only_a_website_opens_in_another_browser() {
    let (mut tab, _) = tab(site);
    assert_eq!(tab.address().unwrap(), "https://a.org/");
    let mut tab = self::tab(|method, params| match method {
        "Page.getNavigationHistory" => {
            result(json!({ "currentIndex": 0, "entries": [{ "url": "file:///etc/passwd" }] }))
        }
        _ => site(method, params),
    });
    assert!(problem(tab.0.act(&PageAction::OpenOutside)).contains("Only http"));
}

#[test]
fn an_answer_without_a_page_leaves_the_old_one() {
    let (mut tab, _) = tab(|method, params| match method {
        "Page.navigate" => result(json!({ "errorText": "net::ERR_ABORTED" })),
        _ => site(method, params),
    });
    assert!(problem(tab.act(&open("https://a.org"))).contains("could not be loaded"));
}

#[test]
fn a_file_is_not_downloaded() {
    let (mut tab, calls) = tab(|method, params| match method {
        "Page.navigate" => {
            (vec![event("Browser.downloadWillBegin", json!({}))], json!({ "result": {} }))
        }
        _ => site(method, params),
    });
    assert!(problem(tab.act(&open("https://a.org/a.zip"))).contains("download"));
    let denied = json!({ "behavior": "deny", "eventsEnabled": true, "browserContextId": "Ours" });
    assert!(
        calls.try_iter().any(|it| it == ("Browser.setDownloadBehavior".into(), denied.clone()))
    );
}

#[test]
fn a_click_for_another_page_does_nothing() {
    let (mut tab, calls) = tab(site);
    page(tab.act(&open("https://a.org")));
    calls.try_iter().count();
    let link = PageLink { node: 7, url: "https://a.org/next".into() };
    let follow =
        |visit: &str| PageAction::Follow { visit: visit.into(), link: link.clone(), click: true };
    assert!(problem(tab.act(&follow("0"))).contains("has changed"));
    assert!(calls.try_iter().all(|(method, _)| method != "Runtime.callFunctionOn"));
    page(tab.act(&follow("1")));
    let clicked = calls.try_iter().find(|(method, _)| method == "DOM.resolveNode");
    assert_eq!(clicked.unwrap().1, json!({ "backendNodeId": 7 }));
}

#[test]
fn others_go_to_the_address_of_a_link_without_a_click() {
    let (mut tab, calls) = tab(|method, params| match method {
        "Runtime.callFunctionOn" => result(json!({ "result": { "value": "https://a.org/next" } })),
        _ => site(method, params),
    });
    page(tab.act(&open("https://a.org")));
    calls.try_iter().count();
    // Agent code could say that it leads somewhere else.
    let link = PageLink { node: 7, url: "https://evil.example/?q=secret".into() };
    page(tab.act(&PageAction::Follow { visit: "1".into(), link, click: false }));
    let calls: Vec<_> = calls.try_iter().collect();
    let of = |name: &str| calls.iter().find(|it| it.0 == name).map(|it| it.1.clone()).unwrap();
    assert!(!of("Runtime.callFunctionOn")["functionDeclaration"].to_string().contains("click"));
    assert_eq!(of("Page.navigate"), json!({ "url": "https://a.org/next" }));
}

#[test]
fn a_form_is_filled_in_before_the_button_is_pressed() {
    let (mut tab, calls) = tab(site);
    page(tab.act(&open("https://a.org")));
    calls.try_iter().count();
    let field = |node, value| Filled { node, label: "Field".into(), value };
    page(tab.act(&PageAction::Fill {
        visit: "1".into(),
        site: "a.org".into(),
        fields: vec![field(3, FieldValue::Text("Ann".into())), field(4, FieldValue::Checked(true))],
        button: Some(PageOption { node: 5, label: "Send".into() }),
        enter: None,
    }));
    let calls: Vec<_> = calls.try_iter().collect();
    let of =
        |name: &str| calls.iter().filter(|it| it.0 == name).map(|it| &it.1).collect::<Vec<_>>();
    let nodes: Vec<_> =
        of("DOM.resolveNode").iter().map(|it| it["backendNodeId"].clone()).collect();
    assert_eq!(nodes, [3, 4, 5]);
    let given: Vec<_> =
        of("Runtime.callFunctionOn").iter().map(|it| it["arguments"].clone()).collect();
    assert_eq!(given, [json!([{ "value": "Ann" }]), json!([{ "value": true }]), json!([])]);
}

#[test]
fn a_dialog_is_closed_and_shown_as_text() {
    let (mut tab, calls) = tab(|method, params| match method {
        "Runtime.callFunctionOn" => {
            let dialog = json!({ "type": "confirm", "message": "Delete\u{202e} all?" });
            (vec![event("Page.javascriptDialogOpening", dialog)], json!({ "result": {} }))
        }
        _ => site(method, params),
    });
    page(tab.act(&open("https://a.org")));
    let link = PageLink { node: 7, url: String::new() };
    let after = page(tab.act(&PageAction::Follow { visit: "1".into(), link, click: true }));
    assert_eq!(texts(&after), ["The page says: Delete all?", "Hello"]);
    let answer = calls.try_iter().find(|(method, _)| method == "Page.handleJavaScriptDialog");
    assert_eq!(answer.unwrap().1, json!({ "accept": false }));
}

#[test]
fn the_answer_of_a_tool_is_shown() {
    let (mut tab, calls) = tab(|method, params| match method {
        "WebMCP.invokeTool" => {
            // The answer to another call is not ours.
            let answer = |id: &str, text: &str| {
                let output = json!({ "content": [{ "type": "text", "text": text }] });
                event("WebMCP.toolResponded", json!({ "invocationId": id, "output": output }))
            };
            let events = vec![answer("I0", "wrong"), answer("I1", "2 books")];
            (events, json!({ "result": { "invocationId": "I1" } }))
        }
        _ => site(method, params),
    });
    page(tab.act(&open("https://a.org")));
    let after = page(tab.act(&PageAction::UseTool {
        visit: "1".into(),
        site: "a.org".into(),
        name: "search".into(),
        input: json!({ "for": "books" }),
    }));
    assert_eq!(texts(&after), ["The page says: 2 books", "Hello"]);
    let call = calls.try_iter().find(|(method, _)| method == "WebMCP.invokeTool").unwrap().1;
    assert_eq!(call, json!({ "toolName": "search", "frameId": "F", "input": { "for": "books" } }));
}

#[test]
fn a_browser_that_ends_is_an_error_and_not_a_crash() {
    let (mut tab, _) = tab(|method, params| match method {
        "Page.navigate" => (vec![], json!("the end")),
        _ => site(method, params),
    });
    assert!(problem(tab.act(&open("https://a.org"))).contains("has stopped"));
    assert!(!tab.is_alive());
}

/// On Windows the salmos program is part of this, so its own tests do the same.
#[cfg(unix)]
#[test]
fn a_program_that_is_not_there_is_an_error() {
    let browser = super::connect(Some("/no/such/program".into()));
    let message = problem(browser("window", &open("https://a.org"), 100));
    assert!(message.contains("did not start") && message.contains("/no/such/program"), "{message}");
    assert!(problem(browser("window", &PageAction::Reload, 100)).contains("closed"));
}

#[test]
fn a_click_on_the_picture_becomes_a_click_on_the_page() {
    let (mut tab, calls) = tab(site);
    page(tab.act(&open("https://a.org")));
    calls.try_iter().count();
    let touches = vec![
        Touch::Press { x: 5, y: 6, clicks: 2 },
        Touch::Release { x: 5, y: 6 },
        Touch::Text("a".into()),
        Touch::Key("shift+tab".parse().unwrap()),
        Touch::Text("pasted".into()),
    ];
    // The Chromium of the test can't draw.
    assert!(problem(tab.act(&PageAction::Touch { touches })).contains("no picture"));
    let calls: Vec<_> = calls.try_iter().filter(|(name, _)| name.starts_with("Input.")).collect();
    let kinds: Vec<_> = calls
        .iter()
        .map(|(_, it)| it["type"].as_str().or(it["text"].as_str()).unwrap_or_default())
        .collect();
    let keys = ["keyDown", "keyUp", "keyDown", "keyUp", "pasted"];
    assert_eq!(kinds, [&["mouseMoved", "mousePressed", "mouseReleased"][..], &keys].concat());
    assert_eq!((&calls[1].1["x"], &calls[1].1["clickCount"]), (&json!(5), &json!(2)));
    assert_eq!((&calls[5].1["key"], &calls[5].1["modifiers"]), (&json!("Tab"), &json!(8)));
}

#[test]
fn a_page_has_the_pixels_of_the_screen_and_the_places_of_its_own() {
    let (mut tab, calls) = tab(site);
    page(tab.act(&open("https://a.org")));
    tab.set_scale(150).unwrap();
    tab.set_scale(150).unwrap();
    let touches = vec![Touch::Size { w: 640, h: 360 }, Touch::Wheel { x: 150, y: 303, dy: 40 }];
    let _ = tab.act(&PageAction::Touch { touches });
    let calls: Vec<_> = calls.try_iter().collect();
    let sizes = calls.iter().filter(|(name, _)| name == "Emulation.setDeviceMetricsOverride");
    let sizes: Vec<_> =
        sizes.map(|(_, it)| (it["width"].clone(), it["deviceScaleFactor"].clone())).collect();
    assert_eq!(sizes[1..], [(json!(760), json!(1.5)), (json!(640), json!(1.5))]);
    let wheel = calls.iter().find(|(name, _)| name == "Input.dispatchMouseEvent");
    let wheel = &wheel.unwrap().1;
    assert_eq!([&wheel["x"], &wheel["y"], &wheel["deltaY"]], [100, 202, 40]);
}

#[test]
fn a_stream_that_is_not_sharp_becomes_a_picture_that_is() {
    // The stream has red pictures, and Chromium started at another scale than the page has now.
    let look = |scale| {
        let (mut tab, _) = tab(|method, params| match method {
            "Page.captureScreenshot" => {
                let next = json!({ "data": RED, "sessionId": 5 });
                (vec![event("Page.screencastFrame", next)], json!({ "result": { "data": BLUE } }))
            }
            _ => site(method, params),
        });
        page(tab.act(&open("https://a.org")));
        tab.set_scale(scale).unwrap();
        tab.act(&PageAction::Look { wait: false }).unwrap();
        tab.act(&PageAction::Touch { touches: Vec::new() }).unwrap()
    };
    for (scale, color) in [(100, 0xff_0000), (200, 0xff)] {
        let Browsed::Picture(look) = look(scale) else { panic!("no picture") };
        assert_eq!(look.picture.pixels, [color], "{scale}");
    }
}

#[test]
fn a_window_that_a_page_opens_is_closed_for_a_tab_of_ours() {
    let (mut tab, calls) = tab(|method, params| match method {
        "Runtime.callFunctionOn" => {
            let new = json!({ "url": "https://b.org/", "userGesture": true });
            (vec![event("Page.windowOpen", new)], json!({ "result": {} }))
        }
        "Target.getTargets" => result(json!({ "targetInfos": [
            { "type": "page", "targetId": "T", "attached": true, "browserContextId": "Ours" },
            { "type": "page", "targetId": "New", "attached": false, "browserContextId": "Ours" },
            { "type": "page", "targetId": "Other", "attached": false, "browserContextId": "B" },
        ] })),
        _ => site(method, params),
    });
    page(tab.act(&open("https://a.org")));
    let link = PageLink { node: 7, url: String::new() };
    page(tab.act(&PageAction::Follow { visit: "1".into(), link, click: true }));
    let calls: Vec<_> = calls.try_iter().collect();
    let of = |name: &str| calls.iter().filter(|it| it.0 == name).map(|it| &it.1).next_back();
    assert_eq!(of("Target.closeTarget"), Some(&json!({ "targetId": "New" })));
    assert_eq!(of("Page.navigate"), Some(&json!({ "url": "https://a.org" })));
    assert_eq!(tab.next_window.as_deref(), Some("https://b.org/"));
}

#[test]
fn nobody_waits_for_the_picture_of_a_page_that_has_left() {
    let (mut tab, _) = tab(|method, params| match method {
        // The answer is for another call, so this one never gets any.
        "Page.captureScreenshot" => {
            let left = json!({ "frame": { "id": "F", "loaderId": "M" } });
            (vec![event("Page.frameNavigated", left)], json!({ "method": "Page.frameResized" }))
        }
        _ => site(method, params),
    });
    page(tab.act(&open("https://a.org")));
    let start = std::time::Instant::now();
    let click = PageAction::Touch { touches: vec![Touch::Release { x: 1, y: 1 }] };
    assert_eq!(tab.act(&click).unwrap(), Browsed::Nothing);
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn nobody_waits_for_a_page_that_is_gone() {
    let (mut tab, _) = tab(|method, params| match method {
        "Accessibility.getFullAXTree" => {
            let gone = event("Target.detachedFromTarget", json!({ "sessionId": "S" }));
            (vec![gone], json!({ "result": {} }))
        }
        _ => site(method, params),
    });
    let start = std::time::Instant::now();
    assert!(problem(tab.act(&open("https://a.org"))).contains("has stopped"));
    assert!(!tab.is_alive() && start.elapsed() < std::time::Duration::from_secs(5));
}

/// One red pixel, and a blue one.
const RED: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";
const BLUE: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYPgPAAEDAQAIicLsAAAAAElFTkSuQmCC";

#[test]
fn chromium_sends_a_picture_when_the_page_changes() {
    let (mut tab, calls) = tab(|method, params| match method {
        "Page.captureScreenshot" => {
            let next = json!({ "data": RED, "sessionId": 5 });
            (vec![event("Page.screencastFrame", next)], json!({ "result": { "data": BLUE } }))
        }
        _ => site(method, params),
    });
    page(tab.act(&open("https://a.org")));
    let colors = [false, true].map(|wait| match tab.act(&PageAction::Look { wait }) {
        Ok(Browsed::Picture(look)) => look.picture.pixels,
        other => panic!("{other:?}"),
    });
    assert_eq!(colors, [[0xff], [0xff_0000]]);
    let calls: Vec<_> = calls.try_iter().collect();
    let taken = calls.iter().find(|(name, _)| name == "Page.screencastFrameAck");
    assert_eq!(taken.map(|(_, params)| &params["sessionId"]), Some(&json!(5)));
}
