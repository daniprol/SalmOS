//! Tests of the rows of a feed: where their parts are, what the mouse finds, and what agents read.

use super::*;
use crate::ui::ascii::ascii;
use crate::ui::font::text_width;
use crate::ui::layout::feed::{FeedPart, FeedPlace, FeedSpot, ICON_STEP};
use crate::ui::outline::{outline, with_visible_rows};

const NARROW: i32 = 380;
const WIDE: i32 = 900;

fn letters() -> Value {
    json!([
        { "title": "Donaudampfschifffahrtsgesellschaft mbH", "line": "Rechtsschutzversicherungen",
          "start": "Sehr geehrte Damen und Herren, anbei erhalten Sie die Unterlagen", "note": "14:05",
          "icons": ["star", "attach", "users"], "strong": true, "hint": "Antworten: Danke" },
        { "title": "Anna", "line": "Lunch?", "start": "Are you free?", "note": "Yesterday" },
        { "title": "佐藤 健", "line": "", "start": "🎣", "marked": true }
    ])
}

/// A window that is only a feed, with the three letters from `first` on.
fn mail(w: i32, first: usize, total: usize, selected: Option<usize>) -> Desktop {
    let feed = json!([{ "type": "feed", "id": "letters", "rows": letters(), "first": first,
        "total": total, "selected_index": selected }]);
    let mut page = window("mail", [0, 0, w, 400], feed);
    let UiNode::Window { flush, .. } = &mut page else { panic!("no window") };
    *flush = true;
    desktop_with(vec![page])
}

fn part_in(desktop: &Desktop, theme: &Theme, place: FeedPlace) -> FeedPart {
    let mut view = ViewState::default();
    view.feeds.insert(key("mail", "letters"), place);
    let layout = layout_desktop(desktop, theme, &view, 1000, 500);
    match &layout.find("mail", "letters").unwrap().parts {
        Parts::Feed(part) => part.clone(),
        _ => panic!("no feed"),
    }
}

#[test]
fn rows_have_room_for_their_parts_in_every_theme() {
    for theme in &Themes::built_in().all() {
        for w in [NARROW, WIDE] {
            let part = part_in(&mail(w, 0, 3, Some(0)), theme, FeedPlace::default());
            let what = format!("{} {w}", theme.id);
            assert_eq!((part.is_wide, part.lines.len()), (w == WIDE, 3), "{what}");
            assert!(part.scroll.is_none(), "{what}");
            for (line, row) in part.lines.iter().zip(letters().as_array().unwrap()) {
                let inside = |rect: Rect| rect.intersect(line.rect) == rect;
                let (note, icons) = (row["note"].as_str(), row["icons"].as_array());
                let note_w = text_width(theme.small, note.unwrap_or_default());
                assert!(line.note.w >= note_w, "{what}: the note is never cut");
                assert!(
                    line.icons.w >= (icons.map_or(0, Vec::len) as i32 - 1) * ICON_STEP,
                    "{what}"
                );
                assert!(line.title.right() <= line.icons.x && line.icons.right() <= line.note.x);
                assert!(line.title.w >= 80, "{what}: the title has {}", line.title.w);
                let parts = [line.sign, line.title, line.words, line.icons, line.note];
                assert!(parts.into_iter().all(inside), "{what}: {line:?}");
                assert!(inside(line.check(theme)), "{what}");
                assert_eq!(line.words.y > line.title.y, w == NARROW, "{what}");
            }
            let hint = part.lines[0].hint.unwrap();
            assert!(
                hint.x >= part.lines[0].words.right()
                    && hint.bottom() <= part.lines[0].rect.bottom()
            );
            assert!(part.lines[1].hint.is_none());
        }
    }
}

#[test]
fn a_usual_window_shows_nine_or_more_letters() {
    for theme in &Themes::built_in().all() {
        // A window of 1280 by 720 has about 580 pixels for them, below its title and its buttons.
        let rows = 580 / theme.feed_row_h(false) as i32;
        assert!((9..=17).contains(&rows), "{}: {rows}", theme.id);
        assert!(theme.feed_row_h(true) < theme.feed_row_h(false));
    }
}

#[test]
fn a_chosen_row_shows_its_key_and_nothing_below_the_mouse_moves() {
    for theme in &Themes::built_in().all() {
        for w in [NARROW, WIDE] {
            let line = |selected| {
                part_in(&mail(w, 0, 3, selected), theme, FeedPlace::default()).lines[0].clone()
            };
            let (before, after) = (line(None), line(Some(0)));
            assert_eq!(before.key, None);
            assert_eq!(
                (before.hint, before.title, before.icons),
                (after.hint, after.title, after.icons)
            );
            if w == WIDE {
                assert!(after.key.unwrap().right() < after.hint.unwrap().x, "{}", theme.id);
            }
        }
    }
}

