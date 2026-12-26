//! Where the rows, the caret and the Fix button of a terminal are, and how they look.

use super::*;
use crate::ui::layout::TerminalPart;
use crate::ui::view_state::Selected;

/// A window that is only a terminal.
fn terminal(rect: [i32; 4], lines: &[(&str, &str)], state: Value) -> UiNode {
    let lines: Vec<_> =
        lines.iter().map(|(style, text)| json!({ "style": style, "text": text })).collect();
    let mut tree = json!({
        "type": "terminal", "id": "line", "prompt": "~ $", "value": "", "lines": lines
    });
    for (name, value) in state.as_object().unwrap() {
        tree[name] = value.clone();
    }
    let mut window = window("term", rect, json!([tree]));
    let UiNode::Window { flush, .. } = &mut window else { panic!() };
    *flush = true;
    window
}

/// What is in a terminal of 20 letters and as many rows as fit, in a pixel theme and a smooth one.
fn seen(window: UiNode, view: &ViewState, look: impl Fn(&TerminalPart, Option<Rect>)) {
    let desktop = desktop_with(vec![window]);
    for theme in ["win95", "shadcn"].map(theme) {
        let layout = layout_desktop(&desktop, &theme, view, W, H);
        let Parts::Terminal(part) = &layout.find("term", "line").unwrap().parts else { panic!() };
        look(part, layout.find("term", "os.fix").map(|fix| fix.rect));
    }
}

fn rows(part: &TerminalPart) -> Vec<&str> {
    part.shown_rows().map(|(row, _)| &part.text[row.range.clone()]).collect()
}

fn typing(position: usize, anchor: usize) -> ViewState {
    let mut view = ViewState { focus: Some(key("term", "line")), ..ViewState::default() };
    (view.caret.position, view.caret.anchor) = (position, anchor);
    view
}

const SMALL: [i32; 4] = [20, 30, 186, 160];

#[test]
fn the_typed_line_comes_after_the_output_and_long_lines_go_on_in_the_next_row() {
    let lines = [("command", "~/a $ make all"), ("output", "0123456789012345678901234 ok")];
    let window = terminal(SMALL, &lines, json!({ "value": "ls" }));
    seen(window, &ViewState::default(), |part, fix| {
        let width = part.rows[1].range.len();
        assert!((20..=23).contains(&width), "{width}");
        let long = lines[1].1.split_at(width);
        assert_eq!(rows(part), ["~/a $ make all", long.0, long.1, "~ $ ls"]);
        assert_eq!(part.rows[0].prompt_end, "~/a $ ".len(), "the folder was another one");
        assert_eq!(part.text.split_at(part.typed_at).1, "ls");
        let caret = part.caret.unwrap();
        assert_eq!(caret.y, part.y + 3 * part.line_h + 1);
        assert!((caret.x - part.x - caret.w * 6).abs() <= 3);
        assert!(part.scroll.is_none() && fix.is_none());
    });
}

#[test]
fn a_full_row_has_a_new_one_for_the_caret() {
    let mut value = "x".repeat(16);
    for _ in 0..4 {
        let window = terminal(SMALL, &[], json!({ "value": value }));
        seen(window, &typing(usize::MAX, usize::MAX), |part, _| {
            let caret = part.caret.unwrap();
            assert!(caret.x + caret.w <= SMALL[0] + SMALL[2] - 8, "{caret:?}");
        });
        value.push('x');
    }
}

#[test]
fn while_a_command_runs_there_is_only_the_caret() {
    let window = terminal(SMALL, &[("command", "~ $ make")], json!({ "busy": true }));
    seen(window, &ViewState::default(), |part, _| {
        assert_eq!(rows(part), ["~ $ make", ""]);
        assert_eq!(part.caret.unwrap().x, part.x);
    });
}

