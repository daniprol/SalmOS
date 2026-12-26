//! A person makes things larger in the settings.

use os_core::Display;

use super::*;

fn page(size: (u32, u32), suited: u16) -> Desk {
    let mut desk = desk(&[]);
    desk.os.set_display(Display::new(size, size, suited, None));
    desk.choose(BAR_ID, "salmos", "Settings");
    desk.act("settings", "tab", Interaction::Pick(1));
    desk
}

fn list(desk: &mut Desk, id: &str) -> (Vec<String>, usize) {
    match desk.window("settings").find(id) {
        Some(UiNode::Select { options, selected_index, .. }) => (options.clone(), *selected_index),
        other => panic!("no list {id}: {other:?}"),
    }
}

#[test]
fn the_scales_are_those_that_fit_on_the_screen() {
    let mut desk = page((1920, 1080), 100);
    let shown =
        (["Automatic (100%)", "100%", "125%", "150%", "175%"].map(String::from).to_vec(), 0);
    assert_eq!(list(&mut desk, "scale"), shown);
    desk.act("settings", "scale", Interaction::Pick(3));
    assert_eq!((desk.os.scale(), list(&mut desk, "scale").1), (Some(150), 3));
    desk.act("settings", "scale", Interaction::Pick(0));
    assert_eq!((desk.os.scale(), list(&mut desk, "scale").1), (None, 0));
    // One that is not in the list, such as from the command line.
    desk.os.set_scale(Some(160)).unwrap();
    assert_eq!(list(&mut desk, "scale").0[4], "160%");
    assert_eq!(list(&mut desk, "scale").1, 4);
}

#[test]
fn the_page_says_how_much_room_there_is() {
    let mut desk = page((3840, 2160), 200);
    let page = format!("{:?}", desk.window("settings"));
    let room = "SalmOS has 3840×2160 pixels here. At 200% that is as much room as 1920×1080.";
    assert!(page.contains(room), "{page}");
    assert!(page.contains("makes everything larger"), "{page}");
}

#[test]
fn every_part_has_a_size_of_its_own_and_buttons_change_all() {
    let mut desk = page((1920, 1080), 100);
    for part in os_core::display::PARTS {
        let id = format!("size:{}", part.key);
        let (options, now) = list(&mut desk, &id);
        assert_eq!(options[now], "100%");
        desk.act("settings", &id, Interaction::Pick(options.len() - 1));
        assert_eq!(desk.os.sizes().of(part.key), part.steps.last().copied(), "{id}");
    }
    desk.click("settings", "sizes:2");
    assert_eq!((desk.os.sizes().text, desk.os.sizes().spacing), (125, 110));
    desk.click("settings", "sizes:0");
    assert_eq!(desk.os.sizes().text, 90);
    desk.click("settings", "sizes:1");
    assert!(desk.os.sizes().is_usual());
}
