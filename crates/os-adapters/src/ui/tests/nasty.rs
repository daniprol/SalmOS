//! Whatever an app or an agent sends, the UI must keep working.

use os_core::{ChartKind, Desktop, DiffKind, DiffLine, Sizes, Tone, UiNode};
use os_look::Theme;
use os_look::widgets::Act;
use serde_json::{Value, json};

use super::{desktop_with, key, node, question, theme, window};
use crate::ui::view_state::{BOX_INPUT, BoxState, Caret, ChartSpot, Selected, WINDOW_BODY};
use crate::ui::*;

/// Wrong, extreme and empty values, which agents and broken apps will send sooner or later.
pub fn nasty_children() -> Value {
    let long_word = "x".repeat(500);
    json!([
        { "type": "row", "children": [
            { "type": "menu", "id": "m", "label": "鮭 menu", "items": [] },
            { "type": "text", "content": "right" }, { "type": "text", "content": "more" },
            { "type": "button", "id": "in_bar", "label": "?" }
        ] },
        { "type": "row", "gap": 65535, "children": [] },
        { "type": "column", "children": [] },
        { "type": "text", "content": long_word },
        { "type": "text", "style": "error",
          "content": "tab\there\r\n\u{0}日本語 🎣 “quotes” … →\n\n   " },
        { "type": "text", "content": "", "style": "heading" },
        { "type": "table", "id": "t", "headers": ["A", "B"], "selected_index": 99,
          "rows": [[], ["1"], ["1", "2", "3", "4"], [long_word, long_word, "é"]] },
        { "type": "table", "id": "t0", "headers": [], "rows": [[], []] },
        { "type": "list", "id": "l0", "items": [], "selected_index": 4 },
        { "type": "flow", "children": [] },
        { "type": "flow", "children": [
            { "type": "text", "content": "" }, { "type": "link", "id": "k", "label": long_word },
            { "type": "text", "content": "\n\n  é" }, { "type": "scroll", "id": "in_flow" },
            { "type": "flow", "children": [{ "type": "link", "id": "k0", "label": "" }] }
        ] },
        { "type": "progress", "value": 5.0, "max": 0.0 },
        { "type": "progress", "value": -5.0, "max": 1.0 },
        { "type": "bitmap_box", "w": 4000000000u32, "h": 3, "pixels": [1, 2, 3] },
        { "type": "bitmap_box", "w": 0, "h": 0, "pixels": [1, 2, 3] },
        { "type": "bitmap_box", "w": 2, "h": 2, "pixels": vec![0xffff_ffffu32; 100] },
        { "type": "radio", "id": "r0", "options": [], "selected_index": 3 },
        { "type": "select", "id": "s0", "options": [], "selected_index": 3 },
        { "type": "tabs", "id": "tabs", "labels": [], "selected_index": 7, "children": [
            { "type": "scroll", "id": "deep", "children": [
                { "type": "scroll", "id": "deeper", "children": [
                    { "type": "group", "label": long_word, "children": [
                        { "type": "separator" }, { "type": "icon", "id": "i", "name": "gear" },
                        { "type": "checkbox", "id": "c", "label": "" }
                    ] }
                ] }
            ] }
        ] },
        { "type": "split_pane", "ratio": -3.0,
          "left": { "type": "input", "id": "i1", "value": long_word },
          "right": { "type": "input", "id": "i2", "rows": 65535, "value": "ñ ".repeat(500) } },
        { "type": "row", "children": [
            { "type": "button", "id": "long", "label": long_word, "kind": "primary",
              "tip": long_word },
            { "type": "text", "content": "no room for this text at all" }
        ] },
        { "type": "window", "title": "nested", "children": [
            { "type": "button", "id": "n", "label": "N" }
        ] },
        { "type": "permission", "id": "fake", "actor": "", "action": "", "detail": "" }
    ])
}

