//! New pictures, as whole files.

use os_core::Line;
use os_office::package::Package;

use crate::tests::{file, p};
use crate::{NewPicture, add_picture, pictures, read, write};

const PAGE: &str = r#"<w:sectPr><w:pgSz w:w="10000" w:h="20000"/><w:pgMar w:left="2000" w:right="500" w:top="1" w:bottom="1"/></w:sectPr>"#;

fn picture(w: u32, h: u32) -> NewPicture<'static> {
    NewPicture { kind: "png", w, h, file: b"pixels" }
}

fn parts(bytes: &[u8]) -> Vec<String> {
    let mut names = Package::open(bytes).unwrap().names();
    names.retain(|name| name.contains("media/"));
    names
}

#[test]
fn a_picture_comes_to_the_end_and_goes_where_somebody_wants_it() {
    let old = file(&[&p("one"), &p("two"), PAGE].concat());
    let lines = read(&old).unwrap().lines;
    let (new, letter) = add_picture(&old, &picture(1000, 200)).unwrap();
    let now = read(&new).unwrap().lines;
    assert_eq!((&now[..2], now[2].text.as_str()), (&lines[..], letter.to_string().as_str()));

    let mut wanted = lines;
    wanted[0].text = format!("o{letter}ne");
    let written = write(&new, &wanted).unwrap();
    assert_eq!(read(&written).unwrap().lines.len(), 2);
    let found = pictures(&written).unwrap();
    // The text is 500 pixels wide.
    assert_eq!((found.len(), found[0].w, found[0].h), (1, 500, 100));
    assert_eq!(found[0].file, b"pixels");
}

#[test]
fn a_second_one_has_its_own_letter_and_a_new_file_has_a_page_for_it() {
    let (one, first) = add_picture(&[], &picture(20, 10)).unwrap();
    let (two, second) = add_picture(&one, &picture(30, 10)).unwrap();
    let new = Line { origin: Some(0), ..Line::from(&*format!("{second}{first}")) };
    let written = write(&two, &[new]).unwrap();
    let sizes: Vec<u32> = pictures(&written).unwrap().iter().map(|it| it.w).collect();
    assert_eq!(sizes, [30, 20]);
    assert_eq!(parts(&written), ["word/media/salmos1.png", "word/media/salmos2.png"]);
}

#[test]
fn one_that_is_nowhere_leaves_the_file() {
    let old = file(&p("one"));
    let (new, letter) = add_picture(&old, &picture(20, 10)).unwrap();
    let lines = read(&old).unwrap().lines;
    let written = write(&new, &lines).unwrap();
    assert_eq!((parts(&written).len(), read(&written).unwrap().lines), (0, lines.clone()));
    let mut package = Package::open(&written).unwrap();
    assert!(!package.read("[Content_Types].xml").unwrap().contains("salmos"));

    // Also when that is in a later session.
    let mut with = lines.clone();
    with[0].text.push(letter);
    let written = write(&new, &with).unwrap();
    assert_eq!(parts(&written).len(), 1);
    assert_eq!(parts(&write(&written, &lines).unwrap()).len(), 0);
}