#[test]
fn the_mouse_finds_the_sign_the_suggestion_and_the_row() {
    let desktop = mail(NARROW, 7, 5000, None);
    let theme = theme("shadcn");
    let mut view = ViewState::default();
    view.feeds.insert(key("mail", "letters"), FeedPlace { row: 7, above: 0, show: None });
    let layout = layout_desktop(&desktop, &theme, &view, 1000, 500);
    let Parts::Feed(part) = &layout.find("mail", "letters").unwrap().parts else {
        panic!("no feed")
    };
    let at = |rect: Rect| hit(&layout, rect.x + rect.w / 2, rect.y + rect.h / 2);
    let row = |index, spot| Some(Hit::FeedRow { key: key("mail", "letters"), index, spot });
    let line = |index: usize| part.lines.iter().find(|line| line.index == index).unwrap();
    assert_eq!(at(line(7).hint.unwrap()), row(7, FeedSpot::Hint));
    assert_eq!(at(line(7).check(&theme)), row(7, FeedSpot::Sign));
    assert_eq!(at(line(7).title), row(7, FeedSpot::Row));
    assert_eq!(at(line(8).note), row(8, FeedSpot::Row));
    assert_eq!(at(line(10).check(&theme)), row(10, FeedSpot::Row), "it can't be marked yet");
}

#[test]
fn only_the_rows_that_show_are_placed() {
    for total in [100_000, usize::MAX] {
        for place in [
            FeedPlace::default(),
            FeedPlace { row: 50_000, above: 9, show: None },
            FeedPlace { show: Some(99_999), ..FeedPlace::default() },
            FeedPlace { row: usize::MAX, above: i32::MAX, show: None },
        ] {
            let part = part_in(&mail(NARROW, 0, total, None), &theme("macos"), place);
            assert!((6..=12).contains(&part.lines.len()), "{place:?}: {}", part.lines.len());
            let area = part.scroll.as_ref().unwrap();
            assert!((0..=area.max).contains(&area.offset));
            assert_eq!(part.place_at(area.offset).row, part.lines[0].index);
        }
    }
    let part = part_in(
        &mail(NARROW, 0, 100_000, None),
        &theme("macos"),
        FeedPlace { show: Some(99_999), ..FeedPlace::default() },
    );
    let last = part.lines.last().unwrap();
    assert!(last.index == 99_999 && last.rect.bottom() <= part.view.bottom());
}

#[test]
fn missing_rows_are_bars_that_show_no_text() {
    let part = part_in(&mail(NARROW, 2, 6, None), &theme("shadcn"), FeedPlace::default());
    let known: Vec<_> = part.lines.iter().map(|line| line.known).collect();
    assert_eq!(known, [None, None, Some(0), Some(1), Some(2), None]);
    for theme in &Themes::built_in().all() {
        let desktop = mail(NARROW, 2, 6, None);
        let part = part_in(&desktop, theme, FeedPlace::default());
        let picture = Picture::new(&desktop, &theme.id, &ViewState::default(), (400, 420), 1);
        let row = part.lines[0].rect;
        let ground = picture.at(row.x + row.w / 2, row.y + 2);
        let is_bar = |y: i32| picture.at(part.lines[0].title.x + 20, y) != ground;
        assert!((row.y + 2..row.bottom() - 2).any(is_bar), "{} shows a bar", theme.id);
    }
}

#[test]
fn new_chosen_and_marked_rows_look_different_in_every_theme() {
    let row = |more: Value| {
        let mut row = json!({ "title": "Anna", "line": "Lunch?", "note": "13:41" });
        row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        row
    };
    for theme in &Themes::built_in().all() {
        let picture = |row: Value, selected: Option<usize>, focus: Option<&str>| {
            let feed = json!({ "type": "feed", "id": "letters", "rows": [row],
                "selected_index": selected });
            let mut desktop = desktop_with(vec![window("mail", [0, 0, 300, 160], json!([feed]))]);
            if focus.is_none() {
                desktop.focused = None;
            }
            let focus = focus.map(|id| key("mail", id));
            let view = ViewState { focus, ..ViewState::default() };
            let picture = Picture::new(&desktop, &theme.id, &view, (300, 160), 1);
            // Below the title, which also looks different in the back.
            picture.sheet.pixels()[picture.sheet.row() * 4 * 45..].to_vec()
        };
        let plain = picture(row(json!({})), None, None);
        let strong = picture(row(json!({ "strong": true })), None, None);
        let marked = picture(row(json!({ "marked": true })), None, None);
        let back = picture(row(json!({})), Some(0), None);
        let front = picture(row(json!({})), Some(0), Some("letters"));
        for (one, other) in
            [(&plain, &strong), (&plain, &marked), (&strong, &marked), (&plain, &back)]
        {
            assert!(one != other, "{}", theme.id);
        }
        assert!(plain != front, "{}", theme.id);
    }
}

#[test]
fn agents_read_the_rows_that_show() {
    let desktop = mail(NARROW, 40, 5000, Some(41));
    let mut view = ViewState::default();
    let at = |row| FeedPlace { row, above: 12, show: None };
    view.feeds.insert(key("mail", "letters"), at(41));
    let layout = layout_desktop(&desktop, &theme("win95"), &view, 1000, 500);
    let text = outline(&with_visible_rows(&desktop, &layout));
    assert!(text.contains(">41 Anna | Lunch? | Yesterday\n"), "{text}");
    assert!(text.contains(" 42 佐藤 健 marked\n"), "{text}");
    assert!(!text.contains("Donau"), "{text}");
    let all = outline(&desktop);
    let expected = "| 14:05 new hint=\"Antworten: Danke\"\n";
    assert!(all.contains(expected), "{all}");

    view.feeds.insert(key("mail", "letters"), at(39));
    let layout = layout_desktop(&desktop, &theme("win95"), &view, 1000, 500);
    let screen = ascii(&layout);
    for part in ["...", "14:05", "> ", "Anna", "Lunch?", "<Antw"] {
        assert!(screen.contains(part), "{part} is not in\n{screen}");
    }
}
