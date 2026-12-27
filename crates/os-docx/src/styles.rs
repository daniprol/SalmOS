//! The styles of a file: what a paragraph is, such as a title, and how letters look that say nothing themselves.

use std::collections::HashMap;

use os_core::{Align, LineKind, MarkLook};
use os_office::Unreadable;
use os_office::xml::{escaped, find_all};

use crate::props::{OF_LETTERS, OF_PARAGRAPH, Props, attribute_of, child};

/// A style can be based on another one, but not in a circle.
const MOST_BASES: usize = 20;
/// Letters of equal width.
const MONO_FONTS: &[&str] = &[
    "consolas",
    "courier",
    "courier new",
    "cascadia code",
    "cascadia mono",
    "lucida console",
    "menlo",
    "monaco",
    "liberation mono",
    "dejavu sans mono",
    "source code pro",
    "jetbrains mono",
    "fira code",
    "noto sans mono",
];
/// The font for letters that somebody makes look like code.
pub const MONO_FONT: &str = "Consolas";
/// The looks of letters that a line can have, in the order of [`Looks`].
pub const LOOKS: [MarkLook; 5] =
    [MarkLook::Bold, MarkLook::Italic, MarkLook::Underlined, MarkLook::Struck, MarkLook::Code];

/// Which of [`LOOKS`] some letters have.
pub type Looks = [bool; LOOKS.len()];

#[derive(Debug, Clone, Default)]
struct Style {
    /// In small letters. The id can be in any language, but the name of a style that Word brings is in English.
    name: String,
    based_on: Option<String>,
    is_of_letters: bool,
    is_default: bool,
    looks: [Option<bool>; LOOKS.len()],
    hidden: Option<bool>,
    list: Option<(u32, Option<u8>)>,
    outline: Option<u8>,
    align: Option<Align>,
}

#[derive(Debug, Clone, Default)]
pub struct Styles {
    all: HashMap<String, Style>,
    /// The style of paragraphs that name none.
    default: Option<String>,
    /// New ones, as XML.
    pub added: String,
    prefix: String,
}

impl Styles {
    pub fn read(xml: &str, prefix: &str) -> Result<Self, Unreadable> {
        let mut styles = Styles { prefix: prefix.into(), ..Styles::default() };
        for element in find_all(xml, "style")? {
            let Some(id) = attribute_of(&element.tag, "styleId") else { continue };
            let inner =
                |name: &str| child(element.inner, name).map(|it| it.map_or("", |it| it.inner));
            let val = |name: &str| -> Result<Option<String>, Unreadable> {
                let found = child(element.inner, name)?;
                Ok(found.and_then(|it| attribute_of(&it.tag, "val").map(String::from)))
            };
            let (letters, paragraph) = (
                Props::read(OF_LETTERS, inner("rPr")?)?,
                Props::read(OF_PARAGRAPH, inner("pPr")?)?,
            );
            let kind = attribute_of(&element.tag, "type").unwrap_or("paragraph");
            let is_default =
                matches!(attribute_of(&element.tag, "default"), Some("1" | "true" | "on"));
            let style = Style {
                name: val("name")?.unwrap_or_default().to_lowercase(),
                based_on: val("basedOn")?,
                is_of_letters: kind == "character",
                is_default,
                looks: looks_in(&letters),
                hidden: letters.is_on("vanish"),
                list: list_in(&paragraph),
                outline: paragraph.val("outlineLvl").and_then(|level| level.parse().ok()),
                align: align_in(&paragraph),
            };
            if style.is_default && kind == "paragraph" {
                styles.default = Some(id.into());
            }
            styles.all.insert(id.into(), style);
        }
        Ok(styles)
    }

    /// A style and those that it is based on.
    fn chain(&self, id: Option<&str>) -> impl Iterator<Item = &Style> {
        let first = id.and_then(|id| self.all.get(id));
        std::iter::successors(first, |style| self.all.get(style.based_on.as_ref()?))
            .take(MOST_BASES)
    }

