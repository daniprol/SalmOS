//! KDE Plasma.

use super::*;

pub fn theme() -> Theme {
    let (ink, dim, blue, face, line) =
        (hex(0x232629), hex(0x5f6569), hex(0x3daee9), hex(0xeff0f1), hex(0xc3c6c8));
    let lift = drop(1., 1., 0., BLACK.alpha(10));
    let sel = skin(hex(0xbfe3f6), ink).round(4.).line(1., blue);
    let win = skin(face, ink).round(6.).line(1., hex(0xb2b5b8));
    Theme {
        id: "kde".into(),
        family: Family::Breeze,
        name: "KDE Breeze".into(),
        about: "Plasma's calm light greys, thin lines and one clear blue.".into(),
        body: f(Face::Noto, 13.),
        strong: f(Face::NotoSemi, 13.),
        small: f(Face::Noto, 11.5),
        heading: f(Face::NotoSemi, 20.),
        title: f(Face::Noto, 13.),
        control: f(Face::Noto, 13.),
        mono: f(Face::VeraMono, 12.),
        line_h: 20.,
        control_h: 30.,
        row_h: 28.,
        title_h: 32.,
        toolbar_h: 42.,
        bar_h: 44.,
        pad: 12.,
        gap: 10.,
        button_pad: 12.,
        field_pad: 8.,
        check: 18.,
        stroke: 1.5,
        text: ink,
        dim,
        line,
        accent: blue,
        link: hex(0x1b6a98),
        side: hex(0xf7f7f8).into(),
        agent: hex(0x8a4fbf),
        desk_text: WHITE,
        desk_shadow: BLACK.alpha(65),
        wall: Wall::Facets,
        tones: Tones {
            good: tone(0x1f8a4c, 0xd9f3e3, 0x145c33).lined(hex(0x7fcfa0)),
            warning: tone(0xa85b00, 0xfdf0d5, 0x6b3a00).lined(hex(0xf0c36d)),
            bad: tone(0xbf2b3a, 0xfbe0e3, 0x8a1823).lined(hex(0xeb98a1)),
        },
        term: Terminal {
            back: hex(0x232627),
            text: hex(0xfcfcfc),
            prompt: hex(0x54d18b),
            error: hex(0xff8a80),
            dim: hex(0xa3abb0),
            ansi: ansi::BREEZE,
        },
        title_center: true,
        tabs: Tabs::Sheet,
        icons: Icons::Flat,
        bar_style: Bar::Floating,
        focus: Focus::Ring { gap: 0., width: 1., color: blue },
        window: win.clone().shade(drop(10., 34., -2., BLACK.alpha(42))),
        window_off: win.shade(drop(6., 20., -2., BLACK.alpha(26))),
        titles: vec![skin(hex(0xe3e5e7), ink)],
        title_off: skin(face, hex(0x7f8487)),
        toolbar: skin(hex(0xe3e5e7), ink),
        min: States::new(none().ink(ink).round(9.)).hover(skin(ink, WHITE).round(9.)),
        close: States::new(skin(hex(0x3b4045), WHITE).round(9.))
            .hover(skin(hex(0xda4453), WHITE).round(9.)),
        button: States::new(skin(hex(0xfcfcfc), ink).round(4.).line(1., line).shade(lift))
            .hover(skin(hex(0xfcfcfc), ink).round(4.).line(1., blue).shade(lift))
            .down(skin(hex(0xc7e7f8), ink).round(4.).line(1., blue))
            .off(skin(hex(0xf2f3f4), hex(0x9ea2a5)).round(4.).line(1., hex(0xd6d8da))),
        primary: States::new(skin(hex(0xc4e6f8), ink).round(4.).line(1., blue).shade(lift))
            .hover(skin(hex(0xaedcf5), ink).round(4.).line(1., blue).shade(lift))
            .down(skin(hex(0x93cfee), ink).round(4.).line(1., hex(0x2a8fc4))),
        tool: States::new(none().ink(ink).round(4.))
            .hover(skin(hex(0xf6fbfe), ink).round(4.).line(1., blue))
            .down(skin(hex(0xc7e7f8), ink).round(4.).line(1., blue))
            .off(none().ink(hex(0xb0b4b7))),
        ghost: skin(hex(0xfcfcfc), ink).round(4.).shade(drop(2., 8., 0., BLACK.alpha(20))),
        fix: skin(hex(0xfdd58f), hex(0x4a3000)).round(4.).line(1., hex(0xf67400)),
        field: States::new(skin(WHITE, ink).round(4.).line(1., line))
            .hover(skin(WHITE, ink).round(4.).line(1., blue))
            .on(skin(WHITE, ink).round(4.).line(1., blue).shade(Shadow {
                x: 0.,
                y: 0.,
                blur: 0.,
                spread: 1.,
                color: blue.alpha(45),
                inset: false,
            })),
        list: skin(WHITE, ink).round(4.).line(1., line),
        head: skin(face, ink),
        check_box: States::new(skin(WHITE, ink).round(3.).line(1., hex(0x9a9ea1)).shade(lift))
            .on(skin(hex(0xc4e6f8), ink).round(3.).line(1., hex(0x2a93cc))),
        radio: States::new(skin(WHITE, ink).round(9.).line(1., hex(0x9a9ea1)).shade(lift))
            .on(skin(hex(0xc4e6f8), ink).round(9.).line(1., hex(0x2a93cc))),
        track: skin(hex(0xd5d8da), ink).round(3.).line(1., hex(0xbabdc0)),
        fill: skin(blue, ink).round(3.).line(1., hex(0x2a93cc)),
        thumb: States::new(skin(hex(0xfcfcfc), ink).round(10.).line(1., hex(0x9a9ea1)).shade(lift))
            .hover(skin(hex(0xfcfcfc), ink).round(10.).line(1., blue)),
        progress: skin(hex(0xd5d8da), ink).round(3.).line(1., hex(0xbabdc0)),
        bar_fill: skin(blue, ink).round(3.).line(1., hex(0x2a93cc)),
        tab: States::new(
            skin(hex(0xe3e5e7), dim).corners([4., 4., 0., 0.]).line(1., hex(0xd0d3d5)),
        )
        .on(skin(hex(0xfcfcfc), ink).corners([4., 4., 0., 0.]).line(1., line)),
        page: skin(hex(0xfcfcfc), ink).round(4.).line(1., line),
        group: skin(hex(0xf7f8f8), ink).round(5.).line(1., hex(0xd3d6d8)),
        select_off: skin(hex(0xdfe2e4), ink).round(4.).line(1., line),
        select: sel.clone(),
        hover: skin(hex(0xe6f4fb), ink).round(4.),
        scroll_thumb: skin(hex(0xa9adb0), ink).round(4.),
        menu: skin(hex(0xfcfcfc), ink).round(6.).line(1., line).shade(drop(
            6.,
            20.,
            -2.,
            BLACK.alpha(28),
        )),
        menu_on: sel,
        tip: skin(face, ink).round(4.).line(1., line).shade(drop(2., 6., 0., BLACK.alpha(18))),
        bar: skin(hex(0xf3f4f5).alpha(95), ink)
            .round(9.)
            .line(1., hex(0xffffff).alpha(70))
            .shade(drop(4., 18., 0., BLACK.alpha(35))),
        start: States::new(none().ink(ink).round(5.))
            .hover(skin(hex(0xdff1fb), ink).round(5.))
            .on(skin(hex(0xc4e6f8), ink).round(5.)),
        task: States::new(none().ink(ink).round(5.))
            .hover(skin(hex(0xe2f2fb), ink).round(5.))
            .on(skin(hex(0xcfeaf8), ink).round(5.)),
        ask: States::new(skin(hex(0x8a4fbf), WHITE).round(5.))
            .hover(skin(hex(0x7a40ad), WHITE).round(5.))
            .on(skin(hex(0x6b3599), WHITE).round(5.)),
        agent_box: skin(face, ink).round(8.).line(1., line).shade(drop(
            12.,
            40.,
            0.,
            BLACK.alpha(45),
        )),
        chip: skin(hex(0xfcfcfc), ink).round(4.).line(1., line),
        key: skin(hex(0xe3e5e7), dim).round(3.),
        ..base()
    }
}