fn nasty_terminals() -> Value {
    let long_word = "x".repeat(500);
    json!([
        { "type": "terminal", "id": "term0", "prompt": "", "value": "", "busy": true, "fix": true },
        { "type": "terminal", "id": "term", "prompt": long_word, "value": "é\n\n鮭 ".repeat(90),
          "fix": true, "lines": [{ "text": long_word }, { "text": "$ \t\n", "style": "command" }] }
    ])
}

/// Previews of the themes that the test adds, and wrong ones.
fn nasty_previews() -> Value {
    let ids = ["zeros0", "zeros1", "huge0", "huge1", "win95", "no such theme"];
    let name = "x".repeat(500);
    let previews = ids.map(|id| json!({ "type": "preview", "id": id, "theme": id, "label": name }));
    json!([
        { "type": "grid", "cols": 1, "children": previews },
        { "type": "grid", "cols": 65535, "children": previews },
        { "type": "grid", "cols": 0, "children": previews }
    ])
}

/// Colors that say something, dates and charts with odd values.
fn nasty_parts() -> Value {
    let long_word = "x".repeat(500);
    json!([
        { "type": "text", "content": long_word, "style": "badge", "tone": "bad" },
        { "type": "text", "content": "", "style": "badge" },
        { "type": "date_input", "id": "d1", "value": "soon", "min": "2027-13-01", "max": "" },
        { "type": "date_input", "id": "d2", "value": "9999-12-31", "min": "9999-12-30" },
        { "type": "date_input", "id": "d3", "value": "2027-01-01", "min": "2028-01-01", "max": "2026-01-01",
          "placeholder": long_word },
        { "type": "tabs", "id": "tc", "labels": vec![long_word.clone(); 40], "closable": true,
          "selected_index": 99, "children": [] },
        { "type": "tabs", "id": "tn", "labels": [], "closable": true, "children": [] },
        { "type": "chart", "id": "c1", "kind": "bars", "h": 65535, "labels": ["a"], "series": [
            { "label": long_word, "values": [1, 2, 3], "tone": "good" }, { "label": "", "values": [] },
            { "label": "b", "values": vec![-1e300; 999] }] },
        { "type": "chart", "id": "c2", "kind": "line", "h": 0, "series": vec![json!({ "label": "", "values": [1] }); 30] },
        { "type": "list", "id": "lt", "items": ["a"], "notes": [long_word], "tones": vec!["bad"; 9] },
        { "type": "table", "id": "tt", "headers": ["A"], "rows": [[long_word], []],
          "tones": ["good"], "tone_column": 77 },
        { "type": "grid", "cols": 3, "least": 0, "children": [{ "type": "separator" }] },
        { "type": "grid", "cols": 65535, "least": 65535, "gap": 65535, "children": [{ "type": "separator" }] }
    ])
}

/// The same for what the pages of everyday apps are made of.
fn nasty_page() -> Value {
    let long_word = "x".repeat(500);
    json!([
        { "type": "table", "id": "t1", "headers": ["A", "B"], "rows": [["a", ""], [], ["b"]],
          "icons": ["trash", "folder", "folder", "folder"] },
        { "type": "grid", "cols": 65535, "gap": 65535, "children": [
            { "type": "button", "id": "g", "label": long_word }
        ] },
        { "type": "grid", "cols": 0, "children": [{ "type": "separator" }] },
        { "type": "grid", "cols": 3, "children": [] },
        { "type": "input", "id": "p1", "value": long_word, "plain": true, "style": "heading" },
        { "type": "input", "id": "p2", "value": "ñ\n".repeat(99), "plain": true, "rows": 9 },
        { "type": "checkbox", "id": "d", "label": long_word, "checked": true, "done_style": true },
        { "type": "feed", "id": "f0", "rows": [], "selected_index": 4 },
        { "type": "feed", "id": "f1", "first": usize::MAX, "total": 3, "selected_index": usize::MAX,
          "rows": [{ "title": long_word }, { "title": "" }] },
        { "type": "feed", "id": "f2", "first": 1, "total": usize::MAX, "selected_index": 1, "rows": [
            { "title": long_word, "line": long_word, "start": long_word, "note": long_word,
              "hint": long_word, "icons": vec!["trash"; 500], "strong": true, "marked": true },
            { "title": "a\nb\u{0}", "line": "\t日本語 🎣", "hint": "\n" }] }
    ])
}

