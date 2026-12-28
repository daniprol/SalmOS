//! What people have written about the text, which is in parts of its own: one with the notes, and one that says which note
//! answers which, and what is done. [`crate::anchors`] has their places in the text.

use std::collections::{BTreeMap, BTreeSet};

use os_core::Line;
use os_core::document::{Comment, Note};
use os_office::Unreadable;
use os_office::package::Package;
use os_office::relations::{add_part, relations};
use os_office::xml::{self, Tag, escaped, find_all, insert_after, replace};

use crate::Refused;
use crate::props::attribute_of;
use crate::writing::{KIND, MAIN, RELATIONS};

/// The part that says which note answers which. Word has it since 2013.
const MORE: &str = "commentsExtended";
const MORE_KIND: &str = "http://schemas.microsoft.com/office/2011/relationships/commentsExtended";
const MORE_NAMES: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
/// The names of paragraphs, by which it knows the notes.
const PARAGRAPH_NAMES: &str = "http://schemas.microsoft.com/office/word/2010/wordml";

/// All that a file has, whether its place in the text is known or not.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Comments {
    found: BTreeMap<u32, Found>,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Found {
    note: Note,
    /// Its place among all in the file, where answers come in their order.
    order: usize,
    /// The name of its last paragraph, if it has one.
    paragraph: Option<String>,
    /// The note that this one answers.
    answers: Option<u32>,
    is_done: bool,
}

/// What is different in the new lines of a file.
#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    /// The notes that are gone.
    pub gone: BTreeSet<u32>,
    /// New ones, each with the one that it answers.
    come: Vec<(Note, Option<u32>)>,
    /// The comments that are done now, or not any more, with all their notes.
    done: BTreeMap<u32, bool>,
}

impl Comments {
    pub fn read(package: &mut Package, part: &str) -> Result<Self, Unreadable> {
        let mut found = BTreeMap::new();
        let mut names = BTreeMap::new();
        let xml = part_of(package, part, "comments")?.1;
        for (order, it) in find_all(&xml, "comment")?.into_iter().enumerate() {
            let Some(id) = attribute_of(&it.tag, "id").and_then(|id| id.parse::<u32>().ok()) else {
                continue;
            };
            let about = |name| attribute_of(&it.tag, name).unwrap_or_default().to_string();
            let paragraphs = find_all(it.inner, "p")?;
            let texts = paragraphs.iter().map(|it| words_of(it.inner));
            let text = texts.collect::<Result<Vec<_>, _>>()?.join("\n");
            let paragraph = paragraphs.last().and_then(|it| attribute_of(&it.tag, "paraId"));
            let paragraph = paragraph.map(String::from);
            names.extend(paragraph.iter().map(|name: &String| (name.clone(), id)));
            let note = Note { id, who: about("author"), when: about("date"), text };
            found.insert(id, Found { note, order, paragraph, ..Found::default() });
        }
        for it in find_all(&part_of(package, part, MORE)?.1, "commentEx")? {
            let named = |name| attribute_of(&it.tag, name).and_then(|it| names.get(it)).copied();
            let Some(found) = named("paraId").and_then(|id| found.get_mut(&id)) else { continue };
            found.answers = named("paraIdParent").filter(|parent| *parent != found.note.id);
            found.is_done =
                attribute_of(&it.tag, "done").is_some_and(|it| it == "1" || it == "true");
        }
        Ok(Comments { found })
    }

    /// The note that everything began with. Answers to answers belong to it too.
    fn first(&self, id: u32) -> u32 {
        let next = |id: &u32| self.found.get(id).and_then(|it| it.answers);
        let above = std::iter::successors(Some(id), next).take(self.found.len() + 1);
        above.last().unwrap_or(id)
    }

    /// A comment with all its answers, for the note that is at this place. `None` for an answer, which is with its comment.
    pub fn at(&self, id: u32, from: usize, to: usize) -> Option<Comment> {
        let first = self.found.get(&id).filter(|it| it.answers.is_none())?;
        let answers = self.found.iter().filter(|(it, _)| **it != id && self.first(**it) == id);
        let mut answers: Vec<&Found> = answers.map(|(_, it)| it).collect();
        answers.sort_by_key(|it| it.order);
        let notes = [first].into_iter().chain(answers).map(|it| it.note.clone()).collect();
        Some(Comment { from, to, is_done: first.is_done, notes })
    }

    /// What is different between the comments of two versions of the lines.
    pub fn changes(&self, old: &[Line], new: &[Line]) -> Result<Changes, Refused> {
        let before: BTreeMap<u32, &Comment> = all_in(old).map(|it| (it.id(), it)).collect();
        let now: BTreeMap<u32, &Comment> = all_in(new).map(|it| (it.id(), it)).collect();
        let ids = |all: &BTreeMap<u32, &Comment>| -> BTreeSet<u32> {
            all.values().flat_map(|it| it.notes.iter().map(|note| note.id)).collect()
        };
        let (known, wanted) = (ids(&before), ids(&now));
        let mut changes = Changes { gone: &known - &wanted, ..Changes::default() };
        for (id, comment) in &now {
            for (at, note) in comment.notes.iter().enumerate() {
                if known.contains(&note.id) {
                    continue;
                }
                if self.found.contains_key(&note.id) {
                    return Err(Refused::Lost("a comment that is not in the text".into()));
                }
                changes.come.push((note.clone(), (at > 0).then_some(*id)));
            }
            let was_done = before.get(id).is_some_and(|it| it.is_done);
            if was_done != comment.is_done {
                changes.done.insert(*id, comment.is_done);
            }
        }
        Ok(changes)
    }

