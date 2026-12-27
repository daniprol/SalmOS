//! Two or more whole computers in one test, over the real network inside of this one.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use os_adapters::ui::Themes;
use os_core::{Actor, Brain, Desktop, Display, InMemoryEventStore, Message, ToolCall, UiNode};
use os_engine::apps;
use os_engine::harness::MockBrain;
use os_engine::registry::Registry;
use os_engine::runtime::RuntimeConfig;
use serde_json::{Value, json};

use super::*;

const PATIENCE: Duration = Duration::from_secs(20);

struct Computer {
    runtime: Runtime,
    sharing: Sharing,
    devices: Devices,
    woke: Receiver<()>,
    folder: tempfile::TempDir,
}

impl Computer {
    fn new(name: &str, brain: Option<Box<dyn Brain>>) -> Computer {
        let folder = tempfile::tempdir().unwrap();
        let mut registry = Registry::new();
        apps::add_built_in(&mut registry);
        let store = Box::new(InMemoryEventStore::default());
        let bare = RuntimeConfig::bare(folder.path(), store, registry);
        let runtime = Runtime::new(RuntimeConfig { brain, ..bare }).unwrap();
        Computer::with(name, runtime, folder)
    }

    fn with(name: &str, mut runtime: Runtime, folder: tempfile::TempDir) -> Computer {
        runtime.suggest_device_name(name).unwrap();
        let (sender, woke) = channel();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = sender.send(());
        });
        let keys = DeviceKeys::open(&folder.path().join("devices.json")).unwrap();
        let devices = Devices::new(keys, wake.clone()).unwrap();
        let address = Some("quic://127.0.0.1:0");
        let nearby = "127.0.0.1:0".parse().unwrap();
        let sharing = Sharing::new(address, devices.identity(), nearby, wake).unwrap();
        Computer { runtime, sharing, devices, woke, folder }
    }

    /// The same as the window does.
    fn step(&mut self) {
        self.runtime.run_until_idle(Duration::ZERO);
        for message in self.sharing.received() {
            let _ = self.runtime.dispatch(message);
        }
        self.devices.step(&mut self.runtime, &mut self.sharing).unwrap();
        self.sharing.follow(&mut self.runtime, &self.devices);
        self.sharing.publish(&mut self.runtime).unwrap();
    }

    fn send(&mut self, window: &str, msg_type: &str, payload: Value) {
        let message = Message::new(Actor::Human, window, msg_type, payload);
        if let Some(message) = self.devices.send(message) {
            self.runtime.dispatch(message).unwrap();
        }
    }

    fn screen(&mut self) -> Desktop {
        let own = self.runtime.desktop();
        let display = Display::new((1280, 720), (1280, 720), 100, None);
        self.devices.shown(own, &self.runtime, &Themes::built_in(), display)
    }

    fn windows(&mut self) -> Vec<String> {
        self.screen().windows.iter().filter_map(UiNode::id).map(String::from).collect()
    }

    fn other(&self) -> DeviceNow {
        self.runtime.system_info().devices.others[0].1
    }

    fn other_id(&self) -> String {
        self.runtime.devices()[0].id.clone()
    }
}

/// Goes on until both are where they should be.
fn until(
    a: &mut Computer,
    b: &mut Computer,
    what: &str,
    is_there: impl Fn(&mut Computer, &mut Computer) -> bool,
) {
    let deadline = Instant::now() + PATIENCE;
    loop {
        a.step();
        b.step();
        if is_there(a, b) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{what}: {:?}, {:?}",
            a.runtime.pairing(),
            b.runtime.pairing()
        );
        // Either of them may have news.
        let _ = a.woke.recv_timeout(Duration::from_millis(5));
        let _ = b.woke.try_recv();
    }
}

fn show_words(desk: &mut Computer) -> (String, String) {
    desk.send("desktop", "os.add_device", json!({}));
    desk.step();
    match desk.runtime.pairing() {
        Pairing::Shows { words, address } => {
            let port = address.rsplit(':').next().unwrap();
            (words.clone(), format!("127.0.0.1:{port}"))
        }
        other => panic!("{other:?}"),
    }
}

