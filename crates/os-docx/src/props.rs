//! The properties of a paragraph or of some letters, such as `<w:pPr>`. Word wants them in one order, and all that
//! nobody asked to change stay as they are.

use os_office::Unreadable;
use os_office::xml::{Element, Kind, Pieces, Tag, find_all, local};

/// The order in a `pPr`.
pub const OF_PARAGRAPH: &[&str] = &[
    "pStyle",
    "keepNext",
    "keepLines",
    "pageBreakBefore",
    "framePr",
    "widowControl",
    "numPr",
    "suppressLineNumbers",
    "pBdr",
    "shd",
    "tabs",
    "suppressAutoHyphens",
    "kinsoku",
    "wordWrap",
    "overflowPunct",
    "topLinePunct",
    "autoSpaceDE",
    "autoSpaceDN",
    "bidi",
    "adjustRightInd",
    "snapToGrid",
    "spacing",
    "ind",
    "contextualSpacing",
    "mirrorIndents",
    "suppressOverlap",
    "jc",
    "textDirection",
    "textAlignment",
    "textboxTightWrap",
    "outlineLvl",
    "divId",
    "cnfStyle",
    "rPr",
    "sectPr",
    "pPrChange",
];
/// The order in an `rPr`.
pub const OF_LETTERS: &[&str] = &[
    "ins",
    "del",
    "moveFrom",
    "moveTo",
    "rStyle",
    "rFonts",
    "b",
    "bCs",
    "i",
    "iCs",
    "caps",
    "smallCaps",
    "strike",
    "dstrike",
    "outline",
    "shadow",
    "emboss",
    "imprint",
    "noProof",
    "snapToGrid",
    "vanish",
    "webHidden",
    "color",
    "spacing",
    "w",
    "kern",
    "position",
    "sz",
    "szCs",
    "highlight",
    "u",
    "effect",
    "bdr",
    "shd",
    "fitText",
    "vertAlign",
    "rtl",
    "cs",
    "em",
    "lang",
    "eastAsianLayout",
    "specVanish",
    "oMath",
    "rPrChange",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Props {
    order: &'static [&'static str],
    /// The name without its prefix, and all of the element.
    children: Vec<(String, String)>,
}

impl Props {
    pub fn new(order: &'static [&'static str]) -> Self {
        Props { order, children: Vec::new() }
    }

    /// `inner` is what is inside of the element.
    pub fn read(order: &'static [&'static str], inner: &str) -> Result<Self, Unreadable> {
        let mut props = Props::new(order);
        let mut pieces = Pieces::new(inner);
        while let Some(piece) = pieces.read()? {
            if matches!(piece.kind, Kind::Open(_) | Kind::Empty(_)) {
                let element = pieces.element(&piece)?;
                props.children.push((local(&element.tag.name).into(), element.raw.into()));
            }
        }
        Ok(props)
    }

    pub fn raw(&self, name: &str) -> Option<&str> {
        self.children.iter().find(|(it, _)| it == name).map(|(_, raw)| raw.as_str())
    }

    /// The start of a child, with its attributes.
    pub fn tag(&self, name: &str) -> Option<Tag> {
        let raw = self.raw(name)?;
        let mut pieces = Pieces::new(raw);
        Tag::read(&pieces.read().ok()??).ok()
    }

    /// An attribute of a child, whatever prefix it has.
    pub fn get(&self, name: &str, attribute: &str) -> Option<String> {
        attribute_of(&self.tag(name)?, attribute).map(String::from)
    }

    pub fn val(&self, name: &str) -> Option<String> {
        self.get(name, "val")
    }

    /// Whether something is on or off, such as bold. `None` when nothing is said about it.
    pub fn is_on(&self, name: &str) -> Option<bool> {
        let tag = self.tag(name)?;
        Some(!matches!(attribute_of(&tag, "val"), Some("0" | "false" | "off" | "none")))
    }

    /// A child of a child, such as `numId` in `numPr`.
    pub fn inner_val(&self, name: &str, inner: &str) -> Option<String> {
        let found = find_all(self.raw(name)?, inner).ok()?;
        attribute_of(&found.first()?.tag, "val").map(String::from)
    }

    /// Puts an element in its place, or takes it away.
    pub fn set(&mut self, name: &str, element: Option<String>) {
        let old = self.children.iter().position(|(it, _)| it == name);
        match (old, element) {
            (Some(at), Some(element)) => self.children[at].1 = element,
            (Some(_), None) => self.children.retain(|(it, _)| it != name),
            (None, Some(element)) => {
                let place = |name: &str| self.order.iter().position(|it| *it == name);
                let mine = place(name);
                let is_after =
                    |(it, _): &(String, String)| place(it).is_some_and(|it| Some(it) > mine);
                let at = self.children.iter().position(is_after).unwrap_or(self.children.len());
                self.children.insert(at, (name.into(), element));
            }
            (None, None) => {}
        }
    }

    pub fn remove(&mut self, names: &[&str]) {
        self.children.retain(|(name, _)| !names.contains(&name.as_str()));
    }

    /// `name` is the whole name of the element. Nothing when nothing is in it.
    pub fn to_xml(&self, name: &str) -> String {
        if self.children.is_empty() {
            return String::new();
        }
        let inner: String = self.children.iter().map(|(_, raw)| raw.as_str()).collect();
        format!("<{name}>{inner}</{name}>")
    }
}

/// An attribute by its name without a prefix.
pub fn attribute_of<'t>(tag: &'t Tag, name: &str) -> Option<&'t str> {
    tag.attributes.iter().find(|(key, _)| local(key) == name).map(|(_, value)| value.as_str())
}

/// The first element called `name` directly in `inner`.
pub fn child<'a>(inner: &'a str, name: &str) -> Result<Option<Element<'a>>, Unreadable> {
    let mut pieces = Pieces::new(inner);
    while let Some(piece) = pieces.read()? {
        if matches!(piece.kind, Kind::Open(_) | Kind::Empty(_)) {
            let is_it = piece.name() == name;
            let element = pieces.element(&piece)?;
            if is_it {
                return Ok(Some(element));
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_keep_their_order_and_what_nobody_knows() {
        let inner = r#"<w:rStyle w:val="Link"/><w:i w:val="0"/><w:new a="1"/><w:sz w:val="24"/>"#;
        let mut props = Props::read(OF_LETTERS, inner).unwrap();
        assert_eq!((props.is_on("i"), props.is_on("b")), (Some(false), None));
        assert_eq!(props.val("sz").as_deref(), Some("24"));
        props.set("b", Some("<w:b/>".into()));
        props.set("i", None);
        props.set("u", Some("<w:u/>".into()));
        let xml = r#"<w:rPr><w:rStyle w:val="Link"/><w:b/><w:new a="1"/><w:sz w:val="24"/><w:u/></w:rPr>"#;
        assert_eq!(props.to_xml("w:rPr"), xml);
        props.remove(&["rStyle", "b", "new", "sz", "u"]);
        assert_eq!(props.to_xml("w:rPr"), "");
    }
}
