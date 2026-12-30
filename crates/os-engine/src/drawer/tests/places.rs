//! Apps that say which folders and websites they use, and are held to it.

use std::sync::Arc;
use std::time::Duration;

use os_core::{Fetched, Package, PackageSource};

use super::*;
use crate::effects::links::link_folder;

/// It runs the command that a message names.
const WEATHER: &str = r#"
app = { title = "Weather", capabilities = { "fs_read", "fs_write", "fs_delete", "shell" },
  folders = { "Trips" }, sites = { "a.example" }, messages = { "go" } }
function init() return { heard = "", degrees = 0 } end
function update(m, msg)
  if msg.type == "go" then return m, { cmd[msg.name](table.unpack(msg.args)) } end
  m.heard = msg.type
  if msg.type == "fetched" then m.degrees = msg.data and msg.data.degrees or msg.text end
  return m
end
function view(m) return Window("Weather", { Text(m.heard), Button("go", "Go") }) end
"#;

impl TestDesk {
    pub(super) fn with_weather() -> Self {
        let mut desk = TestDesk::new();
        desk.os.fetcher = Some(Arc::new(|address, sites| {
            assert_eq!(sites, ["a.example"]);
            let text = if address.ends_with("/today") { r#"{ "degrees": 21 }"# } else { "warm" };
            Ok(Fetched::Text(text.into()))
        }));
        std::fs::create_dir_all(desk.folder.path().join("home/Trips")).unwrap();
        desk
    }

    fn install_weather(&mut self) {
        let package = json!({
            "id": "weather", "name": "Weather", "version": "1.0", "files": { "app.lua": WEATHER },
            "may": ["fs_read", "fs_write", "fs_delete", "shell", "folder:Trips", "site:a.example"],
        });
        let package = Package::read(&package.to_string()).unwrap();
        let source = PackageSource::Repo {
            repo: "ana/weather".into(),
            commit: "01".into(),
            is_fixed: false,
            fingerprint: String::new(),
        };
        let payload = json!({ "package": package, "source": source });
        self.person("desktop", "os.import_app", payload);
        self.open("weather");
    }

    fn weather_window(&mut self) -> String {
        self.info()
            .windows
            .into_iter()
            .map(|it| it.id)
            .find(|id| id.starts_with("weather"))
            .unwrap()
    }

    /// The app runs this command, and this is what it heard after that.
    fn weather(&mut self, name: &str, args: Value) -> String {
        let window = self.weather_window();
        self.person(&window, "go", json!({ "name": name, "args": args }));
        assert!(self.os.run_until_idle(Duration::from_secs(10)));
        self.model(&window)["heard"].as_str().unwrap_or_default().into()
    }

    fn weather_error(&mut self) -> String {
        let window = self.weather_window();
        let text = format!("{:?}", self.window(&window));
        self.person(&window, "os.dismiss_error", json!({}));
        text
    }
}

#[test]
fn an_app_stays_in_its_folders() {
    let mut desk = TestDesk::with_weather();
    desk.write("secret.txt", "mine");
    desk.write("Trips/rome.txt", "Rome");
    let outside = desk.folder.path().join("home");
    link_folder(outside, desk.folder.path().join("home/Trips/out")).unwrap();
    desk.install_weather();
    assert_eq!(desk.weather("read_file", json!(["Trips/rome.txt"])), "file_read");
    assert_eq!(desk.weather("list_dir", json!(["Trips"])), "dir_listed");
    for (name, args) in [
        ("read_file", json!(["secret.txt"])),
        ("read_file", json!(["Trips/../secret.txt"])),
        ("read_file", json!(["Trips/out/secret.txt"])),
        ("list_dir", json!(["."])),
        ("find_files", json!([".", "mine"])),
        ("rename", json!(["Trips/rome.txt", "rome.txt"])),
        ("write_file", json!(["Trips2/a.txt", "x"])),
        ("shell", json!(["ls Trips"])),
    ] {
        desk.weather(name, args.clone());
        let error = desk.weather_error();
        assert!(error.contains("own folders"), "{name} {args}: {error}");
        assert_eq!(desk.question(), None);
    }
}

#[test]
fn what_the_person_agreed_to_needs_no_question() {
    let mut desk = TestDesk::with_weather();
    desk.write("Trips/rome.txt", "Rome");
    desk.install_weather();
    assert_eq!(desk.weather("fetch", json!(["https://a.example/today"])), "fetched");
    assert_eq!(desk.model("weather")["degrees"], 21);
    // Now it has something from a website, and goes on all the same.
    assert_eq!(desk.weather("write_file", json!(["Trips/rome.txt", "21"])), "file_written");
    assert_eq!(desk.weather("fetch", json!(["https://a.example/text"])), "fetched");
    assert_eq!(desk.model("weather")["degrees"], "warm");
    // But deleting asks.
    desk.weather("delete", json!(["Trips/rome.txt"]));
    assert!(desk.question().is_some());
}

#[test]
fn an_app_gets_data_only_from_its_websites() {
    let mut desk = TestDesk::with_weather();
    desk.install_weather();
    for address in ["https://b.example/", "http://a.example/", "https://a.example@b.example/"] {
        assert_eq!(desk.weather("fetch", json!([address])), "effect_failed");
        assert!(desk.weather_error().contains("only over https from the websites"), "{address}");
    }
}

#[test]
fn an_app_that_nobody_kept_asks_first() {
    let mut desk = TestDesk::with_weather();
    let window = desk.os.open_app_from_source(agent(), "weather", WEATHER).unwrap();
    assert_eq!(window, "weather");
    desk.weather("fetch", json!(["https://a.example/today"]));
    let (_, _, action) = desk.question().unwrap();
    assert_eq!(action, "The app Weather wants to get data from a.example");
}

#[test]
fn a_change_of_an_agent_does_not_add_a_place() {
    let mut desk = TestDesk::with_weather();
    desk.write("secret.txt", "mine");
    desk.install_weather();
    let patch = "app.folders = {}; app.sites = { 'a.example', 'b.example' }";
    desk.os.patch_app(agent(), "weather", patch).unwrap();
    let check = |desk: &mut TestDesk| {
        desk.weather("read_file", json!(["secret.txt"]));
        assert!(desk.weather_error().contains("own folders"));
        desk.weather("fetch", json!(["https://b.example/"]));
        assert!(desk.weather_error().contains("only over https"));
    };
    check(&mut desk);
    desk.person("weather", "os.save_app", json!({}));
    desk.person("weather", "os.close", json!({}));
    desk.open("weather");
    check(&mut desk);
}

#[test]
fn the_person_takes_something_away_and_gives_it_back() {
    let mut desk = TestDesk::with_weather();
    desk.write("Trips/rome.txt", "Rome");
    desk.install_weather();
    desk.weather("fetch", json!(["https://a.example/today"]));
    let limit = |desk: &mut TestDesk, may: Value| {
        desk.person("desktop", "os.limit_app", json!({ "app": "weather", "may": may }));
        desk.info().saved_apps[0].may.words()
    };
    let may = json!(["fs_read", "ask_agent", "folder:Other"]);
    assert_eq!(limit(&mut desk, may), ["fs_read", "folder:Trips"], "and nothing that is new");
    assert_eq!(desk.model("weather")["degrees"], 21, "the open window has its data");
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.weather("fetch", json!(["https://a.example/today"])), "fetched");
    limit(&mut desk, json!(["fs_read"]));
    desk.weather("fetch", json!(["https://a.example/today"]));
    assert!(desk.weather_error().contains("only over https"));

    assert_eq!(limit(&mut desk, json!(["site:a.example"])), ["folder:Trips", "site:a.example"]);
    assert_eq!(desk.weather("fetch", json!(["https://a.example/today"])), "fetched");
    let error = desk.refuses(agent(), "os.limit_app", json!({ "app": "weather", "may": [] }));
    assert!(matches!(error, OsError::Denied(_)), "{error}");
}
