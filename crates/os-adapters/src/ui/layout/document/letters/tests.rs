//! Letters, tabs, rows and pictures.

use os_look::text::{Face, font};

use super::*;

const MONO: Font = font(Face::JetBrains, 10.0);
const BOLD: Font = font(Face::InterSemi, 14.0);

fn letters(text: &str, marks: &[(usize, usize)]) -> Letters {
    let marks = marks.iter().map(|(from, to)| Mark { from: *from, to: *to, look: MarkLook::Bold });
    let line = Line { marks: marks.collect(), ..Line::from(text) };
    Letters::new(
        &line,
        &[],
        Signs::Shown,
        |looks| if looks.is_empty() { MONO } else { BOLD },
        |_, _| None,
    )
}

#[test]
fn a_tab_is_one_letter_and_goes_to_the_next_column() {
    let it = letters("a\tb\t\tç", &[]);
    assert_eq!(it.text, "a   b       ç");
    for letter in 0..=6 {
        assert_eq!(it.letter_at(it.byte_of(letter)), letter, "{letter}");
    }
    assert_eq!((it.letter_at(2), it.letter_at(3)), (1, 1), "in the middle of the first tab");
    assert_eq!(it.byte_of(99), it.text.len());
}

#[test]
fn every_letter_is_found_where_it_is() {
    let it = letters("some bold wörds here", &[(5, 9), (7, 15)]);
    assert_eq!(it.runs.len(), 5);
    let row = 0..it.text.len();
    for (at, _) in it.text.char_indices() {
        assert_eq!(it.closest(&row, it.x_at(at) + 0.1), at);
    }
    assert_eq!(it.closest(&row, 9999.0), it.text.len());
    assert_eq!(it.closest(&(5..9), 0.0), 5);
}

#[test]
fn hidden_signs_have_no_width_but_a_place() {
    let sign = |from, to| Mark { from, to, look: MarkLook::Sign };
    let signs = [sign(2, 4), sign(5, 7)];
    let of = |shown| Letters::new(&Line::from("a **b** c"), &signs, shown, |_| MONO, |_, _| None);
    let hidden = of(Signs::Hidden);
    assert_eq!((hidden.text.as_str(), of(Signs::Shown).text.as_str()), ("a b c", "a **b** c"));
    assert_eq!([2, 4, 5, 7, 8].map(|letter| hidden.byte_of(letter)), [2, 2, 3, 3, 4]);
    assert_eq!([2, 3].map(|byte| hidden.letter_at(byte)), [4, 7]);
}

#[test]
fn rows_have_all_letters_and_fit() {
    let it = letters("a few words and a_very_long_word_that_is_too_wide end", &[(2, 11)]);
    let rows = it.wrap(0..it.text.len(), 100.0, 0.0);
    assert!(rows.iter().rev().skip(1).all(|(_, is_last)| !is_last));
    let rows: Vec<_> = rows.into_iter().map(|(row, _)| row).collect();
    assert!(rows.len() > 3);
    assert_eq!(rows.iter().map(|row| &it.text[row.clone()]).collect::<String>(), it.text);
    for row in &rows {
        let end = row.start + it.text[row.clone()].trim_end().len();
        assert!(it.x_at(end) - it.x_at(row.start) <= 100.0, "{row:?}");
    }
    assert_eq!(letters("", &[]).wrap(0..0, 100.0, 0.0).len(), 1);
}

#[test]
fn a_line_of_a_word_file_has_breaks_and_pictures() {
    let picture = Object::Picture.letter(0).unwrap();
    let line = Line::from(&*format!("a{BREAK}{picture}b{CELL}c"));
    let it = Letters::new(&line, &[], Signs::Rich, |_| MONO, |_, _| None);
    assert_eq!(it.text, "a [Picture]b c");
    assert_eq!([2, 3].map(|letter| it.byte_of(letter)), [2, 11], "it is one letter");
    let rows = it.wrap(0..it.text.len(), 500.0, 0.0);
    let texts: Vec<_> = rows.iter().map(|(row, last)| (&it.text[row.clone()], *last)).collect();
    assert_eq!(texts, [("a", true), ("[Picture]b", true), ("c", true)]);
    assert_eq!(it.space_before(&(0..1), 100.0, 0.5), px((100.0 - it.x_at(1)) / 2.0));
}

#[test]
fn a_picture_is_a_letter_as_wide_as_it_is() {
    let picture = Object::Picture.letter(0).unwrap();
    let of = |text: &str, is_alone| {
        let shown = |_, _| Some(PictureSize { at: 0, w: 80.0, h: 50.0, is_alone });
        Letters::new(&Line::from(text), &[], Signs::Rich, |_| MONO, shown)
    };
    let rows = |it: &Letters, width| -> Vec<String> {
        let rows = it.wrap(0..it.text.len(), width, 0.0);
        rows.into_iter().map(|(row, _)| it.text[row].replace(PICTURE, "=")).collect()
    };
    let it = of(&format!("ab{picture}cd"), false);
    assert_eq!(it.x_at(it.byte_of(3)) - it.x_at(it.byte_of(2)), 80.0);
    let row = 0..it.text.len();
    assert_eq!(it.closest(&row, it.x_at(2) + 30.0), 2);
    assert_eq!(it.closest(&row, it.x_at(2) + 50.0), it.byte_of(3));
    assert_eq!((it.picture_h(&row), it.picture_h(&(0..2))), (50.0, 0.0));
    assert_eq!(rows(&it, 500.0), ["ab=cd"]);
    assert_eq!(rows(&it, 85.0), ["ab", "=", "cd"], "no word is cut for it");
    assert_eq!(rows(&it, 20.0), ["ab", "=", "cd"], "nor is it when there is no room");

    assert_eq!(rows(&of(&format!("ab{picture}cd"), true), 500.0), ["ab", "=", "cd"]);
    assert_eq!(rows(&of(&format!("{picture}{picture}"), true), 500.0), ["=", "="]);
    assert_eq!(rows(&of(&format!("{picture} a b"), true), 500.0), ["=", " a b"]);
}
