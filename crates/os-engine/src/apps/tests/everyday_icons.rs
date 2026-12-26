//! What a person does with the icons on the desktop.

use super::everyday::THREE;
use super::*;

#[test]
fn a_file_goes_to_the_desktop_and_opens_from_there() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[0, 1]);
    desk.menu("files", "pin");
    let icons = desk.icons();
    assert_eq!(icons[icons.len() - 2..], ["os.open_path:docs", "os.open_path:a.txt"]);

    desk.select("files", &[1]);
    desk.menu("files", "rename");
    desk.act("files", "name", Interaction::Submit("ideas.txt".into()));
    assert_eq!(desk.icons().last().unwrap(), "os.open_path:ideas.txt");
    desk.os("os.open_path", json!({ "arg": "ideas.txt" }));
    assert_eq!(desk.model("notes")["body"], "a");

    // The icon goes with the file, and comes back with it.
    desk.menu("files", "delete");
    desk.answer("os.permit");
    assert_eq!(desk.icons().last().unwrap(), "os.open_path:docs");
    desk.os("os.undo", json!({}));
    assert_eq!(desk.icons().last().unwrap(), "os.open_path:ideas.txt");
}

#[test]
fn icons_can_be_moved_removed_and_put_back() {
    let mut desk = desk(&[]);
    let all = desk.icons();
    assert_eq!(all[0], "os.open:files");
    desk.os("os.pin", json!({ "arg": "os.open:files", "at": 2 }));
    assert_eq!(desk.icons()[..3], [all[1].clone(), all[2].clone(), all[0].clone()]);
    desk.os("os.unpin", json!({ "arg": "os.open:files" }));
    assert_eq!(desk.icons().len(), all.len() - 1);
    assert!(!desk.icons().contains(&all[0]));
    desk.os("os.reset_icons", json!({}));
    assert_eq!(desk.icons().len(), all.len());
    assert!(desk.icons().contains(&all[0]));
    for wrong in ["os.open:nothing", "os.open_path:nothing", "os.quit", "", "os.open_path:../x"] {
        let message = Message::new(Actor::Human, "desktop", "os.pin", json!({ "arg": wrong }));
        let _ = desk.os.dispatch(message);
        assert_eq!(desk.icons().len(), all.len(), "{wrong}");
    }
}

#[test]
fn an_icon_keeps_its_place_while_its_file_is_away() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[1, 2]);
    desk.menu("files", "pin");
    let icons = desk.icons();
    desk.select("files", &[1]);
    desk.menu("files", "delete");
    desk.answer("os.permit");
    // Another icon moves in between.
    desk.os("os.pin", json!({ "arg": "os.open_path:b.txt", "at": 0 }));
    desk.os("os.undo", json!({}));
    let now = desk.icons();
    assert_eq!(now[0], "os.open_path:b.txt");
    assert_eq!(now.last().unwrap(), "os.open_path:a.txt");
    assert_eq!(now.len(), icons.len());
}
