//! The pictures in the text of a file: which part each one is, and how large it is on the page. What is in the part is
//! for somebody else, because it can be any kind of picture.

use std::collections::HashMap;

use os_core::document::objects::Object;
use os_office::Unreadable;
use os_office::relations::relations;
use os_office::xml::{Element, find_all, local};

use crate::props::attribute_of;
use crate::word::Word;

/// So many of these units are a pixel, of which an inch has 96.
pub const UNITS_IN_PIXEL: f32 = 9525.0;
/// Files count the parts that are cut off in these units.
const WHOLE: f32 = 100_000.0;
/// No page is wider or higher, in pixels.
const LARGEST: f32 = 4000.0;

/// A picture as the file has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// The letter that stands for it in the lines.
    pub letter: char,
    /// How large it is on the page, in pixels of which an inch has 96.
    pub w: u32,
    pub h: u32,
    /// Words flow around it in the file, so it stands in no row of words.
    pub is_alone: bool,
    /// How much of it doesn't show at its left, top, right and bottom, each from 0 to 1.
    pub cut: [f32; 4],
    pub file: Vec<u8>,
}

/// What the XML of a picture says about it.
#[derive(Debug, PartialEq)]
struct Shape {
    /// The id of the relation to its part.
    id: String,
    w: f32,
    h: f32,
    is_alone: bool,
    cut: [f32; 4],
}

/// The pictures that show in the text. Those that are only somewhere else, or drawn from several parts, are left out.
pub fn pictures(bytes: &[u8]) -> Result<Vec<Found>, Unreadable> {
    let mut word = Word::open(bytes)?;
    word.lines()?;
    let parts = relations(&mut word.package, &word.part)?;
    let parts: HashMap<String, String> =
        parts.into_iter().filter_map(|it| Some((it.id, it.part?))).collect();
    let mut found = Vec::new();
    for (letter, (object, _)) in &word.objects {
        if Object::of(*letter) != Some(Object::Picture) {
            continue;
        }
        let Some(shape) = shape_of(object.raw.as_deref().unwrap_or_default())? else { continue };
        let Some(part) = parts.get(&shape.id).filter(|part| word.package.has(part)) else {
            continue;
        };
        found.push(Found {
            letter: *letter,
            w: pixels(shape.w),
            h: pixels(shape.h),
            is_alone: shape.is_alone,
            cut: shape.cut,
            file: word.package.read_bytes(part)?,
        });
    }
    found.sort_by_key(|it| it.letter);
    Ok(found)
}

fn pixels(side: f32) -> u32 {
    side.clamp(1.0, LARGEST).round() as u32
}

/// `None` for a picture that is drawn in another way.
fn shape_of(raw: &str) -> Result<Option<Shape>, Unreadable> {
    // Two ways to say the same. Older programs only know the second one.
    for way in ["Choice", "Fallback"] {
        for it in find_all(raw, way)? {
            if let Some(shape) = drawn(it.inner)? {
                return Ok(Some(shape));
            }
        }
    }
    drawn(raw)
}

fn drawn(raw: &str) -> Result<Option<Shape>, Unreadable> {
    let blips = find_all(raw, "blip")?;
    let images = find_all(raw, "imagedata")?;
    match (&*blips, &*images) {
        // A group of pictures has no size for each.
        ([blip], _) => {
            let Some(id) = attribute_of(&blip.tag, "embed") else { return Ok(None) };
            let sizes = find_all(raw, "extent")?;
            let side = |name: &str| {
                let side = attribute_of(&sizes.first()?.tag, name)?.parse::<f32>().ok()?;
                Some(side / UNITS_IN_PIXEL)
            };
            let Some((w, h)) = side("cx").zip(side("cy")) else { return Ok(None) };
            let cut = find_all(raw, "srcRect")?.first().map_or([0.0; 4], cut_of);
            let is_alone = !find_all(raw, "anchor")?.is_empty();
            Ok(Some(Shape { id: id.into(), w, h, is_alone, cut }))
        }
        ([], [image]) => {
            // It says in another way what is cut off, and then nobody may see it here either.
            let is_cut =
                image.tag.attributes.iter().any(|(name, _)| local(name).starts_with("crop"));
            let mut shapes = find_all(raw, "shape")?;
            shapes.extend(find_all(raw, "rect")?);
            let style = shapes.first().and_then(|shape| attribute_of(&shape.tag, "style"));
            let style = style.unwrap_or_default();
            let size = length(style, "width").zip(length(style, "height"));
            let (Some(id), Some((w, h)), false) = (image.tag.relation(), size, is_cut) else {
                return Ok(None);
            };
            let is_alone = value(style, "position") == Some("absolute");
            Ok(Some(Shape { id: id.into(), w, h, is_alone, cut: [0.0; 4] }))
        }
        _ => Ok(None),
    }
}

