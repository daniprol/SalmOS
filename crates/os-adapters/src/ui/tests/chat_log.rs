//! Where the parts of a conversation are, and what stands beside the items of a list.

use super::*;
use crate::ui::layout::{ChatPart, RowsPart};

fn log(rect: [i32; 4], lines: Value) -> Desktop {
    let mut talk = window("w", rect, json!([{ "type": "chat_log", "id": "log", "lines": lines }]));
    let UiNode::Window { flush, .. } = &mut talk else { panic!() };
    *flush = true;
    desktop_with(vec![talk])
}

fn draw(desktop: &Desktop, theme: &str) {
    Picture::new(desktop, theme, &ViewState::default(), (W, H), 1);
}

fn seen(desktop: &Desktop, theme_id: &str, look: impl FnOnce(&ChatPart, Rect)) {
    let layout = layout_desktop(desktop, &theme(theme_id), &ViewState::default(), W, H);
    let placed = layout.find("w", "log").unwrap();
    let Parts::ChatLog(part) = &placed.parts else { panic!() };
    look(part, placed.rect);
}

#[test]
fn all_words_start_at_the_same_place_and_the_last_ones_are_at_the_bottom() {
    let lines = json!([
        { "time": "14:02", "who": "ana", "text": "hi" },
        { "time": "14:02", "who": "somebody_with_a_very_long_name_indeed", "text": "long ".repeat(30) },
        { "text": "bea came", "kind": "news" }
    ]);
    for id in ["win95", "shadcn", "manga"] {
        seen(&log([0, 0, 360, 260], lines.clone()), id, |part, rect| {
            assert!(part.rows.len() > 5, "{id}: a long line has several rows");
            assert!(part.words_x - rect.x < rect.w / 2, "{id}: names leave room for the words");
            let last = part.rows.last().unwrap();
            assert!((rect.bottom() - 12..=rect.bottom()).contains(&(last.y + part.line_h)), "{id}");
            assert!(part.scroll.is_none());
            let text = |index: usize| &part.text[part.rows[index].words.clone()];
            assert_eq!((text(0), text(part.rows.len() - 1)), ("hi", "bea came"));
        });
    }
}

#[test]
fn strange_letters_do_no_harm() {
    let lines = json!([
        { "who": "ñ", "text": "日本語のとても長い文章".repeat(20), "marks": [{ "from": 3, "to": 900, "look": "strong" }] },
        { "who": "", "text": "" },
        { "who": "b", "text": "a\u{301}👩‍👩‍👧", "marks": [{ "from": 5, "to": 2, "look": "link" }, { "from": 1, "to": 2, "look": "link" }] }
    ]);
    for w in [10, 60, 300] {
        for id in ["win95", "shadcn"] {
            let desktop = log([0, 0, w, 120], lines.clone());
            seen(&desktop, id, |part, _| {
                for at in 0..part.text.len() {
                    part.word_at(at);
                }
                part.position_at(w / 2, 60);
            });
            draw(&desktop, id);
        }
    }
}

#[test]
fn a_list_has_notes_at_its_right_end() {
    let long = "a name that is much too long for this list";
    let list =
        json!([{ "type": "list", "id": "l", "items": ["salmos", long], "notes": ["3", "@12"] }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 200, 120], list)]);
    for id in ["win95", "shadcn"] {
        let layout = layout_desktop(&desktop, &theme(id), &ViewState::default(), W, H);
        let Parts::Rows(rows) = &layout.find("w", "l").unwrap().parts else { panic!() };
        let RowsPart { view, columns, last_is_right, .. } = rows;
        let [(x, w), (notes_x, notes_w)] = columns[..] else { panic!("{columns:?}") };
        assert!(*last_is_right && x + w <= notes_x && notes_x + notes_w == view.right(), "{id}");
        draw(&desktop, id);
    }
}
