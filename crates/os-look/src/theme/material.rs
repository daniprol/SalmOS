//! Sheets of paper with depth.

use super::*;

pub fn theme() -> Theme {
    let (ink, dim, blue, purple) = (hex(0x212121), hex(0x616161), hex(0x1976d2), hex(0x9c27b0));
    let e2 = [
        drop(3., 1., -2., BLACK.alpha(20)),
        drop(2., 2., 0., BLACK.alpha(14)),
        drop(1., 5., 0., BLACK.alpha(12)),
    ];
    let up = |mut s: Skin| {
        s.shadows.extend(e2);
        s
    };
    let e12 = |s: Skin| {
        s.shade(drop(7., 8., -4., BLACK.alpha(20)))
            .shade(drop(12., 17., 2., BLACK.alpha(14)))
            .shade(drop(5., 22., 4., BLACK.alpha(12)))
    };
    let paper = skin(WHITE, ink).round(4.);
    Theme {
        id: "material".into(),
        family: Family::Material,
        name: "Material".into(),
        about: "Sheets of paper with real depth, one strong blue, capitals on the buttons.".into(),
        body: f(Face::Roboto, 14.),
        strong: f(Face::RobotoMedium, 14.),
        small: f(Face::Roboto, 12.),
        heading: f(Face::RobotoMedium, 22.),
        title: f(Face::RobotoMedium, 15.).track(0.15),
        control: f(Face::RobotoMedium, 13.5).track(0.45),
        mono: f(Face::RobotoMono, 13.),
        caps: true,
        control_h: 36.,
        row_h: 36.,
        title_h: 44.,
        toolbar_h: 48.,
        bar_h: 52.,
        pad: 16.,
        gap: 14.,
        button_pad: 16.,
        field_pad: 12.,
        check: 18.,
        icon: 18.,
        stroke: 2.,
        line_h: 21.,
        frame: 0.,
        text: ink,
        dim,
        line: hex(0xe0e0e0),
        accent: blue,
        link: blue,
        side: hex(0xfafafa).into(),
        agent: purple,
        desk_text: WHITE,
        wall: Wall::Sheets,
        tones: Tones {
            good: tone(0x2e7d32, 0xe8f5e9, 0x1b5e20),
            warning: tone(0xb45309, 0xfff3e0, 0x7a3d00),
            bad: tone(0xc62828, 0xffebee, 0xa31515),
        },
        term: Terminal {
            back: hex(0x263238),
            text: hex(0xeceff1),
            prompt: hex(0x80cbc4),
            error: hex(0xffab91),
            dim: hex(0xa7b8c0),
            ansi: ansi::MATERIAL,
        },
        tabs: Tabs::Underline,
        icons: Icons::Tonal,
        focus: Focus::Ring { gap: 0., width: 3., color: blue.alpha(35) },
        window: e12(paper.clone()),
        window_off: up(paper.clone()),
        titles: vec![skin(blue, WHITE)],
        title_off: skin(hex(0x5c8dbf), WHITE).ink(WHITE),
        min: States::new(none().ink(WHITE).round(14.))
            .hover(skin(WHITE.alpha(16), WHITE).round(14.)),
        close: States::new(none().ink(WHITE).round(14.))
            .hover(skin(WHITE.alpha(16), WHITE).round(14.)),
        button: States::new(skin(WHITE, blue).round(4.).line(1., hex(0x8cbae8)))
            .hover(skin(hex(0xf4f8fd), hex(0x1565c0)).round(4.).line(1., blue))
            .down(skin(hex(0xd6e6f7), hex(0x0f55a0)).round(4.).line(1., blue))
            .off(skin(WHITE, hex(0xa6a6a6)).round(4.).line(1., hex(0xe0e0e0))),
        primary: States::new(up(skin(blue, WHITE).round(4.)))
            .hover(up(skin(hex(0x1565c0), WHITE).round(4.)))
            .down(skin(hex(0x0d4c94), WHITE).round(4.))
            .off(skin(hex(0xe0e0e0), hex(0x8a8a8a)).round(4.)),
        tool: States::new(none().ink(hex(0x5f5f5f)).round(18.))
            .hover(skin(BLACK.alpha(5), ink).round(18.))
            .down(skin(BLACK.alpha(12), ink).round(18.))
            .off(none().ink(hex(0xbdbdbd))),
        ghost: up(skin(WHITE, purple).round(18.)),
        fix: skin(hex(0xffb300), hex(0x3e2700)).round(4.),
        field: States::new(skin(WHITE, ink).round(4.).line(1., hex(0xbdbdbd)))
            .hover(skin(WHITE, ink).round(4.).line(1., ink))
            .on(skin(WHITE, ink).round(4.).line(2., blue)),
        list: skin(WHITE, ink).round(4.).line(1., hex(0xe0e0e0)),
        head: none().ink(dim),
        check_box: States::new(skin(WHITE, ink).round(2.).line(2., hex(0x757575)))
            .on(skin(blue, WHITE).round(2.)),
        radio: States::new(skin(WHITE, blue).round(9.).line(2., hex(0x757575))).on(skin(
            WHITE, blue,
        )
        .round(9.)
        .line(2., blue)),
        track: skin(hex(0xa7caed), ink).round(2.),
        fill: skin(blue, ink).round(2.),
        thumb: States::new(up(skin(blue, WHITE).round(9.))),
        progress: skin(hex(0xb9d5f1), ink).round(2.),
        bar_fill: skin(blue, ink).round(2.),
        tab: States::new(none().ink(dim)).on(none().ink(blue)),
        page: none(),
        group: skin(Fill::None, ink).round(4.).line(1., hex(0xdadada)),
        select_off: skin(hex(0xebebeb), ink),
        select: skin(hex(0xe3eefa), hex(0x0f5aa8)),
        hover: skin(hex(0xf5f5f5), ink),
        scroll_thumb: skin(hex(0xbdbdbd), ink).round(4.),
        menu: e12(skin(WHITE, ink).round(4.)),
        menu_on: skin(hex(0xeef4fb), ink),
        tip: skin(hex(0x616161), WHITE).round(4.),
        bar: e12(skin(WHITE, ink)),
        start: States::new(none().ink(ink).round(18.))
            .hover(skin(BLACK.alpha(5), ink).round(18.))
            .on(skin(hex(0xe3eefa), hex(0x0f5aa8)).round(18.)),
        task: States::new(none().ink(dim).round(18.))
            .hover(skin(BLACK.alpha(5), ink).round(18.))
            .on(skin(hex(0xe3eefa), hex(0x0f5aa8)).round(18.)),
        ask: States::new(up(skin(purple, WHITE).round(18.)))
            .hover(up(skin(hex(0x7b1fa2), WHITE).round(18.)))
            .on(skin(hex(0x7b1fa2), WHITE).round(18.)),
        agent_box: e12(skin(WHITE, ink).round(8.)),
        chip: skin(hex(0xebebeb), ink).round(12.),
        key: skin(hex(0xeeeeee), dim).round(3.),
        ..base()
    }
}
