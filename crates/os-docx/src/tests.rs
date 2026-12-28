//! Whole files. Each test says what is in the text of a file, and looks at that text after a change.

use os_core::document::cells::CELL;
use os_core::document::lists::{InList, numbers_of};
use os_core::document::objects::Object;
use os_core::{Align, Line, LineKind, Mark, MarkLook, OsError};
use os_office::package::Package;

use crate::{blank, pictures, read, write};

const SECTION: &str = "<w:sectPr><w:pgSz w:w=\"1\"/></w:sectPr>";

pub fn part(bytes: &[u8], name: &str) -> String {
    Package::open(bytes).unwrap().read(name).unwrap()
}

pub fn with_part(bytes: &[u8], name: &str, xml: &str) -> Vec<u8> {
    let mut package = Package::open(bytes).unwrap();
    package.write(name, xml).unwrap();
    package.finish().unwrap()
}

/// A file with this text and nothing else.
pub fn file(text: &str) -> Vec<u8> {
    let blank = blank::blank().unwrap();
    let xml = part(&blank, "word/document.xml");
    let (start, _) = xml.split_once("<w:body>").unwrap();
    with_part(&blank, "word/document.xml", &format!("{start}<w:body>{text}</w:body></w:document>"))
}

pub fn text_of(bytes: &[u8]) -> String {
    let xml = part(bytes, "word/document.xml");
    let (_, text) = xml.split_once("<w:body>").unwrap();
    text.strip_suffix("</w:body></w:document>").unwrap().into()
}