fn pair(desk: &mut Computer, laptop: &mut Computer, along: Value) {
    let (words, address) = show_words(desk);
    laptop.send("desktop", "os.join_device", json!({ "words": format!("{words} at {address}") }));
    until(desk, laptop, "ask", |desk, _| matches!(desk.runtime.pairing(), Pairing::Asks { .. }));
    assert!(laptop.runtime.devices().is_empty() && desk.runtime.devices().is_empty());
    let mut answer = along;
    answer["yes"] = true.into();
    desk.send("desktop", "os.answer_device", answer);
    until(desk, laptop, "connect", |desk, laptop| {
        !laptop.runtime.devices().is_empty() && desk.other().is_on && laptop.other().is_on
    });
}

fn two() -> (Computer, Computer) {
    let (mut desk, mut laptop) = (Computer::new("Desk", None), Computer::new("Laptop", None));
    pair(&mut desk, &mut laptop, json!({}));
    (desk, laptop)
}

#[test]
fn three_words_make_two_computers_devices_of_each_other() {
    let (mut desk, mut laptop) = two();
    let done = |name: &str| Pairing::Done { name: name.into() };
    assert_eq!(
        (desk.runtime.pairing(), laptop.runtime.pairing()),
        (&done("Laptop"), &done("Desk"))
    );
    assert!(!desk.sharing.is_offering());

    // A device that the person removes can't come any more.
    let id = desk.other_id();
    desk.send("desktop", "os.remove_device", json!({ "id": id }));
    until(&mut desk, &mut laptop, "remove", |_, laptop| !laptop.other().is_on);
    assert!(desk.runtime.devices().is_empty() && desk.sharing.devices().is_empty());
}

#[test]
fn wrong_words_and_a_no_add_nothing() {
    let (mut desk, mut laptop) = (Computer::new("Desk", None), Computer::new("Laptop", None));
    let (words, address) = show_words(&mut desk);
    let wrong = format!("no such 11 at {address}");
    laptop.send("desktop", "os.join_device", json!({ "words": wrong }));
    until(
        &mut desk,
        &mut laptop,
        "wrong words",
        |_, laptop| matches!(laptop.runtime.pairing(), Pairing::Failed { reason } if reason.contains("not the words")),
    );
    assert!(matches!(desk.runtime.pairing(), Pairing::Shows { .. }));

    let right = format!("{words} at {address}");
    laptop.send("desktop", "os.join_device", json!({ "words": right }));
    until(&mut desk, &mut laptop, "ask", |desk, _| {
        matches!(desk.runtime.pairing(), Pairing::Asks { .. })
    });
    desk.send("desktop", "os.answer_device", json!({ "yes": false }));
    until(
        &mut desk,
        &mut laptop,
        "no",
        |_, laptop| matches!(laptop.runtime.pairing(), Pairing::Failed { reason } if reason.contains("said no")),
    );
    assert!(desk.runtime.devices().is_empty() && laptop.runtime.devices().is_empty());
}

#[test]
fn the_desktop_of_a_device_can_be_used_from_here() {
    let (mut desk, mut laptop) = two();
    desk.send("desktop", "os.open", json!({ "app": "files" }));
    let id = laptop.other_id();
    until(&mut desk, &mut laptop, "news", |_, laptop| laptop.other().windows == 1);
    assert!(laptop.windows().is_empty());
    laptop.send("desktop", "os.visit", json!({ "id": id }));
    laptop.step();
    assert_eq!(laptop.windows(), ["files"]);
    assert!(json!(laptop.screen().bar).to_string().contains("Back to Laptop"));

    laptop.send("desktop", "os.open", json!({ "app": "history" }));
    until(&mut desk, &mut laptop, "open", |desk, laptop| {
        desk.windows() == ["files", "history"] && laptop.windows() == ["files", "history"]
    });
    assert!(laptop.runtime.desktop().windows.is_empty());
    laptop.send("desktop", "os.visit", json!({ "arg": "" }));
    assert!(laptop.windows().is_empty());
}

