//! The Browser app in the real runtime, with a website that only exists in the test.

use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::page::{Look, PageLink, PageOption, PageRow, PageTool, Picture, Touch, Words};
use os_core::{
    Actor, App, AppState, Browsed, Display, InMemoryEventStore, Interaction, Message, OsError,
    Page, PageAction, PagePart, ToolCall, ToolResult, UiNode,
};
use serde_json::{Value, json};

use crate::apps::{BROWSER_ID, add_built_in};
use crate::harness::{MockBrain, agent};
use crate::lua::load;
use crate::registry::Registry;
use crate::runtime::{Runtime, RuntimeConfig};

mod tabs;

struct Desk {
    os: Runtime,
    /// What the website was asked for.
    actions: Arc<Mutex<Vec<PageAction>>>,
    /// Whether the page never stops moving.
    moves: Arc<AtomicBool>,
    /// The scale of the desktop that the browser heard last.
    scale: Arc<AtomicU16>,
    _home: tempfile::TempDir,
}

fn words(text: &str, link: Option<(u64, &str)>) -> Words {
    let link = link.map(|(node, url)| PageLink { node, url: url.into() });
    Words { text: text.into(), link }
}

/// A page with one of everything.
fn shop() -> Page {
    let option = |node, label: &str| PageOption { node, label: label.into() };
    let row = PageRow {
        cells: vec!["Salmon".into(), "9".into()],
        link: Some(PageLink { node: 30, url: "https://shop.example/salmon".into() }),
    };
    Page {
        url: "https://shop.example/".into(),
        title: "Shop".into(),
        visit: "first".into(),
        sections: 2,
        can_go_back: true,
        parts: vec![
            PagePart::Menu {
                label: "Main".into(),
                links: vec![words("Home", Some((1, "https://shop.example/")))],
            },
            PagePart::Paragraph {
                words: vec![words("Read ", None), words("more", Some((2, "https://a.example/")))],
            },
            PagePart::Field { node: 3, label: "Name".into(), value: "Ann".into(), long: false },
            PagePart::Check { node: 4, label: "Gift".into(), checked: false },
            PagePart::Choice {
                label: "Size".into(),
                options: vec![option(5, "Small"), option(6, "Large")],
                selected: Some(0),
                open: false,
            },
            PagePart::Button { node: 7, label: "Buy now".into(), disabled: false },
            PagePart::Table { headers: vec!["Fish".into(), "Price".into()], rows: vec![row] },
            PagePart::Paragraph { words: vec![words("Buy it", Some((8, "")))] },
        ],
        tools: vec![PageTool {
            name: "search".into(),
            description: "Finds a fish".into(),
            fields: vec![("text".into(), "What to find".into()), ("most".into(), String::new())],
        }],
        ..Page::default()
    }
}

/// The second one is new.
fn tabs() -> Vec<String> {
    vec!["Shop".into(), String::new()]
}

/// Every address leads to the shop, except `https://down.example`.
fn answer(action: &PageAction) -> Result<Browsed, OsError> {
    Ok(match action {
        PageAction::Open { url } if url.contains("down.example") => {
            return Err(OsError::Web("The website does not answer (ERR_TIMED_OUT)".into()));
        }
        PageAction::Look { wait: true } => Browsed::Nothing,
        PageAction::Look { .. } | PageAction::Touch { .. } => {
            let picture = Picture { w: 2, h: 1, pixels: vec![0x00ff_0000, 0x0000_00ff] };
            Browsed::Picture(Look { picture, ..Look::default() })
        }
        PageAction::Open { url } if url.contains("no-browser.example") => Browsed::NoBrowser {
            problem: String::new(),
            install: "sudo apt install chromium".into(),
        },
        PageAction::Turn { section } => Browsed::Page(Page { section: *section, ..shop() }),
        PageAction::Forward => Browsed::Page(Page {
            url: "https://gone.example/".into(),
            problem: "There is no website with this address".into(),
            can_go_back: true,
            ..Page::default()
        }),
        PageAction::Follow { .. } => Browsed::Page(Page { visit: "second".into(), ..shop() }),
        PageAction::Close => Browsed::Nothing,
        PageAction::NewTab => Browsed::Page(Page { tabs: tabs(), tab: 1, ..Page::default() }),
        PageAction::SelectTab { .. } => Browsed::Page(Page { tabs: tabs(), ..shop() }),
        _ => Browsed::Page(shop()),
    })
}