    /// The styles of a paragraph with these properties.
    fn of(&self, props: &Props) -> impl Iterator<Item = &Style> {
        let id =
            props.val("pStyle").filter(|id| self.all.contains_key(id)).or(self.default.clone());
        self.chain(id.as_deref()).collect::<Vec<_>>().into_iter()
    }

    /// What a paragraph is when it is in no list.
    pub fn kind(&self, props: &Props) -> LineKind {
        let named = self.of(props).find_map(|style| kind_of_name(&style.name));
        let outline = || {
            let own = props.val("outlineLvl").and_then(|level| level.parse::<u8>().ok());
            let level = own.or_else(|| self.of(props).find_map(|style| style.outline))?;
            (level < 9).then(|| LineKind::Heading((level + 1).min(6)))
        };
        named.or_else(outline).unwrap_or_default()
    }

    /// The list that a paragraph is in, by its number in the file, and how deep.
    pub fn list(&self, props: &Props) -> Option<(u32, u8)> {
        let own = list_in(props);
        let of_style = self.of(props).find_map(|style| style.list);
        // Only the level can be there, and the list comes from the style.
        let level = props.inner_val("numPr", "ilvl").and_then(|level| level.parse().ok());
        let (id, of_list) = own.or(of_style)?;
        (id != 0).then(|| (id, level.or(of_list).unwrap_or(0)))
    }

    pub fn align(&self, props: &Props) -> Align {
        align_in(props).or_else(|| self.of(props).find_map(|style| style.align)).unwrap_or_default()
    }

    /// How letters look. The style of a title doesn't count, because titles always have their own look here.
    pub fn looks(&self, letters: &Props, paragraph: &Props, kind: LineKind) -> Looks {
        let own = looks_in(letters);
        let style = letters.val("rStyle");
        std::array::from_fn(|at| {
            own[at].unwrap_or_else(|| {
                let of_letters = self.chain(style.as_deref()).find_map(|style| style.looks[at]);
                let of_paragraph = match kind {
                    LineKind::Heading(_) => None,
                    // Its letters have equal width anyway.
                    LineKind::Code if LOOKS[at] == MarkLook::Code => None,
                    _ => self.of(paragraph).find_map(|style| style.looks[at]),
                };
                match (of_letters, of_paragraph) {
                    // What is bold in a bold paragraph is not.
                    (Some(true), Some(true)) if at < 2 => false,
                    (of_letters, of_paragraph) => of_letters.or(of_paragraph).unwrap_or(false),
                }
            })
        })
    }

    /// Whether letters are hidden, which Word shows only on request.
    pub fn is_hidden(&self, letters: &Props, paragraph: &Props) -> bool {
        let style = letters.val("rStyle");
        let of_letters = || self.chain(style.as_deref()).find_map(|style| style.hidden);
        let of_paragraph = || self.of(paragraph).find_map(|style| style.hidden);
        letters.is_on("vanish").or_else(of_letters).or_else(of_paragraph).unwrap_or(false)
    }