#[test]
fn a_window_moves_to_the_second_screen_and_comes_back() {
    let (mut desk, mut laptop) = two();
    desk.send("desktop", "os.open", json!({ "app": "files" }));
    let id = desk.other_id();
    desk.send("desktop", "os.second_screen", json!({ "id": id }));
    until(&mut desk, &mut laptop, "begin", |_, laptop| laptop.windows() == ["agents"]);
    assert_eq!(desk.windows(), ["files"]);
    desk.send("files", "os.to_screen", json!({ "id": id }));
    until(&mut desk, &mut laptop, "move", |_, laptop| laptop.windows() == ["agents", "files"]);
    assert!(desk.windows().is_empty() && laptop.screen().second_screen);

    // What the person opens there stays there.
    laptop.send("desktop", "os.open", json!({ "app": "history" }));
    until(&mut desk, &mut laptop, "open", |_, laptop| laptop.windows().len() == 3);
    assert!(desk.windows().is_empty());

    laptop.send("desktop", "os.end_screen", json!({ "id": id }));
    until(&mut desk, &mut laptop, "end", |desk, laptop| {
        desk.windows().len() == 3 && laptop.windows().is_empty()
    });
}

#[test]
fn settings_apps_and_files_come_along() {
    let (mut desk, mut laptop) = (Computer::new("Desk", None), Computer::new("Laptop", None));
    let size = json!({ "key": "sizes.text", "value": 125 });
    desk.send("desktop", "os.setting", size);
    let file =
        |computer: &Computer, name: &str| computer.folder.path().join("workspace").join(name);
    std::fs::write(file(&desk, "plan.txt"), "from the desk").unwrap();
    std::fs::write(file(&desk, "both.txt"), "from the desk").unwrap();
    std::fs::write(file(&laptop, "both.txt"), "from the laptop").unwrap();
    pair(&mut desk, &mut laptop, json!({ "look": true, "files": true }));
    until(&mut desk, &mut laptop, "arrive", |_, laptop| {
        !laptop.runtime.system_info().devices.note.is_empty()
    });
    assert_eq!(laptop.runtime.sizes().text, 125);
    let read = |name: &str| std::fs::read_to_string(file(&laptop, name)).unwrap();
    assert_eq!(
        (read("plan.txt").as_str(), read("both.txt").as_str()),
        ("from the desk", "from the laptop")
    );
}

#[test]
fn a_question_of_the_agent_is_answered_on_the_other_device() {
    let brain = MockBrain::new(vec![vec![ToolCall::RunCommand {
        command: "git push".into(),
        network: false,
    }]]);
    let mut desk = Computer::new("Desk", Some(Box::new(brain)));
    let mut laptop = Computer::new("Laptop", None);
    pair(&mut desk, &mut laptop, json!({}));
    desk.send("desktop", "os.ask", json!({ "prompt": "send my work" }));
    until(&mut desk, &mut laptop, "ask", |_, laptop| !laptop.screen().questions.is_empty());
    assert_eq!(laptop.other().agent, DeviceAgent::Asks);
    let question = laptop.screen().questions.remove(0);
    let UiNode::Permission { id, run, action, because, .. } = &question else { panic!() };
    assert!(action.starts_with("Desk: ") && !run.is_empty());
    assert!(because.contains("send my work"), "{because}");

    laptop.send("desktop", "os.deny", json!({ "arg": id }));
    until(&mut desk, &mut laptop, "answer", |desk, laptop| {
        desk.screen().questions.is_empty() && laptop.screen().questions.is_empty()
    });
}

#[test]
fn a_restarted_computer_is_still_a_device() {
    let (mut desk, laptop) = two();
    let Computer { runtime, sharing, devices, folder, .. } = laptop;
    drop((sharing, devices));
    desk.step();
    let mut laptop = Computer::with("Laptop", runtime, folder);
    until(&mut desk, &mut laptop, "come back", |desk, laptop| {
        laptop.other().is_on && desk.sharing.devices().contains("Laptop")
    });
}