    /// Changes the parts of the file. The places in the text are not its business.
    pub fn write(
        self,
        package: &mut Package,
        part: &str,
        changes: &Changes,
    ) -> Result<(), Refused> {
        if *changes == Changes::default() {
            return Ok(());
        }
        let (name, mut notes) = part_of(package, part, "comments")?;
        if notes.is_empty() {
            notes = format!(r#"<w:comments xmlns:w="{MAIN}"></w:comments>"#);
        }
        let gone = |id: Option<&str>| {
            id.and_then(|id| id.parse().ok()).is_some_and(|id| changes.gone.contains(&id))
        };
        notes = replace(&notes, "comment", |it| {
            Ok::<_, Unreadable>(gone(attribute_of(&it.tag, "id")).then(String::new))
        })?;
        let prefix = xml::root(&notes)?.sibling("");
        let come = changes.come.iter().map(|(note, _)| new_note(note, &prefix));
        notes = insert_after(&notes, &["comment"], &come.collect::<String>())?;

        // The names of the paragraphs that the other part has to know.
        let of_gone = changes.gone.iter().filter_map(|id| self.found[id].paragraph.clone());
        let of_gone: Vec<String> = of_gone.collect();
        let mut more = self.clone();
        for (note, answers) in &changes.come {
            let it = Found { note: note.clone(), answers: *answers, ..Found::default() };
            more.found.insert(note.id, it);
        }
        changes.gone.iter().for_each(|id| drop(more.found.remove(id)));
        for (id, is_done) in &changes.done {
            let all: Vec<u32> =
                more.found.keys().copied().filter(|it| more.first(*it) == *id).collect();
            all.iter().for_each(|id| {
                more.found.entry(*id).and_modify(|it| it.is_done = *is_done);
            });
        }
        more.name_paragraphs(&mut notes, &package.read(part)?)?;
        store(package, part, ["comments", &format!("{RELATIONS}/comments")], &name, notes)?;
        forget(package, part, [MORE, "commentEx", "paraId"], &of_gone)?;
        let durable = forget(package, part, ["commentsIds", "commentId", "paraId"], &of_gone)?;
        forget(package, part, ["commentsExtensible", "commentExtensible", "durableId"], &durable)?;
        more.write_more(&self, package, part)
    }

    /// Gives a name to the last paragraph of each note that has none, when somebody has to know it.
    fn name_paragraphs(&mut self, notes: &mut String, text: &str) -> Result<(), Refused> {
        let is_answered: BTreeSet<u32> = self.found.values().filter_map(|it| it.answers).collect();
        let needs = |id: &u32, it: &Found| {
            it.paragraph.is_none()
                && (it.answers.is_some() || it.is_done || is_answered.contains(id))
        };
        let nameless: Vec<u32> =
            self.found.iter().filter(|(id, it)| needs(id, it)).map(|(id, _)| *id).collect();
        for id in nameless {
            // Word wants them below 0x80000000.
            let names =
                (0..).map(|more| format!("{:08X}", (0x5a00_0000 + id + more) & 0x7fff_ffff));
            let is_free = |name: &String| !notes.contains(name) && !text.contains(name);
            let Some(name) = names.into_iter().find(is_free) else { continue };
            let mut is_named = false;
            *notes = replace(notes, "comment", |it| {
                if attribute_of(&it.tag, "id") != Some(&id.to_string()) {
                    return Ok::<_, Unreadable>(None);
                }
                let count = find_all(it.inner, "p")?.len();
                let mut at = 0;
                let inner = replace(it.inner, "p", |p| {
                    at += 1;
                    let tag =
                        p.tag.clone().with("xmlns:w14", PARAGRAPH_NAMES).with("w14:paraId", &name);
                    Ok::<_, Unreadable>((at == count).then(|| tag.around(p.inner)))
                })?;
                is_named = count > 0;
                Ok(Some(it.tag.clone().around(&inner)))
            })?;
            if !is_named {
                return Err(Refused::Lost("a comment without a text".into()));
            }
            self.found.entry(id).and_modify(|it| it.paragraph = Some(name));
        }
        Ok(())
    }

    /// Says which note answers which, and what is done, where `old` says something else.
    fn write_more(&self, old: &Comments, package: &mut Package, part: &str) -> Result<(), Refused> {
        let is_new = |id: &u32, it: &Found| {
            let old = old.found.get(id);
            old.map_or(it.answers.is_some() || it.is_done, |old| {
                (old.answers, old.is_done) != (it.answers, it.is_done)
            })
        };
        // The one that it answers has to be there too.
        let mut wanted: BTreeSet<u32> = BTreeSet::new();
        for (id, it) in self.found.iter().filter(|(id, it)| is_new(id, it)) {
            wanted.insert(*id);
            wanted.extend(it.answers);
        }
        if wanted.is_empty() {
            return Ok(());
        }
        let (name, mut xml) = part_of(package, part, MORE)?;
        if xml.is_empty() {
            xml = format!(r#"<w15:commentsEx xmlns:w15="{MORE_NAMES}"></w15:commentsEx>"#);
        }
        let tag = Tag::new(&xml::root(&xml)?.sibling("commentEx"));
        let own = |name: &str| tag.sibling(name);
        let mut added = String::new();
        for it in wanted.iter().filter_map(|id| self.found.get(id)) {
            let Some(paragraph) = &it.paragraph else { continue };
            let is_done = if it.is_done { "1" } else { "0" };
            let mut is_there = false;
            xml = replace(&xml, "commentEx", |it| {
                if attribute_of(&it.tag, "paraId") != Some(paragraph) {
                    return Ok::<_, Unreadable>(None);
                }
                is_there = true;
                Ok(Some(it.tag.clone().with(&own("done"), is_done).around(it.inner)))
            })?;
            if !is_there {
                let mut tag = tag.clone().with(&own("paraId"), paragraph);
                let first = it.answers.and_then(|id| self.found.get(&id)?.paragraph.as_ref());
                if let Some(first) = first {
                    tag.set(&own("paraIdParent"), first);
                }
                added += &tag.with(&own("done"), is_done).around("");
            }
        }
        let xml = insert_after(&xml, &["commentEx"], &added)?;
        store(package, part, [MORE, MORE_KIND], &name, xml)
    }
}

pub fn all_in(lines: &[Line]) -> impl Iterator<Item = &Comment> {
    lines.iter().flat_map(|line| &line.comments)
}

/// The words in a paragraph of a note.
fn words_of(paragraph: &str) -> Result<String, Unreadable> {
    let mut words = String::new();
    let mut pieces = xml::Pieces::new(paragraph);
    while let Some(piece) = pieces.read()? {
        match piece.name() {
            "t" => words += &xml::text(pieces.element(&piece)?.inner)?,
            "tab" | "br" | "cr" => words.push(' '),
            "delText" | "del" | "pPr" | "rPr" => drop(pieces.element(&piece)?),
            _ => {}
        }
    }
    Ok(words)
}

fn new_note(note: &Note, p: &str) -> String {
    let initials: String =
        note.who.split_whitespace().filter_map(|name| name.chars().next()).take(3).collect();
    let lines = note.text.split('\n').map(|line| {
        format!(r#"<{p}p><{p}r><{p}t xml:space="preserve">{}</{p}t></{p}r></{p}p>"#, escaped(line))
    });
    let mut tag = Tag::new(&format!("{p}comment"))
        .with(&format!("{p}id"), note.id)
        .with(&format!("{p}author"), &note.who);
    if !note.when.is_empty() {
        tag.set(&format!("{p}date"), &note.when);
    }
    tag.with(&format!("{p}initials"), initials).around(&lines.collect::<String>())
}

/// The name and the XML of a part that the text uses. Both are empty when there is none.
fn part_of(package: &mut Package, part: &str, kind: &str) -> Result<(String, String), Unreadable> {
    let found = relations(package, part)?.into_iter().find(|it| it.kind == kind);
    match found.and_then(|it| it.part).filter(|name| package.has(name)) {
        Some(name) => Ok((name.clone(), package.read(&name)?)),
        None => Ok(Default::default()),
    }
}

/// Takes away what another part says about some notes. The answer is by which names a third one knows them.
fn forget(
    package: &mut Package,
    part: &str,
    [kind, element, by]: [&str; 3],
    gone: &[String],
) -> Result<Vec<String>, Unreadable> {
    let (name, xml) = part_of(package, part, kind)?;
    let mut others = Vec::new();
    if xml.is_empty() || gone.is_empty() {
        return Ok(others);
    }
    let xml = replace(&xml, element, |it| {
        let is_gone = attribute_of(&it.tag, by).is_some_and(|by| gone.iter().any(|it| it == by));
        if is_gone {
            others.extend(attribute_of(&it.tag, "durableId").map(String::from));
        }
        Ok::<_, Unreadable>(is_gone.then(String::new))
    })?;
    package.write(&name, xml)?;
    Ok(others)
}

/// Writes a part, which is a new one when it has no name yet.
fn store(
    package: &mut Package,
    part: &str,
    [kind, relation]: [&str; 2],
    name: &str,
    xml: String,
) -> Result<(), Refused> {
    if !name.is_empty() {
        return Ok(package.write(name, xml)?);
    }
    let folder = part.rsplit_once('/').map_or(String::new(), |(folder, _)| format!("{folder}/"));
    let content = format!("{KIND}.{kind}+xml");
    add_part(package, part, &format!("{folder}{kind}.xml"), [relation, &content], xml)?;
    Ok(())
}
