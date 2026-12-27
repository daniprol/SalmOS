//! Gives a paragraph other letters and other looks. Letters that stay keep everything that they have, and new ones
//! look like those beside them.

use std::collections::HashMap;
use std::ops::Range;

use os_core::document::cells::PARAGRAPH;
use os_core::document::objects::Object;
use os_core::{Line, LineKind, MarkLook};

use crate::Refused;
use crate::differing::changes;
use crate::paragraph::{Item, Letter, Paragraph, Run};
use crate::props::{OF_LETTERS, Props};
use crate::styles::{LOOKS, Looks, MONO_FONT, Styles, with_prefix};
use crate::tidying::{place_in, tidy};

/// What another paragraph can take from the rest of the document.
pub struct Around<'a> {
    pub styles: &'a Styles,
    pub prefix: &'a str,
    /// Pictures and the like by their letter, each with its run.
    pub objects: &'a HashMap<char, (Letter, Option<Run>)>,
    /// How letters look in a paragraph that has none yet.
    pub sample: Option<Run>,
}

impl Paragraph {
    /// `line` says what its letters are now and how they look. Its properties are right already.
    pub fn change(&mut self, line: &Line, kind: LineKind, around: &Around) -> Result<(), Refused> {
        for run in &mut self.runs {
            run.looks = around.styles.looks(&run.props, &self.props, kind);
        }
        let old: Vec<char> = self.letters().map(|letter| letter.letter).collect();
        let new: Vec<char> = line.text.chars().filter(|letter| can_be_written(*letter)).collect();
        self.change_letters(&changes(&old, &new), &new, kind, around)?;
        let looks = looks_of(line).into_iter().filter(|(letter, _)| can_be_written(*letter));
        self.change_looks(&looks.map(|(_, looks)| looks).collect::<Vec<_>>(), kind, around);
        Ok(())
    }

    fn change_letters(
        &mut self,
        changes: &[(Range<usize>, Range<usize>)],
        new: &[char],
        kind: LineKind,
        around: &Around,
    ) -> Result<(), Refused> {
        let items = std::mem::take(&mut self.items);
        let places: Vec<usize> =
            (0..items.len()).filter(|at| items[*at].letter().is_some()).collect();
        let mut at = 0;
        for (gone, come) in changes {
            // Everything between the last letter that stays before the change, and the first one after it.
            let start = gone.start.checked_sub(1).map_or(0, |last| places[last] + 1);
            let end = places.get(gone.end).copied().unwrap_or(items.len());
            self.items.extend_from_slice(&items[at..start]);
            let region = &items[start..end];
            at = end;
            let (place, is_outside) = match region.iter().position(|item| item.letter().is_some()) {
                Some(place) => (place, false),
                None => place_in(region, start == 0),
            };
            let run = self.run_for(&items, start, region, is_outside, kind, around);
            let letters = self.new_letters(&new[come.clone()], run, around)?;
            let hidden = |items: &[Item]| -> Vec<Item> {
                items.iter().filter(|item| item.letter().is_none()).cloned().collect()
            };
            if gone.is_empty() {
                self.items.extend_from_slice(&region[..place]);
                self.add_outside_of_tracked(letters, &items);
                self.items.extend_from_slice(&region[place..]);
            } else {
                let mut left = hidden(&region[..place]);
                left.extend(letters);
                left.extend(hidden(&region[place..]));
                self.items.extend(tidy(left));
            }
        }
        self.items.extend_from_slice(&items[at..]);
        Ok(())
    }

    /// The run for new letters: that of the first one that they replace, or else that of the closest one.
    fn run_for(
        &mut self,
        items: &[Item],
        start: usize,
        region: &[Item],
        is_outside: bool,
        kind: LineKind,
        around: &Around,
    ) -> usize {
        // A letter like the number of a note is small and high, and the next one is not.
        let usual = |item: &Item| {
            item.letter().filter(|it| Object::of(it.letter).is_none()).and_then(|it| it.run)
        };
        let run = region
            .iter()
            .find_map(usual)
            .or_else(|| items[..start].iter().rev().find_map(usual))
            .or_else(|| items[start..].iter().find_map(usual));
        match run {
            Some(run) if !is_outside => run,
            Some(run) => {
                // Behind a link, a text is no link.
                let mut run = self.runs[run].clone();
                run.props.remove(&["rStyle", "color", "u"]);
                self.add_run(run, kind, around)
            }
            None => {
                let empty = || Run {
                    open: format!("<{}r>", around.prefix),
                    props: Props::new(OF_LETTERS),
                    looks: Looks::default(),
                };
                self.add_run(around.sample.clone().unwrap_or_else(empty), kind, around)
            }
        }
    }

    fn add_run(&mut self, mut run: Run, kind: LineKind, around: &Around) -> usize {
        run.looks = around.styles.looks(&run.props, &self.props, kind);
        self.runs.push(run);
        self.runs.len() - 1
    }

