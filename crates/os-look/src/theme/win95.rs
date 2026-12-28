//! Grey bevels, one pixel at a time.

use super::*;

pub fn theme() -> Theme {
    let (g, d, l, navy) = (hex(0xc0c0c0), hex(0x808080), hex(0xdfdfdf), hex(0x000080));
    let up = |c: Rgba| skin(c, BLACK).edge(0., WHITE, BLACK).edge(1., l, d);
    let inn = |c: Rgba| skin(c, BLACK).edge(0., d, WHITE).edge(1., BLACK, l);
    let press = skin(g, BLACK).edge(0., BLACK, BLACK).edge(1., d, g);
    let win = skin(g, BLACK).edge(0., l, BLACK).edge(1., WHITE, d);
    Theme {
        id: "win95".into(),
        family: Family::Win95,
        name: "Windows 95".into(),
        about: "Grey bevels, navy titles and a teal desktop, drawn pixel by pixel.".into(),
        body: f(Face::Pixel, 11.),
        strong: f(Face::PixelBold, 11.),
        small: f(Face::Pixel, 11.),
        heading: f(Face::PixelBold, 22.),
        title: f(Face::PixelBold, 11.),
        control: f(Face::Pixel, 11.),
        mono: f(Face::VeraMono, 12.),
        line_h: 16.,
        control_h: 23.,
        row_h: 18.,
        title_h: 18.,
        toolbar_h: 30.,
        bar_h: 28.,
        pad: 12.,
        gap: 9.,
        button_pad: 14.,
        field_pad: 5.,
        check: 13.,
        scroll_w: 16.,
        frame: 4.,
        stroke: 1.,
        arrows: true,
        blocks: true,
        text: BLACK,
        dim: hex(0x484848),
        line: d,
        accent: navy,
        link: hex(0x0000ff),
        side: Fill::None,
        agent: hex(0x800080),
        desk_text: WHITE,
        wall: Wall::Plain,
        tones: Tones {
            good: ToneLook { color: hex(0x006000), ground: hex(0x008000), ink: WHITE, line: BLACK },
            warning: ToneLook {
                color: hex(0x6a4a00),
                ground: hex(0xffff00),
                ink: BLACK,
                line: BLACK,
            },
            bad: ToneLook { color: hex(0xa00000), ground: hex(0xc00000), ink: WHITE, line: BLACK },
        },
        term: Terminal {
            back: BLACK,
            text: g,
            prompt: WHITE,
            error: hex(0xffff00),
            dim: hex(0x9a9a9a),
            ansi: ansi::CONSOLE,
        },
        tabs: Tabs::Sheet,
        icons: Icons::Pixel,
        focus: Focus::Dotted,
        window: win.clone(),
        window_off: win,
        titles: vec![skin(navy, WHITE)],
        title_off: skin(d, hex(0xe6e6e6)),
        min: States::new(up(g)).down(press.clone()),
        close: States::new(up(g)).down(press.clone()),
        button: States::new(up(g)).down(press.clone()).off(up(g).ink(d)),
        primary: States::new(
            skin(g, BLACK).edge(0., BLACK, BLACK).edge(1., WHITE, BLACK).edge(2., l, d),
        )
        .down(press.clone()),
        tool: States::new(none().ink(BLACK))
            .hover(skin(g, BLACK).edge(0., WHITE, d))
            .down(skin(g, BLACK).edge(0., d, WHITE))
            .off(none().ink(d)),
        ghost: skin(hex(0xffffe1), BLACK),
        fix: skin(hex(0xffff00), BLACK).edge(0., WHITE, BLACK),
        field: States::new(inn(WHITE)),
        list: inn(WHITE),
        head: up(g),
        check_box: States::new(inn(WHITE)),
        radio: States::new(skin(WHITE, BLACK).round(7.).line(1., d)),
        track: skin(g, BLACK).edge(0., d, WHITE),
        thumb: States::new(up(g)),
        progress: skin(g, BLACK).edge(0., d, WHITE),
        bar_fill: skin(navy, WHITE),
        tab: States::new(up(g)).on(up(g)),
        page: up(g),
        group: skin(Fill::None, BLACK).line(1., d),
        select_off: skin(g, BLACK),
        select: skin(navy, WHITE),
        scroll: skin(hex(0xdfdfdf), BLACK),
        scroll_thumb: up(g),
        menu: win_menu(),
        menu_on: skin(navy, WHITE),
        tip: skin(hex(0xffffe1), BLACK).line(1., BLACK),
        bar: skin(g, BLACK).edge(0., l, g).edge(1., WHITE, g),
        start: States::new(up(g)).on(inn(g)),
        task: States::new(up(g)).on(skin(
            Fill::Dots { paper: WHITE, ink: g, step: 2., size: 1. },
            BLACK,
        )
        .edge(0., BLACK, WHITE)
        .edge(1., d, l)),
        ask: States::new(skin(hex(0x800080), WHITE).edge(0., hex(0xe0a0e0), BLACK).edge(
            1.,
            hex(0xb050b0),
            hex(0x400040),
        ))
        .on(skin(hex(0x600060), WHITE).edge(0., BLACK, hex(0xe0a0e0))),
        tray: skin(g, BLACK).edge(0., d, WHITE),
        agent_box: skin(g, BLACK).edge(0., l, BLACK).edge(1., WHITE, d),
        chip: skin(g, BLACK).edge(0., WHITE, d),
        key: skin(g, BLACK).edge(0., WHITE, d),
        ..base()
    }
}
fn win_menu() -> Skin {
    skin(hex(0xc0c0c0), BLACK).edge(0., hex(0xdfdfdf), BLACK).edge(1., WHITE, hex(0x808080))
}