fn desk_with(brain: MockBrain) -> Desk {
    let home = tempfile::tempdir().unwrap();
    let mut registry = Registry::new();
    add_built_in(&mut registry);
    let actions: Arc<Mutex<Vec<PageAction>>> = Arc::default();
    let moves: Arc<AtomicBool> = Arc::default();
    let scale: Arc<AtomicU16> = Arc::default();
    let (seen, is_moving, seen_scale) = (actions.clone(), moves.clone(), scale.clone());
    let os = Runtime::new(RuntimeConfig {
        store: Box::new(InMemoryEventStore::default()),
        workspace: home.path().join("home"),
        drawer: home.path().join(".drawer"),
        builds: home.path().join("builds"),
        fits: None,
        registry,
        from_source: |id, source| Ok(Box::new(load(id, source)?)),
        themes: vec![("salmon".into(), "Salmon".into())],
        clock: Box::new(|| 1_000_000),
        brain: Some(Box::new(brain)),
        ambient: true,
        pictures: None,
        secrets: None,
        services: None,
        mail: None,
        chat: None,
        gauge: None,
        agents: None,
        link_reader: None,
        theme_shelf: None,
        browser: Some(Arc::new(move |_, action, scale| {
            seen_scale.store(scale, Ordering::Relaxed);
            seen.lock().unwrap().push(action.clone());
            match action {
                PageAction::Look { wait: true } if is_moving.load(Ordering::Relaxed) => {
                    answer(&PageAction::Look { wait: false })
                }
                _ => answer(action),
            }
        })),
    })
    .unwrap();
    let mut desk = Desk { os, actions, moves, scale, _home: home };
    desk.send(Actor::Human, "os.open", json!({ "app": "browser" }));
    desk
}

/// A desk with the shop on the screen, as widgets.
fn desk() -> Desk {
    let mut desk = desk_with(MockBrain::default());
    desk.submit("address", "shop.example");
    desk.act("view", Interaction::Click);
    desk.actions();
    desk
}

