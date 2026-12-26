//! A page as Chromium describes it, and what becomes of it.

use os_core::PagePart;
use os_core::page::{PageLink, PageOption, Words};
use serde_json::{Value, json};

use super::{SECTION_PARTS, clean, empty_fields, picture, sections, tool};

/// A node of the accessibility tree, with its children inside.
fn node(id: u64, role: &str, name: &str, children: Vec<Value>) -> Value {
    json!({ "id": id, "role": role, "name": name, "children": children })
}

fn text(name: &str) -> Value {
    node(1000, "StaticText", name, vec![])
}

fn block(id: u64, children: Vec<Value>) -> Value {
    node(id, "block", "", children)
}

fn link(id: u64, name: &str, url: &str) -> Value {
    with(node(id, "link", name, vec![text(name)]), "url", json!(url))
}

fn with(mut node: Value, property: &str, value: Value) -> Value {
    node["properties"][property] = value;
    node
}

fn valued(mut node: Value, value: &str) -> Value {
    node["value"] = json!(value);
    node
}

/// The flat list that Chromium sends.
fn flatten(node: &Value, parent: Option<usize>, list: &mut Vec<Value>) -> usize {
    let id = list.len();
    list.push(Value::Null);
    let children = node["children"].as_array().into_iter().flatten();
    let children: Vec<String> =
        children.map(|child| flatten(child, Some(id), list).to_string()).collect();
    let properties = node["properties"].as_object().into_iter().flatten();
    let properties: Vec<Value> = properties
        .map(|(name, value)| json!({ "name": name, "value": { "value": value } }))
        .collect();
    list[id] = json!({
        "nodeId": id.to_string(),
        "parentId": parent.map(|parent| parent.to_string()),
        "childIds": children,
        "ignored": node["role"] == "block",
        "role": { "value": node["role"] },
        "name": { "value": node["name"] },
        "value": { "value": node["value"] },
        "properties": properties,
        "backendDOMNodeId": node["id"],
    });
    id
}

/// Nodes from 100 to 199 are blocks, and node 66 is a field for a password.
fn read_all(children: Vec<Value>) -> Vec<Vec<PagePart>> {
    let mut nodes = Vec::new();
    flatten(&node(1, "RootWebArea", "", children), None, &mut nodes);
    let ids: Vec<u64> = (100..200).chain([66]).collect();
    let mut attributes = vec![vec![]; 100];
    attributes.push(vec![1, 2]);
    let snapshot = json!({
        "strings": ["block", "type", "password"],
        "documents": [{
            "nodes": { "backendNodeId": ids, "attributes": attributes },
            "layout": { "nodeIndex": (0..100).collect::<Vec<_>>(), "styles": vec![[0]; 100] },
        }],
    });
    sections(json!({ "nodes": nodes }), snapshot)
}

fn read(children: Vec<Value>) -> Vec<PagePart> {
    read_all(children).remove(0)
}

fn plain(text: &str) -> Words {
    Words { text: text.into(), link: None }
}

fn linked(node: u64, text: &str, url: &str) -> Words {
    Words { text: text.into(), link: Some(PageLink { node, url: url.into() }) }
}

fn paragraph(words: Vec<Words>) -> PagePart {
    PagePart::Paragraph { words }
}

#[test]
fn text_and_links_become_headings_and_paragraphs() {
    let parts = read(vec![
        link(9, "Skip to content", "https://a.org/#main"),
        node(2, "heading", "Docs", vec![text("Docs"), link(3, "¶", "https://a.org/#docs")]),
        block(
            100,
            vec![
                text("See "),
                link(4, "the\n guide", "https://a.org/guide"),
                text(", or "),
                link(5, "write", "mailto:me@a.org"),
                node(6, "strong", "", vec![text(" now")]),
                text("."),
            ],
        ),
        block(101, vec![node(7, "ListMarker", "• ", vec![]), block(102, vec![text("One")])]),
        block(103, vec![link(8, "Press", "javascript:go()"), link(9, "Next", "https://a.org/2")]),
    ]);
    assert_eq!(
        parts,
        [
            PagePart::Heading { words: vec![plain("Docs")] },
            paragraph(vec![
                plain("See "),
                linked(4, "the guide", "https://a.org/guide"),
                plain(", or write now."),
            ]),
            paragraph(vec![plain("• One")]),
            paragraph(vec![
                linked(8, "Press", ""),
                plain(" · "),
                linked(9, "Next", "https://a.org/2")
            ]),
        ]
    );
}

