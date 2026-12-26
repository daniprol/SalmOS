//! Brings the OS up for the demo. Its files are in the folder that the page gives it, which a browser
//! keeps only in memory.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use os_adapters::ui::{Themes, fit_check};
use os_core::{Actor, InMemoryEventStore, Message, OsError, Rect};
use os_engine::desktop::DESKTOP_ID;
use os_engine::registry::Registry;
use os_engine::runtime::{Runtime, RuntimeConfig};
use os_engine::{apps, lua};
use serde_json::{Value, json};

use crate::brain::RecordedBrain;
use crate::scenes::{FILES, Scene};

const APPS: [(&str, &str); 4] = [
    ("calculator.lua", include_str!("../../../apps/calculator.lua")),
    ("notes.lua", include_str!("../../../apps/notes.lua")),
    ("showcase.lua", include_str!("../../../apps/showcase.lua")),
    ("todo.lua", include_str!("../../../apps/todo.lua")),
];
/// They need other programs, a network, or an agent that can do more than repeat itself.
const LEFT_OUT: [&str; 7] =
    ["terminal", "browser", "viewer", "chat", "schedule", "activity", "usage"];

/// The space between a window and the right side of the screen.
const EDGE: i32 = 24;

/// Starts a new OS in `folder`, with the windows of an example or with the welcome note, on a screen of
/// this size.
pub fn start(
    folder: &Path,
    themes: &Themes,
    scene: Option<&Scene>,
    (w, h): (i32, i32),
) -> Result<Runtime, OsError> {
    let (workspace, apps) = (folder.join("workspace"), folder.join("apps"));
    for (path, text) in FILES {
        write(&workspace.join(path), text)?;
    }
    for (name, code) in APPS {
        write(&apps.join(name), code)?;
    }
    let mut runtime = Runtime::new(RuntimeConfig {
        store: Box::new(InMemoryEventStore::default()),
        workspace,
        drawer: folder.join("drawer"),
        builds: folder.join("builds"),
        registry: registry(&apps),
        from_source: |id, source| Ok(Box::new(lua::load(id, source)?)),
        themes: themes.all().iter().map(|theme| (theme.id.clone(), theme.name.clone())).collect(),
        clock: Box::new(now_ms),
        brain: Some(Box::new(RecordedBrain)),
        agents: None,
        ambient: false,
        browser: None,
        link_reader: None,
        pictures: None,
        secrets: None,
        services: None,
        mail: None,
        chat: None,
        fits: Some(fit_check()),
        gauge: None,
        theme_shelf: None,
    })?;
    runtime.set_area(Rect { x: 0, y: 0, w, h });
    match scene {
        Some(scene) => set_up(&mut runtime, scene, w)?,
        None => open_note(&mut runtime, "Welcome", ((w - 640) / 2, 60, 640, 440))?,
    }
    Ok(runtime)
}

fn write(path: &Path, text: &str) -> Result<(), OsError> {
    let failed = |error| OsError::File(format!("{}: {error}", path.display()));
    path.parent().map_or(Ok(()), fs::create_dir_all).map_err(failed)?;
    fs::write(path, text).map_err(failed)
}

fn registry(folder: &Path) -> Registry {
    let mut registry = Registry::new();
    let (lua_apps, problems) = lua::find_apps(folder);
    problems.iter().for_each(|problem| eprintln!("app {problem}"));
    for (info, make) in lua_apps {
        registry.add(info, make, false);
    }
    apps::add_built_in(&mut registry);
    LEFT_OUT.iter().for_each(|id| registry.remove(id));
    registry
}

fn set_up(runtime: &mut Runtime, scene: &Scene, screen_width: i32) -> Result<(), OsError> {
    // On the right, because the agent box is in the middle and would cover what the agent changes.
    let (y, w, h) = scene.place;
    let place = (screen_width - w - EDGE, y, w, h);
    send(runtime, DESKTOP_ID, "os.theme", json!({ "id": scene.theme }))?;
    for app in scene.behind {
        send(runtime, DESKTOP_ID, "os.open", json!({ "app": app }))?;
    }
    if let Some(note) = scene.note {
        return open_note(runtime, note, place);
    }
    send(runtime, DESKTOP_ID, "os.open", json!({ "app": scene.app }))?;
    put(runtime, scene.app, place)
}

fn open_note(
    runtime: &mut Runtime,
    note: &str,
    place: (i32, i32, i32, i32),
) -> Result<(), OsError> {
    let show = json!({ "path": format!("notes/{note}.txt") });
    let message = json!({ "msg_type": "open_file", "payload": show });
    send(runtime, DESKTOP_ID, "os.open", json!({ "app": "notes", "message": message }))?;
    put(runtime, "notes", place)
}

fn put(
    runtime: &mut Runtime,
    window: &str,
    (x, y, w, h): (i32, i32, i32, i32),
) -> Result<(), OsError> {
    send(runtime, window, "os.resize", json!({ "w": w, "h": h }))?;
    send(runtime, window, "os.move", json!({ "x": x, "y": y }))
}

fn send(runtime: &mut Runtime, to: &str, msg_type: &str, payload: Value) -> Result<(), OsError> {
    runtime.dispatch(Message::new(Actor::System, to, msg_type, payload))
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}
