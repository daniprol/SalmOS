//! One more picture for a file. It comes to the end of the text, in a paragraph of its own, and all other lines and
//! letters stay as they are. So whoever has the lines of the file open goes on with the new file, leaves out the last
//! line, and puts the letter where the picture belongs. The rest is as for a picture that somebody moves.

use os_core::document::objects::Object;
use os_office::package::Package;
use os_office::relations::{add_part, relations, remove_part};
use os_office::xml::find_all;

use crate::Refused;
use crate::flow::{BlockKind, Flow, Of, offset};
use crate::pictures::UNITS_IN_PIXEL;
use crate::props::attribute_of;
use crate::word::Word;
use crate::writing::RELATIONS;

/// The names of pictures from here begin like this. One that is in no text any more leaves the file again.
const OWN: &str = "/media/salmos";
const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006";
/// The page has as many units in a pixel: a twentieth of a point.
const TWIPS_IN_PIXEL: f32 = 15.0;
/// The text of an A4 page with the usual edges, in pixels.
const USUAL: [f32; 2] = [602.0, 930.0];

/// A picture that every Word knows.
pub struct NewPicture<'p> {
    /// `png`, `jpeg`, `gif` or `bmp`.
    pub kind: &'p str,
    /// Its own size in pixels.
    pub w: u32,
    pub h: u32,
    pub file: &'p [u8],
}

/// The new file, and the letter of the picture.
pub fn add_picture(original: &[u8], picture: &NewPicture) -> Result<(Vec<u8>, char), Refused> {
    let mut word = Word::open(original)?;
    if let Some(reason) = word.read_only {
        return Err(Refused::Lost(reason));
    }
    let lines = word.lines()?;
    let folder = word.part.rsplit_once('/').map_or("", |(folder, _)| folder).to_string();
    let names = (1..).map(|number| format!("{folder}{OWN}{number}.{}", picture.kind));
    let name = names.map(|name| name.trim_start_matches('/').to_string());
    let name = name.into_iter().find(|name| !word.package.has(name)).unwrap_or_default();
    let kinds = [format!("{RELATIONS}/image"), format!("image/{}", picture.kind)];
    let kinds = [kinds[0].as_str(), kinds[1].as_str()];
    let id = add_part(&mut word.package, &word.part, &name, kinds, picture.file)?;

    let body = &word.xml[word.body.clone()];
    let flow = Flow::read(body, Of::Document)?;
    // The page of the last part of the text is behind everything else.
    let is_page = |raw: &str| raw.starts_with(&format!("<{}sectPr", word.prefix));
    let page = flow.blocks.iter().rfind(|it| it.kind == BlockKind::Hidden && is_page(it.raw));
    let end = page.map_or(body.len(), |page| offset(body, page.raw));
    let most = page.map(|page| room_on(page.raw)).transpose()?.flatten().unwrap_or(USUAL);
    let drawing = drawing(&word.xml, &word.prefix, &id, size_in(most, picture))?;
    let at = word.body.start + end;
    let xml = [&word.xml[..at], &drawing, &word.xml[at..]].concat();
    word.package.write(&word.part, xml)?;
    let bytes = word.package.finish()?;

    let mut now = Word::open(&bytes)?.lines()?;
    let last = now.pop().map(|line| line.text).unwrap_or_default();
    let letter = last.chars().next().filter(|it| Object::of(*it) == Some(Object::Picture));
    match letter {
        Some(letter) if last.chars().count() == 1 && now == lines => Ok((bytes, letter)),
        _ => Err(Refused::Lost("a line, for a new picture".into())),
    }
}

/// Takes the pictures from here out of the file that are nowhere in its text, `xml`.
pub fn tidy_pictures(package: &mut Package, part: &str, xml: &str) -> Result<(), Refused> {
    for it in relations(package, part)? {
        let is_own = it.kind == "image" && it.part.is_some_and(|name| name.contains(&OWN[1..]));
        if is_own && !xml.contains(&format!("\"{}\"", it.id)) {
            remove_part(package, part, &it.id)?;
        }
    }
    Ok(())
}

/// How wide and high a text can be on a page, in pixels.
fn room_on(page: &str) -> Result<Option<[f32; 2]>, Refused> {
    let (size, edges) = (find_all(page, "pgSz")?, find_all(page, "pgMar")?);
    let (Some(size), Some(edges)) = (size.first(), edges.first()) else { return Ok(None) };
    let side = |all: &str, one: &str, other: &str| {
        let of = |tag, name| attribute_of(tag, name)?.parse::<f32>().ok();
        let left = of(&size.tag, all)? - of(&edges.tag, one)?.abs() - of(&edges.tag, other)?.abs();
        Some(left / TWIPS_IN_PIXEL).filter(|side| *side >= 1.0)
    };
    Ok(side("w", "left", "right").zip(side("h", "top", "bottom")).map(|(w, h)| [w, h]))
}

/// As large as the picture itself, but not larger than the page has room. In the units of the file.
fn size_in([most_w, most_h]: [f32; 2], picture: &NewPicture) -> [u64; 2] {
    let (w, h) = (picture.w.max(1) as f32, picture.h.max(1) as f32);
    let scale = (most_w / w).min(most_h / h).min(1.0);
    [w, h].map(|side| ((side * scale * UNITS_IN_PIXEL).round() as u64).max(1))
}

/// A paragraph with nothing but the picture. `p` is what the names of the file begin with.
fn drawing(xml: &str, p: &str, relation: &str, [w, h]: [u64; 2]) -> Result<String, Refused> {
    let taken = find_all(xml, "docPr")?;
    let taken = taken.iter().filter_map(|it| attribute_of(&it.tag, "id")?.parse::<u32>().ok());
    let id = taken.max().unwrap_or(0).saturating_add(1);
    let shape = format!(
        r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>"#
    );
    let fill = format!(
        r#"<pic:blipFill><a:blip xmlns:r="{RELATIONS}" r:embed="{relation}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#
    );
    let picture = format!(
        r#"<pic:pic xmlns:pic="{DRAWING}/picture"><pic:nvPicPr><pic:cNvPr id="{id}" name="Picture {id}"/><pic:cNvPicPr/></pic:nvPicPr>{fill}{shape}</pic:pic>"#
    );
    Ok(format!(
        concat!(
            r#"<{p}p><{p}r><{p}drawing><wp:inline xmlns:wp="{d}/wordprocessingDrawing" distT="0" distB="0" distL="0" distR="0">"#,
            r#"<wp:extent cx="{w}" cy="{h}"/><wp:docPr id="{id}" name="Picture {id}"/><wp:cNvGraphicFramePr>"#,
            r#"<a:graphicFrameLocks xmlns:a="{d}/main" noChangeAspect="1"/></wp:cNvGraphicFramePr>"#,
            r#"<a:graphic xmlns:a="{d}/main"><a:graphicData uri="{d}/picture">{picture}</a:graphicData></a:graphic>"#,
            r#"</wp:inline></{p}drawing></{p}r></{p}p>"#
        ),
        p = p,
        d = DRAWING,
        w = w,
        h = h,
        id = id,
        picture = picture,
    ))
}