pub fn p(text: &str) -> String {
    format!(r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

pub fn row(cells: &[&str]) -> String {
    let cells: String =
        cells.iter().map(|cell| format!("<w:tc><w:tcPr/>{}</w:tc>", p(cell))).collect();
    format!("<w:tr>{cells}</w:tr>")
}

pub fn table(rows: &[&str]) -> String {
    format!("<w:tbl><w:tblPr/><w:tblGrid/>{}</w:tbl>", rows.concat())
}

/// What the text is after something happened to its lines.
pub fn after(text: &str, change: impl FnOnce(&mut Vec<Line>)) -> Result<String, OsError> {
    let original = file(text);
    let mut lines = read(&original).unwrap().lines;
    change(&mut lines);
    write(&original, &lines).map(|bytes| text_of(&bytes))
}

fn texts(bytes: &[u8]) -> Vec<String> {
    read(bytes).unwrap().lines.into_iter().map(|line| line.text).collect()
}

#[test]
fn only_what_somebody_changed_is_different() {
    let odd = r#"<w:p  w:x='1'><w:r><w:t>a  b</w:t></w:r><!-- c --></w:p>"#;
    let text = [odd, "\n", &p("one"), odd, SECTION].concat();
    assert_eq!(after(&text, |_| {}).unwrap(), text);
    let new = after(&text, |lines| lines[1].text = "one two".into()).unwrap();
    assert_eq!(new, [odd, "\n", &p("one two"), odd, SECTION].concat());
}

#[test]
fn lines_come_go_and_move() {
    let text = [
        &p("a"),
        "<w:bookmarkStart w:id=\"1\"/>",
        &p("b"),
        &p("c"),
        "<w:bookmarkEnd w:id=\"1\"/>",
        SECTION,
    ];
    let text = text.concat();
    let changed = |change: &dyn Fn(&mut Vec<Line>)| after(&text, change).unwrap();
    let hidden = ["<w:bookmarkStart w:id=\"1\"/>", "<w:bookmarkEnd w:id=\"1\"/>"];
    let new = changed(&|lines| lines.insert(1, "x".into()));
    assert_eq!(new, [&p("a"), &*p("x"), hidden[0], &p("b"), &p("c"), hidden[1], SECTION].concat());
    let new = changed(&|lines| lines.truncate(1));
    assert_eq!(new, [&p("a"), hidden[0], hidden[1], SECTION].concat());
    let new = changed(&|lines| lines.swap(0, 1));
    assert_eq!(new, [&p("b"), &*p("a"), hidden[0], &p("c"), hidden[1], SECTION].concat());
    let new = changed(&|lines| *lines = vec!["new".into()]);
    assert!(new.contains("new") && hidden.iter().all(|it| new.contains(it)), "{new}");
}

#[test]
fn the_end_of_a_bookmark_stays_in_the_text() {
    let (start, end) = (r#"<w:bookmarkStart w:id="1"/>"#, r#"<w:bookmarkEnd w:id="1"/>"#);
    let text =
        [start, &p("a"), &p("b").replace("</w:p>", &format!("{end}</w:p>")), SECTION].concat();
    let new = after(&text, |lines| drop(lines.pop())).unwrap();
    assert_eq!(new, [start, &p("a"), end, SECTION].concat());
}

#[test]
fn what_a_tag_says_about_itself_goes_away_with_it() {
    let tag = |text: &str| {
        let props = r#"<w:smartTagPr><w:attr w:name="City"/></w:smartTagPr>"#;
        format!(
            r#"<w:p><w:smartTag w:element="place">{props}<w:r><w:t>{text}</w:t></w:r></w:smartTag></w:p>"#
        )
    };
    let old = [tag("Vigo"), tag("Lugo"), p("the end")].concat();
    let new = after(&old, |lines| drop(lines.remove(0))).unwrap();
    assert_eq!(new, [tag("Lugo"), p("the end")].concat());
    let new = after(&old, |lines| lines[0].text = "Ourense".into()).unwrap();
    assert!(
        new.starts_with("<w:p><w:smartTag") && new.matches("smartTagPr>").count() == 4,
        "{new}"
    );
}

#[test]
fn a_copy_has_no_bookmark_twice() {
    let text =
        r#"<w:p><w:bookmarkStart w:id="1"/><w:r><w:t>a</w:t></w:r><w:bookmarkEnd w:id="1"/></w:p>"#;
    let new = after(text, |lines| lines.insert(0, lines[0].clone())).unwrap();
    assert_eq!((new.matches("<w:bookmarkStart").count(), new.matches("<w:p>").count()), (1, 2));
}

#[test]
fn a_new_line_looks_like_those_around_it() {
    let small = r#"<w:p><w:pPr><w:spacing w:after="0"/></w:pPr><w:r><w:rPr><w:sz w:val="18"/></w:rPr><w:t>small</w:t></w:r></w:p>"#;
    let new = after(small, |lines| lines.push("more".into())).unwrap();
    let more = new.strip_prefix(small).unwrap();
    assert!(
        more.contains(r#"<w:spacing w:after="0"/>"#) && more.contains(r#"<w:sz w:val="18"/>"#),
        "{more}"
    );
}

#[test]
fn styles_and_lists_are_added_to_a_file_that_has_none() {
    let original = file(&["one", "two", "three", "four", "five"].map(p).concat());
    let mut lines = read(&original).unwrap().lines;
    lines[0].kind = LineKind::Heading(1);
    lines[0].align = Align::Center;
    for at in [1, 2] {
        lines[at].kind = LineKind::Numbered;
    }
    lines[2].list.level = 1;
    lines[3].kind = LineKind::Quote;
    lines[4].kind = LineKind::Bullet;
    let saved = write(&original, &lines).unwrap();
    let again = read(&saved).unwrap().lines;
    let kinds: Vec<LineKind> = again.iter().map(|line| line.kind).collect();
    assert_eq!(kinds, lines.iter().map(|line| line.kind).collect::<Vec<_>>());
    assert_eq!((again[0].align, again[1].align), (Align::Center, Align::Start));
    assert_eq!(numbers_of(&again), ["", "1.", "a.", "", ""]);
    assert!(part(&saved, "word/styles.xml").contains(r#"<w:name w:val="heading 1"/>"#));
    assert!(part(&saved, "[Content_Types].xml").contains("/word/numbering.xml"));
    // And back again. The lists stay in the file, but no line is in them.
    let plain = |line: &Line| Line { origin: line.origin, ..Line::from(&*line.text) };
    let saved = write(&saved, &again.iter().map(plain).collect::<Vec<_>>()).unwrap();
    assert!(read(&saved).unwrap().lines.iter().all(|line| line.kind == LineKind::Plain));
}

#[test]
fn a_new_line_of_a_list_is_in_it() {
    let original = file(&[p("one"), p("two")].concat());
    let numbered = |text: &str| Line { kind: LineKind::Numbered, ..Line::from(text) };
    let saved = write(&original, &[numbered("a"), numbered("b")]).unwrap();
    let mut lines = read(&saved).unwrap().lines;
    lines.insert(1, numbered("between"));
    lines.push(Line { list: InList { level: 1, ..InList::default() }, ..numbered("below") });
    let again = read(&write(&saved, &lines).unwrap()).unwrap().lines;
    assert_eq!(numbers_of(&again), ["1.", "2.", "3.", "a."]);
    assert!(again.iter().all(|line| line.list.id == again[0].list.id));
}

#[test]
fn rows_are_lines_with_cells() {
    let text = [&p("a"), &*table(&[&row(&["1", "2"]), &row(&["3", "4"])]), &p("b")].concat();
    let original = file(&text);
    let lines = read(&original).unwrap().lines;
    assert_eq!(lines.iter().map(|it| it.kind).filter(|it| *it == LineKind::Row).count(), 2);
    assert_eq!(lines[1].text, format!("1{CELL}2"));
    let new = after(&text, |lines| lines[2].text = format!("3{CELL}5")).unwrap();
    assert_eq!(new, text.replace("4", "5"));
    let new = after(&text, |lines| {
        lines.insert(2, Line { kind: LineKind::Row, ..Line::from(&*format!("x{CELL}y")) });
    });
    assert_eq!(
        new.unwrap(),
        [
            &p("a"),
            &*table(&[
                &row(&["1", "2"]),
                &row(&["x", "y"]).replace("<w:tcPr/>", ""),
                &row(&["3", "4"])
            ]),
            &p("b")
        ]
        .concat()
    );
    let gone = after(&text, |lines| drop(lines.drain(1..3))).unwrap();
    assert_eq!(gone, [p("a"), p("b")].concat());
    let cells = after(&text, |lines| lines[1].text = "1".into());
    assert!(matches!(cells, Err(OsError::File(reason)) if reason.contains("cells")));
}

#[test]
fn a_paragraph_between_rows_makes_two_tables() {
    let text = table(&[&row(&["1"]), &row(&["2"])]);
    let new = after(&text, |lines| lines.insert(1, "x".into())).unwrap();
    assert_eq!(new, [table(&[&row(&["1"])]), p("x"), table(&[&row(&["2"])])].concat());
}

#[test]
fn a_new_table_has_lines_around_its_cells() {
    let cells = |text: &str| Line {
        kind: LineKind::Row,
        ..Line::from(&*text.replace('|', &CELL.to_string()))
    };
    let new = after(&p("a"), |lines| lines.extend([cells("1|2"), cells("3|4")])).unwrap();
    assert_eq!((new.matches("<w:tbl>").count(), new.matches("<w:tr>").count()), (1, 2));
    assert!(new.contains("<w:insideH"));
}

#[test]
fn a_cell_can_have_several_paragraphs() {
    let text = table(&[&row(&["a", "b"])]);
    let new = after(&text, |lines| lines[0].text = format!("a\u{2029}new{CELL}b")).unwrap();
    assert_eq!(new, text.replace(&p("a"), &(p("a") + &p("new"))));
}

#[test]
fn a_picture_can_move_but_not_come_from_elsewhere() {
    let picture = r#"<w:r><w:drawing><pic:pic>x</pic:pic></w:drawing></w:r>"#;
    let text = [&format!("<w:p>{picture}</w:p>"), &*p("b")].concat();
    let new = after(&text, |lines| {
        let letter = std::mem::take(&mut lines[0].text);
        lines[1].text.push_str(&letter);
    });
    let b = p("b").replace("</w:p>", &format!("{picture}</w:p>"));
    assert_eq!(new.unwrap(), ["<w:p></w:p>", &b].concat());
    let stranger = after(&text, |lines| lines[1].text.push(Object::Picture.letter(7).unwrap()));
    assert!(stranger.is_err());
}

#[test]
fn half_of_a_field_goes_to_the_neighbor() {
    let sign = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    let with = |sign: &str, text: &str| p(text).replace("<w:p>", &format!("<w:p>{sign}"));
    let text =
        [with(&sign("begin"), "first"), p("middle"), with(&sign("end"), "last"), p("b")].concat();
    let new = after(&text, |lines| drop(lines.remove(2))).unwrap();
    assert_eq!(new.matches("fldChar ").count(), 2);
    let new = after(&text, |lines| drop(lines.drain(..3))).unwrap();
    assert_eq!(new, p("b"));
}

#[test]
fn a_section_stays_or_goes_as_a_whole() {
    let header = r#"<w:headerReference w:type="default" r:id="rId9"/>"#;
    let ends = format!(r#"<w:p><w:pPr><w:sectPr>{header}</w:sectPr></w:pPr></w:p>"#);
    let text = [&p("a"), &*ends, &p("b"), SECTION].concat();
    let new = after(&text, |lines| drop(lines.remove(1))).unwrap();
    assert!(
        new.starts_with(&format!("<w:p><w:pPr><w:sectPr>{header}</w:sectPr></w:pPr>")),
        "{new}"
    );
    let new = after(&text, |lines| drop(lines.drain(..2))).unwrap();
    assert_eq!(new, [&p("b"), &*SECTION.replace("<w:pgSz", &format!("{header}<w:pgSz"))].concat());
}

#[test]
fn a_new_file_begins_empty() {
    assert_eq!(texts(&[]), [""]);
    let title = Line { kind: LineKind::Heading(1), ..Line::from("Title") };
    let bold = Mark { from: 0, to: 4, look: MarkLook::Bold };
    let text = Line { marks: vec![bold], ..Line::from("Bold & <new>") };
    let saved = write(&[], &[title.clone(), text.clone()]).unwrap();
    let lines = read(&saved).unwrap().lines;
    assert_eq!(
        (lines[0].kind, &lines[1].text, &lines[1].marks),
        (title.kind, &text.text, &text.marks)
    );
}

#[test]
fn some_files_can_only_be_read() {
    let protected =
        r#"<w:settings><w:documentProtection w:edit="readOnly" w:enforcement="1"/></w:settings>"#;
    let original = file(&p("a"));
    let list = part(&original, "word/_rels/document.xml.rels");
    let relation =
        r#"<Relationship Id="rId5" Type="x/settings" Target="settings.xml"/></Relationships>"#;
    let original = with_part(
        &original,
        "word/_rels/document.xml.rels",
        &list.replace("</Relationships>", relation),
    );
    let original = with_part(&original, "word/settings.xml", protected);
    assert!(read(&original).unwrap().read_only.is_some());
    assert!(write(&original, &["b".into()]).is_err());
    for broken in [&b"PK"[..], b"text", b"\xd0\xcf\x11\xe0"] {
        assert!(read(broken).is_err());
    }
}

#[test]
fn a_picture_is_found_by_its_letter() {
    let drawn = |id: &str| {
        format!(
            r#"<w:r><w:drawing><wp:inline><wp:extent cx="95250" cy="190500"/><pic:pic ><a:blip r:embed="{id}"/></pic:pic></wp:inline></w:drawing></w:r>"#
        )
    };
    let of = |id| format!("<w:p>{}</w:p>", drawn(id));
    let bytes = file(&[of("missing"), p("a"), of("rId77"), of("rId77")].concat());
    let names = "word/_rels/document.xml.rels";
    let relation = r#"<Relationship Id="rId77" Type="http://x/image" Target="media/one.png"/></Relationships>"#;
    let relations = part(&bytes, names).replace("</Relationships>", relation);
    let bytes = with_part(&with_part(&bytes, names, &relations), "word/media/one.png", "pixels");
    let found = pictures(&bytes).unwrap();
    let letters: Vec<String> = found.iter().map(|it| it.letter.to_string()).collect();
    assert_eq!(letters, texts(&bytes)[2..]);
    assert_eq!((found[0].w, found[0].h, found[0].file.as_slice()), (10, 20, &b"pixels"[..]));
    assert_eq!(pictures(&[]).unwrap(), []);
}
