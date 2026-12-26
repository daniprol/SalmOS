//! What a person does with the bin.

use super::everyday::THREE;
use super::*;

#[test]
fn the_bin_puts_things_back_where_they_were() {
    let mut desk = desk(&THREE);
    desk.open("bin");
    assert_eq!(desk.status("bin"), "The bin is empty");
    desk.open("files");
    desk.double_click("docs");
    desk.select("files", &[0]);
    desk.menu("files", "delete");
    desk.answer("os.permit");
    assert_eq!(desk.items("bin", "pick"), ["plan.txt"]);
    assert!(desk.text("bin").contains(r#"["plan.txt","docs","#));

    std::fs::remove_dir(desk.home.join("docs")).unwrap();
    std::fs::write(desk.home.join("docs"), "").unwrap();
    std::fs::remove_file(desk.home.join("docs")).unwrap();
    desk.select("bin", &[0]);
    desk.menu("bin", "restore");
    assert_eq!(desk.file("docs/plan.txt").unwrap(), "plan", "with its folder");
    assert_eq!(desk.status("bin"), "The bin is empty");
    desk.os("os.undo", json!({}));
    assert_eq!(desk.items("bin", "pick"), ["plan.txt"]);
    assert_eq!(desk.file("docs/plan.txt"), None);
}

#[test]
fn what_is_deleted_for_good_is_gone_and_undo_says_so() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[1, 2, 3]);
    desk.menu("files", "delete");
    desk.answer("os.permit");
    desk.open("bin");
    desk.select("bin", &[0]);
    desk.menu("bin", "delete");
    assert_eq!(desk.questions(), 1, "always a question");
    desk.answer("os.permit");
    assert_eq!(desk.items("bin", "pick").len(), 2);
    desk.menu("bin", "empty");
    desk.answer("os.deny");
    assert_eq!(desk.items("bin", "pick").len(), 2);
    desk.menu("bin", "empty");
    desk.answer("os.permit");
    assert_eq!(desk.status("bin"), "The bin is empty");
    let undone = desk.os.dispatch(Message::new(Actor::Human, "desktop", "os.undo", json!({})));
    let words = format!("{undone:?}{}", desk.text("files"));
    assert!(words.contains("bin") && !words.contains("os error"), "{words}");
}

#[test]
fn undo_never_finds_something_else_in_the_place_of_what_was_emptied() {
    let mut desk = desk(&[("a.txt", "secret")]);
    desk.open("files");
    let delete = |desk: &mut Desk| {
        desk.select("files", &[0]);
        desk.menu("files", "delete");
        desk.answer("os.permit");
    };
    delete(&mut desk);
    desk.open("bin");
    desk.menu("bin", "empty");
    desk.answer("os.permit");
    std::fs::write(desk.home.join("a.txt"), "other").unwrap();
    let changed = Message::new(Actor::System, "files", "files_changed", json!({}));
    desk.os.dispatch(changed).unwrap();
    delete(&mut desk);
    desk.os("os.undo", json!({}));
    assert_eq!(desk.file("a.txt").unwrap(), "other");
    std::fs::remove_file(desk.home.join("a.txt")).unwrap();
    let _ = desk.os.dispatch(Message::new(Actor::Human, "desktop", "os.undo", json!({})));
    assert_eq!(desk.file("a.txt"), None);
}

#[test]
fn a_folder_that_came_back_with_its_file_goes_again_with_undo() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.double_click("docs");
    desk.select("files", &[0]);
    desk.menu("files", "delete");
    desk.answer("os.permit");
    std::fs::remove_dir(desk.home.join("docs")).unwrap();
    desk.open("bin");
    desk.select("bin", &[0]);
    desk.menu("bin", "restore");
    assert!(desk.home.join("docs").is_dir());
    desk.os("os.undo", json!({}));
    assert!(!desk.home.join("docs").exists());
    desk.os("os.redo", json!({}));
    assert_eq!(desk.file("docs/plan.txt").unwrap(), "plan");
}

#[test]
fn the_next_one_is_selected_and_an_undone_copy_can_come_back() {
    let mut desk = desk(&THREE);
    desk.open("files");
    desk.select("files", &[1, 2, 3]);
    desk.menu("files", "delete");
    desk.answer("os.permit");
    desk.open("bin");
    desk.select("bin", &[0]);
    desk.menu("bin", "restore");
    assert_eq!(desk.model("bin")["selected"].as_array().unwrap().len(), 1);
    desk.menu("bin", "restore");
    desk.menu("bin", "restore");
    assert_eq!(desk.status("bin"), "The bin is empty");

    desk.double_click("docs");
    desk.select("files", &[0]);
    desk.menu("files", "copy");
    desk.menu("files", "paste");
    desk.os("os.undo", json!({}));
    assert!(desk.text("bin").contains(r#"["plan (2).txt","docs","#));
}
