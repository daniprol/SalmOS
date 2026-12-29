//! One question for everything that an app reads at a service, and what a yes to it counts for.

use os_core::{Package, PackageSource, UiNode};

use super::*;
use crate::runtime::test_app::lua_file;

const ISSUE: &str = "github.issue_read";
const MAIL: &str = "gmail.search_threads";

/// It uses every tool that a message names, all in one go.
fn app(services: &[&str]) -> String {
    format!(
        "app = {{ title = 'Pulls', services = {{ '{}' }} }}
        function init() return {{ answers = 0 }} end
        function update(m, msg)
          if msg.type == 'service_answered' then m.answers = m.answers + 1 end
          local all = {{}}
          if msg.type == 'go' then
            for _, tool in ipairs(msg.tools) do table.insert(all, cmd.use_service(tool)) end
          end
          return m, all
        end
        function view(m) return Window('Pulls', {{ Text(m.answers) }}) end",
        services.join("', '")
    )
}

fn package(version: &str, services: &[&str]) -> Value {
    let package = json!({
        "id": "pulls", "name": "Pulls", "version": version, "may": services,
        // Whoever makes an app can't say yes in the place of the person.
        "files": { "app.lua": format!("-- reads: {READ}, {ISSUE}\n{}", app(services)) },
    });
    let repo = "ana/pulls".into();
    let source = PackageSource::Repo {
        repo,
        commit: version.into(),
        is_fixed: false,
        fingerprint: String::new(),
    };
    json!({ "app": "pulls", "package": Package::read(&package.to_string()).unwrap(), "source": source })
}

fn with_installed(services: &[&str]) -> (TestDesk, Heard) {
    let mut desk = TestDesk::new();
    let heard = connect(&mut desk);
    desk.person("desktop", "os.import_app", package("1", services));
    desk.open("pulls");
    (desk, heard)
}

impl TestDesk {
    fn pulls(&mut self, tools: &[&str]) {
        let window = self.pulls_window();
        self.person(&window, "go", json!({ "tools": tools }));
        self.wait_for_answers();
    }

    /// It has another id each time.
    fn pulls_window(&mut self) -> String {
        let mut windows = self.os.system_info().windows.into_iter().map(|it| it.id);
        windows.find(|id| id.starts_with("pulls")).unwrap()
    }

    fn agreed(&self) -> Vec<String> {
        self.os.saved_apps()[0].agreed.clone()
    }

    fn open_again(&mut self) {
        let window = self.pulls_window();
        self.person(&window, "os.close", json!({}));
        self.open("pulls");
    }
}

#[test]
fn the_question_lists_all_that_the_app_reads_and_one_yes_answers_it() {
    let (mut desk, heard) = with_installed(&[READ, ISSUE, WRITE, MAIL]);
    desk.pulls(&[READ, ISSUE]);
    let UiNode::Permission { action, because, detail, words, lasting, .. } =
        desk.os.desktop().questions.remove(0)
    else {
        panic!("no question")
    };
    assert_eq!(action, "The app Pulls wants to read your data at GitHub");
    assert!(because.contains("asks each time before it changes something"), "{because}");
    let github = desk.os.links.known.iter().find(|it| it.id == "github").unwrap().clone();
    let line = |id: &str| {
        format!("• {}", crate::apps::app_words::for_people(&github.tool(id).unwrap().about))
    };
    let lines: Vec<&str> = detail.lines().collect();
    assert_eq!(lines, [line(READ), line(ISSUE)], "not what changes, and not Gmail");
    assert_eq!((words.unwrap().allow.as_str(), lasting.as_str()), {
        ("Allow in this window", "Always allow")
    });
    assert_eq!(count(&heard), 0);

    desk.say("os.permit", false);
    assert_eq!((desk.question(), count(&heard)), (None, 2), "the second question is answered too");
    assert!(desk.agreed().is_empty());
    desk.pulls(&[READ]);
    assert_eq!((desk.question(), count(&heard)), (None, 3));
    desk.pulls(&[MAIL]);
    assert_eq!(desk.question().unwrap().2, "The app Pulls wants to read your data at Gmail");
    desk.say("os.deny", false);
    assert_eq!(count(&heard), 3);

    desk.open_again();
    desk.pulls(&[READ]);
    assert!(desk.question().is_some(), "the yes was for that window");
}