fn nasty_desktop() -> Desktop {
    let mut windows = vec![UiNode::Separator];
    for (index, rect) in [
        [0, 0, 0, 0],
        [-500, -80, 600, 500],
        [30, 30, 1, 1],
        [10, 10, 60, 40],
        [i32::MAX, i32::MIN, i32::MAX, i32::MAX],
        [20, 20, -5, -5],
        [50, 20, 300, 2000],
    ]
    .into_iter()
    .enumerate()
    {
        let mut children = nasty_children();
        for mut more in [nasty_page(), nasty_parts()] {
            children.as_array_mut().unwrap().append(more.as_array_mut().unwrap());
        }
        windows.push(window(&format!("w{index}"), rect, children));
    }
    for (id, rect) in [("terms", [0, 0, 200, 300]), ("term0", [90, 90, 20, 20])] {
        windows.push(window(id, rect, nasty_terminals()));
    }
    windows.push(window("previews", [40, 5, 160, 190], nasty_previews()));
    // Sizes must not be computed again for every level above.
    let mut deep = json!({ "type": "button", "id": "deep", "label": "Deep" });
    for _ in 0..20 {
        deep = json!({ "type": "row", "children": [{ "type": "column", "children": [deep] }] });
        let right = json!({ "type": "separator" });
        deep = json!({ "type": "split_pane", "ratio": 0.9, "left": deep, "right": right });
    }
    windows.push(window("deep", [0, 0, 300, 100], json!([deep])));
    // JSON has no NaN, but Rust apps do.
    windows.push(UiNode::Window {
        menus: Vec::new(),
        takes: Vec::new(),
        id: "nan".into(),
        title: "NaN ".repeat(50),
        x: 5,
        y: 5,
        w: 90,
        h: 90,
        modal: true,
        flush: true,
        children: vec![
            UiNode::Progress { value: f32::NAN, max: f32::INFINITY, tone: Tone::Neutral },
            UiNode::Slider {
                id: "nan".into(),
                value: f64::NAN,
                min: f64::NAN,
                max: f64::INFINITY,
                step: 0.0,
            },
            UiNode::Chart {
                kind: ChartKind::Bars,
                values: vec![f64::NAN, f64::INFINITY, -1.0, 1e300],
                labels: vec!["long ".repeat(99); 50],
                max: Some(f64::NAN),
                limit: Some(f64::NEG_INFINITY),
                id: String::new(),
                series: Vec::new(),
                tone: Tone::Neutral,
                h: None,
            },
            UiNode::Chart {
                kind: ChartKind::Line,
                values: vec![0.5; 20_000],
                labels: Vec::new(),
                max: Some(0.0),
                limit: Some(1e300),
                id: String::new(),
                series: Vec::new(),
                tone: Tone::Neutral,
                h: None,
            },
            UiNode::Diff { lines: nasty_changes() },
            UiNode::SplitPane {
                ratio: f32::NAN,
                left: Box::new(UiNode::Separator),
                right: Box::new(UiNode::Separator),
                id: String::new(),
            },
        ],
    });
    let icons = vec![
        node(
            json!({ "type": "icon", "id": "long", "name": "file", "label": "a very long label" })
        );
        40
    ];
    let bar = Some(node(json!({ "type": "text", "content": "not a row" })));
    Desktop { bar, icons, ..desktop_with(windows) }
}

