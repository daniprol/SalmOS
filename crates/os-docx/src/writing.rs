//! The file with other lines in it, and the lists and styles that those need.

use std::collections::BTreeSet;

use os_core::{Line, LineKind};
use os_office::Unreadable;
use os_office::package::Package;
use os_office::relations::{add_part, relations};
use os_office::xml::insert_after;

use crate::Refused;
use crate::adding::tidy_pictures;
use crate::anchors::{references, without};
use crate::comments::all_in;
use crate::comparing::{check, has_whole_fields};
use crate::flow::{Flow, Of};
use crate::layout::put_together;
use crate::maker::Maker;
use crate::word::Word;

pub const MAIN: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub const KIND: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";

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
    let changes = word.comments.changes(&old, &new)?;
    let old_body = &word.xml[word.body.clone()];
    let mut text = put_all_together(&mut maker, old_body, &old, &new, changes.gone.clone())?;
    let elsewhere = misplaced(&old, old_body, &new, &text)?;
    if !elsewhere.is_empty() {
        // Comments that went to another paragraph with their words. They are put there as new ones.
        let gone = changes.gone.union(&elsewhere).copied().collect();
        text = put_all_together(&mut maker, old_body, &old, &new, gone)?;
    }
    let xml = [&word.xml[..word.body.start], &text, &word.xml[word.body.end..]].concat();
    let was_whole = has_whole_fields(&word.xml)?;
    if was_whole && !has_whole_fields(&xml)? {
        return Err(Refused::Lost("half of a field".into()));
    }
    tidy_pictures(&mut word.package, &word.part, &xml)?;
    word.package.write(&word.part, xml)?;
    word.comments.write(&mut word.package, &word.part, &changes)?;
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

/// The text with the new lines, and without any sign of the notes in `gone`.
fn put_all_together(
    maker: &mut Maker,
    body: &str,
    old: &[Line],
    new: &[Line],
    gone: BTreeSet<u32>,
) -> Result<String, Refused> {
    let body = without(body, &gone)?;
    let mut old = old.to_vec();
    for line in old.iter_mut().filter(|line| !line.comments.is_empty()) {
        line.comments.retain_mut(|it| {
            it.notes.retain(|note| !gone.contains(&note.id));
            !it.notes.is_empty()
        });
    }
    put_together(maker, &Flow::read(&body, Of::Document)?, &old, new)
}

/// The notes of `new` that the text has not exactly once. Some answers never had a place of their own.
fn misplaced(
    old: &[Line],
    old_text: &str,
    new: &[Line],
    text: &str,
) -> Result<BTreeSet<u32>, Refused> {
    let ids = |lines| -> BTreeSet<u32> {
        all_in(lines).flat_map(|it| it.notes.iter().map(|note| note.id)).collect()
    };
    let (before, now) = (references(old_text)?, references(text)?);
    let mut never = ids(old);
    never.retain(|id| !before.contains_key(id) && !now.contains_key(id));
    let mut wanted = ids(new);
    wanted.retain(|id| now.get(id) != Some(&1) && !never.contains(id));
    Ok(wanted)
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
