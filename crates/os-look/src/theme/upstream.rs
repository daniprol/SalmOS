//! A clear river in the morning: water, stones, and one salmon color for the agent.

use super::*;

pub fn theme() -> Theme {
    let (ink, dim, water) = (hex(0x123a38), hex(0x4b6b68), hex(0x1f5f5a));
    let (soft, line, stone) = (hex(0xeaf2ef), hex(0xdfe9e6), hex(0xc5d6d2));
    let (salmon, blush, on_blush) = (hex(0xff8066), hex(0xffe3da), hex(0x4a160b));
    let shadow = |percent: u32| hex(0x0f4740).alpha(percent);
    let near = drop(1., 3., 0., shadow(15));
    let paper = skin(WHITE, ink).round(18.).line(1., hex(0xe3ecea));
    let quiet = |radius: f32| {
        States::new(none().ink(dim).round(radius)).hover(skin(soft, ink).round(radius))
    };
    let mark = |radius: f32| skin(WHITE, ink).round(radius).line(1.5, hex(0x9db6b2));
    Theme {
        id: "upstream".into(),
        family: Family::Upstream,
        name: "Upstream".into(),
        about: "A clear river in the morning: water, pale stones and one salmon.".into(),
        body: f(Face::Instrument, 14.),
        strong: f(Face::InstrumentSemi, 14.),
        small: f(Face::Instrument, 12.5),
        heading: f(Face::InstrumentSemi, 21.).track(-0.35),
        title: f(Face::InstrumentMedium, 14.5),
        control: f(Face::InstrumentMedium, 14.),
        mono: f(Face::SplineMono, 13.),
        control_h: 34.,
        row_h: 32.,
        title_h: 44.,
        toolbar_h: 48.,
        bar_h: 54.,
        button_pad: 15.,
        field_pad: 12.,
        check: 18.,
        text: ink,
        dim,
        line,
        accent: water,
        link: hex(0x1c6a64),
        side: hex(0xf1f7f5).into(),
        agent: hex(0xbe3c20),
        desk_text: ink,
        warn: hex(0xd97706),
        tones: Tones {
            good: tone(0x1f7a4d, 0xdcf1e3, 0x14532f),
            warning: tone(0xa85b08, 0xfdeecb, 0x5f3d06),
            bad: tone(0xb42318, 0xfde0dc, 0x7a1610),
        },
        term: Terminal {
            back: hex(0x0f3230),
            text: hex(0xe5f3ef),
            prompt: hex(0xff9d87),
            error: hex(0xffb9a8),
            dim: hex(0x8fd0c7),
            ansi: ansi::UPSTREAM,
        },
        icons: Icons::Pebble,
        bar_style: Bar::Floating,
        wall: Wall::River,
        focus: Focus::Ring { gap: 0., width: 3., color: salmon.alpha(45) },
        window: paper.clone().shade(drop(28., 56., -18., shadow(38))).shade(drop(
            6.,
            16.,
            -6.,
            shadow(16),
        )),
        window_off: paper.clone().shade(drop(14., 34., -16., shadow(30))),
        titles: vec![none().ink(ink)],
        title_off: none().ink(dim),
        min: quiet(9.),
        close: quiet(9.),
        button: States::new(skin(soft, ink).round(11.))
            .hover(skin(line, ink).round(11.))
            .down(skin(hex(0xcfdeda), ink).round(11.))
            .off(skin(hex(0xf3f7f5), hex(0x8aa19e)).round(11.)),
        primary: States::new(skin(ink, WHITE).round(11.))
            .hover(skin(water, WHITE).round(11.))
            .down(skin(hex(0x0b2927), WHITE).round(11.))
            .off(skin(hex(0x8aa19e), WHITE).round(11.)),
        tool: States::new(none().ink(ink).round(10.))
            .hover(skin(soft, ink).round(10.))
            .down(skin(line, ink).round(10.))
            .off(none().ink(hex(0xa3b8b5))),
        ghost: skin(WHITE, ink).round(11.).shade(drop(6., 14., -4., shadow(26))),
        fix: skin(hex(0xfdeecb), hex(0x5f3d06)).round(8.).line(1., hex(0xf0cf8c)),
        field: States::new(skin(WHITE, ink).round(11.).line(1., stone)).on(skin(WHITE, ink)
            .round(11.)
            .line(1.5, salmon)
            .shade(Shadow { blur: 0., spread: 4., ..drop(0., 0., 0., salmon.alpha(22)) })),
        list: skin(WHITE, ink).round(13.).line(1., line),
        head: none().ink(dim),
        check_box: States::new(mark(6.)).on(skin(water, WHITE).round(6.)),
        radio: States::new(mark(9.)).on(skin(WHITE, water).round(9.).line(1.5, water)),
        track: skin(line, ink).round(3.),
        fill: skin(Fill::Across(vec![(0., hex(0x5fb0a8)), (1., water)]), ink).round(3.),
        thumb: States::new(skin(WHITE, ink).round(8.).line(1.5, water).shade(near)),
        progress: skin(line, ink).round(4.),
        bar_fill: skin(Fill::Across(vec![(0., hex(0x5fb0a8)), (1., water)]), ink).round(4.),
        tab: States::new(none().ink(dim).round(9.)).on(skin(WHITE, ink).round(9.).shade(near)),
        tab_strip: skin(soft, ink).round(13.),
        group: skin(Fill::None, ink).round(14.).line(1., line),
        select: skin(blush, on_blush).round(10.),
        select_off: skin(soft, ink).round(10.),
        second: Some(skin(soft, ink).round(11.)),
        hover: skin(hex(0xf1f7f5), ink).round(10.),
        scroll_thumb: skin(hex(0xc5d6d2), ink).round(4.),
        menu: skin(WHITE, ink).round(14.).line(1., line).shade(drop(14., 30., -12., shadow(36))),
        menu_on: skin(blush, on_blush).round(9.),
        tip: skin(ink, WHITE).round(8.),
        bar: skin(WHITE.alpha(94), ink).round(20.).line(1., WHITE).shade(drop(
            18.,
            40.,
            -16.,
            shadow(34),
        )),
        start: States::new(none().ink(ink).round(12.))
            .hover(skin(soft, ink).round(12.))
            .on(skin(soft, ink).round(12.)),
        task: States::new(none().ink(dim).round(12.))
            .hover(skin(soft, ink).round(12.))
            .on(skin(soft, ink).round(12.)),
        ask: States::new(skin(salmon, hex(0x3d1208)).round(12.))
            .hover(skin(hex(0xff937c), hex(0x3d1208)).round(12.))
            .on(skin(hex(0xf56f53), hex(0x2f0d05)).round(12.)),
        agent_box: skin(WHITE, ink)
            .round(22.)
            .line(1., hex(0xe3ecea))
            .shade(drop(30., 64., -16., shadow(44)))
            .shade(drop(6., 18., -4., shadow(16))),
        chip: skin(blush, hex(0x5c1f10)).round(9.),
        key: skin(soft, dim).round(6.),
        ..base()
    }
}
