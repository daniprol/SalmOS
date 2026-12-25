//! The Viewer, with a reader that needs no real pictures.

use os_core::PictureFit;

use super::*;

impl Desk {
    /// Waits for the picture that is on its way.
    #[track_caller]
    fn idle(&mut self) {
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    #[track_caller]
    fn opens(&mut self, row: usize) {
        self.act("viewer", "pick", Interaction::Pick(row));
        self.idle();
    }

    /// The number of the page that is on the screen.
    fn shown(&mut self) -> Option<u32> {
        fn pixel(node: &UiNode) -> Option<u32> {
            match node {
                UiNode::BitmapBox { pixels, .. } => pixels.first().copied(),
                _ => node.children().into_iter().find_map(pixel),
            }
        }
        pixel(&self.window("viewer"))
    }
}

#[test]
fn files_open_from_files_and_from_the_viewer() {
    let mut desk = desk(&[("a.png", "1"), ("b.pdf", "3"), ("c.txt", "text"), ("more/d.jpg", "1")]);
    desk.open("files");
    desk.double_click("b.pdf");
    desk.idle();
    assert_eq!(desk.os.desktop().focused.as_deref(), Some("viewer"));
    assert!(desk.text("viewer").contains("Page 1 of 3"));
    assert_eq!(desk.shown(), Some(0));

    desk.click("viewer", "list");
    assert_eq!(desk.items("viewer", "pick"), ["more", "a.png", "b.pdf"]);
    desk.opens(1);
    assert!(desk.text("viewer").contains("640 × 480"));
    desk.click("viewer", "next");
    desk.idle();
    assert_eq!(desk.model("viewer")["file"], "b.pdf");

    desk.click("viewer", "list");
    desk.act("viewer", "pick", Interaction::Pick(0));
    assert_eq!(desk.items("viewer", "pick"), ["d.jpg"]);
    desk.click("viewer", "up");
    assert_eq!(desk.items("viewer", "pick").len(), 3);
}

#[test]
fn only_the_page_where_somebody_stops_is_shown() {
    let mut desk = desk(&[("b.pdf", "9")]);
    desk.open("viewer");
    desk.opens(0);
    // Nobody waits for the pages between.
    for _ in 0..3 {
        desk.click("viewer", "page_forward");
    }
    desk.idle();
    assert_eq!((desk.shown(), desk.model("viewer")["page"].as_u64()), (Some(3), Some(3)));
    let turn =
        Message::new(Actor::Agent("salmos".into()), "viewer", "turn_to", json!({ "page": 99 }));
    desk.os.dispatch(turn).unwrap();
    desk.idle();
    assert_eq!(desk.shown(), Some(8), "it is the last one");
}

#[test]
fn a_broken_file_says_so_and_the_next_one_opens() {
    let mut desk = desk(&[("a.png", "nonsense"), ("b.png", "1")]);
    desk.open("viewer");
    desk.opens(0);
    assert!(desk.text("viewer").contains("this file is broken"));
    desk.click("viewer", "next");
    desk.idle();
    assert_eq!(desk.shown(), Some(0));
    assert!(!desk.text("viewer").contains("broken"));
}

#[test]
fn a_file_that_changes_is_opened_again() {
    let mut desk = desk(&[("b.pdf", "2")]);
    desk.open("viewer");
    desk.opens(0);
    desk.open("files");
    std::fs::write(desk.home.path().join("b.pdf"), "0007").unwrap();
    desk.open("terminal");
    desk.run("true");
    assert_eq!(desk.model("viewer")["pages"], 7);
}

#[test]
fn only_the_os_shows_pictures_and_no_event_holds_them() {
    let mut desk = desk(&[("a.png", "1")]);
    desk.open("viewer");
    desk.opens(0);
    let fake = json!({ "picture": { "w": 1, "h": 1, "pixels": [77] }, "page": 0, "pages": 1,
        "width": 1, "height": 1 });
    let agent = Actor::Agent("salmos".into());
    desk.os.dispatch(Message::new(agent, "viewer", "picture_ready", fake)).unwrap();
    assert_eq!(desk.shown(), Some(0));
    for event in desk.os.events().filter(|event| event.message.msg_type == "picture_ready") {
        assert!(event.message.payload["picture"]["pixels"].is_null());
    }
    let outside = Message::new(Actor::Human, "viewer", "open_file", json!({ "path": "../a.png" }));
    desk.os.dispatch(outside).unwrap();
    assert!(desk.text("viewer").contains("outside the workspace"));
}

#[test]
fn a_page_can_be_as_wide_as_the_window() {
    let mut desk = desk(&[("a.png", "1")]);
    desk.open("viewer");
    desk.opens(0);
    assert!(desk.window("viewer").find("page:a.png:0").is_none(), "a photo starts whole");
    desk.click("viewer", "fit");
    let window = desk.window("viewer");
    let Some(UiNode::Scroll { children, .. }) = window.find("page:a.png:0") else {
        panic!("it doesn't scroll")
    };
    assert!(matches!(children[..], [UiNode::BitmapBox { fit: PictureFit::Width, .. }]));
}