    fn new_letters(
        &mut self,
        new: &[char],
        run: usize,
        around: &Around,
    ) -> Result<Vec<Item>, Refused> {
        let mut letters = Vec::new();
        for letter in new {
            if Object::of(*letter).is_none() {
                letters.push(Item::Letter(Letter { letter: *letter, run: Some(run), raw: None }));
                continue;
            }
            let (object, of) = around.objects.get(letter).ok_or(Refused::Stranger)?;
            // A whole table can't be in a paragraph.
            if Object::of(*letter) == Some(Object::Table) {
                return Err(Refused::Stranger);
            }
            let run = of.clone().map(|run| {
                self.runs.push(run);
                self.runs.len() - 1
            });
            letters.push(Item::Letter(Letter { run, ..object.clone() }));
        }
        Ok(letters)
    }

    /// What somebody types into the change of another person is not theirs. `items` has the end of that change.
    fn add_outside_of_tracked(&mut self, letters: Vec<Item>, items: &[Item]) {
        let mut open: Vec<&Item> = Vec::new();
        for item in &self.items {
            match item {
                Item::Open { .. } => open.push(item),
                Item::Close { .. } => {
                    open.pop();
                }
                _ => {}
            }
        }
        let Some(Item::Open { raw, number, is_tracked: true }) = open.pop().cloned() else {
            self.items.extend(letters);
            return;
        };
        let ends = |item: &&Item| matches!(item, Item::Close { number: it, .. } if *it == number);
        self.items.extend(items.iter().find(ends).cloned());
        self.items.extend(letters);
        self.items.push(Item::Open { raw, number, is_tracked: true });
    }

    fn change_looks(&mut self, wanted: &[Looks], kind: LineKind, around: &Around) {
        let mut changed: HashMap<(usize, Looks), usize> = HashMap::new();
        let mut at = 0;
        for index in 0..self.items.len() {
            let Item::Letter(letter) = &self.items[index] else { continue };
            let wanted = wanted.get(at).copied().unwrap_or_default();
            at += 1;
            let Some(run) = letter.run.filter(|_| Object::of(letter.letter).is_none()) else {
                continue;
            };
            if self.runs[run].looks == wanted {
                continue;
            }
            let run = *changed.entry((run, wanted)).or_insert_with(|| {
                let old = &self.runs[run];
                let props = with_looks(&old.props, wanted, &self.props, kind, around);
                self.runs.push(Run { open: old.open.clone(), props, looks: wanted });
                self.runs.len() - 1
            });
            if let Item::Letter(letter) = &mut self.items[index] {
                letter.run = Some(run);
            }
        }
    }
}

/// XML has no way to write some letters.
pub fn can_be_written(letter: char) -> bool {
    letter == '\t' || !letter.is_control() && !matches!(letter, PARAGRAPH | '\u{fffe}' | '\u{ffff}')
}

/// The letters of a line and their looks.
pub fn looks_of(line: &Line) -> Vec<(char, Looks)> {
    let mut looks: Vec<_> = line.text.chars().map(|letter| (letter, Looks::default())).collect();
    for mark in &line.marks {
        let Some(at) = LOOKS.iter().position(|look| *look == mark.look) else { continue };
        let end = mark.to.min(looks.len());
        looks[mark.from.min(end)..end].iter_mut().for_each(|(_, looks)| looks[at] = true);
    }
    looks
}

