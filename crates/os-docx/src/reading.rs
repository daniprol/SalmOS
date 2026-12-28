//! Reads paragraphs from the XML of a file.

use std::collections::HashMap;

use os_core::LineKind;
use os_core::document::cells::{BREAK, PARAGRAPH};
use os_core::document::objects::Object;
use os_office::xml::{self, Element, Kind, Pieces, Tag};
use os_office::{Unreadable, broken};

use crate::flow::offset;
use crate::paragraph::{Item, Letter, Paragraph, Role, Run};
use crate::props::{OF_LETTERS, OF_PARAGRAPH, Props, attribute_of, child};
use crate::styles::Styles;

const MOST_DEEP: usize = 60;

/// Reads paragraphs, and gives each picture and everything like it a letter.
pub struct Reader<'s> {
    pub styles: &'s Styles,
    /// How many of each kind there were so far.
    counts: HashMap<Object, usize>,
    /// Things around letters so far.
    around: usize,
}

impl<'s> Reader<'s> {
    pub fn new(styles: &'s Styles) -> Self {
        Reader { styles, counts: HashMap::new(), around: 0 }
    }

    /// `kind` gets the properties and says what the paragraph is, because the looks of its letters depend on it.
    pub fn read(
        &mut self,
        raw: &str,
        kind: impl Fn(&Props) -> LineKind,
    ) -> Result<Paragraph, Unreadable> {
        let mut pieces = Pieces::new(raw);
        let piece = pieces.read()?.ok_or_else(|| broken("a paragraph is missing"))?;
        let element = pieces.element(&piece)?;
        let props = child(element.inner, "pPr")?.map_or("", |props| props.inner);
        let props = Props::read(OF_PARAGRAPH, props)?;
        let kind = kind(&props);
        let mut paragraph =
            Paragraph { open: opened(&element.tag), props, items: Vec::new(), runs: Vec::new() };
        self.add(element.inner, &mut paragraph, kind, 0)?;
        Ok(paragraph)
    }

    /// A whole table in a cell is one letter in a line of its own.
    pub fn table(&mut self, raw: &str) -> Letter {
        self.object(Object::Table, raw, None)
    }

    fn object(&mut self, kind: Object, raw: &str, run: Option<usize>) -> Letter {
        let count = self.counts.entry(kind).or_default();
        // Those that are too many all get the same letter, which nobody can put anywhere else.
        let letter = kind.letter(*count).unwrap_or('\u{fffc}');
        *count += 1;
        Letter { letter, run, raw: Some(raw.into()) }
    }

    fn add(
        &mut self,
        inner: &str,
        paragraph: &mut Paragraph,
        kind: LineKind,
        deep: usize,
    ) -> Result<(), Unreadable> {
        if deep > MOST_DEEP {
            return Err(broken("too much is in one another"));
        }
        let mut pieces = Pieces::new(inner);
        while let Some(piece) = pieces.read()? {
            if !matches!(piece.kind, Kind::Open(_) | Kind::Empty(_)) {
                continue;
            }
            let element = pieces.element(&piece)?;
            // An `m:r` in an equation is something else, but that is never looked at.
            let name = xml::local(&element.tag.name);
            let hidden = |role| Item::Hidden { raw: element.raw.into(), run: None, role };
            match name {
                "pPr" => {}
                "r" => self.add_run(&element, paragraph, kind)?,
                "hyperlink" | "ins" | "moveTo" | "smartTag" | "sdt" | "fldSimple" | "customXml"
                | "dir" | "bdo" => {
                    let content = match name {
                        "sdt" => {
                            child(element.inner, "sdtContent")?.map_or("", |content| content.inner)
                        }
                        // What the tag says about itself goes away with it.
                        "smartTag" | "customXml" | "fldSimple" => {
                            let own = match name {
                                "smartTag" => "smartTagPr",
                                "customXml" => "customXmlPr",
                                _ => "fldData",
                            };
                            child(element.inner, own)?.map_or(element.inner, |own| {
                                &element.inner[offset(element.inner, own.raw) + own.raw.len()..]
                            })
                        }
                        _ => element.inner,
                    };
                    if content.is_empty() {
                        paragraph.items.push(hidden(Role::Other));
                        continue;
                    }
                    self.around += 1;
                    let number = self.around;
                    let start = offset(element.raw, content);
                    let (open, close) =
                        (&element.raw[..start], &element.raw[start + content.len()..]);
                    let is_tracked = matches!(name, "ins" | "moveTo");
                    paragraph.items.push(Item::Open { raw: open.into(), number, is_tracked });
                    self.add(content, paragraph, kind, deep + 1)?;
                    paragraph.items.push(Item::Close { raw: close.into(), number });
                }
                "oMath" | "oMathPara" => {
                    let letter = self.object(Object::Equation, element.raw, None);
                    paragraph.items.push(Item::Letter(letter));
                }
                "AlternateContent" => {
                    let letter = self.object(picture_or_other(element.raw), element.raw, None);
                    paragraph.items.push(Item::Letter(letter));
                }
                "proofErr" => paragraph.items.push(hidden(Role::Forgettable)),
                _ => {
                    let id = attribute_of(&element.tag, "id").unwrap_or_default();
                    let role = match (name.strip_suffix("Start"), name.strip_suffix("End")) {
                        (Some(what), _) => Role::Start(format!("{what} {id}")),
                        (_, Some(what)) => Role::End(format!("{what} {id}")),
                        _ => Role::Other,
                    };
                    paragraph.items.push(hidden(role));
                }
            }
        }
        Ok(())
    }

