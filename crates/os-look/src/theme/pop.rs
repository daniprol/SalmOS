//! Thick outlines and loud colours.

use super::*;

pub fn theme() -> Theme {
    let ink = hex(0x141414);
    let (yellow, pink, cyan, violet, orange, lime) =
        (hex(0xffd43b), hex(0xff7ab6), hex(0x5ce1e6), hex(0x7453f7), hex(0xff8a4c), hex(0xb8f34a));
    let b = |c: Rgba, r: f32| skin(c, ink).round(r).line(2., ink);
    let hard = |s: Skin, d: f32| s.shade(block(d, d, ink));
    Theme {
        id: "pop".into(),
        family: Family::Pop,
        name: "Pop".into(),
        about: "Thick outlines, hard shadows and loud colours. Every window has its own.".into(),
        body: f(Face::Space, 14.),
        strong: f(Face::SpaceBold, 14.),
        small: f(Face::Space, 12.),
        heading: f(Face::Archivo, 21.),
        title: f(Face::SpaceBold, 14.5),
        control: f(Face::SpaceBold, 14.),
        mono: f(Face::JetBrains, 13.),
        line_h: 21.,
        control_h: 32.,
        row_h: 32.,
        title_h: 38.,
        toolbar_h: 46.,
        bar_h: 52.,
        pad: 16.,
        gap: 13.,
        button_pad: 14.,
        check: 18.,
        frame: 2.5,
        stroke: 2.25,
        text: ink,
        dim: hex(0x5a5a5a),
        line: ink,
        accent: violet,
        link: hex(0x5a35e8),
        side: hex(0xfff6d6).into(),
        agent: violet,
        desk_text: ink,
        wall: Wall::Dots,
        warn: orange,
        tones: Tones {
            good: ToneLook { color: hex(0x15803d), ground: lime, ink, line: ink },
            warning: ToneLook { color: hex(0xb45309), ground: yellow, ink, line: ink },
            bad: ToneLook { color: hex(0xc81e4a), ground: hex(0xff8fa3), ink, line: ink },
        },
        term: Terminal {
            back: ink,
            text: WHITE,
            prompt: lime,
            error: hex(0xff9ac6),
            dim: hex(0xb8b8b8),
            ansi: ansi::POP,
        },
        icons: Icons::Inked,
        tabs: Tabs::Segmented,
        focus: Focus::Ring { gap: 2., width: 2.5, color: violet },
        window: hard(skin(WHITE, ink).round(12.).line(2.5, ink), 7.),
        window_off: hard(skin(WHITE, ink).round(12.).line(2.5, ink), 4.),
        titles: vec![
            skin(pink, ink),
            skin(cyan, ink),
            skin(lime, ink),
            skin(orange, ink),
            skin(hex(0xb9a5ff), ink),
        ],
        title_off: skin(WHITE, hex(0x5a5a5a)),
        min: States::new(b(WHITE, 6.)).hover(b(yellow, 6.)),
        close: States::new(b(WHITE, 6.)).hover(b(hex(0xff6b6b), 6.)),
        button: States::new(hard(b(WHITE, 8.), 2.5))
            .hover(hard(b(yellow, 8.), 2.5))
            .down(b(yellow, 8.))
            .off(skin(hex(0xf1f1f1), hex(0x8a8a8a)).round(8.).line(2., hex(0xb5b5b5))),
        primary: States::new(hard(b(violet, 8.).ink(WHITE), 2.5))
            .hover(hard(b(hex(0x6847f5), 8.).ink(WHITE), 2.5))
            .down(b(hex(0x5a35e8), 8.).ink(WHITE)),
        tool: States::new(none().ink(ink).round(8.))
            .hover(b(yellow, 8.))
            .down(b(orange, 8.))
            .off(none().ink(hex(0xb0b0b0))),
        ghost: hard(skin(WHITE, ink).round(8.), 0.),
        fix: b(orange, 7.),
        field: States::new(b(WHITE, 8.)).on(b(WHITE, 8.).shade(Shadow {
            x: 0.,
            y: 0.,
            blur: 0.,
            spread: 2.5,
            color: violet,
            inset: false,
        })),
        list: b(WHITE, 10.),
        head: skin(hex(0xfff0b3), ink),
        check_box: States::new(b(WHITE, 5.)).on(b(lime, 5.)),
        radio: States::new(b(WHITE, 9.)).on(b(lime, 9.)),
        track: b(WHITE, 5.),
        fill: b(pink, 5.),
        thumb: States::new(b(yellow, 10.)),
        progress: b(WHITE, 8.),
        bar_fill: b(cyan, 8.),
        tab: States::new(none().ink(ink).round(7.)).on(b(yellow, 7.)),
        tab_strip: b(WHITE, 10.),
        group: b(hex(0xfffbea), 10.),
        select_off: skin(hex(0xf0ead2), ink).round(7.),
        select: b(yellow, 7.),
        hover: skin(hex(0xfff3c4), ink).round(7.),
        scroll_thumb: skin(ink, ink).round(4.),
        menu: hard(b(WHITE, 10.), 5.),
        menu_on: skin(yellow, ink).round(6.),
        tip: skin(ink, WHITE).round(6.),
        bar: skin(WHITE, ink),
        start: States::new(hard(b(pink, 9.), 2.)).on(b(pink, 9.)),
        task: States::new(none().ink(ink).round(9.))
            .hover(skin(hex(0xfff3c4), ink).round(9.))
            .on(b(yellow, 9.)),
        ask: States::new(hard(b(violet, 9.).ink(WHITE), 2.5)).on(b(hex(0x5a35e8), 9.).ink(WHITE)),
        agent_box: hard(skin(WHITE, ink).round(14.).line(3., ink), 8.),
        chip: b(lime, 8.),
        key: skin(WHITE, ink).round(4.).line(1.5, ink),
        ..base()
    }
}
