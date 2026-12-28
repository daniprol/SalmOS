//! Blue, green and round.

use super::*;

pub fn theme() -> Theme {
    let (face, line, navy, field_line) =
        (hex(0xece9d8), hex(0xaca899), hex(0x0831d9), hex(0x7f9db9));
    let rim = hex(0x003c74);
    let title = |a: bool| {
        if a {
            down(&[
                (0., hex(0x0997ff)),
                (0.08, hex(0x0053ee)),
                (0.4, hex(0x0050ee)),
                (0.88, hex(0x0066ff)),
                (0.93, hex(0x0066ff)),
                (0.95, hex(0x005bff)),
                (0.97, hex(0x003dd7)),
                (1., hex(0x003dd7)),
            ])
        } else {
            down(&[
                (0., hex(0x9db9eb)),
                (0.08, hex(0x6b87d3)),
                (0.5, hex(0x6b87d3)),
                (0.93, hex(0x7c97dc)),
                (1., hex(0x627ec8)),
            ])
        }
    };
    let push = down(&[(0., WHITE), (0.86, hex(0xecebe5)), (1., hex(0xd8d0c4))]);
    let glow = |s: Skin, a: Rgba, b: Rgba| {
        s.edge(1., a, b).edge(2., a.mix(WHITE, 0.45), b.mix(WHITE, 0.25))
    };
    let btn = skin(push.clone(), BLACK).round(3.).line(1., rim);
    let white_rim = WHITE;
    let cap = |a: Rgba, m: Rgba, z: Rgba| {
        skin(Fill::Diagonal(vec![(0., a), (0.45, m), (1., z)]), WHITE).round(3.).line(1., white_rim)
    };
    let win = |c: Rgba| skin(face, BLACK).corners([8., 8., 0., 0.]).line(4., c);
    Theme {
        id: "winxp".into(),
        family: Family::Xp,
        name: "Windows XP".into(),
        about: "The friendly blue one: green start button, round titles, buttons that glow orange."
            .into(),
        body: f(Face::Vera, 12.),
        strong: f(Face::VeraBold, 12.),
        small: f(Face::Vera, 11.),
        heading: f(Face::Fira, 20.),
        title: f(Face::Fira, 14.),
        control: f(Face::Vera, 12.),
        mono: f(Face::VeraMono, 12.),
        line_h: 18.,
        control_h: 24.,
        row_h: 20.,
        title_h: 28.,
        toolbar_h: 34.,
        bar_h: 32.,
        pad: 12.,
        gap: 9.,
        button_pad: 14.,
        field_pad: 5.,
        check: 13.,
        scroll_w: 17.,
        frame: 4.,
        stroke: 1.8,
        arrows: true,
        blocks: true,
        text: BLACK,
        dim: hex(0x5c5a50),
        line,
        accent: hex(0x316ac6),
        link: hex(0x0046d5),
        side: two(hex(0x7ba2e7), hex(0x6375d6)),
        agent: hex(0x7a2fb5),
        desk_text: WHITE,
        desk_shadow: BLACK.alpha(85),
        wall: Wall::Meadow,
        tones: Tones {
            good: tone(0x2f7d1b, 0xe4f5d8, 0x1f5a10).lined(hex(0x8cc070)),
            warning: tone(0x9a5200, 0xfff4c8, 0x633400).lined(hex(0xe0b84c)),
            bad: tone(0xc02a10, 0xffe4da, 0x8a1c08).lined(hex(0xe39a80)),
        },
        term: Terminal {
            back: BLACK,
            text: hex(0xd6d6d6),
            prompt: hex(0x7ee05a),
            error: hex(0xffa07a),
            dim: hex(0xa0a0a0),
            ansi: ansi::CONSOLE,
        },
        tabs: Tabs::Sheet,
        icons: Icons::Gloss,
        focus: Focus::Dotted,
        window: win(hex(0x0a4ee6)).shade(drop(3., 10., 0., BLACK.alpha(35))),
        window_off: win(hex(0x6b87d3)).shade(drop(2., 6., 0., BLACK.alpha(20))),
        titles: vec![skin(title(true), WHITE)],
        title_off: skin(title(false), WHITE),
        toolbar: skin(two(hex(0xf6f5ee), hex(0xece9d8)), BLACK),
        min: States::new(cap(hex(0x8db4ff), hex(0x3a6ff0), hex(0x1c4fd6))).hover(cap(
            hex(0xb5d0ff),
            hex(0x5f91ff),
            hex(0x3a6fec),
        )),
        close: States::new(cap(hex(0xf5a48f), hex(0xe2512f), hex(0xb9300f))).hover(cap(
            hex(0xffc4b4),
            hex(0xf0704f),
            hex(0xd64a28),
        )),
        button: States::new(btn.clone())
            .hover(glow(btn.clone(), hex(0xfdd889), hex(0xe5a01a)))
            .down(
                skin(
                    down(&[(0., hex(0xcdcac3)), (0.1, hex(0xe3e3db)), (1., hex(0xf2f2f1))]),
                    BLACK,
                )
                .round(3.)
                .line(1., rim),
            )
            .off(skin(hex(0xf5f4ea), hex(0xa1a192)).round(3.).line(1., hex(0xc9c7ba))),
        primary: States::new(glow(btn.clone(), hex(0xbcd4f6), hex(0x89ade4)))
            .hover(glow(btn.clone(), hex(0xfdd889), hex(0xe5a01a)))
            .down(skin(hex(0xe3e3db), BLACK).round(3.).line(1., rim)),
        tool: States::new(none().ink(hex(0x1e3f7a)).round(3.))
            .hover(skin(two(WHITE, hex(0xece9d8)), hex(0x1e3f7a)).round(3.).line(1., hex(0xc1bfae)))
            .down(skin(hex(0xe0ddcb), hex(0x1e3f7a)).round(3.).line(1., line))
            .off(none().ink(hex(0xb5b2a0))),
        ghost: skin(hex(0xffffe1), BLACK).round(3.).shade(drop(2., 4., 0., BLACK.alpha(25))),
        fix: skin(two(hex(0xffe9a8), hex(0xf7c04a)), BLACK).round(3.).line(1., hex(0xb27a00)),
        field: States::new(skin(WHITE, BLACK).line(1., field_line)),
        list: skin(WHITE, BLACK).line(1., field_line),
        head: skin(down(&[(0., hex(0xf4f2e8)), (0.86, hex(0xebeadb)), (1., hex(0xd6d2c2))]), BLACK),
        check_box: States::new(
            skin(Fill::Diagonal(vec![(0., hex(0xdcdcd7)), (1., WHITE)]), hex(0x21a121))
                .line(1., hex(0x1c5180)),
        ),
        radio: States::new(
            skin(Fill::Diagonal(vec![(0., hex(0xdcdcd7)), (1., WHITE)]), hex(0x21a121))
                .round(7.)
                .line(1., hex(0x1c5180)),
        ),
        track: skin(hex(0xf0efe6), BLACK).round(1.).line(1., hex(0x9d9c99)),
        thumb: States::new(
            skin(two(hex(0xf8f7f2), hex(0xe3e1d5)), BLACK)
                .corners([2., 2., 5., 5.])
                .line(1., hex(0x778892))
                .edge(1., hex(0x8fdf6f), hex(0x3fa21f)),
        ),
        progress: skin(WHITE, BLACK).round(3.).line(1., hex(0x686868)).shade(inner(
            1.,
            2.,
            BLACK.alpha(22),
        )),
        bar_fill: skin(
            down(&[
                (0., hex(0xb9f3b0)),
                (0.35, hex(0x4fd844)),
                (0.6, hex(0x2fc422)),
                (1., hex(0x9cec92)),
            ]),
            BLACK,
        ),
        tab: States::new(
            skin(two(WHITE, hex(0xececdf)), BLACK)
                .corners([3., 3., 0., 0.])
                .line(1., hex(0x91a7b4)),
        )
        .on(skin(hex(0xfcfcfe), BLACK).corners([3., 3., 0., 0.]).line(1., hex(0x919b9c))),
        page: skin(two(hex(0xfcfcfe), hex(0xf4f3ee)), BLACK).line(1., hex(0x919b9c)),
        group: skin(Fill::None, hex(0x0046d5)).round(4.).line(1., hex(0xd0d0bf)),
        select_off: skin(hex(0xe3dfca), BLACK),
        select: skin(hex(0x316ac6), WHITE),
        hover: none(),
        scroll: skin(Fill::Across(vec![(0., hex(0xf3f1ec)), (1., hex(0xfefefb))]), BLACK),
        scroll_thumb: skin(
            Fill::Across(vec![(0., hex(0xd3e0fd)), (1., hex(0xb9cdfb))]),
            hex(0x4d6185),
        )
        .round(2.)
        .line(1., hex(0x9fb5ec))
        .shade(inner(0., 0., WHITE)),
        menu: skin(WHITE, BLACK).line(1., line).shade(Shadow {
            x: 2.,
            y: 3.,
            blur: 4.,
            spread: 0.,
            color: BLACK.alpha(35),
            inset: false,
        }),
        menu_on: skin(hex(0x316ac6), WHITE),
        tip: skin(hex(0xffffe1), BLACK).line(1., BLACK).shade(drop(2., 3., 0., BLACK.alpha(25))),
        bar: skin(
            down(&[
                (0., hex(0x1f2f86)),
                (0.03, hex(0x3165c4)),
                (0.06, hex(0x3682e5)),
                (0.1, hex(0x4490e6)),
                (0.12, hex(0x3883e5)),
                (0.15, hex(0x2b71e0)),
                (0.2, hex(0x235bd6)),
                (0.38, hex(0x2157d6)),
                (0.54, hex(0x245ddb)),
                (0.86, hex(0x2562df)),
                (0.92, hex(0x2158d4)),
                (0.95, hex(0x1d4ec0)),
                (1., hex(0x1941a5)),
            ]),
            WHITE,
        ),
        start: States::new(
            skin(
                down(&[
                    (0., hex(0x2f7d2f)),
                    (0.06, hex(0x7fc97b)),
                    (0.14, hex(0x459f42)),
                    (0.3, hex(0x338733)),
                    (0.75, hex(0x328632)),
                    (0.92, hex(0x2f8230)),
                    (1., hex(0x1f5f20)),
                ]),
                WHITE,
            )
            .corners([0., 9., 9., 0.])
            .shade(Shadow {
                x: 2.,
                y: 0.,
                blur: 5.,
                spread: 0.,
                color: BLACK.alpha(45),
                inset: false,
            }),
        )
        .on(skin(two(hex(0x2c7a2c), hex(0x2a742b)), WHITE).corners([0., 9., 9., 0.])),
        task: States::new(
            skin(
                down(&[
                    (0., hex(0x7db0fb)),
                    (0.1, hex(0x4a8bf7)),
                    (0.3, hex(0x306fe0)),
                    (0.85, hex(0x2f6ddd)),
                    (1., hex(0x2759c0)),
                ]),
                WHITE,
            )
            .round(3.)
            .shade(drop(0., 1., 0., BLACK.alpha(25))),
        )
        .on(skin(
            down(&[(0., hex(0x1c48a8)), (0.12, hex(0x1e52b7)), (1., hex(0x2259c4))]),
            WHITE,
        )
        .round(3.)
        .shade(inner(1., 3., BLACK.alpha(45)))),
        ask: States::new(
            skin(
                down(&[
                    (0., hex(0xd9a8f5)),
                    (0.12, hex(0xa65ede)),
                    (0.5, hex(0x8a3fc7)),
                    (0.9, hex(0x8a3fc7)),
                    (1., hex(0x5f2493)),
                ]),
                WHITE,
            )
            .round(4.)
            .line(1., hex(0x4a1c78)),
        )
        .on(skin(two(hex(0x5f2493), hex(0x7a34b4)), WHITE).round(4.).line(1., hex(0x4a1c78))),
        tray: skin(
            down(&[
                (0., hex(0x0c59b9)),
                (0.03, hex(0x139ee9)),
                (0.1, hex(0x18b5f2)),
                (0.14, hex(0x139beb)),
                (0.63, hex(0x0d8dea)),
                (0.81, hex(0x0d9ff1)),
                (0.94, hex(0x1392e2)),
                (1., hex(0x095bc9)),
            ]),
            WHITE,
        )
        .edge(0., hex(0x1042af), CLEAR),
        agent_box: skin(face, BLACK).round(7.).line(3., hex(0x0a4ee6)).shade(drop(
            5.,
            16.,
            0.,
            BLACK.alpha(45),
        )),
        chip: skin(WHITE, BLACK).round(3.).line(1., hex(0xc1bfae)),
        key: skin(hex(0xf6f5ee), hex(0x5c5a50)).round(2.).line(1., hex(0xc1bfae)),
        ..{
            let mut b = base();
            b.accent = navy;
            b
        }
    }
}
