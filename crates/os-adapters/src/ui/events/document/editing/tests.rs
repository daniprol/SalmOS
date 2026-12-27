//! A text with `|` for the caret, a key, and the text afterwards.

use os_core::document::{lines_of, text_of};

use super::*;

fn seen(text: &str) -> Seen {
    let lines = lines_of(text);
    Seen { total: lines.len(), lines, ..Seen::default() }
}

/// `|` is the caret, and `[` the other end of the selection.
fn after(marked: &str, key: impl Fn(&Editing) -> Done) -> String {
    let place = |sign: char, other: char| {
        let before = marked.split_once(sign)?.0.replace(other, "");
        let line = before.matches('\n').count();
        Some(Spot { line, letter: before.rsplit('\n').next()?.chars().count() })
    };
    let to = place('|', '[').unwrap();
    let selection = Selection { from: place('[', '|').unwrap_or(to), to };
    let mut seen = seen(&marked.replace(['[', '|'], ""));
    let done = key(&Editing::new(&seen.clone(), DocumentLook::Code, selection));
    let selection = match done {
        Done::Moved(selection) => selection,
        Done::Changed(step, selection) => {
            assert!(seen.apply(&step));
            selection
        }
        Done::Beyond(text) => panic!("{text}"),
    };
    let mut lines: Vec<Vec<char>> =
        seen.lines.iter().map(|line| line.text.chars().collect()).collect();
    let mut signs = vec![(selection.to, '|')];
    if !selection.is_empty() {
        signs.push((selection.from, '['));
    }
    signs.sort_by_key(|(spot, _)| std::cmp::Reverse(*spot));
    for (spot, sign) in signs {
        lines[spot.line].insert(spot.letter, sign);
    }
    let lines: Vec<String> = lines.into_iter().map(|line| line.into_iter().collect()).collect();
    lines.join("\n")
}

#[test]
fn enter_goes_in_as_far_as_the_line() {
    assert_eq!(after("  let a;|", |it| it.enter()), "  let a;\n  |");
    assert_eq!(after("\ta|b", |it| it.enter()), "\ta\n\t|b");
    assert_eq!(after(" | a", |it| it.enter()), " \n | a");
    assert_eq!(after("a[b\nc|d", |it| it.enter()), "a\n|d");
}

#[test]
fn tab_goes_in_and_out_like_the_rest_of_the_file() {
    assert_eq!(after("|a", |it| it.tab(false)), "    |a");
    assert_eq!(after("a|", |it| it.tab(false)), "a   |");
    assert_eq!(after("\tx\n|a", |it| it.tab(false)), "\tx\n\t|a");
    assert_eq!(after("  x\n[a\nb|\nc", |it| it.tab(false)), "  x\n[  a\n  b|\nc");
    assert_eq!(after("  x\n[  a\n b\n|c", |it| it.tab(true)), "  x\n[a\nb\n|c");
    assert_eq!(after("  x|", |it| it.tab(true)), "x|");
    assert_eq!(after("x|", |it| it.tab(true)), "x|");
}

#[test]
fn backspace_joins_lines_and_takes_back_a_tab() {
    assert_eq!(after("a\n|b", |it| it.delete_left(false)), "a|b");
    assert_eq!(after("    b\n       |b", |it| it.delete_left(false)), "    b\n    |b");
    assert_eq!(after("one two|", |it| it.delete_left(true)), "one |");
    assert_eq!(after("[one\ntw|o", |it| it.delete_left(false)), "|o");
    assert_eq!(after("|", |it| it.delete_left(false)), "|");
    assert_eq!(after("a|\nb", |it| it.delete_to(it.right(false))), "a|b");
}

#[test]
fn a_list_ends_with_an_empty_entry() {
    let mut seen = seen("");
    seen.lines[0].kind = LineKind::Bullet;
    for key in [|it: &Editing| it.enter(), |it: &Editing| it.delete_left(false)] {
        let it = Editing::new(&seen, DocumentLook::Page, Selection::default());
        let Done::Changed(Step::Lines { new, .. }, _) = key(&it) else { panic!() };
        assert_eq!(new, [Line::default()]);
    }
}

#[test]
fn home_goes_to_the_first_letter_and_then_to_the_edge() {
    let home = |it: &Editing| it.go_to(it.home(), false);
    assert_eq!(after("  ab|", home), "  |ab");
    assert_eq!(after("  |ab", home), "|  ab");
    assert_eq!(after("ab|", |it| it.go_to(it.home(), true)), "|ab[");
}

#[test]
fn a_selection_can_go_beyond_the_lines_that_are_here() {
    let mut seen = seen("a\nb");
    (seen.first, seen.total) = (5, 100);
    let it = Editing::new(&seen, DocumentLook::Code, Selection::default());
    let all = Editing { selection: it.everything(), ..it };
    assert_eq!(all.selection.to.line, 99);
    assert_eq!(all.put("x"), Done::Beyond("x".into()));
    assert_eq!(all.text_of(all.selection), None);
    assert_eq!(all.text_of(all.whole_line(5)).unwrap(), "a\n");
}

#[test]
fn words_are_selected_in_their_line() {
    let seen = seen("fn main() {\n}");
    let it = Editing::new(&seen, DocumentLook::Code, Selection::default());
    assert_eq!(it.text_of(it.word_at(Spot { line: 0, letter: 5 })).unwrap(), "main");
    assert_eq!(text_of(&seen.lines[..1]), "fn main() {");
}
