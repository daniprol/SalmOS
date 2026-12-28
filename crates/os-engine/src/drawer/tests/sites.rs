//! Apps with `sites = { "*" }`: the person adds a website by saying yes to a question.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::{Fetched, Package, PackageSource};

use super::*;

/// It gets every address that somebody sends it, now or a moment later.
const READER: &str = r#"
app = { title = "Reader", sites = { "*" }, messages = { "get", "later", "effect_failed" },
  remember = { "heard" } }
function init() return { heard = {} } end
function update(m, msg)
  if msg.type == "get" then return m, { cmd.fetch(msg.value) } end
  if msg.type == "later" then return m, { cmd.schedule(0, "get", { value = msg.value }) } end
  if msg.type == "fetched" then table.insert(m.heard, msg.moved or msg.text) end
  if msg.type == "effect_failed" then table.insert(m.heard, "failed: " .. msg.error) end
  return m
end
function view(m) return Window("Reader", { Text(table.concat(m.heard, " ")) }) end
"#;

struct Reader {
    desk: TestDesk,
    /// The addresses that somebody really asked.
    asked: Arc<Mutex<Vec<String>>>,
}

fn package(version: &str, code: &str, may: &[&str]) -> Package {
    let package = json!({
        "id": "reader", "name": "Reader", "version": version, "files": { "app.lua": code }, "may": may,
    });
    Package::read(&package.to_string()).unwrap()
}

fn source() -> PackageSource {
    PackageSource::Repo {
        repo: "ana/reader".into(),
        commit: "01".into(),
        is_fixed: false,
        fingerprint: String::new(),
    }
}

impl Reader {
    fn new() -> Self {
        let mut desk = TestDesk::new();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        desk.os.fetcher = Some(Arc::new(move |address, _| {
            log.lock().unwrap().push(address.into());
            Ok(match address {
                "https://old.example/feed" => Fetched::Moved {
                    address: "https://new.example/feed".into(),
                    site: "new.example".into(),
                },
                _ => Fetched::Text("news".into()),
            })
        }));
        let package = package("1", READER, &["site:*"]);
        let payload = json!({ "package": package, "source": source() });
        desk.person("desktop", "os.import_app", payload);
        desk.open("reader");
        Reader { desk, asked }
    }

    fn get(&mut self, address: &str) {
        self.desk.person("reader", "get", json!({ "value": address }));
        self.settle();
    }

    fn settle(&mut self) {
        assert!(self.desk.os.run_until_idle(Duration::from_secs(10)));
    }

    fn say(&mut self, answer: &str, always: bool) {
        let (id, _, _) = self.desk.question().expect("a question");
        self.desk.person("desktop", answer, json!({ "arg": id, "always": always }));
        self.settle();
    }

    fn add(&mut self, address: &str) {
        self.get(address);
        self.say("os.permit", true);
    }

    fn may(&mut self) -> Vec<String> {
        self.desk.info().saved_apps[0].may.words()
    }

    fn heard(&self) -> Vec<String> {
        serde_json::from_value(self.desk.model("reader")["heard"].clone()).unwrap()
    }