#[test]
fn code_keeps_its_spaces_and_lines() {
    let raw = block(100, vec![text("\nif a:\n    b()\n")]);
    // An editor that has a block for every line and buttons in the code.
    let line = |id, children| block(id, children);
    let editor = node(
        2,
        "code",
        "",
        vec![
            line(101, vec![text("let a = "), node(3, "button", "make", vec![]), text("();")]),
            line(102, vec![text("  a")]),
        ],
    );
    let code = |text: &str| PagePart::Code { text: text.into() };
    assert_eq!(read(vec![raw]), [code("if a:\n    b()")]);
    assert_eq!(read(vec![editor]), [code("let a = make();\n  a")]);
}

#[test]
fn a_form_becomes_fields() {
    let parts = read(vec![
        node(2, "LabelText", "", vec![text("Name: ")]),
        valued(node(3, "textbox", "Name", vec![]), "Ann"),
        with(node(4, "textbox", "Message", vec![]), "multiline", json!(true)),
        with(node(5, "checkbox", "News", vec![]), "checked", json!("true")),
        with(node(6, "radio", "Red", vec![]), "checked", json!("false")),
        with(node(7, "radio", "Blue", vec![]), "checked", json!("true")),
        node(
            8,
            "combobox",
            "Size",
            vec![node(
                9,
                "MenuListPopup",
                "",
                vec![
                    node(10, "option", "Small", vec![]),
                    with(node(11, "option", "Large", vec![]), "selected", json!(true)),
                ],
            )],
        ),
        with(node(12, "button", "Send", vec![]), "disabled", json!(true)),
        node(13, "button", "", vec![]),
    ]);
    let option = |node, label: &str| PageOption { node, label: label.into() };
    assert_eq!(
        parts,
        [
            PagePart::Field { node: 3, label: "Name".into(), value: "Ann".into(), long: false },
            PagePart::Field { node: 4, label: "Message".into(), value: "".into(), long: true },
            PagePart::Check { node: 5, label: "News".into(), checked: true },
            PagePart::Choice {
                label: "".into(),
                options: vec![option(6, "Red"), option(7, "Blue")],
                selected: Some(1),
                open: true,
            },
            PagePart::Choice {
                label: "Size".into(),
                options: vec![option(10, "Small"), option(11, "Large")],
                selected: Some(1),
                open: false,
            },
            PagePart::Button { node: 12, label: "Send".into(), disabled: true },
        ]
    );
}

#[test]
fn a_field_for_a_password_is_not_offered() {
    let parts = read(vec![valued(node(66, "textbox", "Password", vec![]), "••••")]);
    assert!(matches!(&parts[..], [PagePart::Missing { text }] if text.ends_with("Password")));
}

#[test]
fn the_navigation_becomes_a_menu_unless_it_is_too_long() {
    let links = |count| (0..count).map(|id| link(id, "Page", "https://a.org/")).collect::<Vec<_>>();
    let page = |count| read(vec![node(2, "navigation", "Main", links(count)), text("Hello")]);
    let short = page(3);
    assert!(
        matches!(&short[0], PagePart::Menu { label, links } if label == "Main" && links.len() == 3)
    );
    assert_eq!(short[1], paragraph(vec![plain("Hello")]));
    assert_eq!(page(30)[0], paragraph(vec![plain("Hello")]), "the page comes first");
}

#[test]
fn a_table_with_long_cells_or_controls_becomes_paragraphs() {
    let row = |role: &str, a: Vec<Value>, b: Vec<Value>| {
        node(2, "row", "", vec![node(3, role, "", a), node(4, role, "", b)])
    };
    let header = row("columnheader", vec![text("City")], vec![text("People")]);
    let madrid = link(5, "Madrid", "https://a.org/madrid");
    let table = |cell| {
        let rows = vec![header.clone(), row("cell", vec![madrid.clone()], vec![cell])];
        read(vec![node(6, "table", "", vec![node(7, "rowgroup", "", rows)])])
    };
    let short = table(text("3 million"));
    let [PagePart::Table { headers, rows }] = &short[..] else { panic!("{short:?}") };
    assert_eq!(headers, &["City", "People"]);
    assert_eq!(rows[0].cells, ["Madrid", "3 million"]);
    assert_eq!(rows[0].link, Some(PageLink { node: 5, url: "https://a.org/madrid".into() }));

    let long = "many people ".repeat(9);
    let expected =
        vec![linked(5, "Madrid", "https://a.org/madrid"), plain(" "), plain(long.trim())];
    let words = |part: &PagePart| match part {
        PagePart::Paragraph { words } => words.iter().map(|it| it.text.clone()).collect::<String>(),
        other => panic!("{other:?}"),
    };
    let parts = table(text(&long));
    assert_eq!(words(&parts[0]), "City People");
    assert_eq!(words(&parts[1]), words(&paragraph(expected)));
    assert!(matches!(
        table(node(8, "button", "Buy", vec![])).last(),
        Some(PagePart::Button { .. })
    ));
}

