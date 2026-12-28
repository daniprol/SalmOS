//! Light and practical, with a dark panel at the top.

use super::*;

pub fn theme() -> Theme {
    let (ink, dim, blue, face, line) =
        (hex(0x2e3032), hex(0x62666a), hex(0x398ee7), hex(0xe9e9e9), hex(0xb9b9b9));
    let deep = hex(0x1f6fc4);
    let lift = drop(1., 1., 0., BLACK.alpha(7));
    let shine = inner(1., 0., WHITE.alpha(80));
    let grey = two(hex(0xf9f9f9), hex(0xe4e4e4));
    let btn = skin(grey.clone(), ink)
        .round(3.)
        .line(1., two(hex(0xbdbdbd), hex(0xa4a4a4)))
        .shade(lift)
        .shade(shine);
    let win = skin(face, ink).corners([5., 5., 1., 1.]).line(1., hex(0x8e8e8e));
    let on_bar = hex(0xe8eaec);
    Theme {
        id: "xfce".into(),
        family: Family::Xfce,
        name: "Xfce".into(),
        about: "Light, quick and practical: a slim dark panel on top and soft grey windows.".into(),
        body: f(Face::Noto, 12.5),
        strong: f(Face::NotoSemi, 12.5),
        small: f(Face::Noto, 11.),
        heading: f(Face::NotoSemi, 19.),
        title: f(Face::NotoSemi, 12.5),
        control: f(Face::Noto, 12.5),
        mono: f(Face::VeraMono, 12.),
        line_h: 19.,
        control_h: 27.,
        row_h: 24.,
        title_h: 26.,
        toolbar_h: 38.,
        bar_h: 30.,
        pad: 12.,
        gap: 9.,
        button_pad: 12.,
        field_pad: 7.,
        check: 15.,
        stroke: 1.6,
        text: ink,
        dim,
        line,
        accent: blue,
        link: hex(0x1b66b8),
        side: hex(0xf3f3f3).into(),
        agent: hex(0x7d4bc0),
        desk_text: WHITE,
        desk_shadow: BLACK.alpha(75),
        wall: Wall::Waves,
        tones: Tones {
            good: tone(0x2a7f3f, 0xe0f2e4, 0x1c5a2b).lined(hex(0x9ccba7)),
            warning: tone(0x9c5700, 0xfaf0d2, 0x653800).lined(hex(0xdfc27a)),
            bad: tone(0xb3261e, 0xf9e0de, 0x82170f).lined(hex(0xdf9d98)),
        },
        term: Terminal {
            back: hex(0x1f2326),
            text: hex(0xe6e8ea),
            prompt: hex(0x7fc1ff),
            error: hex(0xff9088),
            dim: hex(0xa4aab0),
            ansi: ansi::XFCE,
        },
        title_center: true,
        tabs: Tabs::Sheet,
        icons: Icons::Soft,
        bar_style: Bar::Top,
        focus: Focus::Ring { gap: 0., width: 1., color: blue },
        window: win.clone().shade(drop(6., 22., 0., BLACK.alpha(42))),
        window_off: win.shade(drop(4., 14., 0., BLACK.alpha(28))),
        titles: vec![skin(two(hex(0xdcdcdc), hex(0xc6c6c6)), ink).shade(inner(
            1.,
            0.,
            WHITE.alpha(75),
        ))],
        title_off: skin(hex(0xe2e2e2), hex(0x74787c)),
        toolbar: skin(two(hex(0xededed), hex(0xe2e2e2)), ink),
        min: States::new(none().ink(hex(0x4a4d50)).round(3.)).hover(btn.clone()),
        close: States::new(none().ink(hex(0x4a4d50)).round(3.)).hover(
            skin(two(hex(0xf0776c), hex(0xd9483b)), WHITE).round(3.).line(1., hex(0xb23327)),
        ),
        button: States::new(btn.clone())
            .hover(
                skin(two(WHITE, hex(0xeeeeee)), ink).round(3.).line(1., hex(0x9c9c9c)).shade(lift),
            )
            .down(
                skin(two(hex(0xcfcfcf), hex(0xdadada)), ink)
                    .round(3.)
                    .line(1., hex(0x949494))
                    .shade(inner(1., 3., BLACK.alpha(20))),
            )
            .off(skin(hex(0xececec), hex(0x9b9b9b)).round(3.).line(1., hex(0xcccccc))),
        primary: States::new(
            skin(two(hex(0x2f74c0), hex(0x215fa6)), WHITE)
                .round(3.)
                .line(1., hex(0x1f5596))
                .shade(lift)
                .shade(inner(1., 0., WHITE.alpha(30))),
        )
        .hover(skin(two(hex(0x2a6cb6), hex(0x1e589a)), WHITE).round(3.).line(1., hex(0x1f5596)))
        .down(skin(hex(0x1f5596), WHITE).round(3.).line(1., hex(0x174377))),
        tool: States::new(none().ink(hex(0x45494d)).round(3.))
            .hover(btn.clone())
            .down(skin(hex(0xd0d0d0), ink).round(3.).line(1., hex(0xa2a2a2)))
            .off(none().ink(hex(0xb1b1b1))),
        ghost: skin(WHITE, ink).round(3.).shade(drop(2., 6., 0., BLACK.alpha(22))),
        fix: skin(two(hex(0xffe08a), hex(0xf7c04a)), hex(0x3f2e00))
            .round(3.)
            .line(1., hex(0xb98a1c)),
        field: States::new(skin(WHITE, ink).round(3.).line(1., line).shade(inner(
            1.,
            2.,
            BLACK.alpha(8),
        )))
        .on(skin(WHITE, ink).round(3.).line(1., blue).shade(Shadow {
            x: 0.,
            y: 0.,
            blur: 0.,
            spread: 1.,
            color: blue.alpha(35),
            inset: false,
        })),
        list: skin(WHITE, ink).line(1., line),
        head: skin(two(hex(0xfafafa), hex(0xececec)), ink),
        check_box: States::new(skin(WHITE, ink).round(2.).line(1., hex(0x9a9a9a)).shade(lift))
            .on(skin(two(hex(0x5aa5f0), hex(0x3380d4)), WHITE).round(2.).line(1., deep)),
        radio: States::new(skin(WHITE, ink).round(8.).line(1., hex(0x9a9a9a)).shade(lift))
            .on(skin(two(hex(0x5aa5f0), hex(0x3380d4)), WHITE).round(8.).line(1., deep)),
        track: skin(hex(0xd2d2d2), ink).round(2.).line(1., hex(0xadadad)),
        fill: skin(blue, ink).round(2.).line(1., deep),
        thumb: States::new(skin(grey, ink).round(3.).line(1., hex(0x8f8f8f)).shade(lift)),
        progress: skin(hex(0xd6d6d6), ink).round(3.).line(1., hex(0xb0b0b0)),
        bar_fill: skin(two(hex(0x5fa9f2), hex(0x3380d4)), ink).round(3.).line(1., deep),
        tab: States::new(
            skin(hex(0xdadada), hex(0x515559)).corners([3., 3., 0., 0.]).line(1., hex(0xbfbfbf)),
        )
        .on(skin(hex(0xf7f7f7), ink).corners([3., 3., 0., 0.]).line(1., line)),
        page: skin(hex(0xf7f7f7), ink).line(1., line),
        group: skin(hex(0xf1f1f1), ink).round(3.).line(1., hex(0xc9c9c9)),
        select_off: skin(hex(0xd3d3d3), ink),
        select: skin(hex(0x2a74c9), WHITE),
        hover: skin(hex(0xeaf2fb), ink),
        scroll_thumb: skin(hex(0xa6a6a6), ink).round(4.),
        menu: skin(hex(0xf8f8f8), ink).round(3.).line(1., hex(0xa9a9a9)).shade(drop(
            4.,
            12.,
            0.,
            BLACK.alpha(30),
        )),
        menu_on: skin(hex(0x2a74c9), WHITE),
        tip: skin(hex(0x2b2e31), WHITE).round(3.),
        bar: skin(hex(0x25282b).alpha(96), on_bar),
        start: States::new(none().ink(on_bar).round(3.))
            .hover(skin(WHITE.alpha(14), WHITE).round(3.))
            .on(skin(WHITE.alpha(22), WHITE).round(3.)),
        task: States::new(none().ink(hex(0xc4c8cc)).round(3.))
            .hover(skin(WHITE.alpha(10), WHITE).round(3.))
            .on(skin(WHITE.alpha(18), WHITE).round(3.)),
        ask: States::new(skin(hex(0x7d4bc0), WHITE).round(3.))
            .hover(skin(hex(0x6e3eaf), WHITE).round(3.))
            .on(skin(hex(0x5e329b), WHITE).round(3.)),
        agent_box: skin(hex(0xf4f4f4), ink).round(5.).line(1., hex(0x8e8e8e)).shade(drop(
            8.,
            28.,
            0.,
            BLACK.alpha(45),
        )),
        chip: skin(WHITE, ink).round(3.).line(1., line),
        key: skin(hex(0xdedede), hex(0x515559)).round(2.),
        ..base()
    }
}
