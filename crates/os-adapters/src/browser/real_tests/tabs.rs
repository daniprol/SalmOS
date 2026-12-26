//! Several tabs in one window.

use super::*;

#[test]
#[ignore = "needs a Chromium"]
fn real_tabs_share_cookies_and_stay_as_they_are() {
    let site = website();
    let browser = crate::browser::connect(None);
    let act = |action| browser("window", &action, 100);
    let open = |path: &str| page(act(PageAction::Open { url: format!("{site}{path}") }));
    let select = |index| page(act(PageAction::SelectTab { index }));

    let first = open("/cookie?fish=salmon");
    assert_eq!((first.tabs.len(), first.tab), (1, 0));
    let empty = page(act(PageAction::NewTab));
    assert_eq!((empty.url.as_str(), empty.tabs.len(), empty.tab), ("", 2, 1));
    assert!(matches!(act(PageAction::Look { wait: true }), Ok(Browsed::Nothing)));
    let second = open("/cookie?");
    assert_eq!(second.tabs, ["fish=salmon", "fish=salmon"]);
    assert_ne!(second.visit, first.visit);
    let again = select(0);
    assert_eq!((&again.url, &again.visit, again.tab), (&first.url, &first.visit, 0));
    assert!(matches!(act(PageAction::Look { wait: false }), Ok(Browsed::Picture(_))));

    // What a page opens gets a tab, and the page stays.
    let play = open("/play");
    let thanks = page(act(PageAction::Fill {
        visit: play.visit.clone(),
        site: "here".into(),
        fields: Vec::new(),
        button: Some(button(&play, "New window")),
        enter: None,
    }));
    assert_eq!((text(&thanks).as_str(), thanks.tab, thanks.tabs.len()), ("/thanks", 2, 3));
    assert_eq!(thanks.tabs[0], "Play");
    let second = page(act(PageAction::CloseTab { index: 2 }));
    assert_eq!(second.tab, 1);
    assert_eq!(select(0).visit, play.visit);

    page(act(PageAction::CloseTab { index: 1 }));
    let none = page(act(PageAction::CloseTab { index: 0 }));
    assert_eq!((none.url.as_str(), none.tabs.len()), ("", 0));
    assert_eq!(open("/cookie?").tabs.len(), 1);
}

#[test]
#[ignore = "needs a Chromium"]
fn nobody_waits_for_a_moving_page_in_another_tab() {
    let site = website();
    let browser = crate::browser::connect(None);
    let act = |action| browser("window", &action, 100);
    page(act(PageAction::Open { url: format!("{site}/video") }));
    act(PageAction::Look { wait: false }).unwrap();
    thread::scope(|scope| {
        let looks = scope.spawn(|| {
            let look = || act(PageAction::Look { wait: true }).unwrap();
            while look() != Browsed::Nothing {}
        });
        let start = Instant::now();
        page(act(PageAction::NewTab));
        looks.join().unwrap();
        assert!(start.elapsed() < Duration::from_secs(2));
    });
    assert_eq!(page(act(PageAction::SelectTab { index: 0 })).title, "Video");
}
