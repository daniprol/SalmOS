//! The demo without a browser: every example, what a visitor does after it, and the files between the
//! program and the page.

use std::fs;
use std::path::Path;
use std::time::Duration;

use os_adapters::ui::events::{Input, Key, Mods};
use os_web::page::Page;
use os_web::scenes::{SCENES, find};
use os_web::screen::Screen;
use serde_json::{Value, json};

/// Long enough for a slow computer, and nobody waits that long when all is well.
const PATIENCE: Duration = Duration::from_secs(60);

fn screen(folder: &Path) -> Screen {
    let mut screen = Screen::new(folder.join("desktops")).unwrap();
    screen.resize((1280, 720), 1.0).unwrap();
    screen
}

/// Lets the typist and the agent finish.
fn play(screen: &mut Screen, id: &str) -> String {
    screen.restart(find(id), 0).unwrap();
    screen.pass(60_000);
    finish(screen)
}

/// Waits for the agent, and returns everything that the desktop shows.
fn finish(screen: &mut Screen) -> String {
    assert!(screen.runtime.run_until_idle(PATIENCE));
    screen.look();
    serde_json::to_string(&screen.runtime.desktop()).unwrap()
}

#[test]
fn every_example_gives_what_it_promises() {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path());
    let promises = [
        ("split", "Leo owes Ana 34.00"),
        ("recipe", "4 people"),
        ("shop", "25.00 left of 25"),
        ("quiz", "il cane"),
        ("runs", "8.4 km  ★ longest"),
        ("study", "25:00"),
    ];
    assert_eq!(promises.map(|(id, _)| id), SCENES.map(|scene| scene.id));
    for (id, promise) in promises {
        let desktop = play(&mut screen, id);
        assert!(desktop.contains(promise), "{id}: {desktop}");
        assert!(!desktop.contains("os.dismiss_error"), "{id}: {desktop}");
    }
    assert_eq!(screen.runtime.theme(), "winxp", "the last one changes the theme too");
}

#[test]
fn a_change_of_the_agent_can_be_undone() {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path());
    play(&mut screen, "split");
    let key = |key, mods| Input::Key { key, mods };
    screen.input(key(Key::Escape, Mods::default()), 61_000);
    screen.input(key(Key::Char('z'), Mods { ctrl: true, ..Mods::default() }), 62_000);
    assert!(!finish(&mut screen).contains("Leo owes Ana 34.00"));
}

#[test]
fn other_requests_hear_that_there_is_no_live_ai() {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path());
    let ctrl = Mods { ctrl: true, ..Mods::default() };
    screen.input(Input::Key { key: Key::Char('k'), mods: ctrl }, 1000);
    screen.input(Input::Text("make me a sandwich please".into()), 2000);
    screen.input(Input::Key { key: Key::Enter, mods: Mods::default() }, 3000);
    assert!(finish(&mut screen).contains("this demo has no live AI"));
}

#[test]
fn whoever_clicks_does_not_wait_for_the_typist() {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path());
    screen.restart(find("shop"), 0).unwrap();
    screen.pass(10);
    screen.input(Input::MouseUp { x: 5, y: 5 }, 20);
    assert!(finish(&mut screen).contains("25.00 left of 25"));
}

#[test]
fn what_needs_the_whole_program_is_left_out() {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path());
    let desktop = serde_json::to_value(screen.runtime.desktop()).unwrap().to_string();
    assert!(desktop.contains("os.open:notes"), "{desktop}");
    for app in ["terminal", "browser", "viewer", "schedule"] {
        assert!(!desktop.contains(&format!("os.open:{app}")), "{app}");
    }
}

#[test]
fn the_page_and_the_program_talk_through_files() {
    let folder = tempfile::tempdir().unwrap();
    let mut page = Page::open(folder.path()).unwrap();
    let mut turn = |events: &[Value]| {
        let lines: Vec<_> = events.iter().map(Value::to_string).collect();
        fs::write(folder.path().join("events"), lines.join("\n")).unwrap();
        page.turn().unwrap();
        assert!(!folder.path().join("events").exists(), "it was read");
        let news = fs::read_to_string(folder.path().join("news")).ok()?;
        fs::remove_file(folder.path().join("news")).unwrap();
        serde_json::from_str::<Value>(&news).ok()
    };
    let news = turn(&[json!({ "event": "size", "w": 2000, "h": 1400, "scale": 2 })]).unwrap();
    assert_eq!((&news["w"], &news["h"]), (&json!(2000), &json!(1400)));
    assert_eq!(news["pixels"], json!([2000, 1400]));
    assert_eq!(news["scenes"].as_array().unwrap().len(), SCENES.len());
    let picture = fs::metadata(folder.path().join("picture")).unwrap();
    assert_eq!(picture.len(), 2000 * 1400 * 4);

    let news = turn(&[
        json!({ "event": "keys", "keys": "ctrl+k" }),
        json!({ "event": "text", "text": "hello" }),
        json!({ "event": "keys", "keys": "ctrl+a" }),
        json!({ "event": "keys", "keys": "ctrl+c" }),
        json!({ "event": "keys", "keys": "a key that nobody knows" }),
    ]);
    assert_eq!(news.unwrap()["copied"], "hello");

    // Paste in the menu of the input: the page has to read the clipboard for us.
    let news = turn(&[
        json!({ "event": "keys", "keys": "end" }),
        json!({ "event": "keys", "keys": "menu" }),
        json!({ "event": "keys", "keys": "enter" }),
    ]);
    assert_eq!(news.unwrap()["paste"], true);
    turn(&[json!({ "event": "paste", "text": " there" }), json!({ "event": "paste" })]);
    turn(&[json!({ "event": "right_click", "x": 500, "y": 300 })]);
    assert_eq!(page.screen.controller.view.agent_box.draft, "hello there there");
}
