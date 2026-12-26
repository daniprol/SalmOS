//! Pages on screens where a pixel of the desktop has more than one real pixel.

use super::*;

/// The width of the next picture, and how many come in a second.
fn stream(look: impl Fn(PageAction) -> Browsed) -> (u32, f32) {
    let start = Instant::now();
    let mut width = 0;
    for _ in 0..20 {
        match look(PageAction::Look { wait: true }) {
            Browsed::Picture(look) => width = look.picture.w,
            other => panic!("{other:?}"),
        }
    }
    (width, 20.0 / start.elapsed().as_secs_f32())
}

#[test]
#[ignore = "needs a Chromium"]
fn real_pages_are_as_sharp_as_the_screen_also_when_they_move() {
    let site = website();
    for first in [100, 125, 200] {
        let browser = super::super::connect(None);
        let act = |scale, action| browser("window", &action, scale).unwrap();
        page(Ok(act(first, PageAction::Open { url: format!("{site}/video") })));
        act(first, PageAction::Touch { touches: vec![Touch::Size { w: 1200, h: 700 }] });
        // The person changes the scale while the page is open, and goes back.
        for scale in [first, 150, first] {
            act(scale, PageAction::Look { wait: false });
            let (width, speed) = stream(|action| act(scale, action));
            eprintln!("started at {first}%, now {scale}%: {speed:.0} pictures per second");
            assert_eq!(width, 1200 * u32::from(scale) / 100);
        }
    }
}

#[test]
#[ignore = "needs a Chromium"]
fn real_pages_are_the_same_at_every_scale() {
    let site = website();
    let read = |scale| {
        let browser = super::super::connect(None);
        let act = |action| browser("window", &action, scale);
        let page = page(act(PageAction::Open { url: format!("{site}/") }));
        let words = page.parts.iter().map(|part| match part {
            PagePart::Heading { words } | PagePart::Paragraph { words } => {
                words.iter().map(|it| it.text.as_str()).collect()
            }
            PagePart::Menu { label, .. } | PagePart::Field { label, .. } => label.clone(),
            PagePart::Button { label, .. } | PagePart::Check { label, .. } => label.clone(),
            other => format!("{:?}", std::mem::discriminant(other)),
        });
        words.collect::<Vec<String>>()
    };
    assert_eq!(read(100), read(200));
}
