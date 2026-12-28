//! The Mac of the 2010s.

use super::*;

pub fn theme() -> Theme {
    let (ink, dim, line) = (hex(0x262626), hex(0x6e6e6e), hex(0xd2d2d2));
    let rim = two(hex(0xc9c9c9), hex(0xa9a9a9));
    let lift = drop(1., 1., 0., BLACK.alpha(8));
    let blue = down(&[(0., hex(0x4f9df2)), (0.5, hex(0x2571db)), (1., hex(0x1463d2))]);
    let blue_rim = two(hex(0x2f7fe0), hex(0x0b4fb4));
    let halo = Shadow {
        x: 0.,
        y: 0.,
        blur: 1.,
        spread: 3.5,
        color: hex(0x3b99fc).alpha(55),
        inset: false,
    };
    let win = skin(hex(0xf6f6f6), ink).round(6.).line(1., Fill::Solid(hex(0xb4b4b4)));
    Theme {
        id: "macos".into(),
        family: Family::Mac,
        name: "macOS 2010s".into(),
        about: "The Mac of the mid 2010s: a dock, three lights, and soft light from above.".into(),
        body: f(Face::Inter, 13.),
        strong: f(Face::InterSemi, 13.),
        small: f(Face::Inter, 11.),
        heading: f(Face::InterSemi, 21.).track(-0.3),
        title: f(Face::InterMedium, 13.),
        control: f(Face::Inter, 13.),
        mono: f(Face::JetBrains, 12.5),
        line_h: 19.,
        control_h: 24.,
        row_h: 24.,
        title_h: 24.,
        toolbar_h: 38.,
        bar_h: 24.,
        pad: 18.,
        gap: 12.,
        button_pad: 14.,
        field_pad: 7.,
        check: 14.,
        stroke: 1.6,
        text: ink,
        dim,
        line,
        accent: hex(0x1a7cf9),
        link: hex(0x0b66e0),
        side: hex(0xeaebee).into(),
        agent: hex(0x8e44d6),
        desk_text: WHITE,
        desk_shadow: BLACK.alpha(70),
        wall: Wall::Ridges,
        tones: Tones {
            good: tone(0x1b7f37, 0xe3f5e6, 0x145c28).lined(hex(0xa9d8b2)),
            warning: tone(0xa65a00, 0xfff2d6, 0x6b3b00).lined(hex(0xe8cb8c)),
            bad: tone(0xc0271c, 0xfde5e3, 0x8c1810).lined(hex(0xecb3ae)),
        },
        term: Terminal {
            back: hex(0x1e1f24),
            text: hex(0xf2f2f2),
            prompt: hex(0x7ee787),
            error: hex(0xff8e86),
            dim: hex(0xa0a3ab),
            ansi: ansi::MAC,
        },
        caption: Caption::Lights,
        title_center: true,
        tabs: Tabs::Segmented,
        icons: Icons::Squircle,
        bar_style: Bar::Dock,
        focus: Focus::Ring { gap: 0., width: 3.5, color: hex(0x3b99fc).alpha(60) },
        window: win.clone().shade(drop(18., 44., -4., BLACK.alpha(48))).shade(drop(
            2.,
            8.,
            0.,
            BLACK.alpha(18),
        )),
        window_off: win.shade(drop(8., 22., -4., BLACK.alpha(32))),
        titles: vec![skin(two(hex(0xebebeb), hex(0xd6d6d6)), hex(0x404040)).shade(inner(
            1.,
            0.,
            WHITE.alpha(80),
        ))],
        title_off: skin(hex(0xf6f6f6), hex(0x8a8a8a)),
        toolbar: skin(two(hex(0xd6d6d6), hex(0xcfcfcf)), ink),
        button: States::new(skin(WHITE, ink).round(4.).line(1., rim.clone()).shade(lift))
            .hover(skin(hex(0xfafafa), ink).round(4.).line(1., rim.clone()).shade(lift))
            .down(skin(blue.clone(), WHITE).round(4.).line(1., blue_rim.clone()))
            .off(skin(hex(0xf4f4f4), hex(0xb0b0b0)).round(4.).line(1., hex(0xd8d8d8))),
        primary: States::new(
            skin(blue.clone(), WHITE).round(4.).line(1., blue_rim.clone()).shade(lift),
        )
        .down(skin(two(hex(0x2368c8), hex(0x0f52b4)), WHITE).round(4.).line(1., hex(0x0450b4))),
        tool: States::new(
            skin(two(hex(0xfdfdfd), hex(0xf1f1f1)), hex(0x4c4c4c))
                .round(4.)
                .line(1., two(hex(0xc4c4c4), hex(0xaaaaaa)))
                .shade(lift),
        )
        .down(skin(hex(0xd8d8d8), ink).round(4.).line(1., hex(0xa0a0a0)))
        .off(skin(hex(0xf0f0f0), hex(0xbcbcbc)).round(4.).line(1., hex(0xc8c8c8))),
        ghost: skin(WHITE, ink).round(5.).shade(drop(2., 8., 0., BLACK.alpha(22))),
        fix: skin(two(hex(0xffe27a), hex(0xffc93c)), hex(0x4a3300))
            .round(4.)
            .line(1., hex(0xd9a520)),
        field: States::new(skin(WHITE, ink).line(1., two(hex(0xb0b0b0), hex(0xcfcfcf)))).on(skin(
            WHITE, ink,
        )
        .line(1., hex(0x7fb4ee))
        .shade(halo)),
        list: skin(WHITE, ink).line(1., hex(0xc4c4c4)),
        head: skin(two(hex(0xffffff), hex(0xf3f3f3)), ink).line(0., CLEAR),
        check_box: States::new(skin(WHITE, ink).round(3.).line(1., rim.clone()).shade(lift))
            .on(skin(blue.clone(), WHITE).round(3.).line(1., blue_rim.clone())),
        radio: States::new(skin(WHITE, ink).round(7.).line(1., rim.clone()).shade(lift)).on(skin(
            blue.clone(),
            WHITE,
        )
        .round(7.)
        .line(1., blue_rim.clone())),
        track: skin(hex(0xb8b8b8), ink).round(2.).shade(inner(1., 1., BLACK.alpha(20))),
        fill: skin(hex(0x2f8dfb), ink).round(2.),
        thumb: States::new(
            skin(two(WHITE, hex(0xf0f0f0)), ink).round(8.).line(1., hex(0xacacac)).shade(drop(
                1.,
                2.,
                0.,
                BLACK.alpha(22),
            )),
        ),
        progress: skin(hex(0xe2e2e2), ink).round(3.).line(1., hex(0xc6c6c6)),
        bar_fill: skin(two(hex(0x5cb0ff), hex(0x1c83fb)), ink).round(3.),
        tab: States::new(skin(WHITE, ink)).on(skin(blue.clone(), WHITE)),
        tab_strip: skin(WHITE, ink).round(4.).line(1., rim).shade(lift),
        page: none(),
        group: skin(hex(0xececec), ink).round(5.).line(1., hex(0xd9d9d9)),
        select_off: skin(hex(0xd4d4d6), ink),
        select: skin(hex(0x1368e8), WHITE),
        hover: none(),
        scroll_thumb: skin(BLACK.alpha(42), ink).round(4.),
        menu: skin(hex(0xf5f5f7).alpha(97), ink).round(6.).line(1., BLACK.alpha(18)).shade(drop(
            8.,
            24.,
            -2.,
            BLACK.alpha(38),
        )),
        menu_on: skin(two(hex(0x2f6fdc), hex(0x2260cc)), WHITE),
        tip: skin(hex(0xf5f5c8), ink).line(1., hex(0xc9c9a0)).shade(drop(
            2.,
            5.,
            0.,
            BLACK.alpha(20),
        )),
        bar: skin(hex(0xf4f4f7).alpha(90), ink),
        start: States::new(none().ink(ink)).on(skin(hex(0x2f6fea), WHITE)),
        task: States::new(none().ink(ink)),
        ask: States::new(skin(two(hex(0x9450d6), hex(0x7430b8)), WHITE).round(4.)).on(skin(
            two(hex(0x8f4bd2), hex(0x6c28b0)),
            WHITE,
        )
        .round(4.)),
        tray: skin(hex(0xe9ecf4).alpha(62), ink).round(16.).line(1., WHITE.alpha(55)).shade(drop(
            8.,
            24.,
            -4.,
            BLACK.alpha(28),
        )),
        agent_box: skin(hex(0xf7f7f8), ink).round(10.).line(1., BLACK.alpha(22)).shade(drop(
            20.,
            56.,
            -4.,
            BLACK.alpha(50),
        )),
        chip: skin(hex(0xe4e4e7), ink).round(4.).line(1., hex(0xd0d0d4)),
        key: skin(two(WHITE, hex(0xf2f2f2)), dim).round(3.).line(1., hex(0xc8c8c8)),
        ..base()
    }
}