/// Properties that make letters look like this, with as few words as possible.
fn with_looks(
    old: &Props,
    wanted: Looks,
    paragraph: &Props,
    kind: LineKind,
    around: &Around,
) -> Props {
    let mut props = old.clone();
    let has =
        |props: &Props, at: usize| around.styles.looks(props, paragraph, kind)[at] == wanted[at];
    for (at, look) in LOOKS.iter().enumerate() {
        if has(&props, at) {
            continue;
        }
        let names: &[&str] = match look {
            MarkLook::Bold => &["b", "bCs"],
            MarkLook::Italic => &["i", "iCs"],
            MarkLook::Underlined => &["u"],
            MarkLook::Struck => &["strike", "dstrike"],
            _ => &["rFonts"],
        };
        props.remove(names);
        if has(&props, at) {
            continue;
        }
        if *look == MarkLook::Code && !wanted[at] {
            props.remove(&["rStyle"]);
            if has(&props, at) {
                continue;
            }
        }
        for name in names.iter().filter(|name| **name != "dstrike") {
            let element = match (look, wanted[at]) {
                (MarkLook::Underlined, true) => r#"<w:u w:val="single"/>"#.into(),
                (MarkLook::Underlined, false) => r#"<w:u w:val="none"/>"#.into(),
                (MarkLook::Code, is_on) => {
                    let font = if is_on { MONO_FONT } else { "Calibri" };
                    format!(r#"<w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:cs="{font}"/>"#)
                }
                (_, true) => format!("<w:{name}/>"),
                (_, false) => format!(r#"<w:{name} w:val="0"/>"#),
            };
            props.set(name, Some(with_prefix(&element, around.prefix)));
        }
    }
    props
}

#[cfg(test)]
mod tests {
    use os_core::Mark;

    use super::*;
    use crate::reading::Reader;

    /// Writes `line` into a paragraph.
    fn changed(xml: &str, line: &Line) -> String {
        let styles = Styles::default();
        let mut paragraph = Reader::new(&styles).read(xml, |_| LineKind::Plain).unwrap();
        let objects = HashMap::new();
        let around = Around { styles: &styles, prefix: "w:", objects: &objects, sample: None };
        paragraph.change(line, LineKind::Plain, &around).unwrap();
        paragraph.to_xml("w:")
    }

    fn run(props: &str, text: &str) -> String {
        let props =
            if props.is_empty() { String::new() } else { format!("<w:rPr>{props}</w:rPr>") };
        format!(r#"<w:r>{props}<w:t xml:space="preserve">{text}</w:t></w:r>"#)
    }

    fn paragraph(inner: &[&str]) -> String {
        format!("<w:p>{}</w:p>", inner.concat())
    }

    #[test]
    fn new_letters_look_like_those_that_they_replace() {
        let (red, big) = (r#"<w:color w:val="FF0000"/>"#, r#"<w:sz w:val="40"/>"#);
        let old = paragraph(&[&run(red, "one "), &run(big, "two "), &run("", "three")]);
        let new = paragraph(&[&run(red, "one "), &run(big, "2 "), &run("", "three!")]);
        assert_eq!(changed(&old, &"one 2 three!".into()), new);
        let new = paragraph(&[&run(red, "one more "), &run(big, "two "), &run("", "three")]);
        assert_eq!(changed(&old, &"one more two three".into()), new);
    }

    #[test]
    fn looks_change_only_what_they_are_about() {
        let red = r#"<w:color w:val="FF0000"/>"#;
        let bold = Mark { from: 2, to: 5, look: MarkLook::Bold };
        let line = Line { marks: vec![bold], ..Line::from("a red one") };
        let made = changed(&paragraph(&[&run(red, "a red one")]), &line);
        let of_bold = format!("<w:b/><w:bCs/>{red}");
        assert_eq!(made, paragraph(&[&run(red, "a "), &run(&of_bold, "red"), &run(red, " one")]));
        assert_eq!(changed(&made, &"a red one".into()), paragraph(&[&run(red, "a red one")]));
    }

    #[test]
    fn hidden_things_stay_and_go_with_their_text() {
        let (start, end) = (r#"<w:bookmarkStart w:id="1"/>"#, r#"<w:bookmarkEnd w:id="1"/>"#);
        let link =
            |text: &str| format!(r#"<w:hyperlink r:id="r1">{}</w:hyperlink>"#, run("", text));
        let old = paragraph(&[start, &run("", "see "), &link("this"), end, &run("", " now")]);
        assert_eq!(
            changed(&old, &"see now".into()),
            paragraph(&[start, &run("", "see "), end, &run("", "now")]),
        );
        let new = paragraph(&[start, &run("", "see "), &link("that"), end, &run("", " now")]);
        assert_eq!(changed(&old, &"see that now".into()), new);
        let old = paragraph(&[&run("", "see "), &link("this"), end]);
        let new = paragraph(&[&run("", "see "), &link("this"), &run("", " page"), end]);
        assert_eq!(changed(&old, &"see this page".into()), new);
        assert_eq!(changed(&old, &"".into()), paragraph(&[end]));
    }

    #[test]
    fn nobody_writes_in_the_name_of_somebody_else() {
        let ins =
            |text: &str| format!(r#"<w:ins w:id="7" w:author="Ana">{}</w:ins>"#, run("", text));
        let old = paragraph(&[&ins("ab")]);
        assert_eq!(changed(&old, &"axb".into()), paragraph(&[&ins("a"), &run("", "x"), &ins("b")]));
        assert_eq!(changed(&old, &"abx".into()), paragraph(&[&ins("ab"), &run("", "x")]));
    }

    #[test]
    fn a_field_goes_when_its_result_goes() {
        let sign = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
        let code = "<w:r><w:instrText>PAGE</w:instrText></w:r>";
        let (begin, middle, end) = (sign("begin"), sign("separate"), sign("end"));
        let old = paragraph(&[&run("", "page "), &begin, code, &middle, &run("", "7"), &end]);
        assert_eq!(changed(&old, &"page ".into()), paragraph(&[&run("", "page ")]));
        assert_eq!(
            changed(&old, &"page 7.".into()),
            old.replace("</w:p>", &(run("", ".") + "</w:p>"))
        );
    }
}
