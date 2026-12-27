//! The marketplace.

use os_core::online::Publish;

use super::*;

fn trips() -> Value {
    json!({
        "id": "trips", "name": "Trip planner", "version": "1.2", "about": "Days and who owes whom",
        "entry": "app.lua", "may": ["fs_write", "folder:trips"], "tags": ["Travel"],
        "icon": "globe", "news": "New", "data": { "days": [1] }, "files": { "a.txt": "x" },
    })
}

fn app(name: &str) -> Value {
    json!({ "id": "x", "name": name, "version": "1", "about": "100% #1", "entry": "app.lua" })
}

impl World {
    /// Its owner publishes it.
    fn publish(&self, repo: &str) -> (StatusCode, Value) {
        let login = repo.trim().trim_start_matches("https://github.com/").split('/').next();
        let login = login.unwrap().to_lowercase();
        let number = login.bytes().next().unwrap();
        let person = Person::new(number);
        self.sign_in(&person, number.into(), &login);
        self.publish_as(&person, repo)
    }

    fn publish_as(&self, person: &Person, repo: &str) -> (StatusCode, Value) {
        let at_ms = self.clock.load(Ordering::Relaxed);
        self.ask("POST", "/api/apps", person.sign(Publish { repo: repo.into(), at_ms }))
    }

    fn found(&self, search: &str) -> Vec<String> {
        let (status, found) = self.ask("GET", &format!("/api/apps?{search}"), Value::Null);
        assert_eq!(status, 200, "{found}");
        let name = |app: &Value| app["package"]["name"].as_str().unwrap().to_string();
        found.as_array().unwrap().iter().map(name).collect()
    }

    fn got(&self, repo: &str, who: char) -> StatusCode {
        self.ask(
            "POST",
            "/api/apps/got",
            json!({ "repo": repo, "who": who.to_string().repeat(64) }),
        )
        .0
    }
}

#[test]
fn an_app_is_what_its_repository_says() {
    let world = World::new();
    world.push("ana/trips", 'a', trips());
    let (status, listing) = world.publish(" https://github.com/ana/trips ");
    assert_eq!((status, &listing["repo"]), (StatusCode::OK, &json!("ana/trips")));
    assert_eq!(listing["commit"], "a".repeat(40));
    assert_eq!(listing["package"]["may"], json!(["fs_write", "folder:trips"]));
    assert_eq!(
        (&listing["package"]["icon"], listing["package"].get("news")),
        (&json!("globe"), None)
    );
    // The code and the data stay where they are.
    assert_eq!((listing["package"].get("files"), listing["package"].get("data")), (None, None));
    assert_eq!(world.found(""), ["Trip planner"]);

    // Nothing new is no news, whoever asks.
    world.wait(1000);
    assert_eq!(world.publish("ana/trips").1["at_ms"], NOW);
    world.push("ana/trips", 'b', trips());
    assert_eq!(world.publish("ana/trips").1["at_ms"], NOW + 1000);
}

#[test]
fn people_find_apps_by_words_kind_and_tag() {
    let world = World::new();
    let mut theme = app("Midnight");
    theme["kind"] = json!("theme");
    for (repo, manifest) in
        [("ana/trips", trips()), ("bob/water", app("Water")), ("bob/dark", theme)]
    {
        world.wait(1);
        world.push(repo, 'a', manifest);
        world.publish(repo);
    }
    assert_eq!(world.found("newest=true"), ["Midnight", "Water", "Trip planner"]);
    assert_eq!(world.found("words=OWES+trip"), ["Trip planner"]);
    assert_eq!(world.found("words=bob"), ["Midnight", "Water"]);
    assert_eq!(world.found("words=owes+water"), Vec::<String>::new());
    assert_eq!(world.found("words=100%25+%231"), ["Midnight", "Water"]);
    assert_eq!(world.found("tag=travel"), ["Trip planner"]);
    assert_eq!(world.found("tag=trave"), Vec::<String>::new());
    assert_eq!(world.found("kind=theme"), ["Midnight"]);
    assert_eq!(world.found("words='%20or%201=1"), Vec::<String>::new());
    assert_eq!(world.ask("GET", "/api/apps?kind=x", Value::Null).0, 400);
}

