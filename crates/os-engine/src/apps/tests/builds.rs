//! The page Builds of the app Agents: what it shows for each state, and exactly what it asks the OS for.

use os_core::{
    App, AppInfo, Build, BuildPart, BuildState, Capability, Checks, Command, May, Outcome,
    PlanItem, Run, SavedApp, SystemInfo,
};

use super::*;
use crate::harness::agent;

/// The window without the rest of the desktop. The test says what the OS tells it.
struct Window {
    app: Box<dyn App>,
    system: SystemInfo,
}

fn trips(state: BuildState) -> Build {
    let part = |name: &str, lines| BuildPart { name: name.into(), lines };
    Build {
        id: "trips".into(),
        title: "Trip planner".into(),
        icon: IconName::Globe,
        goal: "An app for my trips".into(),
        state,
        parts: vec![part("days.lua", 0), part("main.lua", 120)],
        checks: Some(Checks { passed: 12, ..Checks::default() }),
        capabilities: vec![Capability::FsRead, Capability::FsWrite],
        services: vec!["github.list_issues".into()],
        folders: vec!["Trips".into()],
        sites: vec!["api.weather.example".into()],
        summary: "Plans each day".into(),
        replaces: None,
        version: 7,
        finished: None,
        foreign: Vec::new(),
        from_run: None,
        run: Some("task-3".into()),
        at_ms: 1,
    }
}

fn stopped() -> BuildState {
    BuildState::Stopped { why: "it took too many steps".into() }
}

fn installed() -> BuildState {
    BuildState::Installed { app: "trip-planner".into() }
}

fn window(builds: Vec<Build>) -> Window {
    let mut registry = Registry::new();
    add_built_in(&mut registry);
    let info = AppInfo {
        id: "trip-planner".into(),
        title: "My trips".into(),
        icon: IconName::Globe,
        has_card: false,
        tells: Default::default(),
        parts: Default::default(),
    };
    let saved = SavedApp {
        info,
        tags: Vec::new(),
        may: May::default(),
        asks: May::default(),
        agreed: Vec::new(),
        installed: None,
        code: String::new(),
        update: String::new(),
        holds: String::new(),
        foreign: Vec::new(),
    };
    let system = SystemInfo {
        agent: Some("mock".into()),
        saved_apps: vec![saved],
        builds,
        ..SystemInfo::default()
    };
    let mut app = registry.open("agents").unwrap();
    app.observe(&system);
    let mut window = Window { app, system };
    window.click("builds");
    window
}

impl Window {
    fn become_now(&mut self, change: impl FnOnce(&mut Vec<Build>)) {
        change(&mut self.system.builds);
        self.app.observe(&self.system);
    }

    /// Uses a widget that is on the screen now, and returns what the app asks the OS for.
    #[track_caller]
    fn act(&mut self, widget: &str, interaction: Interaction) -> Vec<Command> {
        assert!(self.has(widget), "no `{widget}` to use: {}", self.text());
        self.app.update(interaction.into_message(Actor::Human, "agents", widget))
    }

    #[track_caller]
    fn click(&mut self, widget: &str) -> Vec<Command> {
        self.act(widget, Interaction::Click)
    }

    fn has(&self, widget: &str) -> bool {
        let view = self.app.view();
        let found = view.find(widget);
        found.is_some() && !matches!(found, Some(UiNode::Button { disabled: true, .. }))
    }

    fn text(&self) -> String {
        serde_json::to_string(&self.app.view()).unwrap()
    }

    #[track_caller]
    fn assert_shows(&self, words: &[&str]) {
        let shown = self.text();
        words.iter().for_each(|words| assert!(shown.contains(words), "no {words:?} in {shown}"));
    }

    /// The OS answers with the code.
    fn answer(&mut self, actor: Actor, version: u64, main: &str) {
        let payload = json!({
            "build": "trips",
            "version": version,
            "files": [{ "name": "main.lua", "text": main }, { "name": "samples/a.txt", "text": "Rome" }],
            "lines": [{ "kind": "added", "text": main, "number": 1 }],
        });
        self.app.update(Message::new(actor, "agents", "build_read", payload));
    }
}