#[test]
fn the_fix_button_is_behind_the_last_output_or_below_it() {
    let short = terminal(SMALL, &[("dim", "failed")], json!({ "fix": true }));
    seen(short, &ViewState::default(), |part, fix| {
        let (fix, end) = (fix.unwrap(), part.x_of(&part.rows[0], 6));
        assert_eq!(fix.x, end.ceil() as i32 + 12);
        assert!((fix.y * 2 + fix.h - part.y * 2 - part.line_h).abs() <= 1, "in the middle");
        assert_eq!(rows(part), ["failed", "~ $ "]);
    });
    let long = terminal(SMALL, &[("dim", "failed with code 1")], json!({ "fix": true }));
    seen(long, &ViewState::default(), |part, fix| {
        let fix = fix.unwrap();
        assert_eq!(fix.x, part.x);
        assert!((fix.y * 2 + fix.h - part.y * 2 - part.line_h * 3).abs() <= 1, "in the next row");
        assert_eq!(rows(part), ["failed with code 1", "", "~ $ "]);
    });
}

#[test]
fn the_end_shows_until_somebody_scrolls_and_only_whole_rows_do() {
    let numbers: Vec<String> = (0..50).map(|number| number.to_string()).collect();
    let lines: Vec<_> = numbers.iter().map(|number| ("output", number.as_str())).collect();
    let window = || terminal(SMALL, &lines, json!({ "fix": true }));
    seen(window(), &ViewState::default(), |part, fix| {
        assert_eq!(rows(part).last(), Some(&"~ $ "));
        let area = part.scroll.as_ref().unwrap();
        assert_eq!(area.offset, area.max);
        assert!(fix.is_some() && part.caret.is_some());
        let bottom = part.y + part.shown.len() as i32 * part.line_h;
        assert!(bottom <= SMALL[1] + SMALL[3] - 3, "{bottom}");
    });
    let mut view = ViewState::default();
    view.scroll.insert(key("term", "line"), 30);
    seen(window(), &view, |part, fix| {
        assert_eq!(part.shown.start as i32, (30 + part.line_h / 2) / part.line_h);
        assert!(fix.is_none() && part.caret.is_none(), "they are further down");
    });
}

#[test]
fn a_place_in_the_text_is_found_again_from_where_it_is() {
    let window = terminal(SMALL, &[("output", "a ñandú 0123456789 and more")], json!({}));
    seen(window, &ViewState::default(), |part, _| {
        for (row, y) in part.shown_rows() {
            for (at, _) in part.text[row.range.clone()].char_indices() {
                let at = row.range.start + at;
                let x = part.x_of(row, at).round() as i32;
                assert_eq!(part.position_at(x, y), at);
            }
        }
        assert_eq!(&part.text[part.word_at(4)], "ñandú");
        assert_eq!(part.position_at(-50, -50), 0);
        assert_eq!(part.position_at(900, 900), part.text.len());
    });
}

#[test]
fn the_selection_is_of_the_typed_line_or_of_everything() {
    let window = || terminal(SMALL, &[("output", "one two")], json!({ "value": "añb" }));
    seen(window(), &typing(1, 3), |part, _| {
        assert_eq!(&part.text[part.selection.clone()], "ñb");
    });
    // It can end in the middle of a letter, when the text changed since.
    let ends = |to: usize| Selected { key: key("term", "line"), from: 4, to };
    let view = ViewState { selected: Some(ends(14)), ..ViewState::default() };
    seen(window(), &view, |part, _| {
        assert_eq!(&part.text[part.selection.clone()], "two\n~ $ a");
    });
}

#[test]
fn the_block_is_full_with_the_keyboard_and_empty_without() {
    let desktop = desktop_with(vec![terminal(SMALL, &[], json!({ "value": "ls" }))]);
    for theme in &Themes::built_in().all() {
        let caret_pixels = |view: &ViewState| {
            let layout = layout_desktop(&desktop, theme, view, W, H);
            let Parts::Terminal(part) = &layout.find("term", "line").unwrap().parts else {
                panic!()
            };
            let caret = part.caret.unwrap();
            let (x, y) = (caret.x, caret.y);
            let picture = Picture::new(&desktop, &theme.id, view, (W, H), 1);
            let ground = picture.at(x + 40, y + 5);
            20 - picture.count(Rect::new(x + 2, y + 5, 4, 5), ground)
        };
        assert_eq!(caret_pixels(&ViewState::default()), 0, "{}", theme.id);
        assert_eq!(caret_pixels(&typing(usize::MAX, usize::MAX)), 20, "{}", theme.id);
    }
}