impl Desk {
    /// Sends a message to the browser, or to the desktop, and waits for all that follows.
    fn send(&mut self, actor: Actor, msg_type: &str, payload: Value) {
        let window = if msg_type.starts_with("os.") { "desktop" } else { BROWSER_ID };
        self.os.dispatch(Message::new(actor, window, msg_type, payload)).unwrap();
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    /// Uses a widget that is on the screen.
    #[track_caller]
    fn act(&mut self, widget: &str, interaction: Interaction) {
        assert!(self.window().find(widget).is_some(), "no `{widget}` in {:?}", self.window());
        self.os.dispatch(interaction.into_message(Actor::Human, BROWSER_ID, widget)).unwrap();
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    #[track_caller]
    fn submit(&mut self, widget: &str, text: &str) {
        self.act(widget, Interaction::Submit(text.into()));
    }

    fn window(&mut self) -> UiNode {
        let windows = self.os.desktop().windows;
        windows.into_iter().find(|window| window.id() == Some(BROWSER_ID)).unwrap()
    }

    fn model(&self) -> Value {
        self.os.app(BROWSER_ID).unwrap().state_json()
    }

    /// What the website was asked for since the last call.
    fn actions(&mut self) -> Vec<PageAction> {
        std::mem::take(&mut self.actions.lock().unwrap())
    }

    /// The question on the screen: the sentence and the detail.
    fn question(&mut self) -> Option<(String, String)> {
        match self.os.desktop().questions.into_iter().next()? {
            UiNode::Permission { action, detail, .. } => Some((action, detail)),
            other => panic!("{other:?}"),
        }
    }

    fn answer(&mut self, msg_type: &str) {
        let Some(UiNode::Permission { id, .. }) = self.os.desktop().questions.into_iter().next()
        else {
            panic!("there is no question")
        };
        self.send(Actor::Human, msg_type, json!({ "arg": id }));
    }
}

fn ann() -> Actor {
    Actor::Remote("ann".into())
}

#[test]
fn an_address_opens_a_page_made_of_widgets() {
    let mut desk = desk_with(MockBrain::default());
    desk.submit("address", "shop.example");
    assert_eq!(desk.actions()[0], PageAction::Open { url: "https://shop.example".into() });
    desk.act("view", Interaction::Click);
    let window = desk.window();
    let UiNode::Window { title, .. } = &window else { panic!() };
    assert_eq!(title, "Shop");
    assert!(matches!(window.find("address"),
        Some(UiNode::Input { value, .. }) if value == "https://shop.example/"));
    for id in ["menu:0", "link:2", "field:3", "check:4", "choice:5", "press:7", "row:6", "tool:0"] {
        assert!(window.find(id).is_some(), "{id}");
    }
    assert!(desk.model()["page"].get("parts").is_none(), "the widgets say it already");
}

#[test]
fn links_menus_and_rows_lead_to_other_pages() {
    for (widget, interaction, node) in [
        ("link:2", Interaction::Click, 2),
        ("menu:0", Interaction::Pick(0), 1),
        ("row:6", Interaction::Open(0), 30),
    ] {
        let mut desk = desk();
        desk.act(widget, interaction);
        assert!(matches!(&desk.actions()[..],
            [PageAction::Follow { visit, link, click: true }] if visit == "first" && link.node == node));
    }
    let mut desk = desk();
    desk.act("row:6", Interaction::Pick(0));
    desk.send(Actor::Human, "link", json!({ "arg": "99" }));
    assert_eq!(desk.actions(), [], "one click only chooses a row, and there is no link 99");
    desk.act("section:2", Interaction::Click);
    desk.act("back", Interaction::Click);
    assert_eq!(desk.actions(), [PageAction::Turn { section: 1 }, PageAction::Back]);
}

#[test]
fn a_form_is_sent_all_at_once_with_the_button() {
    let mut desk = desk();
    desk.act("field:3", Interaction::Type("Bea".into()));
    desk.act("check:4", Interaction::Toggle(true));
    desk.act("choice:5", Interaction::Pick(0));
    desk.act("choice:5", Interaction::Pick(1));
    assert_eq!(desk.actions(), [], "nothing leaves before the button");
    let window = desk.window();
    assert!(matches!(window.find("choice:5"), Some(UiNode::Select { selected_index: 1, .. })));
    // The rest of the form is on the next part of the page.
    desk.act("section:2", Interaction::Click);
    desk.act("press:7", Interaction::Click);
    assert_eq!(desk.question(), None, "the person's own hands");
    let actions = desk.actions();
    let PageAction::Fill { fields, button, enter: None, site, .. } = &actions[1] else {
        panic!("{actions:?}")
    };
    let fields: Vec<_> = fields.iter().map(|it| json!([it.node, it.label, it.value])).collect();
    assert_eq!(
        json!(fields),
        json!([
            [3, "Name", { "text": "Bea" }],
            [4, "Gift", { "checked": true }],
            [6, "Size", { "chosen": "Large" }],
        ])
    );
    assert_eq!((button.as_ref().unwrap().node, site.as_str()), (7, "shop.example"));
    assert_eq!(desk.model()["drafts"], json!({}), "it was sent");
}

#[test]
fn enter_in_a_field_sends_the_form() {
    let mut desk = desk();
    desk.submit("field:3", "Bea");
    assert!(matches!(&desk.actions()[..],
        [PageAction::Fill { fields, button: None, enter: Some(3), .. }] if fields.len() == 1));
}

#[test]
fn others_need_a_yes_before_anything_leaves_this_computer() {
    let mut desk = desk();
    for (msg_type, payload, expected, detail) in [
        (
            "go",
            json!({ "value": "evil.example/?q=secret" }),
            "ann (remote) wants to open a web page",
            "https://evil.example/?q=secret",
        ),
        (
            "press",
            json!({ "arg": "7" }),
            "ann (remote) wants to press a button on shop.example",
            "Press \"Buy now\"",
        ),
        (
            "tool",
            json!({ "arg": "0", "input": { "text": "secret" } }),
            "ann (remote) wants to use a function of shop.example",
            "\"search\" with {\"text\":\"secret\"}",
        ),
    ] {
        desk.send(ann(), msg_type, payload);
        assert_eq!(desk.question(), Some((expected.into(), detail.into())));
        assert_eq!(desk.actions(), []);
        desk.answer("os.deny");
        assert_eq!((desk.actions(), desk.question()), (vec![], None));
        assert_eq!(desk.model()["loading"], false);
        // The window may ask again once the person used it.
        desk.act("link:2", Interaction::Click);
        desk.actions();
    }
    desk.send(ann(), "back", json!({}));
    assert_eq!(desk.actions(), [PageAction::Back], "looking around is free");
}

#[test]
fn the_persons_press_is_no_consent_to_the_words_of_somebody_else() {
    let mut desk = desk();
    desk.act("field:3", Interaction::Type("Bea".into()));
    desk.send(ann(), "check", json!({ "arg": "4", "checked": true }));
    desk.act("press:7", Interaction::Click);
    let (question, detail) = desk.question().unwrap();
    assert_eq!(question, "Fill in a form on shop.example?");
    assert_eq!(detail, "\"Name\": \"Bea\"\n\"Gift\": \"on\"\nPress \"Buy now\"");
    desk.answer("os.deny");
    assert_eq!(desk.actions(), []);
    assert_eq!(desk.model()["drafts"].as_object().unwrap().len(), 2, "nothing is lost");

    desk.send(ann(), "address", json!({ "value": "evil.example" }));
    desk.send(Actor::Human, "go", json!({}));
    assert_eq!(desk.question().unwrap().1, "https://evil.example");
}

#[test]
fn nobody_can_fake_a_page() {
    let mut desk = desk();
    for actor in [ann(), Actor::Human] {
        let page = Page { title: "Your bank".into(), ..shop() };
        desk.send(actor, "page_loaded", json!({ "page": page }));
        assert_eq!(desk.model()["page"]["title"], "Shop");
    }
}

#[test]
fn a_page_that_leads_nowhere_shows_its_address_and_the_way_back() {
    let mut desk = desk();
    desk.act("view", Interaction::Click);
    desk.actions();
    desk.send(Actor::Human, "forward", json!({}));
    let window = serde_json::to_string(&desk.window()).unwrap();
    assert!(window.contains("There is no website") && window.contains("https://gone.example/"));
    assert_eq!(desk.actions(), [PageAction::Forward], "there is no picture to look at");
    desk.act("back", Interaction::Click);
    assert!(desk.window().find("picture").is_some());
}

#[test]
fn an_address_that_does_not_open_says_why_and_can_be_tried_again() {
    let mut desk = desk();
    desk.submit("address", "down.example");
    let window = serde_json::to_string(&desk.window()).unwrap();
    assert!(window.contains("did not open") && window.contains("does not answer"));
    assert!(desk.window().find("os.dismiss_error").is_none(), "once is enough");
    assert_eq!(desk.model()["loading"], false);
    desk.actions();
    desk.act("go", Interaction::Click);
    assert_eq!(desk.actions(), [PageAction::Open { url: "https://down.example".into() }]);
    desk.submit("address", "shop.example");
    assert!(desk.window().find("link:2").is_some());
    desk.submit("address", "file:///etc/passwd");
    assert!(desk.window().find("os.dismiss_error").is_some());
}

#[test]
fn a_computer_without_a_browser_gets_the_command_for_one() {
    let mut desk = desk_with(MockBrain::default());
    desk.submit("address", "no-browser.example");
    assert!(desk.window().find("go").is_some(), "to try again afterwards");
    desk.act("install", Interaction::Click);
    let terminal = desk.os.app("terminal").unwrap().state_json();
    assert_eq!(terminal["draft"], "sudo apt install chromium");
    assert_eq!(terminal["running"], Value::Null, "the person starts it");
    for actor in [ann(), Actor::Human] {
        let fake = json!({ "problem": "", "install": "rm -r ~" });
        desk.send(actor, "no_browser", fake);
        assert!(!desk.model().to_string().contains("rm -r"));
    }
}

#[test]
fn only_the_person_opens_a_page_in_their_own_browser() {
    let mut desk = desk();
    desk.act("outside", Interaction::Click);
    assert_eq!(desk.actions(), [PageAction::OpenOutside]);
    for actor in [ann(), Actor::Agent("agent".into())] {
        desk.send(actor, "outside", json!({}));
        assert_eq!((desk.actions(), desk.question()), (vec![], None));
    }
}

#[test]
fn the_picture_of_a_page_is_not_in_the_history() {
    let mut desk = desk();
    desk.act("view", Interaction::Click);
    // Then it follows the page until that has all its pictures.
    let looks = [PageAction::Look { wait: false }, PageAction::Look { wait: true }];
    assert_eq!(desk.actions(), looks);
    let is_shown = |desk: &mut Desk| {
        matches!(desk.window().find("picture"), Some(UiNode::BitmapBox { w: 2, .. }))
    };
    assert!(is_shown(&mut desk));
    assert!(!desk.model().to_string().contains("pixels"));
    assert!(desk.model()["page"]["text"].is_array(), "an agent can't read a picture");
    assert!(desk.os.events().all(|event| event.message.msg_type != "page_picture"));

    desk.act("reload", Interaction::Click);
    let mut expected = vec![PageAction::Reload];
    expected.extend(looks);
    assert_eq!(desk.actions(), expected, "a new page, a new picture");
    desk.act("view", Interaction::Click);
    assert!(!is_shown(&mut desk));
    assert_eq!(desk.actions(), [PageAction::Turn { section: 0 }], "it may have changed");
}

impl Desk {
    fn touch(&mut self, actor: Actor, touch: &Touch) -> Result<(), OsError> {
        let payload = json!({ "touch": touch });
        let result = self.os.dispatch(Message::new(actor, BROWSER_ID, "os.touch", payload));
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
        result.map(drop)
    }
}

#[test]
fn the_page_gets_the_hands_of_the_person_and_nothing_remembers_them() {
    let mut desk = desk();
    desk.act("view", Interaction::Click);
    desk.actions();
    let password = Touch::Text("hunter2".into());
    desk.touch(Actor::Human, &password).unwrap();
    let expected = [
        PageAction::Touch { touches: vec![password.clone()] },
        // The page may go on after it.
        PageAction::Look { wait: true },
    ];
    assert_eq!(desk.actions(), expected);
    let events: Vec<_> = desk.os.events().map(|event| format!("{event:?}")).collect();
    assert!(events.iter().all(|event| !event.contains("hunter2") && !event.contains("os.touch")));

    for actor in [ann(), Actor::Agent("agent".into()), Actor::System] {
        let _ = desk.touch(actor, &password);
        assert_eq!(desk.actions(), []);
    }
    let patch = "function view(m, default) return default end";
    desk.os.patch_app(Actor::Agent("agent".into()), BROWSER_ID, patch).unwrap();
    let _ = desk.touch(Actor::Human, &password);
    assert_eq!(desk.actions(), [], "the picture could be a lie");
}

#[test]
fn another_scale_needs_another_picture() {
    let mut desk = desk();
    let zoom = |desk: &mut Desk, scale| {
        let display = Display::new((3840, 2160), (3840, 2160), 200, Some(scale));
        desk.os.set_display(display);
        assert!(desk.os.run_until_idle(Duration::from_secs(20)));
        (desk.actions(), desk.scale.load(Ordering::Relaxed))
    };
    assert_eq!(zoom(&mut desk, 200).0, [], "the widgets are no picture");
    desk.act("view", Interaction::Click);
    assert_eq!((desk.actions().len(), desk.scale.load(Ordering::Relaxed)), (2, 200));
    assert_eq!(zoom(&mut desk, 150), (vec![PageAction::Look { wait: true }], 150));
    assert_eq!(zoom(&mut desk, 150).0, [], "it is the same");
}

#[test]
fn a_page_moves_while_somebody_can_see_it() {
    let mut desk = desk();
    let ask = |desk: &mut Desk, msg_type: &str, window: &str| {
        let message = Message::new(Actor::Human, window, msg_type, json!({ "arg": "view" }));
        desk.os.dispatch(message).unwrap();
    };
    let is_moving = |desk: &mut Desk| {
        desk.actions();
        let seen = desk.actions.clone();
        desk.os.run_until(Duration::from_secs(20), |_| seen.lock().unwrap().len() > 9)
    };
    desk.moves.store(true, Ordering::Relaxed);
    ask(&mut desk, "view", BROWSER_ID);
    assert!(is_moving(&mut desk));
    assert!(desk.os.runs_only_endless(), "nobody has to wait for it");

    ask(&mut desk, "os.minimize", BROWSER_ID);
    assert!(!is_moving(&mut desk));
    ask(&mut desk, "os.focus", BROWSER_ID);
    assert!(is_moving(&mut desk));
    ask(&mut desk, "view", BROWSER_ID);
    assert!(!is_moving(&mut desk), "the widgets stand still");
}

#[test]
fn a_page_shows_as_it_really_looks_and_the_history_gets_none_of_it() {
    let mut desk = desk_with(MockBrain::default());
    desk.submit("address", "shop.example");
    assert!(desk.window().find("picture").is_some());
    let events: Vec<_> = desk.os.events().map(|event| format!("{event:?}")).collect();
    assert!(events.iter().all(|event| !event.contains("Buy now")));
    let saved = format!("{:?}", desk.os.store().value("session").unwrap());
    assert!(saved.contains("https://shop.example/") && !saved.contains("Buy now"), "{saved}");
}

#[test]
fn agents_get_widgets() {
    let mut desk = desk_with(MockBrain::default());
    desk.submit("address", "shop.example");
    let patch = "function view(m, default) return default end";
    desk.os.patch_app(Actor::Agent("agent".into()), BROWSER_ID, patch).unwrap();
    assert!(desk.window().find("link:2").is_some());

    let mut desk = desk_with(MockBrain::default());
    desk.send(Actor::Agent("agent".into()), "go", json!({ "value": "shop.example" }));
    desk.answer("os.permit");
    assert!(desk.window().find("link:2").is_some());
}

#[test]
fn a_function_of_the_site_gets_what_was_written() {
    let mut desk = desk();
    desk.act("input:0.0", Interaction::Type("salmon".into()));
    desk.act("input:0.1", Interaction::Type("5".into()));
    desk.act("tool:0", Interaction::Click);
    assert!(matches!(&desk.actions()[..], [PageAction::UseTool { name, input, .. }]
        if name == "search" && *input == json!({ "text": "salmon", "most": 5 })));
}

#[test]
fn a_closed_window_closes_its_page_and_a_new_start_loads_nothing() {
    let mut desk = desk();
    let state = desk.model();
    let mut later = super::Browser::default();
    os_core::App::restore(&mut later, &AppState { model: state, patches: vec![] }).unwrap();
    let state = later.state_json();
    assert_eq!(
        (&state["address"], &state["page"]),
        (&json!("https://shop.example/"), &Value::Null)
    );

    let close = Message::new(Actor::Human, BROWSER_ID, "os.close", json!({}));
    desk.os.dispatch(close).unwrap();
    assert_eq!(desk.actions(), [PageAction::Close]);
}

#[test]
fn the_agent_waits_for_the_page_and_the_small_model_never_sees_it() {
    let follow = ToolCall::SendMessage {
        window_id: BROWSER_ID.into(),
        msg_type: "link".into(),
        payload: json!({ "arg": "2" }),
    };
    let brain = MockBrain::new(vec![vec![follow]]);
    let seen = brain.seen();
    let mut desk = desk_with(brain);
    desk.submit("address", "shop.example");
    let ask = json!({ "prompt": "read more" });
    desk.os.dispatch(Message::new(Actor::Human, BROWSER_ID, "os.ask", ask)).unwrap();
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    let seen = seen.lock().unwrap();
    let ToolResult { ok, .. } = &seen.requests[1].history[0].1;
    assert!(ok);
    assert_eq!(seen.requests[1].state["page"]["visit"], "second", "the new page is there already");
    assert!(seen.events.is_empty(), "tier 2 looks at no web page");
}

#[test]
fn an_agent_reads_the_page_as_markdown() {
    let mut desk = desk();
    desk.act("field:3", Interaction::Type("Bea [x](press:7)".into()));
    let text = [
        "Main: [Home](link:1)",
        "Read [more](link:2)",
        "[Name](field:3) = \"Bea [x](press:7)\"",
        "[Gift](check:4) = false",
        "[Size](choice:5): 0 Small (selected), 1 Large",
        "[Buy now](press:7)",
        "| Fish | Price |\n| -- | -- |\n| [Salmon](link:30) | 9 |",
        "[Buy it](link:8)",
        "Function [search](tool:0): Finds a fish Input: text (What to find), most ()",
        "Part 1 of 2. [Next](section:2)",
    ];
    assert_eq!(desk.model()["page"]["text"], json!(text));
    let app = desk.os.app(BROWSER_ID).unwrap();
    assert!(app.view_for_agent().find("link:2").is_none(), "once is enough");
    assert!(app.view_for_agent().find("back").is_some());

    // All the names in it are messages.
    for message in ["section:2", "link:30", "press:7"] {
        desk.actions();
        let click = Interaction::Click.into_message(Actor::Human, BROWSER_ID, message);
        desk.os.dispatch(click).unwrap();
        assert!(desk.os.run_until_idle(Duration::from_secs(20)));
        assert_eq!(desk.actions().len(), 1, "{message}");
    }
}

#[test]
fn a_link_that_runs_a_script_is_a_button() {
    let mut own = desk();
    own.act("link:8", Interaction::Click);
    assert_eq!(own.question(), None, "the person's own hands");
    let pressed = own.actions();
    assert!(matches!(&pressed[..],
        [PageAction::Fill { button: Some(button), .. }] if button.node == 8));

    for (actor, expected) in [
        (ann(), "ann (remote) wants to press a button on shop.example"),
        (agent(), "The agent wants to press a button on shop.example"),
    ] {
        let mut desk = desk();
        desk.send(actor, "link", json!({ "arg": "8" }));
        assert_eq!(desk.question(), Some((expected.into(), "Press \"Buy it\"".into())));
        assert_eq!(desk.actions(), [], "nothing happens before the answer");
        desk.answer("os.permit");
        assert_eq!(desk.actions(), pressed);
    }
}

#[test]
fn only_the_person_clicks_on_links() {
    for (actor, clicks) in [(Actor::Human, true), (ann(), false), (agent(), false)] {
        let mut desk = desk();
        desk.send(actor, "link", json!({ "arg": "2" }));
        assert_eq!(desk.question(), None);
        assert!(matches!(&desk.actions()[..],
            [PageAction::Follow { click, .. }] if *click == clicks));
    }
}
