//! A theme from somebody else: the person looks at it in the app drawer, uses it, and removes it in
//! the settings.

use os_core::ThemeShelf;

use super::*;
use crate::harness::agent;

const OCEAN: &str = r#"{ "id": "win95", "name": "Ocean",
  "like": "salmon" }"#;

/// Has the file `ocean.json`, and a shelf that takes every theme with the word `Ocean`.
fn desk_with_themes() -> Desk {
    let mut desk =
        desk(&[("got/ocean.json", OCEAN), ("other.json", "{}"), ("bad.json", "{\"like\": 1}")]);
    let known = |id: &'static str| {
        move |source: &str| {
            if source.contains("Ocean") {
                Ok((id.to_string(), "Ocean".to_string()))
            } else {
                Err(OsError::Invalid("this is no theme to add".into()))
            }
        }
    };
    desk.os.theme_shelf = Some(ThemeShelf {
        added: Vec::new(),
        read: Arc::new(known("seen:1")),
        keep: Arc::new(known("ocean")),
        remove: Arc::new(|_| Ok(())),
    });
    desk.os("os.open", json!({ "app": "settings" }));
    desk.click("settings", "add_theme");
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    desk
}

#[test]
fn a_theme_is_seen_before_it_is_added_and_can_be_removed() {
    let mut desk = desk_with_themes();
    assert_eq!(desk.items("drawer", "file"), ["bad.json", "got/ocean.json"]);
    desk.act("drawer", "file", Interaction::Pick(0));
    assert!(desk.text("drawer").contains("this is no theme to add"));
    desk.click("drawer", "back");
    desk.act("drawer", "file", Interaction::Pick(1));
    let shown = desk.window("drawer");
    let Some(UiNode::Preview { theme, .. }) = shown.find("preview") else { panic!("{shown:?}") };
    assert_eq!(theme, "seen:1");
    assert!(desk.text("drawer").contains("from got/ocean.json"));
    assert_ne!(desk.os.theme(), "ocean", "only looked at");

    desk.click("drawer", "get");
    assert_eq!(desk.os.theme(), "ocean");
    desk.click("settings", "os.remove_theme:ocean");
    assert_eq!(desk.os.theme(), "upstream");
    assert!(desk.window("settings").find("theme:ocean").is_none());
    desk.click("settings", "theme:win95");
    assert!(desk.window("settings").find("os.remove_theme:win95").is_none(), "not an added one");
}

#[test]
fn only_the_person_adds_and_removes_themes() {
    let mut desk = desk_with_themes();
    for actor in [agent(), Actor::Remote("ana".into())] {
        for (name, payload) in [
            ("os.import_theme", json!({ "source": OCEAN })),
            ("os.remove_theme", json!({ "id": "win95" })),
        ] {
            let result = desk.os.dispatch(Message::new(actor.clone(), "drawer", name, payload));
            assert!(matches!(result, Err(OsError::Denied(_))), "{actor} {name}");
        }
    }
}
