//! What apps tell the person, in the corner of the screen.

use os_core::{IconName, Notice};

use super::*;

const SCREEN: (i32, i32) = (1280, 720);

fn notice(window: &str, text: &str) -> Notice {
    Notice {
        window: window.into(),
        app: "Pulse".into(),
        icon: IconName::Pulse,
        title: "Time for a break".into(),
        text: text.into(),
        at_ms: 1,
    }
}

/// Four windows with something to say, one that is minimized, and `four` in front.
fn desktop() -> Desktop {
    let windows = ["one", "two", "three", "four"].map(|id| window(id, [0, 0, 300, 200], json!([])));
    let long = "The next part starts in five minutes. ".repeat(8);
    let notices = ["one", "two", "three", "hidden", "four"].map(|id| notice(id, &long));
    Desktop { notices: notices.into(), ..desktop_with(windows.into()) }
}

fn layout<'a>(desktop: &'a Desktop, theme: &Theme) -> ScreenLayout<'a> {
    layout_desktop(desktop, theme, &ViewState::default(), SCREEN.0, SCREEN.1)
}

#[test]
fn the_newest_are_in_the_corner_and_can_be_clicked() {
    let desktop = desktop();
    for theme in &Themes::built_in().all() {
        let layout = layout(&desktop, theme);
        let grounds: Vec<_> = layout.notices.iter().step_by(2).collect();
        let windows: Vec<_> = grounds.iter().map(|it| it.window).collect();
        assert_eq!(windows, ["hidden", "three", "two"], "the front one is seen already");
        for (ground, above) in grounds.iter().zip(&grounds[1..]) {
            assert!(above.rect.bottom() < ground.rect.y, "{}", theme.id);
        }
        for placed in &layout.notices {
            assert_eq!(placed.rect.intersect(layout.area), placed.rect, "{}", theme.id);
            let id = placed.id().unwrap();
            assert_eq!(hit_center(&layout, placed), Some(Hit::Button(key(placed.window, id))));
        }
    }
}

#[test]
fn its_lines_stay_on_it() {
    let mut desktop = desktop();
    for (text, lines) in [("", 0), ("Stretch", 1), (&*"many words ".repeat(18), 2)] {
        desktop.notices = vec![notice("one", text)];
        for theme in &Themes::built_in().all() {
            let layout = layout(&desktop, theme);
            let Parts::Notice(part) = &layout.notices[0].parts else { panic!("no notice") };
            assert_eq!(part.text.len(), lines, "{}", theme.id);
            assert_eq!(part.text.last().is_some_and(|it| it.1.ends_with('…')), lines == 2);
            let rects = [part.picture, part.app.0, part.title.0];
            for rect in rects.into_iter().chain(part.text.iter().map(|it| it.0)) {
                assert_eq!(rect.intersect(layout.notices[0].rect), rect, "{}", theme.id);
            }
        }
    }
}

#[test]
fn it_is_drawn_and_in_the_outline() {
    let desktop = Desktop { notices: vec![notice("one", "Stretch")], ..desktop() };
    let quiet = Desktop { notices: Vec::new(), ..desktop.clone() };
    for theme in Themes::built_in().all() {
        let picture =
            |desktop| Picture::new(desktop, &theme.id, &ViewState::default(), (1280, 720), 1);
        assert_ne!(picture(&quiet).sheet.pixels(), picture(&desktop).sheet.pixels());
    }
    let mut renderer = HeadlessRenderer::new(Themes::built_in(), screen(1280, 720));
    renderer.render(&desktop).unwrap();
    let line = "notice #one Pulse: \"Time for a break\" \"Stretch\"\n";
    assert!(renderer.tree().contains(line), "{}", renderer.tree());
    assert!(renderer.ascii().contains("Time for a break"));
}
