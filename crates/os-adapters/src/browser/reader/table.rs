//! Tables. One with short texts becomes a table in SalmOS. In any other, such as one that only
//! arranges the page, each row is a paragraph, so that nothing in it is lost.

use os_core::PagePart;
use os_core::page::{PageLink, PageRow};
use serde_json::Value;

use super::walk::Walk;
use super::{Node, clean, short};
use crate::browser::visit::is_web;

/// Longer texts would be cut in a column.
const MAX_CELL: usize = 60;
const MAX_COLUMNS: usize = 6;
/// Longer tables come in pieces, which all have the headers.
const MAX_ROWS: usize = 50;

pub fn read(walk: &mut Walk, table: &Node) {
    let rows = walk.find(table, |node| node.role() == "row");
    let cells: Vec<Vec<&Node>> = rows.iter().map(|row| cells(walk, row)).collect();
    let texts: Vec<Vec<String>> =
        cells.iter().map(|row| row.iter().map(|cell| text_of(walk, cell)).collect()).collect();
    let is_plain = texts.iter().all(|row| {
        row.len() <= MAX_COLUMNS && row.iter().all(|text| text.chars().count() <= MAX_CELL)
    });
    let controls = walk.find(table, is_control);
    let is_wide = texts.iter().any(|row| row.len() > 1);
    if !is_plain || !is_wide || !controls.is_empty() {
        for row in rows {
            walk.children(row);
            walk.end_paragraph();
        }
        return;
    }

    let is_header = |row: &Vec<&Node>| row.iter().all(|cell| cell.role() == "columnheader");
    let has_header = cells.first().is_some_and(is_header);
    let mut all: Vec<PageRow> = texts
        .into_iter()
        .zip(&cells)
        .map(|(cells, nodes)| PageRow { cells, link: first_link(walk, nodes) })
        .collect();
    let columns = all.iter().map(|row| row.cells.len()).max().unwrap_or(0);
    let mut headers = if has_header { all.remove(0).cells } else { Vec::new() };
    headers.resize(columns, String::new());
    for rows in all.chunks(MAX_ROWS) {
        walk.add(PagePart::Table { headers: headers.clone(), rows: rows.to_vec() });
    }
}

fn cells<'a>(walk: &Walk<'a>, row: &Node) -> Vec<&'a Node> {
    let is_cell =
        |node: &Node| matches!(node.role(), "cell" | "gridcell" | "columnheader" | "rowheader");
    walk.find(row, is_cell)
}

fn is_control(node: &Node) -> bool {
    matches!(node.role(), "button" | "textbox" | "searchbox" | "checkbox" | "radio" | "combobox")
}

fn text_of(walk: &Walk, cell: &Node) -> String {
    let texts = walk.find(cell, |node| matches!(node.role(), "StaticText" | "image"));
    let texts: Vec<&str> = texts.iter().map(|node| node.name()).collect();
    short(&texts.join(" "), usize::MAX)
}

fn first_link(walk: &Walk, cells: &[&Node]) -> Option<PageLink> {
    let url_of = |node: &Node| node.property("url").and_then(Value::as_str).map(clean);
    let is_link = |node: &Node| node.role() == "link" && url_of(node).is_some_and(|it| is_web(&it));
    let first = cells.iter().flat_map(|cell| walk.find(cell, is_link)).next()?;
    Some(PageLink { node: first.id, url: url_of(first)? })
}