    fn times_asked(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

#[test]
fn a_yes_adds_one_website_and_nothing_is_sent_before_it() {
    let mut it = Reader::new();
    it.get("https://a.example/feed?secret");
    let (_, _, action) = it.desk.question().unwrap();
    assert_eq!(action, "The app Reader wants to get data from a.example");
    assert_eq!(it.times_asked(), 0);
    it.say("os.permit", true);
    assert_eq!(
        (it.may(), it.heard()),
        (vec!["site:*".into(), "site:a.example".into()], vec!["news".into()])
    );

    // From now on it needs no question, also in the next window.
    it.get("https://a.example/other");
    it.desk.person("reader", "os.close", json!({}));
    it.desk.open("reader");
    let window = it.desk.info().windows.into_iter().find(|it| it.id.starts_with("reader")).unwrap();
    it.desk.person(&window.id, "get", json!({ "value": "https://a.example/feed" }));
    it.settle();
    assert_eq!((it.desk.question(), it.times_asked()), (None, 3));
}

#[test]
fn a_neighbor_of_a_website_is_another_one() {
    let mut it = Reader::new();
    it.add("https://a.example/feed");
    for address in ["https://www.a.example/", "https://b.example/"] {
        it.get(address);
        it.say("os.deny", false);
    }
    assert_eq!((it.may().len(), it.times_asked()), (2, 1));
}

#[test]
fn once_is_only_once() {
    let mut it = Reader::new();
    it.get("https://a.example/feed");
    it.say("os.permit", false);
    assert_eq!((it.may(), it.heard()), (vec!["site:*".into()], vec!["news".into()]));
    it.get("https://a.example/feed");
    assert!(it.desk.question().is_some());
    assert_eq!(it.times_asked(), 1);
}

#[test]
fn what_is_no_plain_https_address_is_refused() {
    let mut it = Reader::new();
    for address in ["http://a.example/", "https://a.example:81/", "https://me@a.example/", "*"] {
        it.get(address);
        assert_eq!(it.desk.question(), None, "{address}");
    }
    assert_eq!(it.times_asked(), 0);
}

#[test]
fn an_agent_can_propose_a_website_but_not_add_it() {
    let mut it = Reader::new();
    let send = |it: &mut Reader| {
        it.desk.send(agent(), "reader", "get", json!({ "value": "https://a.example/" })).unwrap();
        it.settle();
    };
    send(&mut it);
    assert_eq!((it.times_asked(), it.may().len()), (0, 1));
    it.say("os.permit", true);
    assert_eq!((it.times_asked(), it.may().len()), (1, 2));

    let words = json!({ "app": "reader", "may": ["site:*", "site:a.example", "site:b.example"] });
    assert!(it.desk.refuses(agent(), "os.limit_app", words.clone()).to_string().len() > 1);
    it.desk.person("desktop", "os.limit_app", words);
    assert_eq!(
        it.may(),
        ["site:*", "site:a.example"],
        "and no message adds one without its question"
    );
}

#[test]
fn a_timer_is_no_moment_for_the_question() {
    let mut it = Reader::new();
    it.add("https://a.example/feed");
    for address in ["https://a.example/feed", "https://b.example/feed"] {
        it.desk.person("reader", "later", json!({ "value": address }));
        it.desk.os.run_until_idle(Duration::from_secs(10));
    }
    it.settle();
    assert_eq!((it.desk.question(), it.times_asked()), (None, 2));
    let heard = it.heard();
    assert!(heard.last().unwrap().contains("only over https from the websites"), "{heard:?}");
    // The app says that itself, so the window has no error.
    assert!(it.desk.window("reader").find("os.dismiss_error").is_none());
}

#[test]
fn a_website_that_moved_is_a_new_one() {
    let mut it = Reader::new();
    it.add("https://old.example/feed");
    assert_eq!(it.heard(), ["https://new.example/feed"]);
    it.get("https://new.example/feed");
    assert!(it.desk.question().is_some());
}

#[test]
fn the_person_sees_the_websites_and_takes_one_away() {
    let mut it = Reader::new();
    it.add("https://a.example/");
    it.add("https://b.example/");
    let limit = |it: &mut Reader, may: Value| {
        it.desk.person("desktop", "os.limit_app", json!({ "app": "reader", "may": may }));
        it.may()
    };
    assert_eq!(limit(&mut it, json!(["site:*", "site:b.example"])), ["site:*", "site:b.example"]);
    assert_eq!(it.heard().len(), 2, "the open window has its data");
    it.desk.person("desktop", "os.undo", json!({}));
    assert_eq!(it.may().len(), 3);
    // Without the star it keeps what it has and gets no other.
    assert_eq!(limit(&mut it, json!(["site:a.example"])), ["site:a.example"]);
    it.get("https://a.example/");
    it.get("https://c.example/");
    assert_eq!((it.desk.question(), it.times_asked()), (None, 3));
}

#[test]
fn an_update_keeps_them_while_the_app_still_takes_websites() {
    for (words, code, left) in [
        ("site:*", READER.to_string(), vec!["site:*", "site:a.example"]),
        ("site:c.example", READER.replace('*', "c.example"), vec!["site:c.example"]),
    ] {
        let mut it = Reader::new();
        it.add("https://a.example/");
        let code = code.replace("Reader\", {", "New reader\", {");
        let payload = json!({
            "app": "reader", "package": package("2", &code, &[words]), "source": source(),
        });
        it.desk.person("desktop", "os.update_app", payload);
        assert_eq!(it.may(), left);
    }
}

#[test]
fn a_shared_app_says_nothing_about_them() {
    let mut it = Reader::new();
    it.add("https://a.example/");
    it.desk.person("desktop", "os.export_app", json!({ "app": "reader" }));
    let path = it.desk.folder.path().join("home/apps/reader.salmos");
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("site:*") && !text.contains("a.example"), "{text}");
}
