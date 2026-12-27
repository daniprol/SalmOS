//! The lists of a file: how each of them writes its numbers, and new ones.

use std::collections::BTreeMap;

use os_core::LineKind;
use os_core::document::lists::MOST_LEVELS;
use os_office::Unreadable;
use os_office::xml::{find_all, insert_after};

use crate::props::{attribute_of, child};
use crate::styles::with_prefix;

#[derive(Debug, Clone, Default, PartialEq)]
struct Level {
    /// Such as `decimal` or `bullet`.
    format: String,
    /// Such as `%1.%2`.
    text: String,
    start: Option<u32>,
    /// All numbers are `1` here, also those of the levels above.
    is_plain: bool,
}

type Levels = BTreeMap<u8, Level>;

#[derive(Debug, Clone, Default)]
struct List {
    levels: Levels,
    /// It counts on where another list with the same description is.
    counts_with: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Numbering {
    lists: BTreeMap<u32, List>,
    /// The highest number of a description of a list.
    last_kind: u32,
    /// The descriptions of the new lists for this file, each once, and the new lists.
    kinds: BTreeMap<bool, u32>,
    added: Vec<(u32, u32)>,
}

/// What a list says about a line in it.
#[derive(Debug, Clone, PartialEq)]
pub struct InFile {
    pub kind: LineKind,
    pub label: String,
    pub start: Option<u32>,
    pub id: u32,
}

impl Numbering {
    pub fn read(xml: &str) -> Result<Self, Unreadable> {
        let mut numbering = Numbering::default();
        // The levels by their number, and by the name of a style for which another one says what they are.
        let (mut kinds, mut by_style) = (BTreeMap::new(), BTreeMap::new());
        let mut linked = Vec::new();
        for element in find_all(xml, "abstractNum")? {
            let id = number(attribute_of(&element.tag, "abstractNumId"));
            let levels = levels_in(element.inner)?;
            let val = |name: &str| -> Result<Option<String>, Unreadable> {
                let found = child(element.inner, name)?;
                Ok(found.and_then(|it| attribute_of(&it.tag, "val").map(String::from)))
            };
            if let Some(style) = val("styleLink")? {
                by_style.insert(style, levels.clone());
            }
            if let Some(style) = val("numStyleLink")? {
                linked.push((id, style));
            }
            numbering.last_kind = numbering.last_kind.max(id);
            kinds.insert(id, levels);
        }
        for (id, style) in linked {
            if let Some(levels) = by_style.get(&style) {
                kinds.insert(id, levels.clone());
            }
        }
        let mut first_with = BTreeMap::new();
        for element in find_all(xml, "num")? {
            let id = number(attribute_of(&element.tag, "numId"));
            let kind = child(element.inner, "abstractNumId")?;
            let kind = number(kind.as_ref().and_then(|it| attribute_of(&it.tag, "val")));
            let mut levels: Levels = kinds.get(&kind).cloned().unwrap_or_default();
            let changes = find_all(element.inner, "lvlOverride")?;
            for change in &changes {
                let at = level_of(attribute_of(&change.tag, "ilvl"));
                levels.extend(levels_in(change.inner)?);
                let start = child(change.inner, "startOverride")?;
                let start = start.and_then(|it| attribute_of(&it.tag, "val")?.parse().ok());
                if let (Some(start), Some(level)) = (start, levels.get_mut(&at)) {
                    level.start = Some(start);
                }
            }
            let counts_with =
                if changes.is_empty() { *first_with.entry(kind).or_insert(id) } else { id };
            numbering.lists.insert(id, List { levels, counts_with });
        }
        Ok(numbering)
    }

    /// What a line is at this place.
    pub fn at(&self, id: u32, level: u8) -> Option<InFile> {
        let list = self.lists.get(&id)?;
        let it = list.levels.get(&level.min(MOST_LEVELS as u8 - 1))?;
        let label = match it.format.as_str() {
            "bullet" => String::new(),
            _ => label_of(it, &list.levels),
        };
        let kind = match it.format.as_str() {
            "bullet" => LineKind::Bullet,
            _ if label.is_empty() => LineKind::Plain,
            _ => LineKind::Numbered,
        };
        Some(InFile {
            kind,
            label,
            start: it.start.filter(|start| *start != 1),
            id: list.counts_with,
        })
    }

    /// A new list. All of one kind have the same description, but each begins with 1.
    pub fn add(&mut self, has_numbers: bool) -> u32 {
        let id = self.lists.keys().next_back().map_or(1, |last| last.saturating_add(1));
        let kind = *self.kinds.entry(has_numbers).or_insert_with(|| {
            self.last_kind += 1;
            self.last_kind
        });
        self.added.push((id, kind));
        let levels = (0..MOST_LEVELS as u8).map(|at| (at, usual(has_numbers, at))).collect();
        self.lists.insert(id, List { levels, counts_with: id });
        id
    }

    pub fn is_changed(&self) -> bool {
        !self.added.is_empty()
    }