#[test]
fn each_person_counts_once() {
    let world = World::new();
    for repo in ["ana/one", "ana/two"] {
        world.push(repo, 'a', app(repo));
        world.publish(repo);
    }
    for who in ['a', 'a', 'b'] {
        assert_eq!(world.got("Ana/Two", who), 200);
    }
    assert_eq!(
        (world.got("ana/one", 'a'), world.got("no/app", 'a')),
        (StatusCode::OK, StatusCode::OK)
    );
    assert_eq!(world.got("ana/one", 'x'), 400);
    let found = world.ask("GET", "/api/apps", Value::Null).1;
    assert_eq!((&found[0]["repo"], &found[0]["used"]), (&json!("ana/two"), &json!(2)));
    // A new version keeps the number.
    world.push("ana/two", 'b', app("Two"));
    assert_eq!(world.publish("ana/two").1["used"], 2);
}

#[test]
fn an_author_takes_an_app_out_in_the_repository() {
    let world = World::new();
    let mut unlisted = trips();
    unlisted["tags"] = json!(["unlisted"]);
    for (commit, manifest, status) in [('b', unlisted, 410), ('c', Value::Null, 404)] {
        world.push("ana/trips", 'a', trips());
        assert_eq!(world.publish("ana/trips").0, 200);
        world.push("ana/trips", commit, manifest.clone());
        if manifest.is_null() {
            let manifests = |address: &String, _: &mut String| !address.ends_with("salmos.json");
            world.pages.lock().unwrap().retain(manifests);
        }
        assert_eq!(world.publish("ana/trips").0.as_u16(), status);
        assert!(world.found("").is_empty());
    }
}

#[test]
fn what_is_no_app_is_refused_with_a_reason() {
    let world = World::new();
    let problem = |repo: &str| {
        let (status, answer) = world.publish(repo);
        (status.as_u16(), answer["problem"].as_str().unwrap_or_default().to_string())
    };
    assert!(problem("trips").1.contains("owner/name"));
    assert!(problem("ana/no").1.contains("no public repository ana/no"));
    let with = |key: &str, value: Value| {
        let mut manifest = trips();
        manifest[key] = value;
        world.push("ana/x", 'a', manifest);
        let (status, words) = problem("ana/x");
        assert_eq!(status, 400, "{words}");
        words
    };
    assert!(with("name", json!("a\nb")).contains("`name`"));
    assert!(with("about", json!("")).contains("`about`"));
    assert!(with("tags", json!(vec!["a"; 9])).contains("`tags`"));
    assert!(with("kind", json!("settings")).contains("only for the person"));
    assert!(with("entry", json!("other.lua")).contains("`other.lua`"));
    assert!(with("entry", json!("../app.lua")).contains("no path inside"));
    assert!(with("may", json!(["root"])).contains("`root`"));
}

#[test]
fn only_the_owner_of_a_repository_publishes_it() {
    let world = World::new();
    world.push("ana/trips", 'a', trips());
    let (ana, eve) = (Person::new(1), Person::new(2));
    let (status, answer) = world.publish_as(&ana, "ana/trips");
    assert_eq!(status, 428, "{answer}");
    world.sign_in(&ana, 1, "Ana");
    assert_eq!(world.publish_as(&ana, "ana/trips").0, 200);

    world.sign_in(&eve, 2, "eve");
    world.pages.lock().unwrap().clear();
    let (status, answer) = world.publish_as(&eve, "ana/trips");
    assert_eq!(status, 403);
    assert_eq!(answer["problem"], "ana/trips belongs to ana, and you are eve on GitHub");
    assert_eq!(world.found(""), ["Trip planner"], "eve can't take it out either");
    let old = ana.sign(Publish { repo: "ana/trips".into(), at_ms: NOW });
    world.wait(6 * 60 * 1000);
    assert!(world.problem("POST", "/api/apps", old).1.contains("clock"));
}
