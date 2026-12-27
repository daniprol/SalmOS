//! What a cell looks like, as far as SalmOS shows it: its number format, its letters, its ground and the side that
//! its text is on. A style in the file has more, such as borders, and that stays as it is.

use crate::Refused;
use crate::book::{Book, relations};
use crate::xml::{self, Element, Tag, find_all};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Look {
    /// The code of a number format, such as `0.00%`. `None` for the usual one.
    pub format: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
    pub struck: bool,
    /// The colors of the letters and of the ground, as `0xff8800`. `None` for the usual ones.
    pub ink: Option<u32>,
    pub ground: Option<u32>,
    pub side: Option<Side>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Center,
    Right,
}

/// The formats that a file only names with a number.
pub const BUILT_IN: [(usize, &str); 28] = [
    (0, "General"),
    (1, "0"),
    (2, "0.00"),
    (3, "#,##0"),
    (4, "#,##0.00"),
    (9, "0%"),
    (10, "0.00%"),
    (11, "0.00E+00"),
    (12, "# ?/?"),
    (13, "# ??/??"),
    (14, "mm-dd-yy"),
    (15, "d-mmm-yy"),
    (16, "d-mmm"),
    (17, "mmm-yy"),
    (18, "h:mm AM/PM"),
    (19, "h:mm:ss AM/PM"),
    (20, "h:mm"),
    (21, "h:mm:ss"),
    (22, "m/d/yy h:mm"),
    (37, "#,##0 ;(#,##0)"),
    (38, "#,##0 ;[Red](#,##0)"),
    (39, "#,##0.00;(#,##0.00)"),
    (40, "#,##0.00;[Red](#,##0.00)"),
    (45, "mm:ss"),
    (46, "[h]:mm:ss"),
    (47, "mmss.0"),
    (48, "##0.0E+0"),
    (49, "@"),
];
/// The first colors of the old list that every file can name with a number.
const INDEXED: [u32; 64] = [
    0x000000, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0xff00ff, 0x00ffff, 0x000000,
    0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0xff00ff, 0x00ffff, 0x800000, 0x008000,
    0x000080, 0x808000, 0x800080, 0x008080, 0xc0c0c0, 0x808080, 0x9999ff, 0x993366, 0xffffcc,
    0xccffff, 0x660066, 0xff8080, 0x0066cc, 0xccccff, 0x000080, 0xff00ff, 0xffff00, 0x00ffff,
    0x800080, 0x800000, 0x008080, 0x0000ff, 0x00ccff, 0xccffff, 0xccffcc, 0xffff99, 0x99ccff,
    0xff99cc, 0xcc99ff, 0xffcc99, 0x3366ff, 0x33cccc, 0x99cc00, 0xffcc00, 0xff9900, 0xff6600,
    0x666699, 0x969696, 0x003366, 0x339966, 0x003300, 0x333300, 0x993300, 0x993366, 0x333399,
    0x333333,
];
/// The usual color of letters. A theme of SalmOS has its own.
const USUAL_INK: &str = "1";

/// The looks of all styles for cells, by their numbers.
pub fn read_all(book: &mut Book) -> Result<Vec<Look>, Refused> {
    let workbook = book.workbook.clone();
    let all = relations(&mut book.package, &workbook)?;
    let part = |kind: &str| all.iter().find(|part| part.kind == kind)?.part.clone();
    let Some(styles) = part("styles") else { return Ok(Vec::new()) };
    let styles = book.package.read(&styles)?;
    // A theme is only needed for its colors, so a broken one does no harm.
    let theme = part("theme").and_then(|theme| book.package.read(&theme).ok()).unwrap_or_default();
    Reader::new(&styles, &theme)?.looks()
}

/// The parts of a list such as `<fonts>`, but not those of the rules for colors, which have some too.
pub fn entries<'x>(xml: &'x str, list: &str, entry: &str) -> Result<Vec<Element<'x>>, Refused> {
    find_all(xml, list)?.first().map_or(Ok(Vec::new()), |list| Ok(find_all(list.inner, entry)?))
}

struct Reader<'x> {
    formats: Vec<(usize, String)>,
    fonts: Vec<Element<'x>>,
    fills: Vec<Element<'x>>,
    styles: Vec<Element<'x>>,
    /// The colors of the theme, in the order of their numbers.
    theme: Vec<u32>,
}

