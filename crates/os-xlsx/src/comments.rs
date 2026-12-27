//! What people have written about cells. Older programs have one note for a cell. In newer files people can answer, and
//! then the note in the old place only says that the program is too old to show it.

use std::collections::BTreeMap;

use crate::Refused;
use crate::book::{Book, Sheet, relations};
use crate::open::words;
use crate::place::Place;
use crate::xml::{self, find_all};

/// The comments of a sheet by their cells. Answers are lines below the first one.
pub fn read(book: &mut Book, sheet: &Sheet) -> Result<BTreeMap<Place, String>, Refused> {
    let mut notes = BTreeMap::new();
    let mut talks: BTreeMap<Place, String> = BTreeMap::new();
    let people = people(book)?;
    for relation in relations(&mut book.package, &sheet.part)? {
        let Some(part) = relation.part.filter(|part| book.package.has(part)) else { continue };
        match relation.kind.as_str() {
            "comments" => {
                for note in find_all(&book.package.read(&part)?, "comment")? {
                    let Some(at) = note.tag.get("ref").and_then(Place::parse) else { continue };
                    notes.insert(at, words(note.inner)?.trim().to_string());
                }
            }
            "threadedComment" => {
                for said in find_all(&book.package.read(&part)?, "threadedComment")? {
                    let Some(at) = said.tag.get("ref").and_then(Place::parse) else { continue };
                    let text = find_all(said.inner, "text")?;
                    let text = text.first().map(|text| xml::text(text.inner)).transpose()?;
                    let who = said.tag.get("personId").and_then(|id| people.get(id));
                    let who = who.map(|name| format!("{name}: ")).unwrap_or_default();
                    let talk = talks.entry(at).or_default();
                    if !talk.is_empty() {
                        talk.push('\n');
                    }
                    talk.push_str(&(who + text.unwrap_or_default().trim()));
                }
            }
            _ => {}
        }
    }
    notes.extend(talks);
    notes.retain(|_, text| !text.is_empty());
    Ok(notes)
}

/// The names of those who write comments, by their ids.
fn people(book: &mut Book) -> Result<BTreeMap<String, String>, Refused> {
    let mut people = BTreeMap::new();
    let workbook = book.workbook.clone();
    for relation in relations(&mut book.package, &workbook)? {
        let part = relation.part.filter(|part| relation.kind == "person" && book.package.has(part));
        let Some(part) = part else { continue };
        for person in find_all(&book.package.read(&part)?, "person")? {
            if let (Some(id), Some(name)) = (person.tag.get("id"), person.tag.get("displayName")) {
                people.insert(id.into(), name.into());
            }
        }
    }
    Ok(people)
}