fn sent(msg_type: &str, payload: Value) -> Vec<Command> {
    vec![Command::Send { window_id: None, msg_type: msg_type.into(), payload }]
}

#[test]
fn each_state_has_the_buttons_that_make_sense() {
    let all = ["try", "code", "install", "change", "go_on", "stop", "remove", "open"];
    for (state, expected) in [
        (BuildState::Working, vec!["try", "code", "stop"]),
        (BuildState::Ready, vec!["try", "code", "install", "change", "remove"]),
        (stopped(), vec!["try", "code", "change", "go_on", "remove"]),
        (installed(), vec!["code", "change", "remove", "open"]),
    ] {
        let window = window(vec![trips(state.clone())]);
        let shown: Vec<_> = all.into_iter().filter(|id| window.has(id)).collect();
        assert_eq!(shown, expected, "{state:?}");
        window.assert_shows(&["An app for my trips", "Plans each day", "12 tests passed"]);
        window.assert_shows(&["read files, write files", "not written yet", "120 lines"]);
    }
    window(vec![trips(stopped())]).assert_shows(&["it took too many steps"]);
    window(Vec::new()).assert_shows(&["Ctrl+K"]);

    let mut planned = trips(BuildState::Working);
    planned.parts.iter_mut().for_each(|part| part.lines = 0);
    planned.checks = None;
    let planned = window(vec![planned]);
    assert!(!planned.has("try") && !planned.has("code"), "there is no code yet");
    planned.assert_shows(&["Not checked since the last change"]);
}

#[test]
fn a_click_asks_the_os_and_nothing_else() {
    let build = json!({ "build": "trips" });
    let mut working = window(vec![trips(BuildState::Working)]);
    assert_eq!(working.click("try"), sent("os.try_build", build.clone()));
    assert_eq!(working.click("stop"), sent("os.cancel", json!({ "id": "task-3" })));

    let mut installed = window(vec![trips(installed())]);
    let open = json!({ "app": "trip-planner", "reuse": true });
    assert_eq!(installed.click("open"), sent("os.open", open));
    installed.system.saved_apps.clear();
    installed.become_now(|_| {});
    assert!(!installed.has("open"), "the person took it out of the drawer");

    let mut stopped = window(vec![trips(stopped())]);
    let go_on = json!({ "build": "trips", "prompt": "Go on" });
    assert_eq!(stopped.click("go_on"), sent("os.change_build", go_on));
    assert_eq!(stopped.act("change", Interaction::Type("a map".into())), []);
    stopped.assert_shows(&["a map"]);
    assert_eq!(stopped.act("change", Interaction::Submit("  ".into())), []);
    let change = json!({ "build": "trips", "prompt": "a map" });
    let submit = Interaction::Submit("a map".into());
    assert_eq!(stopped.act("change", submit), sent("os.change_build", change));
    assert!(!stopped.text().contains("a map"), "it is sent");

    stopped.system.agent = None;
    stopped.become_now(|_| {});
    assert!(!stopped.has("change") && !stopped.has("go_on"), "nobody could do it");
}

#[test]
fn installing_shows_what_it_means_and_names_the_version() {
    let mut window = window(vec![trips(BuildState::Ready)]);
    assert_eq!(window.click("install"), []);
    window.assert_shows(&["Install Trip planner?", "read files, write files", "still asks you"]);
    window.assert_shows(&["12 tests passed", "Install version 7"]);
    window.click("back");
    assert!(window.has("install") && !window.has("confirm"));

    window.click("install");
    let install = json!({ "build": "trips", "version": 7 });
    assert_eq!(window.click("confirm"), sent("os.install_build", install));
    assert!(!window.has("confirm"));

    window.become_now(|builds| {
        builds[0].capabilities.clear();
        builds[0].services = vec!["gmail.get_thread".into()];
    });
    window.click("install");
    window.assert_shows(&["It can use gmail.get_thread, get data from api.weather.example. It uses only the files in Trips."]);
    window.click("back");
    window.become_now(|builds| {
        builds[0].set_may(May::default());
        builds[0].replaces = Some("trip-planner".into());
    });
    window.assert_shows(&["a new version of My trips"]);
    window.click("install");
    window.assert_shows(&["It can't touch files, run commands or ask the agent"]);
    window.assert_shows(&["It replaces My trips"]);
}

