//! Each test builds a small file, does something to it and looks at the parts of the new one.

mod cells;
mod formulas;
mod hostile;
mod live;
mod looks;
mod moving;
mod open;
mod removing;
mod results;

use std::io::{Cursor, Write};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::package::Package;
use crate::{Area, Axis, Calculator, Content, Place, Refused, Saved, Shift, Step, save};

const MAIN: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A file with the sheets `Sales` and `Other`. A part in `parts` comes in addition, or instead of the usual one.
fn file(cells: &str, parts: &[(&str, &str)]) -> Vec<u8> {
    let sheet =
        |inner: &str| format!("<worksheet {MAIN}><sheetData>{inner}</sheetData></worksheet>");
    let relation = |id: &str, kind: &str, target: &str| {
        format!(r#"<Relationship Id="{id}" Type="{RELATIONS}/{kind}" Target="{target}"/>"#)
    };
    let list = |inner: String| {
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{inner}</Relationships>"#
        )
    };
    let kind = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    let mut all: Vec<(String, String)> = [
        ("[Content_Types].xml", format!(
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{kind}.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{kind}.worksheet+xml"/><Override PartName="/xl/worksheets/sheet2.xml" ContentType="{kind}.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="{kind}.styles+xml"/></Types>"#
        )),
        ("_rels/.rels", list(relation("rId1", "officeDocument", "xl/workbook.xml"))),
        ("xl/workbook.xml", format!(
            r#"<workbook {MAIN}><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/><sheet name="Other" sheetId="2" r:id="rId2"/></sheets></workbook>"#
        )),
        ("xl/_rels/workbook.xml.rels", list(
            relation("rId1", "worksheet", "worksheets/sheet1.xml")
                + &relation("rId2", "worksheet", "worksheets/sheet2.xml")
                + &relation("rId3", "styles", "styles.xml"),
        )),
        ("xl/styles.xml", format!(
            r#"<styleSheet {MAIN}><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="1"><fill><patternFill patternType="none"/></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="14" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#
        )),
        ("xl/worksheets/sheet1.xml", sheet(cells)),
        ("xl/worksheets/sheet2.xml", sheet("")),
    ]
    .map(|(name, part)| (name.into(), part))
    .into();
    for (name, part) in parts {
        all.retain(|(other, _)| other != name);
        all.push((name.to_string(), part.to_string()));
    }
    zipped(&all)
}

fn zipped(parts: &[(String, String)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, part) in parts {
        writer.start_file(name.as_str(), SimpleFileOptions::default()).unwrap();
        writer.write_all(part.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// The first sheet as a whole, with `behind` after its cells.
fn sheet(cells: &str, behind: &str) -> String {
    format!("<worksheet {MAIN}><sheetData>{cells}</sheetData>{behind}</worksheet>")
}

/// What uses other parts, as pairs of a kind and a target.
fn relations(all: &[(&str, &str)]) -> String {
    let all = all.iter().enumerate().map(|(number, (kind, target))| {
        format!(
            r#"<Relationship Id="rId{}" Type="{RELATIONS}/{kind}" Target="{target}"/>"#,
            number + 1
        )
    });
    let namespace = "http://schemas.openxmlformats.org/package/2006/relationships";
    format!(r#"<Relationships xmlns="{namespace}">{}</Relationships>"#, all.collect::<String>())
}

fn part(file: &[u8], name: &str) -> String {
    Package::open(file).unwrap().read(name).unwrap()
}

fn first_sheet(file: &[u8]) -> String {
    part(file, "xl/worksheets/sheet1.xml")
}

fn set(at: &str, content: Content) -> Step {
    Step::Set { sheet: "Sales".into(), at: Place::parse(at).unwrap(), content }
}

fn formula(at: &str, formula: &str) -> Step {
    set(at, Content::Formula(formula.into()))
}

fn area(text: &str) -> Area {
    Area::parse(text).unwrap()
}

/// `at` counts from 0.
fn insert(axis: Axis, at: u32, count: u32) -> Step {
    Step::Shift { sheet: "Sales".into(), shift: Shift { axis, at, count, removes: false } }
}

fn remove(axis: Axis, at: u32, count: u32) -> Step {
    Step::Shift { sheet: "Sales".into(), shift: Shift { axis, at, count, removes: true } }
}

fn saved(file: &[u8], steps: &[Step]) -> Saved {
    save(file, steps, Calculator::IronCalc).unwrap()
}

/// The first sheet after `steps`, without any results.
fn changed(file: &[u8], steps: &[Step]) -> String {
    first_sheet(&save(file, steps, Calculator::Excel).unwrap().bytes)
}

fn refused(file: &[u8], step: Step) -> Refused {
    save(file, &[step], Calculator::Excel).unwrap_err()
}

#[track_caller]
fn has(xml: &str, wanted: &str) {
    assert!(xml.contains(wanted), "no `{wanted}` in {xml}");
}
