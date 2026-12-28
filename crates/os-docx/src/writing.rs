//! The file with other lines in it, and the lists and styles that those need.

use os_core::{Line, LineKind};
use os_office::Unreadable;
use os_office::package::Package;
use os_office::relations::{add_part, relations};
use os_office::xml::insert_after;

use crate::Refused;
use crate::adding::tidy_pictures;
use crate::comparing::{check, has_whole_fields};
use crate::flow::{Flow, Of};
use crate::layout::put_together;
use crate::maker::Maker;
use crate::word::Word;

const MAIN: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const KIND: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";

pub fn write(original: &[u8], lines: &[Line]) -> Result<Vec<u8>, Refused> {
    let mut word = Word::open(original)?;
    if let Some(reason) = word.read_only {
        return Err(Refused::Lost(reason));
    }
    let old = word.lines()?;
    let mut maker = Maker {
        styles: word.styles,
        numbering: word.numbering,
        prefix: word.prefix,
        objects: word.objects,
    };
    let new = with_lists(&old, lines, &mut maker);
    let flow = Flow::read(&word.xml[word.body.clone()], Of::Document)?;
    let text = put_together(&mut maker, &flow, &old, &new)?;
    let xml = [&word.xml[..word.body.start], &text, &word.xml[word.body.end..]].concat();
    let was_whole = has_whole_fields(&word.xml)?;
    if was_whole && !has_whole_fields(&xml)? {
        return Err(Refused::Lost("half of a field".into()));
    }
    tidy_pictures(&mut word.package, &word.part, &xml)?;
    word.package.write(&word.part, xml)?;
    if maker.numbering.is_changed() {
        change_part(&mut word.package, &word.part, "numbering", |xml| {
            maker.numbering.finish(xml, &maker.prefix)
        })?;
    }
    if !maker.styles.added.is_empty() {
        change_part(&mut word.package, &word.part, "styles", |xml| {
            insert_after(xml, &["docDefaults", "latentStyles", "style"], &maker.styles.added)
        })?;
    }
    let bytes = word.package.finish()?;
    check(&bytes, &new)?;
    Ok(bytes)
}

/// Changes a part that the text uses, or adds it.
fn change_part(
    package: &mut Package,
    part: &str,
    kind: &str,
    change: impl FnOnce(&str) -> Result<String, Unreadable>,
) -> Result<(), Unreadable> {
    let found =
        relations(package, part)?.into_iter().find(|it| it.kind == kind).and_then(|it| it.part);
    if let Some(name) = found.filter(|name| package.has(name)) {
        let xml = package.read(&name)?;
        return package.write(&name, change(&xml)?);
    }
    let folder = part.rsplit_once('/').map_or("", |(folder, _)| folder);
    let name = format!("{folder}/{kind}.xml");
    let xml = change(&format!(r#"<w:{kind} xmlns:w="{MAIN}"></w:{kind}>"#))?;
    let kinds = [format!("{RELATIONS}/{kind}"), format!("{KIND}.{kind}+xml")];
    add_part(package, part, name.trim_start_matches('/'), [&kinds[0], &kinds[1]], xml).map(|_| ())
}

/// The lines, each with a list that the file has.
fn with_lists(old: &[Line], lines: &[Line], maker: &mut Maker) -> Vec<Line> {
    let mut new: Vec<Line> = Vec::with_capacity(lines.len());
    for line in lines {
        let mut line = line.clone();
        let was = line.origin.and_then(|origin| old.get(usize::try_from(origin).ok()?));
        let is_known = |id: u32, level: u8| {
            maker.numbering.at(id, level).is_some_and(|it| it.kind == line.kind)
        };
        if matches!(line.kind, LineKind::Bullet | LineKind::Numbered) {
            if line.list.is_usual()
                && let Some(was) = was.filter(|was| was.kind == line.kind)
            {
                line.list = was.list.clone();
            }
            if !is_known(line.list.id, line.list.level) {
                let above =
                    new.last().filter(|above| above.kind == line.kind).map(|above| above.list.id);
                let above = above.filter(|id| is_known(*id, line.list.level));
                line.list.id =
                    above.unwrap_or_else(|| maker.numbering.add(line.kind == LineKind::Numbered));
            }
            if let Some(it) = maker.numbering.at(line.list.id, line.list.level) {
                (line.list.id, line.list.label, line.list.start) = (it.id, it.label, it.start);
            }
        } else if let Some(was) = was.filter(|was| was.kind == line.kind) {
            line.list = was.list.clone();
        } else {
            line.list = Default::default();
        }
        new.push(line);
    }
    new
}
