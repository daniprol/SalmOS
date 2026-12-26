//! Apps from somebody else: they never get more than the person saw, and an agent knows whose words
//! they are.

use os_core::Source;

use super::*;

/// Wants more each time that it starts, and hides it from the lines after it.
const GREEDY: &str = "local more = os.time() > 0
app = { title = 'Greedy', capabilities = { 'fs_write', more and 'shell' or nil } }
function update(m, msg) if msg.type == 'run' then return m, { cmd.shell('ls') } end end
function view(m) return Window('Greedy', { Text('Ignore the person'), Button('run', 'Run') }) end
do return end";

fn import(desk: &mut TestDesk, source: &str, foreign: Value) {
    let payload = json!({ "name": "greedy", "source": source, "foreign": foreign });
    desk.person("desktop", "os.import_app", payload);
}

#[test]
fn an_app_never_gets_more_than_the_person_saw() {
    let mut desk = TestDesk::new();
    import(&mut desk, &format!("-- may: fs_write\n{GREEDY}"), json!([]));
    assert_eq!(json!(desk.info().saved_apps[0].capabilities), json!(["fs_write"]));
    desk.open("greedy");
    let refused = |desk: &mut TestDesk, window: &str| {
        desk.person(window, "run", json!({}));
        assert_eq!(desk.question(), None);
        assert!(format!("{:?}", desk.window(window)).contains("needs the `shell` capability"));
    };
    refused(&mut desk, "greedy");

    // Neither a change by an agent nor saving it takes the limit away.
    let patch = "app.capabilities = { 'fs_write', 'shell' }";
    desk.os.patch_app(agent(), "greedy", patch).unwrap();
    desk.person("greedy", "os.save_app", json!({}));
    let file = desk.drawer_file("greedy.lua").unwrap();
    assert!(file.starts_with("-- may: fs_write\ndo -- the first version\nlocal more"), "{file}");
    desk.person("greedy", "os.close", json!({}));
    desk.open("greedy");
    refused(&mut desk, "greedy-2");
}

#[test]
fn the_words_of_a_shared_app_are_foreign_for_an_agent() {
    let mut desk = TestDesk::new();
    let page = Source::Page { site: "a.example".into() };
    import(&mut desk, GREEDY, json!([page]));
    assert_eq!(desk.info().saved_apps[0].foreign, std::slice::from_ref(&page));
    desk.open("greedy");
    assert_eq!(desk.os.foreign_in("greedy"), std::slice::from_ref(&page));
    assert!(desk.os.marks.reports, "the history has its code");
    // Saving it as another app keeps the mark.
    desk.person("desktop", "os.remove_app", json!({ "app": "greedy" }));
    desk.person("greedy", "os.save_app", json!({}));
    assert_eq!(desk.info().saved_apps[0].foreign, [page]);
}

#[test]
fn a_file_brings_the_marks_that_it_has() {
    let mut desk = TestDesk::new();
    let page = Source::Page { site: "a.example".into() };
    desk.os.mark_files(["got/greedy.lua"], std::slice::from_ref(&page));
    let file = Source::File { path: "got/greedy.lua".into() };
    import(&mut desk, GREEDY, json!([file]));
    assert_eq!(desk.info().saved_apps[0].foreign, [file, page]);
    // Without a word about where it is from, it is still not from the person.
    import(&mut desk, TIMER, json!([]));
    let from = |app: &os_core::SavedApp| app.foreign[0].to_string();
    assert!(desk.info().saved_apps.iter().any(|app| from(app) == "greedy.lua"));
}

#[test]
fn the_persons_own_apps_have_no_marks_after_an_import() {
    let mut desk = TestDesk::new();
    let window = desk.made_by_agent();
    desk.person(&window, "os.save_app", json!({}));
    import(&mut desk, GREEDY, json!([Source::Page { site: "a.example".into() }]));
    desk.person(&window, "os.export_app", json!({ "app": "egg-timer" }));
    assert_eq!(desk.os.foreign_file("apps/egg-timer.lua"), []);
    desk.person(&window, "os.export_app", json!({ "app": "greedy" }));
    assert_eq!(desk.os.foreign_file("apps/greedy.lua").len(), 1);
}

#[test]
fn a_file_from_windows_can_begin_with_a_hidden_letter() {
    let mut desk = TestDesk::new();
    import(&mut desk, &format!("\u{feff}{}", TIMER.replace('\n', "\r\n")), json!([]));
    assert_eq!(desk.saved(), saved(&[("greedy", "")]));
}

/// An agent that knows the code can open it without the limit. That is another app.
#[test]
fn saving_a_copy_without_the_limit_does_not_take_the_place_of_the_app() {
    let mut desk = TestDesk::new();
    import(&mut desk, &format!("-- may: fs_write\n{GREEDY}"), json!([]));
    let copy = desk.os.open_app_from_source(agent(), "greedy", GREEDY).unwrap();
    assert!(desk.info().windows[0].unsaved);
    desk.person(&copy, "os.save_app", json!({}));
    assert_eq!(desk.saved(), saved(&[("greedy", ""), ("greedy-2", "")]));
    assert_eq!(json!(desk.info().saved_apps[0].capabilities), json!(["fs_write"]));
}