impl<'x> Reader<'x> {
    fn new(styles: &'x str, theme: &str) -> Result<Self, Refused> {
        let formats = entries(styles, "numFmts", "numFmt")?.into_iter().filter_map(|format| {
            let number = format.tag.get("numFmtId")?.parse().ok()?;
            Some((number, format.tag.get("formatCode")?.to_string()))
        });
        Ok(Self {
            formats: formats.collect(),
            fonts: entries(styles, "fonts", "font")?,
            fills: entries(styles, "fills", "fill")?,
            styles: entries(styles, "cellXfs", "xf")?,
            theme: theme_colors(theme).unwrap_or_default(),
        })
    }

    fn looks(&self) -> Result<Vec<Look>, Refused> {
        self.styles.iter().map(|style| self.look(style)).collect()
    }

    fn look(&self, style: &Element) -> Result<Look, Refused> {
        let number = |name| style.tag.get(name).and_then(|number| number.parse::<usize>().ok());
        let mut look = Look { format: self.format(number("numFmtId")), ..Look::default() };
        if let Some(font) = number("fontId").and_then(|font| self.fonts.get(font)) {
            let has = |name: &str| -> Result<bool, Refused> {
                let found = find_all(font.inner, name)?;
                let is_off = |tag: &Tag| matches!(tag.get("val"), Some("0" | "false" | "none"));
                Ok(found.first().is_some_and(|found| !is_off(&found.tag)))
            };
            (look.bold, look.italic) = (has("b")?, has("i")?);
            (look.underlined, look.struck) = (has("u")?, has("strike")?);
            let color = find_all(font.inner, "color")?;
            let color = color.first().filter(|color| color.tag.get("theme") != Some(USUAL_INK));
            look.ink = color.and_then(|color| self.color(&color.tag));
        }
        if let Some(fill) = number("fillId").and_then(|fill| self.fills.get(fill)) {
            let pattern = find_all(fill.inner, "patternFill")?;
            let is_solid = |pattern: &&Element| pattern.tag.get("patternType") == Some("solid");
            if let Some(pattern) = pattern.first().filter(is_solid) {
                let color = find_all(pattern.inner, "fgColor")?;
                look.ground = color.first().and_then(|color| self.color(&color.tag));
            }
        }
        let alignment = find_all(style.inner, "alignment")?;
        look.side = match alignment.first().and_then(|it| it.tag.get("horizontal")) {
            Some("left") => Some(Side::Left),
            Some("center" | "centerContinuous") => Some(Side::Center),
            Some("right") => Some(Side::Right),
            _ => None,
        };
        Ok(look)
    }

    fn format(&self, number: Option<usize>) -> Option<String> {
        let number = number.filter(|number| *number != 0)?;
        let own = self.formats.iter().find(|(own, _)| *own == number).map(|(_, code)| code.clone());
        let code = own.or_else(|| {
            let known = BUILT_IN.iter().find(|(known, _)| *known == number);
            known.map(|(_, code)| (*code).into())
        })?;
        (!code.eq_ignore_ascii_case("general")).then_some(code)
    }

    fn color(&self, tag: &Tag) -> Option<u32> {
        let color = if let Some(rgb) = tag.get("rgb") {
            // The first two digits say how much shines through, and nothing ever does.
            u32::from_str_radix(rgb.get(rgb.len().checked_sub(6)?..)?, 16).ok()?
        } else if let Some(number) = tag.get("theme") {
            *self.theme.get(number.parse::<usize>().ok()?)?
        } else {
            *INDEXED.get(tag.get("indexed")?.parse::<usize>().ok()?)?
        };
        let tint = tag.get("tint").and_then(|tint| tint.parse().ok()).unwrap_or(0.0);
        Some(tinted(color, tint))
    }
}

