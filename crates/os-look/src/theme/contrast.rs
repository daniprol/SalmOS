//! For people who need strong contrast.

use super::*;

pub fn theme() -> Theme {
    let (y, w, k, c) = (hex(0xffff00), WHITE, BLACK, hex(0x00ffff));
    let b = |col: Rgba, s: Rgba| skin(k, col).round(4.).line(2., s);
    Theme {
        id: "high_contrast".into(),
        family: Family::Contrast,
        name: "High Contrast".into(),
        about: "Black, white and yellow, with heavy lines and larger letters.".into(),
        body: f(Face::InterMedium, 15.),
        strong: f(Face::InterSemi, 15.),
        small: f(Face::InterMedium, 13.),
        heading: f(Face::InterSemi, 23.),
        title: f(Face::InterSemi, 15.),
        control: f(Face::InterSemi, 15.),
        mono: f(Face::JetBrains, 14.),
        line_h: 23.,
        control_h: 34.,
        row_h: 34.,
        title_h: 38.,
        toolbar_h: 48.,
        bar_h: 52.,
        check: 20.,
        frame: 2.,
        stroke: 2.2,
        text: w,
        dim: w,
        line: w,
        accent: y,
        link: c,
        view: k.into(),
        agent: c,
        on_agent: k,
        desk_text: w,
        wall: Wall::Black,
        warn: y,
        tones: Tones {
            good: ToneLook {
                color: hex(0x00ff66),
                ground: k,
                ink: hex(0x00ff66),
                line: hex(0x00ff66),
            },
            warning: ToneLook { color: y, ground: k, ink: y, line: y },
            bad: ToneLook {
                color: hex(0xff8a8a),
                ground: k,
                ink: hex(0xff8a8a),
                line: hex(0xff8a8a),
            },
        },
        term: Terminal { back: k, text: w, prompt: y, error: y, dim: w, ansi: ansi::CONTRAST },
        icons: Icons::Contrast,
        focus: Focus::Ring { gap: 2., width: 3., color: c },
        window: skin(k, w).round(6.).line(3., y),
        window_off: skin(k, w).round(6.).line(2., w),
        titles: vec![skin(y, k)],
        title_off: skin(k, w),
        min: States::new(none().ink(k)),
        close: States::new(none().ink(k)),
        button: States::new(b(w, w))
            .hover(b(y, y))
            .down(skin(w, k).round(4.).line(2., w))
            .off(b(hex(0x9a9a9a), hex(0x9a9a9a))),
        primary: States::new(skin(y, k).round(4.)).hover(skin(w, k).round(4.)),
        tool: States::new(none().ink(w).round(4.))
            .hover(b(y, y))
            .down(skin(y, k).round(4.))
            .off(none().ink(hex(0x9a9a9a))),
        ghost: skin(k, w).round(4.),
        fix: skin(y, k).round(4.),
        field: States::new(b(w, w)).on(skin(k, w).round(4.).line(2., c)),
        list: b(w, w),
        head: skin(k, w),
        check_box: States::new(b(w, w)).on(skin(y, k).round(4.)),
        radio: States::new(skin(k, y).round(10.).line(2., w)).on(skin(k, y).round(10.).line(2., y)),
        track: skin(w, k).round(3.),
        fill: skin(y, k).round(3.),
        thumb: States::new(skin(y, k).round(9.).line(2., k)),
        progress: b(w, w),
        bar_fill: skin(y, k),
        tab: States::new(none().ink(w).round(4.)).on(skin(y, k).round(4.)),
        tab_strip: b(w, w),
        group: b(w, w),
        select_off: b(w, w),
        select: skin(y, k).round(3.),
        hover: b(w, y),
        scroll_thumb: skin(w, k).round(4.),
        menu: b(w, w),
        menu_on: skin(y, k),
        tip: b(w, y),
        bar: skin(k, w),
        start: States::new(none().ink(w).round(4.)).on(skin(y, k).round(4.)),
        task: States::new(b(w, w)).on(skin(y, k).round(4.)),
        ask: States::new(skin(c, k).round(4.)),
        agent_box: skin(k, w).round(8.).line(3., c),
        chip: b(w, w),
        key: skin(k, w).round(3.).line(1., w),
        ..base()
    }
}