fn cut_of(area: &Element) -> [f32; 4] {
    ["l", "t", "r", "b"].map(|side| {
        let part = attribute_of(&area.tag, side).unwrap_or_default();
        let part = match part.strip_suffix('%') {
            Some(percent) => percent.parse::<f32>().map(|percent| percent / 100.0),
            None => part.parse::<f32>().map(|part| part / WHOLE),
        };
        // Less than nothing would be an empty edge.
        part.unwrap_or(0.0).clamp(0.0, 1.0)
    })
}

/// `width` in `width:120pt;height:3in`.
fn value<'s>(style: &'s str, name: &str) -> Option<&'s str> {
    let mut entries = style.split(';').filter_map(|entry| entry.split_once(':'));
    entries.find(|(it, _)| it.trim() == name).map(|(_, value)| value.trim())
}

/// In pixels.
fn length(style: &str, name: &str) -> Option<f32> {
    let value = value(style, name)?;
    let unit = value.trim_start_matches(|it: char| it.is_ascii_digit() || it == '.');
    let number: f32 = value[..value.len() - unit.len()].parse().ok()?;
    let in_inch = match unit {
        "pt" => 72.0,
        "in" => 1.0,
        "cm" => 2.54,
        "mm" => 25.4,
        "pc" => 6.0,
        "px" | "" => 96.0,
        _ => return None,
    };
    Some(number / in_inch * 96.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_has_the_size_of_the_page_and_not_its_own() {
        let inline = concat!(
            r#"<w:drawing><wp:inline><wp:extent cx="952500" cy="476250"/><a:graphic><pic:pic><pic:blipFill>"#,
            r#"<a:blip r:embed="rId4"/><a:srcRect l="25000" b="-10"/></pic:blipFill><pic:spPr><a:xfrm>"#,
            r#"<a:ext cx="1" cy="1"/></a:xfrm></pic:spPr></pic:pic></a:graphic></wp:inline></w:drawing>"#,
        );
        let shape = shape_of(inline).unwrap().unwrap();
        assert_eq!((shape.id.as_str(), shape.w, shape.h), ("rId4", 100.0, 50.0));
        assert_eq!((shape.is_alone, shape.cut), (false, [0.25, 0.0, 0.0, 0.0]));

        let floats = inline.replace("wp:inline", "wp:anchor");
        assert!(shape_of(&floats).unwrap().unwrap().is_alone);
        let both = format!(
            "<mc:AlternateContent><mc:Choice><x/></mc:Choice><mc:Fallback>{inline}</mc:Fallback></mc:AlternateContent>"
        );
        assert_eq!(shape_of(&both).unwrap(), Some(shape));
        assert_eq!(shape_of(&format!("<g>{inline}{inline}</g>")).unwrap(), None, "a group");
        let elsewhere = inline.replace("r:embed", "r:link");
        assert_eq!(shape_of(&elsewhere).unwrap(), None, "nothing is loaded from the web");
    }

    #[test]
    fn older_files_say_it_as_a_style() {
        let raw = r#"<w:pict><v:shape style="position:absolute; width:72pt;height:2in"><v:imagedata r:id="r1" o:title=""/></v:shape></w:pict>"#;
        let shape = shape_of(raw).unwrap().unwrap();
        assert_eq!(
            (shape.id.as_str(), shape.w, shape.h, shape.is_alone),
            ("r1", 96.0, 192.0, true)
        );
        assert_eq!(shape_of(&raw.replace("o:title", "croptop")).unwrap(), None);
        assert_eq!(length("width:auto", "width"), None);
    }
}