#[test]
fn what_somebody_typed_can_be_left_out() {
    let field = |id, role: &str, properties: Value| {
        json!({
            "nodeId": id, "parentId": "1", "childIds": ["9"], "backendDOMNodeId": 5,
            "role": { "value": role }, "name": { "value": "Name" }, "value": { "value": "typed" },
            "properties": properties,
        })
    };
    let editable = json!([{ "name": "editable", "value": { "value": "plaintext" } }]);
    let mut tree = json!({ "nodes": [
        { "nodeId": "1", "childIds": ["2", "3", "4"], "role": { "value": "RootWebArea" } },
        field("2", "textbox", editable.clone()),
        field("3", "generic", editable),
        field("4", "spinbutton", json!([])),
        { "nodeId": "9", "parentId": "3", "role": { "value": "StaticText" },
          "name": { "value": "typed" } },
    ] });
    assert!(format!("{:?}", sections(tree.clone(), json!(null))).contains("typed"));
    empty_fields(&mut tree);
    let parts = sections(tree, json!(null)).remove(0);
    assert_eq!(parts.len(), 2, "both fields are there");
    assert!(!format!("{parts:?}").contains("typed"));
}

#[test]
fn a_long_page_has_sections() {
    let blocks = |count| (0..count).map(|_| block(100, vec![text("a")])).collect::<Vec<_>>();
    let lengths = |count| read_all(blocks(count)).iter().map(Vec::len).collect::<Vec<_>>();
    assert_eq!(lengths(0), [0]);
    assert_eq!(lengths(SECTION_PARTS), [SECTION_PARTS]);
    assert_eq!(lengths(SECTION_PARTS + 1), [SECTION_PARTS, 1]);
    let long = (0..10).map(|_| block(100, vec![text(&"word ".repeat(700))])).collect();
    assert_eq!(read_all(long).len(), 2);
}

#[test]
fn what_nobody_can_see_is_gone() {
    // Letters from the invisible copy of ASCII, a change of direction, and spaces without width.
    let hidden: String =
        "delete".chars().filter_map(|ch| char::from_u32(0xe0000 + ch as u32)).collect();
    assert_eq!(clean(&format!("a{hidden}b\u{202e}c\u{200b}d\u{7}")), "abcd");
    assert_eq!(clean("ñ 漢字 🐟\n\tx"), "ñ 漢字 🐟\n\tx");
}

#[test]
fn a_deep_or_broken_tree_is_read_as_far_as_possible() {
    let deep = |role: &str| {
        let nodes: Vec<Value> = (0..5_000)
            .map(|id: u64| {
                let parent = id.checked_sub(1).map(|parent| parent.to_string());
                let role = if id == 1 { role } else { "generic" };
                json!({
                    "nodeId": id.to_string(), "parentId": parent, "role": { "value": role },
                    "childIds": [(id + 1).to_string()],
                })
            })
            .collect();
        sections(json!({ "nodes": nodes }), json!(null))
    };
    assert_eq!(deep("generic"), [vec![]]);
    assert_eq!(deep("table"), [vec![]]);
    assert_eq!(sections(json!({ "nodes": 5 }), json!(null)), [vec![]]);
}

#[test]
fn a_tool_of_the_site_has_a_name_and_fields() {
    let found = tool(&json!({
        "name": "add_to_cart",
        "description": "Adds\n a product",
        "inputSchema": { "properties": { "id": { "description": "The product" }, "count": {} } },
    }));
    assert_eq!(
        (found.name.as_str(), found.description.as_str()),
        ("add_to_cart", "Adds a product")
    );
    let fields = [("count".to_string(), String::new()), ("id".into(), "The product".into())];
    assert_eq!(found.fields, fields);
}

#[test]
fn a_picture_that_is_none_is_left_out() {
    // One orange pixel.
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP438AAAAQBAYDFKhhdAAAAAElFTkSuQmCC";
    let picture_of = |data| picture(data).map(|it| (it.w, it.h, it.pixels));
    assert_eq!(picture_of(png), Some((1, 1, vec![0x00ff_8000])));
    assert_eq!(picture_of("bm90IGEgcG5n"), None);
    assert_eq!(picture_of("%"), None);
}