    fn add_run(
        &mut self,
        element: &Element,
        paragraph: &mut Paragraph,
        kind: LineKind,
    ) -> Result<(), Unreadable> {
        let props = child(element.inner, "rPr")?.map_or("", |props| props.inner);
        let props = Props::read(OF_LETTERS, props)?;
        let looks = self.styles.looks(&props, &paragraph.props, kind);
        let is_hidden = self.styles.is_hidden(&props, &paragraph.props);
        let run = Some(paragraph.runs.len());
        paragraph.runs.push(Run { open: opened(&element.tag), props, looks });
        let mut pieces = Pieces::new(element.inner);
        while let Some(piece) = pieces.read()? {
            if !matches!(piece.kind, Kind::Open(_) | Kind::Empty(_)) {
                continue;
            }
            let part = pieces.element(&piece)?;
            let hidden = |role| Item::Hidden { raw: part.raw.into(), run, role };
            let as_letter =
                |letter| Item::Letter(Letter { letter, run, raw: Some(part.raw.into()) });
            let name = xml::local(&part.tag.name);
            let item = match name {
                "rPr" => continue,
                "t" if is_hidden => hidden(Role::Text),
                "t" => {
                    paragraph.items.extend(letters_in(&part, run)?);
                    continue;
                }
                "tab" | "ptab" => as_letter('\t'),
                "cr" => as_letter(BREAK),
                "br" => match attribute_of(&part.tag, "type") {
                    None | Some("textWrapping") => as_letter(BREAK),
                    Some(_) => Item::Letter(self.object(Object::PageBreak, part.raw, run)),
                },
                "noBreakHyphen" => as_letter('\u{2011}'),
                "softHyphen" => as_letter('\u{ad}'),
                "footnoteReference" | "endnoteReference" => {
                    Item::Letter(self.object(Object::Note, part.raw, run))
                }
                "drawing" | "pict" | "AlternateContent" | "object" => {
                    Item::Letter(self.object(picture_or_other(part.raw), part.raw, run))
                }
                "sym" | "pgNum" | "ruby" => Item::Letter(self.object(Object::Other, part.raw, run)),
                "lastRenderedPageBreak" => hidden(Role::Forgettable),
                "fldChar" => match attribute_of(&part.tag, "fldCharType") {
                    Some("begin") => hidden(Role::FieldStart),
                    Some("end") => hidden(Role::FieldEnd),
                    _ => hidden(Role::Other),
                },
                "commentReference" => {
                    let id = attribute_of(&part.tag, "id").unwrap_or_default();
                    hidden(Role::End(format!("commentRange {id}")))
                }
                _ => hidden(Role::Other),
            };
            paragraph.items.push(item);
        }
        Ok(())
    }
}

