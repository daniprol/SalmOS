//! Colors, letters and widths.

use super::*;
use crate::{Look, Side, open};

fn look(at: &str, look: &Look) -> Step {
    Step::Look { sheet: "Sales".into(), at: Place::parse(at).unwrap(), look: look.clone() }
}

/// The looks of the first cells after `steps`.
fn looks(file: &[u8]) -> Vec<Look> {
    let opened = open(file).unwrap();
    opened.sheets[0].cells.iter().map(|cell| opened.looks[cell.look].clone()).collect()
}

const TWO: &str = r#"<row r="1"><c r="A1" s="1"><v>1</v></c><c r="B1"><v>1</v></c></row>"#;

#[test]
fn a_cell_gets_the_look_that_it_was_given() {
    let usual = Look::default();
    let all = [
        Look { bold: true, ink: Some(0xff8800), ..usual.clone() },
        Look { format: Some("0.0 \"kg\"".into()), ground: Some(0x00ff10), ..usual.clone() },
        Look {
            italic: true,
            underlined: true,
            struck: true,
            side: Some(Side::Center),
            ..usual.clone()
        },
        usual.clone(),
    ];
    let mut file = file(TWO, &[]);
    for new in &all {
        file = save(&file, &[look("A1", new), look("B1", new)], Calculator::Excel).unwrap().bytes;
        assert_eq!(looks(&file), [new.clone(), new.clone()]);
    }
    let styles = part(&file, "xl/styles.xml");
    // Letters keep their size and their name.
    has(&styles, r#"<font><b/><sz val="11"/><color rgb="FFFF8800"/><name val="Calibri"/></font>"#);
    has(&styles, r#"<fonts count="#);
}

#[test]
fn colors_of_a_theme_are_found() {
    let styles = format!(
        r#"<styleSheet {MAIN}><fonts><font><color theme="1"/></font><font><u val="none"/><color theme="4" tint="-0.5"/></font></fonts><fills><fill/><fill><patternFill patternType="solid"><fgColor indexed="13"/></patternFill></fill></fills><cellXfs><xf fontId="0"/><xf fontId="1" fillId="1"/></cellXfs></styleSheet>"#
    );
    let colors: String = [
        "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5",
        "accent6", "hlink", "folHlink",
    ]
    .map(|name| format!(r#"<a:{name}><a:srgbClr val="204060"/></a:{name}>"#))
    .concat();
    let theme = format!(r#"<a:theme xmlns:a="a"><a:clrScheme>{colors}</a:clrScheme></a:theme>"#);
    let kinds = [
        ("worksheet", "worksheets/sheet1.xml"),
        ("worksheet", "worksheets/sheet2.xml"),
        ("styles", "styles.xml"),
        ("theme", "theme.xml"),
    ];
    let parts = [
        ("xl/styles.xml", &*styles),
        ("xl/theme.xml", &theme),
        ("xl/_rels/workbook.xml.rels", &relations(&kinds)),
    ];
    let found = looks(&file(TWO, &parts));
    assert_eq!(found[0], Look { ink: Some(0x102030), ground: Some(0xffff00), ..Look::default() });
    assert_eq!(found[1], Look::default());
}

#[test]
fn only_some_columns_get_another_width() {
    let sheet = format!(
        r#"<worksheet {MAIN}><cols><col min="2" max="5" width="9" style="1"/></cols><sheetData/></worksheet>"#
    );
    let width = |first, last| Step::Width { sheet: "Sales".into(), first, last, width: 20.0 };
    let old = file("", &[("xl/worksheets/sheet1.xml", &sheet)]);
    let xml = changed(&old, &[width(0, 2)]);
    has(
        &xml,
        r#"<cols><col min="1" max="1" width="20" customWidth="1"/><col min="2" max="3" width="20" style="1" customWidth="1"/><col min="4" max="5" width="9" style="1"/></cols>"#,
    );
    let xml = changed(&file("", &[]), &[width(3, 3)]);
    has(&xml, r#"<cols><col min="4" max="4" width="20" customWidth="1"/></cols><sheetData>"#);
}
