//! Ink, screentone and one red.

use super::*;

pub fn theme() -> Theme {
    let (ink, paper, red) = (hex(0x111111), WHITE, hex(0xd9153b));
    let b = |c: Rgba, w: f32| skin(c, ink).line(w, ink);
    let tone = |s: f32| Fill::Dots { paper, ink, step: 5., size: s };
    Theme {
        id: "manga".into(),
        family: Family::Manga,
        name: "Manga".into(),
        about: "Ink on paper: panels, screentone, speed lines, and one red.".into(),
        body: f(Face::ComicBold, 14.5),
        strong: f(Face::ComicBold, 14.5),
        small: f(Face::ComicBold, 12.5),
        heading: f(Face::Bangers, 27.).track(0.6),
        title: f(Face::Bangers, 18.).track(0.9),
        control: f(Face::ComicBold, 14.5),
        mono: f(Face::JetBrains, 13.),
        line_h: 21.,
        control_h: 31.,
        row_h: 30.,
        title_h: 36.,
        toolbar_h: 44.,
        bar_h: 50.,
        pad: 16.,
        gap: 12.,
        button_pad: 14.,
        check: 17.,
        frame: 3.,
        stroke: 2.3,
        text: ink,
        dim: hex(0x5c5c5c),
        line: ink,
        accent: red,
        link: red,
        side: paper.into(),
        agent: red,
        desk_text: ink,
        wall: Wall::Speed,
        warn: red,
        tones: Tones {
            good: ToneLook { color: hex(0x2f6f4f), ground: paper, ink, line: ink },
            warning: ToneLook { color: hex(0x8a5a00), ground: hex(0xe2e2e2), ink, line: ink },
            bad: ToneLook { color: red, ground: red, ink: WHITE, line: ink },
        },
        term: Terminal {
            back: ink,
            text: WHITE,
            prompt: hex(0xff6b85),
            error: hex(0xffb3c0),
            dim: hex(0xb4b4b4),
            ansi: ansi::MANGA,
        },
        icons: Icons::Manga,
        tabs: Tabs::Segmented,
        focus: Focus::Ring { gap: 2., width: 2., color: red },
        window: skin(paper, ink).line(3., ink).shade(block(6., 6., ink.alpha(100))),
        window_off: skin(paper, ink).line(2., ink),
        titles: vec![skin(ink, WHITE)],
        title_off: skin(tone(1.7), ink),
        min: States::new(none().ink(WHITE)).hover(skin(WHITE.alpha(25), WHITE)),
        close: States::new(none().ink(WHITE)).hover(skin(red, WHITE)),
        button: States::new(b(paper, 2.).round(3.))
            .hover(b(hex(0xf0f0f0), 2.).round(3.).shade(block(2., 2., ink)))
            .down(skin(ink, WHITE).round(3.).line(2., ink))
            .off(skin(paper, hex(0x9a9a9a)).round(3.).line(2., hex(0xb8b8b8))),
        primary: States::new(skin(red, WHITE).round(3.).line(2., ink).shade(block(2., 2., ink)))
            .hover(skin(hex(0xb80f30), WHITE).round(3.).line(2., ink).shade(block(2., 2., ink)))
            .down(skin(ink, WHITE).round(3.).line(2., ink)),
        tool: States::new(none().ink(ink))
            .hover(b(paper, 2.).round(3.))
            .down(skin(ink, WHITE).round(3.))
            .off(none().ink(hex(0xb0b0b0))),
        ghost: skin(paper, ink).round(14.),
        fix: skin(red, WHITE).round(3.).line(1.5, ink),
        field: States::new(b(paper, 2.)).on(b(paper, 2.).shade(Shadow {
            x: 0.,
            y: 0.,
            blur: 0.,
            spread: 2.,
            color: red,
            inset: false,
        })),
        list: b(paper, 2.),
        head: skin(tone(1.4), ink),
        check_box: States::new(b(paper, 2.)).on(skin(ink, WHITE).line(2., ink)),
        radio: States::new(b(paper, 2.).round(9.)).on(b(paper, 2.).round(9.)),
        track: b(paper, 1.5).round(4.),
        fill: skin(ink, ink).round(4.),
        thumb: States::new(b(paper, 2.5).round(9.)),
        progress: b(paper, 2.),
        bar_fill: skin(tone(3.3), ink),
        tab: States::new(none().ink(ink)).on(skin(ink, WHITE)),
        tab_strip: b(paper, 2.),
        group: b(paper, 1.5),
        select_off: skin(hex(0xe2e2e2), ink),
        select: skin(ink, WHITE),
        hover: skin(hex(0xececec), ink),
        scroll_thumb: skin(ink, ink),
        menu: b(paper, 2.5).shade(block(5., 5., ink)),
        menu_on: skin(ink, WHITE),
        tip: b(paper, 2.).round(9.),
        bar: skin(paper, ink),
        start: States::new(skin(ink, WHITE).round(3.)).on(skin(red, WHITE).round(3.)),
        task: States::new(none().ink(ink))
            .hover(skin(hex(0xececec), ink))
            .on(b(paper, 2.).fill(tone(1.3))),
        ask: States::new(skin(red, WHITE).round(17.).line(2., ink).shade(block(2., 2., ink)))
            .on(skin(ink, WHITE).round(17.).line(2., ink)),
        agent_box: skin(paper, ink).round(22.).line(3., ink),
        chip: b(paper, 1.5).round(12.),
        key: skin(paper, ink).round(3.).line(1.5, ink),
        ..base()
    }
}
