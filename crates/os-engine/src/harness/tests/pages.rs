//! An agent reads web pages in the background.

use os_core::page::{PageLink, Words};
use os_core::{Browsed, Page, PageAction, PagePart, Source};

use super::foreign::mode;
use super::together::{busy_desk, reply};
use super::*;

type Asked = Arc<Mutex<Vec<(String, PageAction)>>>;

fn read(url: Option<&str>, link: Option<u64>, part: Option<usize>) -> ToolCall {
    ToolCall::ReadPage { url: url.map(String::from), link, part }
}

/// A website of two pages with secrets, for which `https://down.example` does not exist.
fn website(desk: &mut TestDesk) -> Asked {
    let asked: Asked = Arc::default();
    let seen = asked.clone();
    desk.os.browser = Some(Arc::new(move |id, action, _| {
        seen.lock().unwrap().push((id.into(), action.clone()));
        let (url, problem) = match action {
            PageAction::Close => return Ok(Browsed::Nothing),
            PageAction::Open { url } if url.contains("down") => (url.as_str(), "No such website"),
            PageAction::Follow { link, .. } => (link.url.as_str(), ""),
            _ => ("https://a.example/", ""),
        };
        let word = |text: &str, link| Words { text: text.into(), link };
        let link = |node, url: &str| Some(PageLink { node, url: url.into() });
        let words = vec![
            word("A secret, ", None),
            word("more", link(2, "https://a.example/more")),
            word("Buy", link(3, "")),
        ];
        Ok(Browsed::Page(Page {
            url: url.into(),
            problem: problem.into(),
            visit: "7".into(),
            sections: 2,
            parts: vec![PagePart::Paragraph { words }],
            ..Page::default()
        }))
    }));
    asked
}

fn actions(asked: &Asked) -> Vec<PageAction> {
    asked.lock().unwrap().iter().map(|(_, action)| action.clone()).collect()
}

#[test]
fn an_agent_reads_pages_without_a_window() {
    let steps = vec![
        vec![read(Some("a.example"), None, None)],
        vec![read(None, Some(2), None), read(None, None, Some(2))],
        vec![reply("Read.")],
    ];
    let brain = MockBrain::new(steps);
    let (seen, store) = (brain.seen(), SharedStore::default());
    let mut desk = TestDesk::with_brain(Box::new(store.clone()), Some(Box::new(brain)));
    desk.open("pad");
    let asked = website(&mut desk);
    desk.ask("pad", "go");
    desk.wait();
    let run = desk.run_for("go").id;
    assert_eq!(desk.asked(), [(run.clone(), "The agent wants to open a web page".into())]);
    assert_eq!(actions(&asked), []);
    desk.answer_run(&run, "os.permit", json!({}));

    assert_eq!(desk.asked(), [], "where a link leads is no secret of the person");
    let link = PageLink { node: 2, url: "https://a.example/more".into() };
    let expected = [
        PageAction::Open { url: "https://a.example".into() },
        PageAction::Follow { visit: "7".into(), link, click: false },
        PageAction::Turn { section: 1 },
        PageAction::Close,
    ];
    assert_eq!(actions(&asked), expected);
    assert!(asked.lock().unwrap().iter().all(|(id, _)| *id == format!("run:{run}")));
    let output = requests(&seen)[1].history[0].1.output.clone();
    let text = "A secret, [more](link:2)[Buy](link:3)";
    assert_eq!(
        output,
        json!({ "url": "https://a.example/", "title": "", "text": [
        text, "Part 1 of 2. [Next](section:2)",
    ] })
    );

    let run = desk.run_for("go");
    assert_eq!(run.foreign, [Source::Page { site: "a.example".into() }]);
    let labels: Vec<_> = run.steps.iter().map(|step| step.label.as_str()).collect();
    assert_eq!(
        labels[..3],
        ["Read a.example", "Read a page behind a link", "Read more of the page"]
    );
    assert_eq!(run.steps[0].output, "https://a.example/");
    assert!(!store.stored().contains("secret"), "the text of a page is not kept");
}

#[test]
fn what_a_page_says_can_not_open_the_next_address_by_itself() {
    let steps = vec![
        vec![read(Some("a.example"), None, None)],
        vec![read(Some("evil.example?q=1"), None, None)],
        vec![reply("Done.")],
    ];
    let (mut desk, _) = busy_desk(vec![("go", steps)]);
    let asked = website(&mut desk);
    mode(&mut desk, "pad", "yolo");
    desk.ask("pad", "go");
    desk.wait();
    assert_eq!(actions(&asked).len(), 1);
    assert_eq!(desk.asked().len(), 1);
    desk.os.stop_runs(|_| true);
    assert_eq!(actions(&asked).last(), Some(&PageAction::Close));
}

#[test]
fn an_agent_learns_why_there_is_no_page() {
    for (call, expected) in [
        (read(None, Some(2), None), "read a page with `url` first"),
        (read(None, None, None), "give one of"),
        (read(Some("file:///etc/passwd"), None, None), "Only http and https"),
        (read(Some("down.example"), None, None), "https://down.example: No such website"),
    ] {
        let first = vec![read(Some("a.example"), None, None), read(None, Some(3), None)];
        let steps = vec![vec![call], first, vec![reply("Done.")]];
        let (mut desk, seen) = busy_desk(vec![("go", steps)]);
        website(&mut desk);
        mode(&mut desk, "pad", "yolo");
        desk.ask("pad", "go");
        desk.wait();
        let results = requests(&seen)[2].history.clone();
        let errors: Vec<_> =
            results.iter().filter(|(_, it)| !it.ok).map(|(_, it)| &it.output).collect();
        assert!(errors[0].as_str().unwrap().contains(expected), "{errors:?}");
        assert!(errors[1].as_str().unwrap().contains("only runs a script"), "{errors:?}");
    }
}
