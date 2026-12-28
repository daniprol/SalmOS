//! Opens every app in every language, and looks for texts that have no room.

use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use clap::Parser;
use os_adapters::ui::fit_check;
use os_core::{Actor, Language, Message, UiNode, language};
use os_engine::desktop::DESKTOP_ID;
use os_engine::runtime::Runtime;
use serde_json::{Value, json};

use crate::options::Options;
use crate::{brains, start};

const PAGES: [(&str, usize); 2] = [("settings", 6), ("showcase", 10)];

/// More to look at in some apps: messages, each with an `index`.
const THEN: [(&str, &[(&str, usize)]); 4] = [
    ("schedule", &[("pick", 0), ("new", 0)]),
    ("files", &[("pick", 0), ("new_file", 0), ("rename", 0)]),
    ("bin", &[("pick", 0)]),
    ("history", &[("tab", 1)]),
];

/// Pages of the App drawer: services that SalmOS knows well, one that it only knows by name, and a program.
const CONNECTIONS: [&str; 4] = ["github", "google_calendar", "linear", "notes"];

fn new_desktop(folder: &Path) -> Runtime {
    let path = |name: &str| folder.join(name).display().to_string();
    let mut arguments = vec!["salmos".to_string(), "--headless".into()];
    for name in ["workspace", "data", "keys", "drawer", "builds", "skills", "themes"] {
        arguments.extend([format!("--{name}"), path(name)]);
    }
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps");
    arguments.extend(["--apps".into(), apps.display().to_string()]);
    let options = Options::parse_from(arguments);
    fs::create_dir_all(folder.join("workspace/recipes")).unwrap();
    fs::write(folder.join("workspace/todo.txt"), "[x] bread\n[ ] milk\n").unwrap();
    // The bin has something to show.
    fs::create_dir_all(folder.join(".workspace-trash")).unwrap();
    fs::write(folder.join(".workspace-trash/deleted-1-old.txt"), "").unwrap();
    let (_, answers) = mpsc::channel();
    let agent = brains::connect(&options, answers).unwrap();
    let mut desktop = start::start_runtime(&options, &start::load_themes(&options).unwrap(), agent);
    let task = json!({ "prompt": "tidy up", "time": "08:30", "repeat": "weekly", "day": "monday" });
    send(desktop.as_mut().unwrap(), DESKTOP_ID, "os.schedule", task);
    desktop.unwrap()
}

fn send(desktop: &mut Runtime, window: &str, msg_type: &str, payload: Value) {
    desktop.dispatch(Message::new(Actor::Human, window, msg_type, payload)).unwrap();
    desktop.run_until_idle(Duration::from_secs(5));
}

/// Every window of the apps, one after the other.
fn windows(desktop: &mut Runtime) -> Vec<(String, UiNode)> {
    let mut all = Vec::new();
    for app in desktop.system_info().apps {
        send(desktop, DESKTOP_ID, "os.open", json!({ "app": app.id }));
        let pages = PAGES.iter().find(|(id, _)| *id == app.id).map_or(1, |(_, pages)| *pages);
        for page in 0..pages {
            if pages > 1 {
                // Lua counts from 1.
                let index = if app.id == "showcase" { page + 1 } else { page };
                send(desktop, &app.id, "tab", json!({ "index": index }));
            }
            let window = desktop.desktop().windows.into_iter().find(|it| it.id() == Some(&app.id));
            all.push((format!("{} {page}", app.id), window.unwrap()));
        }
        if let Some((_, then)) = THEN.iter().find(|(id, _)| *id == app.id) {
            for (msg_type, number) in *then {
                send(desktop, &app.id, msg_type, json!({ "index": number }));
                let mut window = desktop.desktop().windows.into_iter();
                let window = window.find(|it| it.id() == Some(&app.id)).unwrap();
                all.push((format!("{} {msg_type} {number}", app.id), window));
            }
        }
        if app.id == "drawer" {
            all.extend(connections(desktop));
        }
        send(desktop, &app.id, "os.close", json!({}));
    }
    all
}

fn connections(desktop: &mut Runtime) -> Vec<(String, UiNode)> {
    let program = json!({ "config": "npx -y @acme/server-notes" });
    send(desktop, DESKTOP_ID, "os.add_server", program);
    let pages = CONNECTIONS.iter().map(|id| ("connection", json!({ "arg": id })));
    let pages = pages.chain([("back", json!({})), ("add_own", json!({}))]);
    pages
        .map(|(msg_type, payload)| {
            let place = format!("drawer {msg_type} {payload}");
            send(desktop, "drawer", msg_type, payload);
            let mut window = desktop.desktop().windows.into_iter();
            (place, window.find(|it| it.id() == Some("drawer")).unwrap())
        })
        .collect()
}

#[test]
fn every_text_has_room_in_every_language() {
    let check = fit_check();
    let mut problems = Vec::new();
    for spoken in Language::ALL {
        language::speak(spoken);
        let folder = tempfile::tempdir().unwrap();
        for (place, window) in windows(&mut new_desktop(folder.path())) {
            let found = check(&window);
            problems.extend(found.iter().map(|it| format!("{} {place}: {it}", spoken.code())));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
