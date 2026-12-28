//! Quiet and flat, like the web apps of today.

use super::*;

pub fn theme() -> Theme {
    let (ink, muted, soft, line) = (hex(0x18181b), hex(0x696972), hex(0xf4f4f5), hex(0xe4e4e7));
    let xs = drop(1., 2., 0., BLACK.alpha(6));
    let ring =
        Shadow { x: 0., y: 0., blur: 0., spread: 3., color: hex(0xa1a1aa).alpha(45), inset: false };
    let card = skin(WHITE, ink).round(12.).line(1., line);
    Theme {
        id: "shadcn".into(),
        family: Family::Shadcn,
        name: "shadcn".into(),
        about: "Quiet black, white and grey, in the manner of today's web apps.".into(),
        body: f(Face::Geist, 13.5),
        strong: f(Face::GeistSemi, 13.5),
        small: f(Face::Geist, 12.),
        heading: f(Face::GeistSemi, 21.).track(-0.4),
        title: f(Face::GeistMedium, 13.5),
        control: f(Face::GeistMedium, 13.5),
        mono: f(Face::GeistMono, 13.),
        control_h: 32.,
        row_h: 32.,
        title_h: 42.,
        toolbar_h: 48.,
        bar_h: 48.,
        button_pad: 14.,
        dim: muted,
        side: hex(0xfafafa).into(),
        accent: ink,
        agent: ink,
        wall: Wall::Grid,
        focus: Focus::Ring { gap: 0., width: 3., color: hex(0xa1a1aa).alpha(55) },
        window: card.clone().shade(drop(20., 50., -12., BLACK.alpha(28))).shade(drop(
            4.,
            12.,
            -2.,
            BLACK.alpha(8),
        )),
        window_off: card.clone().shade(drop(8., 24., -8., BLACK.alpha(14))),
        min: States::new(none().ink(muted).round(6.)).hover(skin(soft, ink).round(6.)),
        close: States::new(none().ink(muted).round(6.)).hover(skin(soft, ink).round(6.)),
        button: States::new(skin(WHITE, ink).round(7.).line(1., line).shade(xs))
            .hover(skin(soft, ink).round(7.).line(1., line).shade(xs))
            .down(skin(line, ink).round(7.).line(1., line))
            .off(skin(WHITE, hex(0xa1a1aa)).round(7.).line(1., line)),
        primary: States::new(skin(ink, hex(0xfafafa)).round(7.).shade(xs))
            .hover(skin(hex(0x2f2f33), WHITE).round(7.))
            .down(skin(hex(0x3f3f46), WHITE).round(7.))
            .off(skin(hex(0x8b8b8d), WHITE).round(7.)),
        tool: States::new(none().ink(ink).round(6.))
            .hover(skin(soft, ink).round(6.))
            .down(skin(line, ink).round(6.))
            .off(none().ink(hex(0xc4c4c8))),
        ghost: skin(WHITE, ink).round(7.).shade(drop(4., 12., -2., BLACK.alpha(12))),
        fix: skin(hex(0xfef3c7), hex(0x78350f)).round(5.).line(1., hex(0xfcd34d)),
        field: States::new(skin(WHITE, ink).round(7.).line(1., line).shade(xs)).on(skin(
            WHITE, ink,
        )
        .round(7.)
        .line(1., hex(0xa1a1aa))
        .shade(ring)),
        list: skin(WHITE, ink).round(8.).line(1., line),
        head: none().ink(muted),
        check_box: States::new(skin(WHITE, ink).round(4.).line(1., hex(0xd4d4d8)).shade(xs))
            .on(skin(ink, WHITE).round(4.)),
        radio: States::new(skin(WHITE, ink).round(9.).line(1., hex(0xd4d4d8)).shade(xs)).on(skin(
            WHITE, ink,
        )
        .round(9.)
        .line(1., ink)),
        track: skin(soft, ink).round(3.),
        fill: skin(ink, ink).round(3.),
        thumb: States::new(skin(WHITE, ink).round(8.).line(1., ink).shade(xs)),
        progress: skin(line, ink).round(4.),
        bar_fill: skin(ink, ink).round(4.),
        tab: States::new(none().ink(muted).round(6.)).on(skin(WHITE, ink).round(6.).shade(drop(
            1.,
            3.,
            0.,
            BLACK.alpha(12),
        ))),
        tab_strip: skin(soft, ink).round(9.),
        page: none(),
        group: skin(Fill::None, ink).round(10.).line(1., line),
        select_off: skin(soft, ink).round(6.),
        second: Some(skin(soft, ink).round(7.)),
        select: skin(soft, ink).round(6.),
        hover: skin(hex(0xfafafa), ink).round(6.),
        scroll_thumb: skin(hex(0xd4d4d8), ink).round(4.),
        menu: skin(WHITE, ink).round(8.).line(1., line).shade(drop(10., 24., -6., BLACK.alpha(18))),
        menu_on: skin(soft, ink).round(5.),
        tip: skin(ink, WHITE).round(6.),
        bar: skin(WHITE.alpha(86), ink).line(0., CLEAR),
        start: States::new(none().ink(ink).round(7.))
            .hover(skin(soft, ink).round(7.))
            .on(skin(soft, ink).round(7.)),
        task: States::new(none().ink(muted).round(7.))
            .hover(skin(soft, ink).round(7.))
            .on(skin(soft, ink).round(7.)),
        ask: States::new(skin(ink, WHITE).round(7.))
            .hover(skin(hex(0x2f2f33), WHITE).round(7.))
            .on(skin(ink, WHITE).round(7.).shade(ring)),
        agent_box: skin(WHITE, ink)
            .round(14.)
            .line(1., line)
            .shade(drop(24., 60., -12., BLACK.alpha(35)))
            .shade(drop(4., 14., -2., BLACK.alpha(10))),
        chip: skin(soft, ink).round(6.),
        key: skin(soft, muted).round(4.).line(1., line),
        ..base()
    }
}