/// The twelve colors of a theme. A number counts the light one before the dark one, but the theme has them the
/// other way round.
fn theme_colors(theme: &str) -> Option<Vec<u32>> {
    let list = find_all(theme, "clrScheme").ok()?;
    let list = list.first()?;
    let names = [
        "lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5",
        "accent6", "hlink", "folHlink",
    ];
    let color = |name: &&str| {
        let entry = find_all(list.inner, name).ok()?;
        let entry = entry.first()?.inner;
        let own = find_all(entry, "srgbClr").ok()?;
        let system = find_all(entry, "sysClr").ok()?;
        let own = own.first().and_then(|color| color.tag.get("val"));
        let color = own.or_else(|| system.first().and_then(|color| color.tag.get("lastClr")))?;
        u32::from_str_radix(color, 16).ok()
    };
    names.iter().map(color).collect()
}

/// A lighter color, or a darker one when `tint` is less than 0.
fn tinted(color: u32, tint: f64) -> u32 {
    let tint = tint.clamp(-1.0, 1.0);
    let part = |shift: u32| {
        let part = f64::from(color >> shift & 0xff);
        let part = if tint < 0.0 { part * (1.0 + tint) } else { part + (255.0 - part) * tint };
        (part.round() as u32) << shift
    };
    part(16) | part(8) | part(0)
}

/// The parts of a font in the order in which Excel wants them.
const FONT_ORDER: [&str; 15] = [
    "b",
    "i",
    "strike",
    "condense",
    "extend",
    "outline",
    "shadow",
    "u",
    "vertAlign",
    "sz",
    "color",
    "name",
    "family",
    "charset",
    "scheme",
];

/// The font `old`, changed from one look to another.
pub fn font(old: &Element, from: &Look, to: &Look) -> Result<String, Refused> {
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut pieces = xml::Pieces::new(old.inner);
    while let Some(piece) = pieces.read()? {
        if !piece.name().is_empty() {
            let name = piece.name().to_string();
            parts.push((name, pieces.element(&piece)?.raw.into()));
        }
    }
    let mut set = |name: &str, new: Option<String>| {
        parts.retain(|(other, _)| other != name);
        parts.extend(new.map(|new| (name.to_string(), new)));
    };
    let tag = |name: &str| Tag::new(&old.tag.sibling(name));
    let flags = [
        ("b", from.bold, to.bold),
        ("i", from.italic, to.italic),
        ("u", from.underlined, to.underlined),
        ("strike", from.struck, to.struck),
    ];
    for (name, _, is_on) in flags.into_iter().filter(|(_, was, is)| was != is) {
        set(name, is_on.then(|| tag(name).around("")));
    }
    if from.ink != to.ink {
        let new = match to.ink {
            Some(ink) => tag("color").with("rgb", format!("FF{ink:06X}")),
            None => tag("color").with("theme", USUAL_INK),
        };
        set("color", Some(new.around("")));
    }
    let rank = |name: &str| FONT_ORDER.iter().position(|known| *known == name);
    parts.sort_by_key(|(name, _)| rank(name).unwrap_or(FONT_ORDER.len()));
    let inner: String = parts.into_iter().map(|(_, raw)| raw).collect();
    Ok(old.tag.clone().around(&inner))
}

/// A ground of one color. `like` is any element of the same part, for its prefix.
pub fn fill(like: &Tag, color: u32) -> String {
    let tag = |name: &str| Tag::new(&like.sibling(name));
    let front = tag("fgColor").with("rgb", format!("FF{color:06X}")).around("");
    let back = tag("bgColor").with("indexed", 64).around("");
    let pattern = tag("patternFill").with("patternType", "solid").around(&(front + &back));
    tag("fill").around(&pattern)
}

/// The style with its text on another side.
pub fn aligned(style: &Element, side: Option<Side>) -> Result<String, Refused> {
    let old = find_all(style.inner, "alignment")?;
    let mut tag = match old.first() {
        Some(old) => old.tag.clone(),
        None => Tag::new(&style.tag.sibling("alignment")),
    };
    match side {
        Some(Side::Left) => tag.set("horizontal", "left"),
        Some(Side::Center) => tag.set("horizontal", "center"),
        Some(Side::Right) => tag.set("horizontal", "right"),
        None => tag.remove("horizontal"),
    }
    let new = tag.around(old.first().map_or("", |old| old.inner));
    let rest = xml::replace(style.inner, "alignment", |_| Ok(Some(String::new())))?;
    // It has to be the first.
    Ok(style.tag.clone().with("applyAlignment", 1).around(&(new + &rest)))
}
