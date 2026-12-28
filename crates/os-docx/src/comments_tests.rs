//! What people have written about a text, as whole files.

use os_core::Line;
use os_core::document::{Comment, Note};
use os_office::package::Package;
use os_office::relations::add_part;

use crate::tests::{file, p, part, row, table, text_of};
use crate::writing::{KIND, MAIN, RELATIONS};
use crate::{read, write};

const NOTES: &str = "word/comments.xml";
const MORE: &str = "word/commentsExtended.xml";

fn start(id: u32) -> String {
    format!(r#"<w:commentRangeStart w:id="{id}"/>"#)
}

fn end(id: u32) -> String {
    format!(r#"<w:commentRangeEnd w:id="{id}"/>{}"#, sign(id))
}

fn sign(id: u32) -> String {
    format!(r#"<w:r><w:commentReference w:id="{id}"/></w:r>"#)
}

fn run(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

fn paragraph(inner: &[&str]) -> String {
    format!("<w:p>{}</w:p>", inner.concat())
}

/// A file with the notes 1, 2 that answers it, and 3, which is done.
fn with_notes(text: &str) -> Vec<u8> {
    let note = |id: u32, who: &str, text: &str| {
        format!(
            r#"<w:comment w:id="{id}" w:author="{who}" w:date="2026-01-0{id}T10:00:00Z"><w:p w14:paraId="0000000{id}"><w:r><w:rPr><w:b/></w:rPr><w:t>{text}</w:t></w:r></w:p></w:comment>"#
        )
    };
    let notes = [note(1, "Ana", "Why?"), note(2, "Ben", "Because"), note(3, "Ana", "Typo")];
    let notes =
        format!(r#"<w:comments xmlns:w="{MAIN}" xmlns:w14="w14">{}</w:comments>"#, notes.concat());
    let more = r#"<w15:commentsEx xmlns:w15="w15"><w15:commentEx w15:paraId="00000001" w15:done="0"/><w15:commentEx w15:paraId="00000002" w15:paraIdParent="00000001" w15:done="0"/><w15:commentEx w15:paraId="00000003" w15:done="1"/></w15:commentsEx>"#;
    let original = file(text);
    let mut package = Package::open(&original).unwrap();
    for (name, kind, xml) in [(NOTES, "comments", &*notes), (MORE, "commentsExtended", more)] {
        let kinds = [format!("{RELATIONS}/{kind}"), format!("{KIND}.{kind}+xml")];
        add_part(&mut package, "word/document.xml", name, [&kinds[0], &kinds[1]], xml).unwrap();
    }
    package.finish().unwrap()
}

fn lines(bytes: &[u8]) -> Vec<Line> {
    read(bytes).unwrap().lines
}

/// Where the comments are: the line, from, to, and their notes.
fn places(lines: &[Line]) -> Vec<(usize, usize, usize, String)> {
    let all = lines.iter().enumerate();
    all.flat_map(|(at, line)| {
        line.comments.iter().map(move |it| (at, it.from, it.to, it.in_words()))
    })
    .collect()
}

fn changed(original: &[u8], change: impl FnOnce(&mut Vec<Line>)) -> Vec<u8> {
    let mut lines = lines(original);
    change(&mut lines);
    write(original, &lines).unwrap()
}

fn typed(line: &mut Line, at: usize, text: &str) {
    let spot = os_core::Spot { line: 0, letter: at };
    let lines = std::slice::from_ref(line);
    let step = os_core::document::put(lines, 0, os_core::Selection::caret(spot), text);
    let (os_core::Step::Lines { new, .. }, _) = step.unwrap();
    *line = new[0].clone();
}

/// "one two three" with the note 1 and its answer about "two", and the note 3 about the place behind "three".
fn commented() -> String {
    let two = [start(1), start(2), run("two"), end(1), end(2)].concat();
    paragraph(&[&run("one "), &two, &run(" three"), &sign(3)])
}

#[test]
fn comments_are_with_their_words_and_have_their_answers() {
    let bytes = with_notes(&[commented(), p("next")].concat());
    let found = lines(&bytes);
    let thread = "Ana: Why? / Ben: Because".to_string();
    assert_eq!(places(&found), [(0, 4, 7, thread), (0, 13, 13, "Ana: Typo".into())]);
    let comments = &found[0].comments;
    assert_eq!([comments[0].is_done, comments[1].is_done], [false, true]);
    assert_eq!(comments[0].notes[1].when, "2026-01-02T10:00:00Z");
    // In several paragraphs, it is where it ends.
    let wide = [
        paragraph(&[&run("a"), &start(1), &run("b")]),
        table(&[&row(&["c"])]),
        paragraph(&[&run("de"), &end(1), &run("f")]),
    ];
    assert_eq!(places(&lines(&with_notes(&wide.concat())))[0].1, 0);
}

#[test]
fn a_comment_stays_with_its_words_while_somebody_writes() {
    let bytes = with_notes(&commented());
    let now = changed(&bytes, |lines| typed(&mut lines[0], 7, "x"));
    let two = [start(1), start(2), run("two"), end(1), end(2)].concat();
    let expected = paragraph(&[&run("one "), &two, &run("x three"), &sign(3)]);
    assert_eq!(text_of(&now), expected);
    assert_eq!(part(&now, NOTES), part(&bytes, NOTES), "nobody changed the notes");
    let now = changed(&bytes, |lines| typed(&mut lines[0], 5, "x"));
    assert!(text_of(&now).contains(&run("txwo")));
    assert_eq!(places(&lines(&now))[0].2, 8);
}

#[test]
fn new_ones_and_answers_are_written_and_old_ones_go() {
    let note = |id, text: &str| Note {
        id,
        who: "Dani & Co".into(),
        when: "2026-12-28T10:30:00Z".into(),
        text: text.into(),
    };
    let bytes = with_notes(&[commented(), p("next")].concat());
    let now = changed(&bytes, |lines| {
        lines[0].comments[0].notes.push(note(8, "So?"));
        lines[0].comments[0].is_done = true;
        lines[0].comments.remove(1);
        let new =
            Comment { from: 0, to: 4, notes: vec![note(9, "Two\nlines")], ..Comment::default() };
        lines[1].comments.push(new);
    });
    let found = lines(&now);
    let thread = "Ana: Why? / Ben: Because / Dani & Co: So?".to_string();
    assert_eq!(places(&found), [(0, 4, 7, thread), (1, 0, 4, "Dani & Co: Two lines".into())]);
    assert!(found[0].comments[0].is_done);
    let two = [start(1), start(2), start(8), run("two"), end(1), end(2), end(8)].concat();
    let next = paragraph(&[&start(9), &run("next"), &end(9)]);
    assert_eq!(text_of(&now), paragraph(&[&run("one "), &two, &run(" three")]) + &next);
    let (notes, more) = (part(&now, NOTES), part(&now, MORE));
    assert!(notes.contains("<w:b/>") && !notes.contains("Typo") && !more.contains("00000003"));
    assert!(
        more.contains(r#"w15:paraIdParent="00000001" w15:done="1"/></w15:commentsEx>"#),
        "{more}"
    );

    // Without the first note, its answers go too.
    let now = changed(&now, |lines| lines[0].comments.clear());
    assert_eq!(places(&lines(&now)).len(), 1);
    assert!(!part(&now, NOTES).contains("Because"));
    assert!(!text_of(&now).contains(r#"w:id="2""#));
}

#[test]
fn the_first_comment_of_a_file_brings_its_parts() {
    let note = |id| Note { id, who: "Ana".into(), when: String::new(), text: "hm".into() };
    let bytes = file(&p("a word"));
    let now = changed(&bytes, |lines| {
        let notes = vec![note(5), note(6)];
        lines[0].comments = vec![Comment { from: 2, to: 2, is_done: false, notes }];
    });
    assert_eq!(places(&lines(&now)), [(0, 2, 2, "Ana: hm / Ana: hm".into())]);
    assert_eq!(text_of(&now), paragraph(&[&run("a "), &sign(5), &sign(6), &run("word")]));
    let again = changed(&now, |lines| lines[0].comments[0].is_done = true);
    assert!(lines(&again)[0].comments[0].is_done);
    let without = changed(&again, |lines| lines[0].comments.clear());
    assert_eq!(
        text_of(&without),
        text_of(&bytes).replace("a word", "a </w:t></w:r><w:r><w:t xml:space=\"preserve\">word")
    );
}

#[test]
fn a_comment_goes_along_to_another_line_and_leaves_with_its_own() {
    let bytes = with_notes(&[commented(), table(&[&row(&["a", "b"])]), p("next")].concat());
    let moved = |to: usize, end: usize| {
        let now = changed(&bytes, |lines| {
            let it = lines[0].comments.remove(0);
            lines[to].comments.push(Comment { from: end - 1, to: end, ..it });
        });
        let found = places(&lines(&now));
        assert_eq!((found[1].0, found[1].1, found[1].2), (to, end - 1, end));
        assert_eq!(text_of(&now).matches("commentReference").count(), 3);
    };
    moved(1, 1);
    moved(1, 3);
    moved(2, 4);
    let now = changed(&bytes, |lines| drop(lines.remove(0)));
    assert!(!text_of(&now).contains("comment"));
    assert!(!part(&now, NOTES).contains("<w:comment "));
}

#[test]
fn one_over_several_paragraphs_keeps_its_start() {
    let first = paragraph(&[&run("a"), &start(1), &run("b")]);
    let text = [first.clone(), paragraph(&[&run("cd"), &end(1), &run("e")])].concat();
    let bytes = with_notes(&text);
    let now = changed(&bytes, |lines| typed(&mut lines[1], 2, "x"));
    // Its answer had no place of its own in this file.
    let signs = [start(2), run("cd"), end(1), end(2)].concat();
    assert_eq!(text_of(&now), first + &paragraph(&[&signs, &run("xe")]));
    let now = changed(&bytes, |lines| lines[1].comments.clear());
    assert!(!text_of(&now).contains("comment"));
}
