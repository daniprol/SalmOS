//! Whether every text of a theme can be read.

use super::*;

/// The least contrast between a text and what is behind it (the WCAG AA level).
pub const LEAST: f32 = 4.5;
/// The title of a window that is not in front may be fainter.
const LEAST_OFF: f32 = 3.0;

/// How different two colors are, from 1 to 21.
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn light(color: Rgba) -> f32 {
    let channel = |value: u8| {
        let value = f32::from(value) / 255.0;
        if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(color.0) + 0.7152 * channel(color.1) + 0.0722 * channel(color.2)
}

/// The colors that a text can meet on this box. None when it shows what is behind it.
pub fn grounds(fill: &Fill) -> Vec<Rgba> {
    match fill {
        Fill::None => Vec::new(),
        Fill::Solid(color) if color.3 < 200 => Vec::new(),
        Fill::Solid(color) => vec![*color],
        Fill::Down(stops) | Fill::Across(stops) | Fill::Diagonal(stops) => {
            // Letters don't reach the edges of a box.
            let near = |at: f32| stops.len() == 2 || (at > 0.15 && at < 0.9);
            stops.iter().filter(|(at, _)| near(*at)).map(|(_, color)| *color).collect()
        }
        Fill::Dots { paper, .. } | Fill::Lines { paper, .. } => vec![*paper],
    }
}

/// This color, or as much closer to `text` as words on all of these grounds need.
pub fn readable_on(color: Rgba, text: Rgba, behind: &[Rgba]) -> Rgba {
    let mut steps = (0..=10).map(|step| color.mix(text, step as f32 / 10.0));
    let is_clear = |ink: &Rgba| behind.iter().all(|ground| contrast(*ink, *ground) >= LEAST);
    steps.find(is_clear).unwrap_or(text)
}

/// One line for each text that is too similar to what is behind it.
pub fn hard_to_read(theme: &Theme) -> Vec<String> {
    let t = theme;
    let mut problems = Vec::new();
    let mut check = |name: &str, ink: Rgba, behind: &[Rgba], least: f32| {
        for ground in behind {
            let contrast = contrast(ink, *ground);
            if contrast < least {
                problems.push(format!("{name} has contrast {contrast:.1}, needs {least}"));
            }
        }
    };

    let (window, view) = (grounds(&t.window.fill), grounds(&t.view));
    for (name, ink) in [("text", t.text), ("dim", t.dim), ("link", t.link), ("agent", t.agent)] {
        check(name, ink, &window, LEAST);
        check(name, ink, &view, LEAST);
    }

    let strip = if t.tab_strip.fill == Fill::None { &t.window.fill } else { &t.tab_strip.fill };
    for (name, states, behind) in [
        ("button", &t.button, &t.window.fill),
        ("primary", &t.primary, &t.window.fill),
        ("tool", &t.tool, &t.window.fill),
        ("ask", &t.ask, &t.window.fill),
        ("task", &t.task, &t.bar.fill),
        ("start", &t.start, &t.bar.fill),
        ("tab", &t.tab, strip),
    ] {
        let others = [&states.hover, &states.down, &states.on].into_iter().flatten();
        for skin in std::iter::once(&states.normal).chain(others) {
            let own = grounds(&skin.fill);
            let behind = if own.is_empty() { grounds(behind) } else { own };
            check(name, skin.ink, &behind, LEAST);
        }
    }

    for (name, skin, least) in [
        ("select", &t.select, LEAST),
        ("select_off", &t.select_off, LEAST),
        ("menu", &t.menu, LEAST),
        ("menu_on", &t.menu_on, LEAST),
        ("tip", &t.tip, LEAST),
        ("chip", &t.chip, LEAST),
        ("key", &t.key, LEAST),
        ("fix", &t.fix, LEAST),
        ("head", &t.head, LEAST),
        ("title_off", &t.title_off, LEAST_OFF),
    ]
    .into_iter()
    .chain(t.titles.iter().map(|title| ("title", title, LEAST)))
    {
        let own = grounds(&skin.fill);
        check(name, skin.ink, if own.is_empty() { &view } else { &own }, least);
    }

    let tones = [("good", t.tones.good), ("warning", t.tones.warning), ("bad", t.tones.bad)];
    for (name, look) in tones {
        check(name, look.ink, &[look.ground], LEAST);
    }

    let term = t.term;
    for (name, ink) in [
        ("term.text", term.text),
        ("term.prompt", term.prompt),
        ("term.error", term.error),
        ("term.dim", term.dim),
    ] {
        check(name, ink, &[term.back], LEAST);
    }
    for (index, ink) in term.ansi.into_iter().enumerate() {
        check(&format!("term.ansi {index}"), ink, &[term.back], LEAST);
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_theme_can_be_read() {
        for theme in all() {
            assert_eq!(hard_to_read(&theme), Vec::<String>::new(), "{}", theme.id);
        }
    }

    #[test]
    fn contrast_goes_from_1_to_21() {
        assert_eq!(contrast(hex(0x777777), hex(0x777777)), 1.0);
        assert!((contrast(BLACK, WHITE) - 21.0).abs() < 1e-4);
    }
}