/// The start tag alone, also when the element had nothing in it.
fn opened(tag: &Tag) -> String {
    let mut open = String::new();
    Tag { is_empty: false, ..tag.clone() }.write(&mut open);
    open
}

fn picture_or_other(raw: &str) -> Object {
    let is_picture = raw.contains(":pic ") || raw.contains(":pic>") || raw.contains(":imagedata");
    // A box with text can have a picture too, but its text is more.
    match is_picture && !raw.contains("txbxContent") {
        true => Object::Picture,
        false => Object::Other,
    }
}

/// The letters of a `t`. Those that mean something here are written as they were.
fn letters_in(part: &Element, run: Option<usize>) -> Result<Vec<Item>, Unreadable> {
    let text = xml::text(part.inner)?.replace('\n', " ");
    let keeps_spaces = part.tag.get("xml:space") == Some("preserve");
    let text = if keeps_spaces { &*text } else { text.trim_matches([' ', '\t']) };
    let name = &part.tag.name;
    let item = |letter: char| {
        let is_special = letter.is_control()
            || matches!(letter, BREAK | PARAGRAPH)
            || Object::of(letter).is_some();
        let raw = is_special.then(|| format!(r#"<{name} xml:space="preserve">{letter}</{name}>"#));
        let letter = if letter == '\t' || !is_special { letter } else { '\u{fffd}' };
        Item::Letter(Letter { letter, run, raw })
    };
    Ok(text.chars().map(item).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(xml: &str) -> Paragraph {
        let styles = Styles::default();
        Reader::new(&styles).read(xml, |_| LineKind::Plain).unwrap()
    }

    fn text(paragraph: &Paragraph) -> String {
        paragraph.letters().map(|letter| letter.letter).collect()
    }

    #[test]
    fn a_paragraph_is_its_letters_and_says_the_same_again() {
        let xml = concat!(
            r#"<w:p w:rsidR="1"><w:pPr><w:jc w:val="center"/></w:pPr><w:bookmarkStart w:id="1"/><w:r><w:rPr><w:b/>"#,
            r#"</w:rPr><w:t xml:space="preserve">a &amp; </w:t><w:tab/></w:r><w:hyperlink r:id="r1"><w:r>"#,
            r#"<w:t xml:space="preserve">link</w:t></w:r></w:hyperlink><w:bookmarkEnd w:id="1"/><w:r><w:br/>"#,
            r#"<w:drawing><pic:pic /></w:drawing><w:fldChar w:fldCharType="begin"/></w:r></w:p>"#,
        );
        let paragraph = read(xml);
        assert_eq!(
            text(&paragraph),
            format!("a & \tlink{BREAK}{}", Object::Picture.letter(0).unwrap())
        );
        assert_eq!(paragraph.to_xml("w:"), xml);
        let first = paragraph.letters().next().unwrap();
        assert!(paragraph.looks_of(first)[0]);
    }

    #[test]
    fn deleted_and_hidden_text_does_not_show_but_stays() {
        let xml = concat!(
            r#"<w:p><w:del w:id="3"><w:r><w:delText>old</w:delText></w:r></w:del><w:ins w:id="4"><w:r>"#,
            r#"<w:t xml:space="preserve">new</w:t></w:r></w:ins><w:r><w:rPr><w:vanish/></w:rPr><w:t>no</w:t></w:r></w:p>"#,
        );
        let paragraph = read(xml);
        assert_eq!((text(&paragraph).as_str(), paragraph.to_xml("w:").as_str()), ("new", xml));
    }

    #[test]
    fn spaces_count_only_where_the_file_says_so() {
        assert_eq!(text(&read("<w:p><w:r><w:t> a\n b </w:t></w:r></w:p>")), "a  b");
        let odd = read("<w:p><w:r><w:t>a\u{2028}\u{f0000}</w:t></w:r></w:p>");
        assert_eq!(text(&odd), "a\u{fffd}\u{fffd}");
        assert!(odd.to_xml("w:").contains("\u{2028}"));
    }
}
