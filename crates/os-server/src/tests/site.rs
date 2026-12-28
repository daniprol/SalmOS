//! The website, as somebody without a script sees it.

use super::*;

impl World {
    pub(super) fn page(&self, path: &str) -> (u16, String) {
        let request = Request::builder().uri(path).body(Body::empty()).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        runtime.block_on(async {
            let answer = self.server.clone().oneshot(request).await.unwrap();
            let status = answer.status().as_u16();
            let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
            (status, String::from_utf8_lossy(&bytes).into_owned())
        })
    }

    /// Both have something: a trip planner by Ana, and a theme by Bob.
    fn with_apps() -> Self {
        let world = World::new();
        let trips = json!({
            "id": "trips", "name": "Trip planner", "version": "1.2", "about": "Days <b>and</b> costs",
            "entry": "app.lua", "may": ["fs_write", "folder:trips"], "tags": ["Travel", "with friends"],
        });
        let dark = json!({
            "id": "dark", "name": "Midnight", "version": "1", "about": "For the evening",
            "entry": "app.lua", "kind": "theme",
        });
        for (repo, number, manifest) in [("Ana/trips", 1, trips), ("bob/dark", 2, dark)] {
            let person = Person::new(number);
            let login = repo.split('/').next().unwrap();
            world.sign_in(&person, number.into(), login);
            world.push(repo, 'a', manifest);
            let publish =
                os_core::online::Publish { repo: repo.into(), files: Vec::new(), at_ms: NOW };
            let (status, answer) = world.ask("POST", "/api/apps", person.sign(publish));
            assert_eq!(status, 200, "{answer}");
        }
        world
    }
}

#[test]
fn an_empty_agora_invites() {
    let world = World::new();
    let (status, front) = world.page("/");
    assert_eq!(status, 200);
    assert!(front.contains("install.sh") && front.contains("install.ps1"));
    assert!(front.contains("no real house was booked"));
    assert!(front.contains("has just opened") && !front.contains("class=\"categories\""));
    let (status, market) = world.page("/agora");
    assert_eq!(status, 200);
    assert!(market.contains("Publish the first app") && !market.contains("role=\"search\""));
}

#[test]
fn people_search_and_look_into_a_category() {
    let world = World::with_apps();
    let has = |path: &str, trips: bool, dark: bool| {
        let (status, page) = world.page(path);
        assert_eq!(status, 200, "{path}");
        let found = (page.contains("/agora/Ana/trips"), page.contains("/agora/bob/dark"));
        assert_eq!(found, (trips, dark), "{path}");
        page
    };
    assert!(has("/", true, true).contains("/agora?tag=travel"));
    has("/agora", true, true);
    has("/agora?words=costs", true, false);
    has("/agora?tag=travel", true, false);
    has("/agora?tag=with+friends", true, false);
    has("/agora?kind=theme", false, true);
    has("/agora/ana", true, false);
    assert!(has("/agora?words=%22%3E%3Cb%3E", false, false).contains("No app has these words"));
}

#[test]
fn the_page_of_an_app_says_what_it_may_do() {
    let world = World::with_apps();
    let (status, page) = world.page("/agora/ana/trips");
    assert_eq!(status, 200);
    assert!(page.contains("Write files") && page.contains("Only in trips"));
    let (repo, commit) = ("Ana/trips", "a".repeat(40));
    assert!(page.contains(&format!("https://github.com/{repo}/tree/{commit}")));
    // What an author writes is never HTML.
    assert!(!page.contains("<b>and</b>"));
}

#[test]
fn a_wrong_address_is_a_page_for_people() {
    let world = World::new();
    for path in ["/x", "/agora/ana/nothing", "/agora/ana/..%2f", "/agora/nobody", "/static/x.css"] {
        let (status, page) = world.page(path);
        assert_eq!(status, 404, "{path}");
        assert!(page.starts_with("<!doctype html>"), "{path}");
    }
    assert_eq!(world.page("/static/site.css").0, 200);
}

#[test]
fn an_app_in_a_folder_has_a_page() {
    let world = World::new();
    let app = json!({ "id": "x", "name": "Tea", "version": "1", "about": "Time for tea" });
    world.push("ana/apps/tea", 'a', app.clone());
    world.push("ana/apps/water@v1", 'b', app.clone());
    world.push("ana/apps/one.salmos@beta", 'c', app);
    for place in ["ana/apps/tea", "ana/apps/water@v1", "ana/apps/one.salmos@beta"] {
        assert_eq!(world.publish(place).0, 200);
    }
    let page = |path: &str| {
        let (status, page) = world.page(path);
        assert_eq!(status, 200, "{path}");
        page
    };
    let tea = page("/agora/ana/apps/tea");
    let (a, b, c) = ("a".repeat(40), "b".repeat(40), "c".repeat(40));
    assert!(tea.contains(&format!("https://github.com/ana/apps/tree/{a}/tea")));
    assert!(tea.contains(&format!("githubusercontent.com/ana/apps/{a}/tea/picture.png")));
    assert!(!tea.contains("<dt>Updates") && tea.contains("href=\"/agora/ana/apps/water\""));
    let water = page("/agora/ana/apps/water");
    assert!(water.contains("ana/apps/water@v1</code>") && water.contains("It stays at v1"));
    assert!(water.contains(&format!("https://github.com/ana/apps/tree/{b}/water")));
    let one = page("/agora/Ana/apps/one.salmos");
    assert!(one.contains("From the branch beta") && !one.contains("data-picture"));
    assert!(one.contains(&format!("https://github.com/ana/apps/blob/{c}/one.salmos")));
    assert_eq!(page("/agora/ana").matches("<b>Tea</b>").count(), 3);
}

#[test]
fn old_links_lead_to_the_new_pages() {
    let world = World::with_apps();
    for (old, new) in [
        ("/apps", "/agora"),
        ("/apps?tag=travel&newest=true", "/agora?tag=travel&newest=true"),
        ("/apps/ana/trips", "/agora/ana/trips"),
        ("/makers/ana", "/agora/ana"),
    ] {
        let request = Request::builder().uri(old).body(Body::empty()).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let answer = runtime.block_on(world.server.clone().oneshot(request)).unwrap();
        assert_eq!((answer.status().as_u16(), answer.headers()["location"] == new), (308, true));
        assert_eq!(world.page(new).0, 200);
    }
}