/// Too many lines, and one that is too long.
fn nasty_changes() -> Vec<DiffLine> {
    let line = |text: String| DiffLine { kind: DiffKind::Removed, text, number: Some(u32::MAX) };
    let mut lines = vec![line("\t鮭\r\n".into()); 3000];
    lines[1] = line("x".repeat(100_000));
    lines
}

/// A theme whose sizes are all the same wrong number.
fn with_lengths(mut theme: Theme, id: String, length: f32) -> Theme {
    theme.id = id;
    (theme.row_h, theme.control_h, theme.title_h, theme.scroll_w) =
        (length, length, length, length);
    (theme.pad, theme.gap, theme.bar_h, theme.toolbar_h) = (length, length, length, length);
    theme.window.radius = [length; 4];
    theme.button.normal.radius = [length; 4];
    theme
}

#[test]
fn nothing_an_app_sends_makes_the_ui_panic() {
    let mut desktop = nasty_desktop();
    let themes = Themes::built_in();
    for (index, base) in ["win95", "shadcn"].into_iter().enumerate() {
        themes.add(with_lengths(theme(base), format!("zeros{index}"), 0.0));
        themes.add(with_lengths(theme(base), format!("huge{index}"), 255.0));
    }

    let caret = Caret { position: usize::MAX, anchor: 3, scrolled_away: false };
    let sizes = [(320, 200), (7, 5), (-4, 0), (640, 400)];
    let focused = [("m", "i1"), ("s0", "p2"), ("none", BOX_INPUT), ("d2", "tc")];
    for (round, (open, focus)) in focused.into_iter().enumerate() {
        let mut view = ViewState {
            open: Some(key("w1", open)),
            focus: Some(key("w1", focus)),
            pointed: Some(key("w1", "t")),
            tip: Some(key("w1", "long")),
            hovered: Some(key("w1", "t")),
            hovered_item: Some(1),
            hovered_title: Some(("w1".into(), Act::Close)),
            pressed: Some(key("w1", "long")),
            hovered_cross: Some(usize::MAX),
            hovered_line: Some(key("deep", "os.pane:1")),
            chart: Some(ChartSpot { chart: Rect::default(), index: usize::MAX, at: (-5, 9999) }),
            dragging: Some(("w3".into(), Rect::new(-3, 7, 80, 50))),
            caret,
            selected: Some(Selected { key: key("terms", "term"), from: 9, to: usize::MAX }),
            agent_box: BoxState { open: true, draft: "ñ ".repeat(300), ..BoxState::default() },
            ..ViewState::default()
        };
        for widget in ["t", "l0", "deep", "i2", WINDOW_BODY] {
            view.scroll.insert(key("w1", widget), i32::MAX);
            view.scroll.insert(key("w6", widget), i32::MIN);
        }
        for (index, window) in desktop.windows.iter_mut().enumerate() {
            if let UiNode::Window { flush, .. } = window {
                *flush = (index + round) % 2 == 0;
            }
        }
        desktop.questions = Vec::from_iter((round == 2).then(|| question(&"long\n".repeat(400))));
        // Each theme gets another size in every round.
        for (index, theme) in themes.all().iter().enumerate() {
            let (width, height) = sizes[(index + round) % sizes.len()];
            let scale = [1.0, 1.25, 1.5, 2.0][(index + round) % 4];
            desktop.theme.clone_from(&theme.id);
            desktop.sizes = Sizes::all([100, 75, 200][(index + round) % 3]);
            let theme = themes.of(&desktop);
            let layout = layout_desktop(&desktop, &theme, &view, width, height);
            let mut sheet = Sheet::new(width, height, scale);
            paint(&desktop, &themes, &view, &mut sheet);
            ascii::ascii(&layout);
            for (x, y) in [(0, 0), (100, 60), (-1, 5), (319, 199), (i32::MAX, i32::MAX)] {
                hit(&layout, x, y);
                scroll_at(&layout, x, y);
                widget_at(&layout, x, y);
            }
        }
    }
    outline::outline(&desktop);
}
