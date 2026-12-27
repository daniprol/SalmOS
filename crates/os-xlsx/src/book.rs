//! The sheets of a file, and which part belongs to which.

use crate::Refused;
use crate::broken;
use crate::package::{Package, plain};
use crate::reference::same_sheet;
use crate::xml::{self, Tag, find_all};
pub use os_office::relations::{Relation, relations};
use os_office::relations::{TYPES, add_part, relations_of};

pub struct Book<'a> {
    pub package: Package<'a>,
    /// The name of the part that lists the sheets.
    pub workbook: String,
    /// In their order.
    pub sheets: Vec<Sheet>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub part: String,
    /// It has cells. Some sheets are only a chart.
    pub has_cells: bool,
}

impl<'a> Book<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, Refused> {
        let mut package = Package::open(bytes)?;
        if package.names().iter().any(|name| name.starts_with("_xmlsignatures/")) {
            return Err(Refused::Signed);
        }
        let workbook = relations(&mut package, "")?
            .into_iter()
            .find(|relation| relation.kind == "officeDocument")
            .and_then(|relation| relation.part)
            .ok_or_else(|| broken("it has no workbook"))?;
        let parts = relations(&mut package, &workbook)?;
        let mut sheets: Vec<Sheet> = Vec::new();
        for sheet in find_all(&package.read(&workbook)?, "sheet")? {
            let relation = parts.iter().find(|part| Some(part.id.as_str()) == sheet.tag.relation());
            let (Some(name), Some(relation)) = (sheet.tag.get("name"), relation) else {
                return Err(broken("a sheet has no part"));
            };
            let part = relation.part.clone().ok_or_else(|| broken("a sheet is in another file"))?;
            if sheets.iter().any(|other| same_sheet(&other.name, name) || other.part == part) {
                return Err(broken("two sheets are the same"));
            }
            sheets.push(Sheet { name: name.into(), part, has_cells: relation.kind == "worksheet" });
        }
        Ok(Self { package, workbook, sheets })
    }

    /// The sheet with cells that is called `name`.
    pub fn sheet(&self, name: &str) -> Result<Sheet, Refused> {
        let is_it = |sheet: &&Sheet| sheet.has_cells && same_sheet(&sheet.name, name);
        self.sheets.iter().find(is_it).cloned().ok_or_else(|| Refused::NoSheet(name.into()))
    }

    /// Everything that `part` uses, directly or not, such as the drawings of a sheet and their charts.
    pub fn used_by(&mut self, part: &str) -> Result<Vec<Relation>, Refused> {
        let mut used: Vec<Relation> = Vec::new();
        let mut open = vec![part.to_string()];
        while let Some(part) = open.pop() {
            for relation in relations(&mut self.package, &part)? {
                let Some(name) = relation.part.clone() else { continue };
                let is_known = used.iter().any(|other| other.part.as_ref() == Some(&name));
                // Pivot tables use the workbook's caches, which are not only theirs.
                if !is_known && name != self.workbook && relation.kind != "pivotCacheDefinition" {
                    open.push(name);
                    used.push(relation);
                }
            }
        }
        Ok(used)
    }

    /// Adds a part that `from` uses, and gives the id of the relation.
    pub fn add_part(
        &mut self,
        from: &str,
        name: &str,
        kinds: [&str; 2],
        xml: String,
    ) -> Result<String, Refused> {
        Ok(add_part(&mut self.package, from, name, kinds, xml)?)
    }

    /// Takes away the order in which Excel calculated last time. It names cells with formulas, so it is wrong
    /// after most changes, and Excel makes a new one.
    pub fn forget_calculation_order(&mut self) -> Result<(), Refused> {
        let workbook = self.workbook.clone();
        let all = relations(&mut self.package, &workbook)?;
        let Some(chain) = all.into_iter().find(|relation| relation.kind == "calcChain") else {
            return Ok(());
        };
        let Some(part) = chain.part else { return Ok(()) };
        self.remove_relation(&workbook, &chain.id)?;
        self.remove_parts(&[part])
    }

    /// `from` doesn't use the part with this id any more.
    pub fn remove_relation(&mut self, from: &str, id: &str) -> Result<(), Refused> {
        let list = relations_of(from);
        let relations = xml::replace(&self.package.read(&list)?, "Relationship", |element| {
            Ok((element.tag.get("Id") == Some(id)).then(String::new))
        })?;
        Ok(self.package.write(&list, relations)?)
    }

    /// Takes parts out that nobody uses, with what they say about others.
    pub fn remove_parts(&mut self, parts: &[String]) -> Result<(), Refused> {
        let types = xml::replace(&self.package.read(TYPES)?, "Override", |element| {
            let name = element.tag.get("PartName").map(plain);
            Ok(name.is_some_and(|name| parts.contains(&name)).then(String::new))
        })?;
        self.package.write(TYPES, types)?;
        for part in parts {
            self.package.remove(part);
            self.package.remove(&relations_of(part));
        }
        Ok(())
    }

    /// Tells Excel to calculate everything when it opens the file.
    pub fn calculate_on_opening(&mut self) -> Result<(), Refused> {
        let old = self.package.read(&self.workbook)?;
        let mut is_there = false;
        let mut new = xml::replace(&old, "calcPr", |element| {
            is_there = true;
            Ok(Some(element.tag.clone().with("fullCalcOnLoad", 1).around(element.inner)))
        })?;
        if !is_there {
            let name = find_all(&old, "sheets")?.first().map(|sheets| sheets.tag.sibling("calcPr"));
            let tag = Tag::new(&name.unwrap_or("calcPr".into())).with("fullCalcOnLoad", 1);
            let before = ["sheets", "functionGroups", "externalReferences", "definedNames"];
            new = xml::insert_after(&old, &before, &tag.around(""))?;
        }
        Ok(self.package.write(&self.workbook, new)?)
    }
}