    /// The id of the style for a kind of line. The file gets one when it has none.
    pub fn for_kind(&mut self, kind: LineKind) -> Option<String> {
        let name = match kind {
            LineKind::Heading(level) => format!("heading {level}"),
            LineKind::Quote => "quote".into(),
            LineKind::Code => "code".into(),
            LineKind::Bullet | LineKind::Numbered => {
                let is_it = |style: &Style| style.name == "list paragraph";
                return self.find(is_it);
            }
            _ => return None,
        };
        if let Some(id) = self.find(|style| !style.is_of_letters && style.name == name) {
            return Some(id);
        }
        let mut id = name.replace(' ', "");
        id[..1].make_ascii_uppercase();
        while self.all.contains_key(&id) {
            id.push('1');
        }
        let (paragraph, letters) = match kind {
            LineKind::Heading(level) => {
                let size = [32, 26, 24].get(usize::from(level) - 1).unwrap_or(&22);
                let spacing =
                    r#"<w:keepNext/><w:keepLines/><w:spacing w:before="240" w:after="80"/>"#;
                let outline = level.saturating_sub(1);
                (
                    format!(r#"{spacing}<w:outlineLvl w:val="{outline}"/>"#),
                    format!(r#"<w:b/><w:bCs/><w:sz w:val="{size}"/><w:szCs w:val="{size}"/>"#),
                )
            }
            LineKind::Quote => {
                (r#"<w:ind w:left="720" w:right="720"/>"#.into(), "<w:i/><w:iCs/>".into())
            }
            _ => (
                r#"<w:spacing w:after="0"/>"#.into(),
                format!(
                    r#"<w:rFonts w:ascii="{MONO_FONT}" w:hAnsi="{MONO_FONT}" w:cs="{MONO_FONT}"/>"#
                ),
            ),
        };
        let default = self.default.as_deref().map(escaped);
        let based_on =
            default.map(|id| format!(r#"<w:basedOn w:val="{id}"/><w:next w:val="{id}"/>"#));
        let xml = format!(
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/>{}<w:qFormat/><w:pPr>{paragraph}</w:pPr><w:rPr>{letters}</w:rPr></w:style>"#,
            based_on.unwrap_or_default(),
        );
        self.added.push_str(&with_prefix(&xml, &self.prefix));
        let looks = std::array::from_fn(|at| {
            let is_on = match kind {
                LineKind::Quote => LOOKS[at] == MarkLook::Italic,
                LineKind::Code => LOOKS[at] == MarkLook::Code,
                _ => LOOKS[at] == MarkLook::Bold,
            };
            is_on.then_some(true)
        });
        let style = Style { name, based_on: self.default.clone(), looks, ..Style::default() };
        self.all.insert(id.clone(), style);
        Some(id)
    }

    /// The first one by id, so that it is always the same.
    fn find(&self, is_it: impl Fn(&Style) -> bool) -> Option<String> {
        self.all.iter().filter(|(_, style)| is_it(style)).map(|(id, _)| id).min().cloned()
    }
}

/// XML as this program writes it, for a file with other prefixes.
pub fn with_prefix(xml: &str, prefix: &str) -> String {
    match prefix {
        "w:" => xml.into(),
        prefix => xml.replace("<w:", &format!("<{prefix}")).replace("</w:", &format!("</{prefix}")),
    }
}

fn kind_of_name(name: &str) -> Option<LineKind> {
    if let Some(level) =
        name.strip_prefix("heading ").and_then(|level| level.trim().parse::<u8>().ok())
    {
        return Some(LineKind::Heading(level.clamp(1, 6)));
    }
    match name {
        "title" => Some(LineKind::Heading(1)),
        "quote" | "intense quote" | "block text" => Some(LineKind::Quote),
        "code" | "source code" | "html preformatted" | "macro" | "macro text"
        | "preformatted text" | "code block" => Some(LineKind::Code),
        _ => None,
    }
}

fn looks_in(letters: &Props) -> [Option<bool>; LOOKS.len()] {
    let font = letters.get("rFonts", "ascii").or_else(|| letters.get("rFonts", "hAnsi"));
    let is_mono = font.map(|font| MONO_FONTS.contains(&font.to_lowercase().as_str()));
    let struck = letters.is_on("strike").or_else(|| letters.is_on("dstrike"));
    // Underlining without a kind says only something about its color.
    let underlined = letters.val("u").map(|kind| kind != "none");
    [letters.is_on("b"), letters.is_on("i"), underlined, struck, is_mono]
}

fn list_in(paragraph: &Props) -> Option<(u32, Option<u8>)> {
    let id = paragraph.inner_val("numPr", "numId")?.parse().ok()?;
    let level = paragraph.inner_val("numPr", "ilvl").and_then(|level| level.parse().ok());
    Some((id, level))
}

fn align_in(paragraph: &Props) -> Option<Align> {
    Some(match paragraph.val("jc")?.as_str() {
        "center" => Align::Center,
        "right" | "end" => Align::End,
        "both" | "distribute" | "thaiDistribute" => Align::Both,
        _ => Align::Start,
    })
}
