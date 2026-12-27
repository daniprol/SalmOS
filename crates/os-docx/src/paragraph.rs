//! A paragraph as its letters, with everything between them that doesn't show: bookmarks, the codes of fields, the
//! edges of links. Written again, it says the same.

use os_core::document::cells::BREAK;
use os_office::xml::escaped;

use crate::props::{OF_PARAGRAPH, Props};
use crate::styles::Looks;

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Letter(Letter),
    /// It doesn't show, and only goes away with what it is about.
    Hidden {
        raw: String,
        run: Option<usize>,
        role: Role,
    },
    /// The start of something around letters, such as a link, and its end with the same number.
    Open {
        raw: String,
        number: usize,
        is_tracked: bool,
    },
    Close {
        raw: String,
        number: usize,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Letter {
    pub letter: char,
    /// Which of the paragraph's runs it is in. An equation is in none.
    pub run: Option<usize>,
    /// How the file says it, when it is no usual letter.
    pub raw: Option<String>,
}

/// What something hidden belongs to.
#[derive(Debug, Clone, PartialEq)]
pub enum Role {
    /// Such as where a page ended the last time. Word finds it again.
    Forgettable,
    FieldStart,
    FieldEnd,
    /// The edges of a bookmark or a comment, with their name.
    Start(String),
    End(String),
    /// A text that Word hides.
    Text,
    Other,
}

/// Letters with the same properties.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// The start tag, such as `<w:r w:rsidR="00A1">`.
    pub open: String,
    pub props: Props,
    pub looks: Looks,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paragraph {
    /// The start tag.
    pub open: String,
    pub props: Props,
    pub items: Vec<Item>,
    pub runs: Vec<Run>,
}

impl Item {
    pub fn letter(&self) -> Option<&Letter> {
        match self {
            Item::Letter(letter) => Some(letter),
            _ => None,
        }
    }
}

impl Paragraph {
    pub fn empty(prefix: &str) -> Self {
        let open = format!("<{prefix}p>");
        Paragraph { open, props: Props::new(OF_PARAGRAPH), items: Vec::new(), runs: Vec::new() }
    }

    pub fn letters(&self) -> impl Iterator<Item = &Letter> {
        self.items.iter().filter_map(Item::letter)
    }

    pub fn looks_of(&self, letter: &Letter) -> Looks {
        letter.run.map(|run| self.runs[run].looks).unwrap_or_default()
    }

    pub fn to_xml(&self, prefix: &str) -> String {
        let mut xml = self.open.clone();
        xml.push_str(&self.props.to_xml(&format!("{prefix}pPr")));
        let mut writer = Writer { xml, runs: &self.runs, prefix, run: None, text: String::new() };
        for item in &self.items {
            match item {
                Item::Letter(Letter { letter, run, raw: None }) => {
                    writer.go_into(*run, true);
                    match *letter {
                        '\t' => writer.raw(&format!("<{prefix}tab/>")),
                        BREAK => writer.raw(&format!("<{prefix}br/>")),
                        letter => writer.text.push(letter),
                    }
                }
                Item::Letter(Letter { run, raw: Some(raw), .. })
                | Item::Hidden { raw, run, .. } => {
                    writer.go_into(*run, false);
                    writer.raw(raw);
                }
                Item::Open { raw, .. } | Item::Close { raw, .. } => {
                    writer.go_into(None, false);
                    writer.raw(raw);
                }
            }
        }
        writer.go_into(None, false);
        writer.xml + &format!("</{prefix}p>")
    }
}

struct Writer<'p> {
    xml: String,
    runs: &'p [Run],
    prefix: &'p str,
    run: Option<usize>,
    /// Letters that are not in the XML yet.
    text: String,
}

impl Writer<'_> {
    /// `goes_on` when a usual letter comes next.
    fn go_into(&mut self, run: Option<usize>, goes_on: bool) {
        // Letters whose looks came and went are in runs that say the same.
        let is_same = |(a, b): (usize, usize)| {
            let (a, b) = (&self.runs[a], &self.runs[b]);
            a.open == b.open && a.props == b.props
        };
        if run == self.run
            || goes_on && !self.text.is_empty() && run.zip(self.run).is_some_and(is_same)
        {
            return;
        }
        self.flush();
        if self.run.is_some() {
            self.xml.push_str(&format!("</{}r>", self.prefix));
        }
        if let Some(run) = run {
            self.xml.push_str(&self.runs[run].open);
            self.xml.push_str(&self.runs[run].props.to_xml(&format!("{}rPr", self.prefix)));
        }
        self.run = run;
    }

    fn raw(&mut self, raw: &str) {
        self.flush();
        self.xml.push_str(raw);
    }

    fn flush(&mut self) {
        if !self.text.is_empty() {
            let text = std::mem::take(&mut self.text);
            let name = format!("{}t", self.prefix);
            self.xml
                .push_str(&format!(r#"<{name} xml:space="preserve">{}</{name}>"#, escaped(&text)));
        }
    }
}