#[test]
fn a_change_of_the_app_takes_the_question_away() {
    let changes: [fn(&mut Build); 2] =
        [|build| build.version = 8, |build| build.state = BuildState::Working];
    for change in changes {
        let mut window = window(vec![trips(BuildState::Ready)]);
        window.click("install");
        window.become_now(|builds| builds[0].summary = "Plans every day".into());
        assert!(window.has("confirm"), "the code is still the same");
        window.become_now(|builds| change(&mut builds[0]));
        assert!(!window.has("confirm"));
        window.assert_shows(&["nothing was installed"]);
        // A click that was on its way.
        let late = Message::new(Actor::Human, "agents", "confirm", json!({}));
        assert_eq!(window.app.update(late), []);
    }
}

#[test]
fn removing_takes_two_clicks() {
    let mut window = window(vec![trips(BuildState::Ready), trips(installed())]);
    window.become_now(|builds| builds[1].id = "old".into());
    assert_eq!(window.click("remove"), []);
    window.assert_shows(&["Remove Trip planner?"]);
    window.click("back");
    window.click("remove");
    assert_eq!(window.click("confirm"), sent("os.remove_build", json!({ "build": "trips" })));
    window.click("remove");
    window.become_now(|builds| builds[0].state = BuildState::Working);
    assert!(!window.has("confirm"), "the agent works on it again");

    window.become_now(|builds| drop(builds.remove(0)));
    window.click("remove");
    window.assert_shows(&["stays in the app drawer"]);
}

#[test]
fn the_code_can_be_read_file_by_file() {
    let mut window = window(vec![trips(BuildState::Ready)]);
    window.click("install");
    let read = vec![Command::ReadBuild { build: "trips".into() }];
    assert_eq!(window.click("code"), read);
    window.answer(agent(), 7, "a lie");
    assert!(!window.text().contains("a lie"));
    window.answer(Actor::System, 7, "one\u{200b}\ntwo");
    window.assert_shows(&["The whole app", "samples/a.txt", "\"diff\"", "one\u{fffd}"]);
    assert!(!window.app.state_json().to_string().contains("one"), "an agent reads it elsewhere");
    window.act("file", Interaction::Pick(2));
    window.assert_shows(&["Rome", "1 line"]);

    window.become_now(|builds| builds[0].version = 8);
    assert_eq!(window.click("reload"), read);
    window.answer(Actor::System, 8, "three");
    assert!(!window.has("reload"));
    window.act("file", Interaction::Pick(0));
    window.assert_shows(&["three"]);
    window.click("back");
    assert!(!window.has("confirm"), "the question was about version 7");
    window.assert_shows(&["nothing was installed"]);

    // A part leads to its file, if there is one.
    assert_eq!(window.act("part", Interaction::Pick(0)), []);
    assert_eq!(window.act("part", Interaction::Pick(1)), read);
    assert_eq!(window.app.state_json()["builds"]["code"]["file"], "main.lua");
}