#[test]
fn a_yes_for_always_counts_in_the_next_window_until_the_person_takes_it_back() {
    let (mut desk, heard) = with_installed(&[READ, ISSUE]);
    desk.pulls(&[READ]);
    desk.say("os.permit", true);
    assert_eq!(desk.agreed(), [READ, ISSUE]);
    desk.open_again();
    desk.pulls(&[READ, ISSUE]);
    assert_eq!((desk.question(), count(&heard)), (None, 3));

    let may = json!({ "app": "pulls", "may": [READ, ISSUE], "ask_again": "github" });
    assert!(
        desk.send(Actor::Remote("ben".into()), "desktop", "os.limit_app", may.clone()).is_err()
    );
    desk.person("desktop", "os.limit_app", may);
    assert!(desk.agreed().is_empty());
    desk.open_again();
    desk.pulls(&[READ]);
    assert!(desk.question().is_some());
}

#[test]
fn a_change_always_asks_whatever_the_person_said_about_reading() {
    let (mut desk, heard) = with_installed(&[READ, WRITE]);
    switch(&mut desk, json!({ WRITE: true }));
    desk.pulls(&[READ]);
    desk.say("os.permit", true);
    assert_eq!(desk.agreed(), [READ]);
    for _ in 0..2 {
        desk.pulls(&[WRITE]);
        assert_eq!(
            desk.question().unwrap().2,
            "The app Pulls wants to use GitHub: add issue comment"
        );
        desk.say("os.permit", true);
    }
    assert_eq!((desk.agreed(), count(&heard)), (vec![READ.into()], 3));
}

#[test]
fn an_update_that_reads_more_asks_again_with_the_whole_list() {
    let (mut desk, _) = with_installed(&[READ]);
    desk.pulls(&[READ]);
    desk.say("os.permit", true);
    desk.person("desktop", "os.update_app", package("2", &[READ, ISSUE]));
    desk.open_again();
    desk.pulls(&[READ]);
    assert_eq!(desk.question(), None, "it read this before");
    desk.pulls(&[ISSUE]);
    assert!(desk.question().is_some());
    desk.say("os.permit", true);
    assert_eq!(desk.agreed(), [READ, ISSUE]);

    // What it lost and got back needs a new yes.
    desk.person("desktop", "os.limit_app", json!({ "app": "pulls", "may": [READ] }));
    desk.person("desktop", "os.limit_app", json!({ "app": "pulls", "may": [READ, ISSUE] }));
    assert_eq!(desk.agreed(), [READ]);
}

#[test]
fn a_yes_for_always_is_not_for_changed_code_nor_after_words_from_elsewhere() {
    let (mut desk, _) = with_installed(&[READ, MAIL]);
    for tool in [READ, MAIL] {
        desk.pulls(&[tool]);
        desk.say("os.permit", true);
    }
    desk.open_again();
    desk.pulls(&[READ, MAIL, READ]);
    assert_eq!(desk.question(), None, "both services are allowed");

    let window = desk.pulls_window();
    desk.os.mark_window(&window, &[Source::Page { site: "a.example".into() }]);
    desk.pulls(&[READ]);
    let UiNode::Permission { lasting, .. } = desk.os.desktop().questions.remove(0) else {
        panic!("no question")
    };
    assert_eq!(lasting, "", "a yes for always would not help here");
    desk.say("os.deny", false);

    desk.open_again();
    let patch = "local old = view function view(m) return old(m) end";
    let window = desk.pulls_window();
    desk.os.patch_app(agent(), &window, patch).unwrap();
    desk.pulls(&[READ]);
    assert!(desk.question().is_some(), "an agent changed the code");
    desk.say("os.deny", false);
    desk.person(&window, "os.save_app", json!({}));
    assert!(desk.agreed().is_empty(), "and the person kept the new code");
}

#[test]
fn an_app_that_reads_when_its_window_opens_asks_the_same_question() {
    let app = format!(
        "app = {{ title = 'Pulls', capabilities = {{ 'fs_read' }}, services = {{ '{READ}' }}, messages = {{ 'files_changed' }} }}
        function init() return {{ answers = 0 }} end
        function update(m, msg)
          if msg.type == 'files_changed' then return m, {{ cmd.use_service('{READ}') }} end
          if msg.type == 'service_answered' then m.answers = m.answers + 1 end
          return m
        end
        function view(m) return Window('Pulls', {{ Text(m.answers) }}) end"
    );
    let mut desk = TestDesk::new();
    let heard = connect(&mut desk);
    desk.person("desktop", "os.import_app", lua_file("pulls", &app));
    desk.open("pulls");
    assert_eq!(desk.question().unwrap().2, "The app Pulls wants to read your data at GitHub");
    desk.say("os.permit", true);
    assert_eq!((desk.agreed(), count(&heard)), (vec![READ.to_string()], 1));
    desk.open_again();
    desk.wait_for_answers();
    assert_eq!((desk.question(), count(&heard)), (None, 2));
}
