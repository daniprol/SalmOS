//! Makes one paragraph as a line says: its style, its list, its side of the page, and its letters.

use std::collections::HashMap;

use os_core::{Align, Line, LineKind};

use crate::Refused;
use crate::changing::Around;
use crate::numbering::Numbering;
use crate::paragraph::{Item, Letter, Paragraph, Run};
use crate::props::{OF_LETTERS, OF_PARAGRAPH, Props};
use crate::reading::Reader;
use crate::styles::{Styles, with_prefix};
use crate::word::About;

pub struct Maker {
    pub styles: Styles,
    pub numbering: Numbering,
    pub prefix: String,
    pub objects: HashMap<char, (Letter, Option<Run>)>,
}

/// How a new paragraph looks: like one that is close to it.
#[derive(Debug, Clone, Default)]
pub struct Sample {
    pub props: Option<Props>,
    pub run: Option<Run>,
}

impl Maker {
    pub fn about(&self, props: &Props) -> About {
        crate::word::about(&self.styles, &self.numbering, props)
    }

    /// A paragraph as the file has it. `text` is its line as it was read, with the right letters for its pictures.
    pub fn read(&self, raw: &str, text: &str) -> Result<Paragraph, Refused> {
        let mut reader = Reader::new(&self.styles);
        let mut paragraph = reader.read(raw, |props| self.about(props).kind)?;
        let letters = paragraph.items.iter_mut().filter_map(|item| match item {
            Item::Letter(letter) => Some(letter),
            _ => None,
        });
        letters.zip(text.chars()).for_each(|(it, letter)| it.letter = letter);
        Ok(paragraph)
    }

    /// The paragraph with everything that the line says about it.
    pub fn change(
        &mut self,
        mut paragraph: Paragraph,
        line: &Line,
        run: Option<Run>,
    ) -> Result<Paragraph, Refused> {
        let before = self.about(&paragraph.props).kind;
        self.change_props(&mut paragraph.props, line);
        if before != line.kind {
            // A title in the size of a text would be no title.
            paragraph.runs.iter_mut().for_each(|run| run.props.remove(&["sz", "szCs", "color"]));
        }
        let of_mark = paragraph.props.raw("rPr").map(crate::word::inner_of).transpose()?;
        let of_mark = of_mark.map(|inner| Props::read(OF_LETTERS, inner)).transpose()?;
        let of_mark = of_mark.filter(|_| before == line.kind).map(|mut props| {
            props.remove(NOT_FOR_OTHERS);
            Run { open: format!("<{}r>", self.prefix), props, looks: Default::default() }
        });
        let around = Around {
            styles: &self.styles,
            prefix: &self.prefix,
            objects: &self.objects,
            sample: of_mark.or(run),
        };
        paragraph.change(line, line.kind, &around)?;
        paragraph.put_comments(&line.comments, &self.prefix);
        Ok(paragraph)
    }

    pub fn new_paragraph(&mut self, line: &Line, sample: Sample) -> Result<Paragraph, Refused> {
        let mut paragraph = Paragraph::empty(&self.prefix);
        paragraph.props = sample.props.unwrap_or(Props::new(OF_PARAGRAPH));
        self.change(paragraph, line, sample.run)
    }

    fn change_props(&mut self, props: &mut Props, line: &Line) {
        let is_list = |kind| matches!(kind, LineKind::Bullet | LineKind::Numbered);
        let now = self.about(props);
        if now.kind != line.kind {
            props.remove(&["outlineLvl", "numPr"]);
            if is_list(now.kind) || is_list(line.kind) {
                props.remove(&["ind"]);
            }
            let has_style = !matches!(self.styles.kind(props), LineKind::Plain)
                || is_list(self.about(props).kind);
            let style = self.styles.for_kind(line.kind);
            if has_style || style.is_some() {
                let style = style.map(|id| self.element("pStyle", &os_office::xml::escaped(&id)));
                props.set("pStyle", style);
            }
        }
        let now = self.about(props);
        let list = &line.list;
        if is_list(line.kind) {
            let is_right = now.kind == line.kind
                && (list.is_usual() || (now.list.id, now.list.level) == (list.id, list.level));
            if !is_right {
                let (level, id) = (
                    self.element("ilvl", &list.level.to_string()),
                    self.element("numId", &list.id.to_string()),
                );
                let p = &self.prefix;
                props.set("numPr", Some(format!("<{p}numPr>{level}{id}</{p}numPr>")));
            }
        } else if is_list(now.kind) {
            // The list comes from the style.
            let p = &self.prefix;
            props
                .set("numPr", Some(format!("<{p}numPr>{}</{p}numPr>", self.element("numId", "0"))));
        }
        if self.about(props).align != line.align {
            props.remove(&["jc"]);
            if self.about(props).align != line.align {
                let side = match line.align {
                    Align::Start => "left",
                    Align::Center => "center",
                    Align::End => "right",
                    Align::Both => "both",
                };
                props.set("jc", Some(self.element("jc", side)));
            }
        }
    }

    fn element(&self, name: &str, value: &str) -> String {
        with_prefix(&format!(r#"<w:{name} w:val="{value}"/>"#), &self.prefix)
    }

    /// What a new paragraph takes from this one.
    pub fn sample_of(&self, paragraph: &Paragraph) -> Result<Sample, Refused> {
        let mut props = paragraph.props.clone();
        props.remove(&["sectPr", "pageBreakBefore", "framePr", "pPrChange", "cnfStyle"]);
        if let Some(raw) = props.raw("rPr") {
            let mut mark = Props::read(OF_LETTERS, crate::word::inner_of(raw)?)?;
            mark.remove(NOT_FOR_OTHERS);
            let mark = mark.to_xml(&format!("{}rPr", self.prefix));
            props.set("rPr", Some(mark).filter(|mark| !mark.is_empty()));
        }
        let usual = |letter: &Letter| letter.raw.is_none().then_some(letter.run).flatten();
        let run = paragraph.letters().filter_map(usual).last().map(|run| {
            let mut run = paragraph.runs[run].clone();
            run.props.remove(NOT_FOR_OTHERS);
            run
        });
        Ok(Sample { props: Some(props), run })
    }
}

/// What some letters have, and those of the next paragraph don't.
const NOT_FOR_OTHERS: &[&str] = &[
    "ins",
    "del",
    "moveFrom",
    "moveTo",
    "rPrChange",
    "rStyle",
    "vertAlign",
    "highlight",
    "shd",
    "bdr",
    "vanish",
    "b",
    "bCs",
    "i",
    "iCs",
    "u",
    "strike",
    "dstrike",
    "webHidden",
];