    /// The part with the new lists.
    pub fn finish(&self, xml: &str, prefix: &str) -> Result<String, Unreadable> {
        let kinds: String =
            self.kinds.iter().map(|(has_numbers, id)| describe(*has_numbers, *id)).collect();
        let xml =
            insert_after(xml, &["numPicBullet", "abstractNum"], &with_prefix(&kinds, prefix))?;
        let one = |(id, kind): &(u32, u32)| {
            let restart =
                r#"<w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride>"#;
            format!(r#"<w:num w:numId="{id}"><w:abstractNumId w:val="{kind}"/>{restart}</w:num>"#)
        };
        let lists: String = self.added.iter().map(one).collect();
        insert_after(&xml, &["numPicBullet", "abstractNum", "num"], &with_prefix(&lists, prefix))
    }
}

fn number(value: Option<&str>) -> u32 {
    value.and_then(|value| value.parse().ok()).unwrap_or(0)
}

fn level_of(value: Option<&str>) -> u8 {
    number(value).min(MOST_LEVELS as u32 - 1) as u8
}

fn levels_in(inner: &str) -> Result<Levels, Unreadable> {
    let mut levels = Levels::new();
    for element in find_all(inner, "lvl")? {
        let val = |name: &str| -> Result<Option<String>, Unreadable> {
            let found = child(element.inner, name)?;
            Ok(found.and_then(|it| attribute_of(&it.tag, "val").map(String::from)))
        };
        let is_plain = child(element.inner, "isLgl")?
            .is_some_and(|it| !matches!(attribute_of(&it.tag, "val"), Some("0" | "false")));
        let level = Level {
            format: val("numFmt")?.unwrap_or("decimal".into()),
            text: val("lvlText")?.unwrap_or_default(),
            start: val("start")?.and_then(|start| start.parse().ok()),
            is_plain,
        };
        levels.insert(level_of(attribute_of(&element.tag, "ilvl")), level);
    }
    Ok(levels)
}

/// `%1.%2` as [`os_core::document::lists::InList::label`] says it.
fn label_of(level: &Level, levels: &Levels) -> String {
    let mut label = String::new();
    let mut signs = level.text.chars().peekable();
    while let Some(sign) = signs.next() {
        let at =
            signs.peek().and_then(|next| next.to_digit(10)).filter(|at| sign == '%' && *at > 0);
        let Some(at) = at else {
            // Braces mean something in a label.
            label.push(match sign {
                '{' => '(',
                '}' => ')',
                sign => sign,
            });
            continue;
        };
        signs.next();
        let format = levels.get(&(at as u8 - 1)).map_or("decimal", |level| &level.format);
        let sign = match format {
            _ if level.is_plain => "",
            "lowerLetter" => ":a",
            "upperLetter" => ":A",
            "lowerRoman" => ":i",
            "upperRoman" => ":I",
            "decimalZero" => ":01",
            "none" => continue,
            _ => "",
        };
        label.push_str(&format!("{{{at}{sign}}}"));
    }
    label
}

/// A level of a new list, as Word makes them.
fn usual(has_numbers: bool, at: u8) -> Level {
    let format = match (has_numbers, at % 3) {
        (false, _) => "bullet",
        (true, 0) => "decimal",
        (true, 1) => "lowerLetter",
        (true, _) => "lowerRoman",
    };
    let bullet = ["•", "◦", "▪"][usize::from(at % 3)];
    let text = if has_numbers { format!("%{}.", at + 1) } else { bullet.into() };
    Level { format: format.into(), text, start: Some(1), is_plain: false }
}

fn describe(has_numbers: bool, id: u32) -> String {
    let level = |at: u8| {
        let Level { format, text, .. } = usual(has_numbers, at);
        let left = 720 * (u32::from(at) + 1);
        format!(
            r#"<w:lvl w:ilvl="{at}"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{left}" w:hanging="360"/></w:pPr></w:lvl>"#
        )
    };
    let levels: String = (0..MOST_LEVELS as u8).map(level).collect();
    format!(
        r#"<w:abstractNum w:abstractNumId="{id}"><w:multiLevelType w:val="hybridMultilevel"/>{levels}</w:abstractNum>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTS: &str = concat!(
        r#"<w:numbering><w:abstractNum w:abstractNumId="4">"#,
        r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperRoman"/><w:lvlText w:val="%1)"/></w:lvl>"#,
        r#"<w:lvl w:ilvl="1"><w:start w:val="3"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2"/></w:lvl>"#,
        r#"<w:lvl w:ilvl="2"><w:numFmt w:val="bullet"/><w:lvlText w:val="o"/></w:lvl></w:abstractNum>"#,
        r#"<w:num w:numId="2"><w:abstractNumId w:val="4"/></w:num>"#,
        r#"<w:num w:numId="5"><w:abstractNumId w:val="4"/></w:num>"#,
        r#"<w:num w:numId="6"><w:abstractNumId w:val="4"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="9"/>"#,
        r#"</w:lvlOverride></w:num></w:numbering>"#,
    );

    #[test]
    fn a_list_says_how_its_numbers_look() {
        let numbering = Numbering::read(LISTS).unwrap();
        let at = |id, level| numbering.at(id, level).unwrap();
        let first = InFile { kind: LineKind::Numbered, label: "{1:I})".into(), start: None, id: 2 };
        assert_eq!((at(2, 0), at(5, 0)), (first.clone(), first), "they count together");
        assert_eq!((at(5, 1).label.as_str(), at(5, 1).start), ("{1:I}.{2}", Some(3)));
        assert_eq!((at(6, 0).start, at(6, 0).id), (Some(9), 6));
        assert_eq!(at(2, 2).kind, LineKind::Bullet);
        assert_eq!((numbering.at(2, 5), numbering.at(3, 0)), (None, None));
    }

    #[test]
    fn new_lists_go_into_the_part() {
        let mut numbering = Numbering::read(LISTS).unwrap();
        assert_eq!([true, false, true].map(|has_numbers| numbering.add(has_numbers)), [7, 8, 9]);
        let again = Numbering::read(&numbering.finish(LISTS, "w:").unwrap()).unwrap();
        for id in [2, 5, 6, 7, 8, 9] {
            assert_eq!(again.at(id, 1), numbering.at(id, 1), "{id}");
        }
        assert_eq!(again.at(9, 1).unwrap().label, "{2:a}.");
    }
}
