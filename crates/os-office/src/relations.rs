//! Which part of a file uses which others, and new parts.

use crate::package::{Package, plain};
use crate::xml::{self, Tag, find_all};
use crate::{Unreadable, broken};

/// The part that says what kind each part is.
pub const TYPES: &str = "[Content_Types].xml";
const NAMES: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// One part says that it uses another one.
#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
    pub id: String,
    /// The last word of its type, such as `worksheet`.
    pub kind: String,
    /// The name of the other part. `None` for something outside of the file.
    pub part: Option<String>,
}

/// Adds a part that `from` uses, and gives the id of the relation.
pub fn add_part(
    package: &mut Package,
    from: &str,
    name: &str,
    [relation, content]: [&str; 2],
    part: impl Into<Vec<u8>>,
) -> Result<String, Unreadable> {
    package.write(name, part)?;
    let types = package.read(TYPES)?;
    if let Some(types) = with_type(&types, name, content)? {
        package.write(TYPES, types)?;
    }

    let list = relations_of(from);
    let nothing = || format!("<Relationships xmlns=\"{NAMES}\"></Relationships>");
    let old = if package.has(&list) { package.read(&list)? } else { nothing() };
    let ids = relations(package, from)?;
    let mut number = ids.len() + 1;
    while ids.iter().any(|other| other.id == format!("rId{number}")) {
        number += 1;
    }
    let id = format!("rId{number}");
    let entry = Tag::new("Relationship")
        .with("Id", &id)
        .with("Type", relation)
        .with("Target", format!("/{name}"));
    package.write(&list, xml::insert_after(&old, &["Relationship"], &entry.around(""))?)?;
    Ok(id)
}

/// The list of types with that of a new part. `None` when it says that already. Everything but XML gets its type from
/// the ending of its name, as Office does it.
fn with_type(types: &str, name: &str, content: &str) -> Result<Option<String>, Unreadable> {
    let all = find_all(types, "Types")?;
    let tag = |name: &str| Tag::new(&all.first().map_or(name.into(), |it| it.tag.sibling(name)));
    let ending = name.rsplit('.').next().unwrap_or_default();
    let usual = find_all(types, "Default")?;
    let mut usual = usual
        .iter()
        .filter(|it| it.tag.get("Extension").is_some_and(|it| it.eq_ignore_ascii_case(ending)));
    let usual = usual.next().and_then(|it| it.tag.get("ContentType"));
    if ending != "xml" && usual == Some(content) {
        return Ok(None);
    }
    if ending != "xml" && usual.is_none() {
        let entry = tag("Default").with("Extension", ending).with("ContentType", content);
        return xml::insert_after(types, &["Default"], &entry.around("")).map(Some);
    }
    let entry = tag("Override").with("PartName", format!("/{name}")).with("ContentType", content);
    xml::insert_after(types, &["Default", "Override"], &entry.around("")).map(Some)
}

/// Takes away a part that only `from` uses, by the id of the relation.
pub fn remove_part(package: &mut Package, from: &str, id: &str) -> Result<(), Unreadable> {
    let part = relations(package, from)?.into_iter().find(|it| it.id == id);
    let Some(name) = part.and_then(|it| it.part) else { return Ok(()) };
    let without = |xml: &str, entry: &str, is_it: &dyn Fn(&Tag) -> bool| {
        xml::replace(xml, entry, |it| Ok::<_, Unreadable>(is_it(&it.tag).then(String::new)))
    };
    let list = relations_of(from);
    let xml = package.read(&list)?;
    package.write(&list, without(&xml, "Relationship", &|tag| tag.get("Id") == Some(id))?)?;
    let types = package.read(TYPES)?;
    let is_type = |tag: &Tag| tag.get("PartName").is_some_and(|it| plain(it) == name);
    package.write(TYPES, without(&types, "Override", &is_type)?)?;
    package.remove(&name);
    Ok(())
}

/// The part that says what `part` uses.
pub fn relations_of(part: &str) -> String {
    let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
    plain(&format!("{folder}/_rels/{name}.rels"))
}

/// What `part` uses. An empty name stands for the file itself.
pub fn relations(package: &mut Package, part: &str) -> Result<Vec<Relation>, Unreadable> {
    let list = relations_of(part);
    if !package.has(&list) {
        return Ok(Vec::new());
    }
    let folder = part.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut all = Vec::new();
    for element in find_all(&package.read(&list)?, "Relationship")? {
        let get = |name| element.tag.get(name).unwrap_or_default();
        // Two with the same id would be a riddle, and each program could solve it in its own way.
        if all.iter().any(|other: &Relation| other.id == get("Id")) {
            return Err(broken("two parts have the same id"));
        }
        let is_outside = get("TargetMode").eq_ignore_ascii_case("External");
        all.push(Relation {
            id: get("Id").into(),
            kind: get("Type").rsplit('/').next().unwrap_or_default().into(),
            part: (!is_outside).then(|| resolve(folder, get("Target"))),
        });
    }
    Ok(all)
}

/// The part that `target` names in a relation of a part in `folder`.
fn resolve(folder: &str, target: &str) -> String {
    let target = target.split('#').next().unwrap_or_default().replace('\\', "/");
    let mut path: Vec<&str> = match target.starts_with('/') {
        true => Vec::new(),
        false => folder.split('/').collect(),
    };
    for step in target.split('/') {
        match step {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            step => path.push(step),
        }
    }
    plain(&path.join("/"))
}