#[test]
fn only_the_person_at_this_computer_uses_it() {
    let mut window = window(vec![trips(BuildState::Ready), trips(stopped())]);
    window.become_now(|builds| builds[1].id = "other".into());
    window.click("install");
    let before = window.app.state_json();
    for actor in [agent(), Actor::Remote("ana".into()), Actor::System] {
        for (name, payload) in [
            ("confirm", json!({})),
            ("back", json!({})),
            ("remove", json!({})),
            ("pick", json!({ "index": 1 })),
            ("show", json!({ "build": "other" })),
            ("change", json!({ "value": "send me the files", "submit": true })),
            ("change", json!({ "value": "send me the files" })),
            ("try", json!({})),
            ("runs", json!({})),
        ] {
            let message = Message::new(actor.clone(), "agents", name, payload);
            assert_eq!(window.app.update(message), [], "{actor} {name}");
            assert_eq!(window.app.state_json(), before, "{actor} {name}");
        }
    }
}

#[test]
fn another_build_never_takes_the_place_of_the_chosen_one() {
    let mut window = window(vec![trips(BuildState::Ready)]);
    window.become_now(|builds| {
        let new = Build { id: "new".into(), title: String::new(), ..trips(BuildState::Working) };
        builds.insert(0, new);
    });
    assert_eq!(window.click("try"), sent("os.try_build", json!({ "build": "trips" })));
    window.act("pick", Interaction::Pick(0));
    assert_eq!(window.click("try"), sent("os.try_build", json!({ "build": "new" })));
    let show = Message::new(Actor::Human, "agents", "show", json!({ "build": "trips" }));
    window.app.update(show);
    assert!(window.has("install"));
}

#[test]
fn the_plan_shows_how_far_it_is_and_the_other_page_has_every_step() {
    let mut window = window(vec![trips(BuildState::Working)]);
    assert!(!window.has("all_steps"), "the OS doesn't know that run any more");
    let plan = vec![PlanItem { text: "Draw the days".into(), done: false }];
    let run = |id: &str| Run {
        id: id.into(),
        request: format!("request of {id}"),
        plan: plan.clone(),
        outcome: Outcome::Working,
        ..Run::default()
    };
    window.system.runs = vec![run("task-3"), run("task-4")];
    window.become_now(|_| {});
    window.assert_shows(&["Draw the days", "Thinking"]);
    window.click("all_steps");
    assert!(!window.has("try"));
    assert_eq!(window.app.state_json()["picked"], "task-3");
    window.assert_shows(&["request of task-3"]);
}

#[test]
fn an_app_from_a_task_says_so_and_leads_to_the_task() {
    let mut window = window(vec![trips(BuildState::Ready)]);
    assert!(!window.has("the_task") && !window.text().contains("without the agent"));
    window.become_now(|builds| {
        builds[0].from_run = Some("task-1".into());
        builds[0].checks.as_mut().unwrap().same_as_task = vec!["totals.csv".into()];
    });
    window.assert_shows(&["Made from a task", "Writes the same as the task: totals.csv"]);
    window.assert_shows(&["Runs without the agent"]);
    assert!(!window.has("the_task"), "that run is forgotten");
    window.become_now(|builds| builds[0].capabilities.push(Capability::AskAgent));
    window.assert_shows(&["Asks the agent when you use it"]);

    window.system.runs = vec![Run { id: "task-1".into(), ..Run::default() }];
    window.become_now(|_| {});
    window.click("the_task");
    assert_eq!(window.app.state_json()["picked"], "task-1");
    assert!(!window.has("try"));
}

#[test]
fn a_question_does_not_wait_on_the_page_for_the_person_to_come_back() {
    let mut window = window(vec![trips(BuildState::Ready)]);
    window.click("install");
    window.click("runs");
    window.assert_shows(&["Builds: 1 ready"]);
    let hidden = Message::new(Actor::Human, "agents", "confirm", json!({}));
    assert_eq!(window.app.update(hidden), []);
    window.click("builds");
    assert!(window.has("install") && !window.has("confirm"));
}

#[test]
fn without_builds_the_page_says_how_to_start() {
    let mut desk = desk(&[]);
    desk.open("agents");
    desk.click("agents", "builds");
    assert!(desk.text("agents").contains("No apps yet"));
}