#[test]
fn a_terminal_as_text() {
    let lines = [("command", "~ $ make"), ("error", "no rule"), ("dim", "failed with code 2")];
    let window = terminal([0, 0, 300, 140], &lines, json!({ "value": "ls", "fix": true }));
    let desktop = desktop_with(vec![window]);
    let mut renderer = HeadlessRenderer::new(Themes::built_in(), screen(W as u32, H as u32));
    renderer.render(&desktop).unwrap();
    let expected = "\
window #term \"term\" 0,0 300x140 focused
  terminal #line \"~ $ ls\" fix
    | ~ $ make
    | no rule
    | failed with code 2
";
    assert!(renderer.tree().ends_with(expected), "{}", renderer.tree());
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), W, H);
    let ascii = ascii::ascii(&layout);
    for line in ["~ $ make", "no rule", "failed with code 2  Fix", "~ $ ls"] {
        assert!(ascii.contains(line), "{ascii}");
    }
}

#[test]
fn a_program_shows_its_own_cursor_and_no_line_to_type() {
    let lines = [("output", "0123456789012345678901234 ok"), ("output", "Name:")];
    let at = |line: usize, letter: usize| json!({ "line": line, "letter": letter });
    let window = |cursor: Value| {
        let state = json!({ "busy": true, "program": true, "cursor": cursor, "value": "later" });
        terminal(SMALL, &lines, state)
    };
    seen(window(at(1, 7)), &ViewState::default(), |part, _| {
        assert_eq!(rows(part).last(), Some(&"Name:"));
        let (caret, end) = (part.caret.unwrap(), part.x_of(&part.rows[2], part.text.len()));
        assert_eq!(caret.y, part.y + 2 * part.line_h + 1);
        assert!((caret.x as f32 - end - 2.0 * caret.w as f32).abs() <= 2.0, "{caret:?} {end}");
    });
    seen(window(at(0, 24)), &ViewState::default(), |part, _| {
        assert_eq!(part.caret.unwrap().y, part.y + part.line_h + 1, "in the second row");
    });
    seen(window(Value::Null), &ViewState::default(), |part, _| {
        assert!(part.caret.is_none(), "the program hides it");
        assert!((18..=23).contains(&part.size.0) && part.size.1 >= 4, "{:?}", part.size);
    });
}

#[test]
fn the_colors_of_a_program_come_from_the_theme() {
    let line = json!({ "text": "aé■■■■ end", "style": "output", "colors": [
        { "from": 2, "to": 4, "text": { "named": 1 } },
        { "from": 4, "to": 6, "text": { "rgb": 0x123456 }, "ground": { "named": 2 } },
        { "from": 7, "to": 10, "inverse": true }
    ]});
    let mut node = terminal(SMALL, &[], json!({ "busy": true, "program": true }));
    let UiNode::Window { children, .. } = &mut node else { panic!() };
    let UiNode::Terminal { lines, .. } = &mut children[0] else { panic!() };
    lines.push(serde_json::from_value(line).unwrap());
    let desktop = desktop_with(vec![node]);
    for theme in &Themes::built_in().all() {
        let layout = layout_desktop(&desktop, theme, &ViewState::default(), W, H);
        let Parts::Terminal(part) = &layout.find("term", "line").unwrap().parts else { panic!() };
        let row = &part.rows[0];
        let texts: Vec<_> = row.inks.iter().map(|(range, _)| &part.text[range.clone()]).collect();
        assert_eq!(texts, ["■■", "■■", "end"], "{}", theme.id);
        let letter = part.x_of(row, part.text.len()) as i32 / 10;
        let picture = Picture::new(&desktop, &theme.id, &ViewState::default(), (W, H), 1);
        let count = |from: usize, letters: i32, color: os_look::skin::Rgba| {
            let x = part.x_of(row, from) as i32;
            let area = Rect::new(x, part.y, letter * letters, part.line_h);
            let solid = u32::from(color.0) << 16 | u32::from(color.1) << 8 | u32::from(color.2);
            picture.count(area, solid)
        };
        let ansi = theme.term.ansi;
        assert!(count(row.inks[0].0.start, 2, ansi[1]) > 10, "{}", theme.id);
        assert!(count(row.inks[1].0.start, 2, ansi[2]) > 10, "{}", theme.id);
        assert!(count(row.inks[2].0.start, 3, theme.term.text) > 10, "{}", theme.id);
    }
}
