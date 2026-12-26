//! The page as an agent reads it: Markdown, in which everything that can be used has the name of the
//! message that uses it, such as `[Buy](press:7)`. It has more in it than the widgets, in fewer words.
//!
//! Every part is a text of its own, because long texts and long lists are cut before a model gets them.

use std::collections::BTreeMap;

use os_core::page::{FieldValue, Filled, PageRow, PageTool, Words};
use os_core::{Page, PagePart};

/// So many rows of a table are one text.
const ROWS: usize = 20;

pub fn markdown(page: &Page, drafts: &BTreeMap<u64, Filled>) -> Vec<String> {
    let parts = page.parts.iter().flat_map(|part| write(part, drafts));
    let tools = page.tools.iter().enumerate().map(|(position, tool)| function(position, tool));
    let more = (page.sections > 1).then(|| {
        let (number, last) = (page.section + 1, page.sections);
        let next =
            if number < last { format!(" [Next](section:{})", number + 1) } else { String::new() };
        format!("Part {number} of {last}.{next}")
    });
    parts.chain(tools).chain(more).collect()
}

fn write(part: &PagePart, drafts: &BTreeMap<u64, Filled>) -> Vec<String> {
    let draft = |node| drafts.get(node).map(|draft| &draft.value);
    let text = match part {
        PagePart::Heading { words } => format!("# {}", flow(words)),
        PagePart::Paragraph { words } => flow(words),
        PagePart::Code { text } => format!("```\n{text}\n```"),
        PagePart::Menu { label, links } => {
            let links: Vec<String> = links.iter().map(word).collect();
            format!("{}: {}", plain(label), links.join(" "))
        }
        PagePart::Table { headers, rows } => return table(headers, rows),
        PagePart::Button { label, disabled: true, .. } => format!("{} (disabled)", plain(label)),
        PagePart::Button { node, label, .. } => format!("[{}](press:{node})", plain(label)),
        PagePart::Field { node, label, value, .. } => {
            let value = match draft(node) {
                Some(FieldValue::Text(draft)) => draft,
                _ => value,
            };
            format!("[{}](field:{node}) = {value:?}", plain(label))
        }
        PagePart::Check { node, label, checked } => {
            let checked = match draft(node) {
                Some(FieldValue::Checked(draft)) => draft,
                _ => checked,
            };
            format!("[{}](check:{node}) = {checked}", plain(label))
        }
        PagePart::Choice { label, options, selected, .. } => {
            let Some(first) = options.first() else { return Vec::new() };
            let selected = options.iter().position(|it| draft(&it.node).is_some()).or(*selected);
            let options = options.iter().enumerate().map(|(index, option)| {
                let mark = if selected == Some(index) { " (selected)" } else { "" };
                format!("{index} {}{mark}", plain(&option.label))
            });
            let options: Vec<String> = options.collect();
            format!("[{}](choice:{}): {}", plain(label), first.node, options.join(", "))
        }
        PagePart::Missing { text } => plain(text),
        PagePart::Line => "---".into(),
    };
    vec![text]
}

fn table(headers: &[String], rows: &[PageRow]) -> Vec<String> {
    let line = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
    let row = |row: &PageRow| {
        let mut cells: Vec<String> = row.cells.iter().map(|cell| plain(cell)).collect();
        if let (Some(link), Some(cell)) =
            (&row.link, cells.iter_mut().find(|cell| !cell.is_empty()))
        {
            *cell = format!("[{cell}](link:{})", link.node);
        }
        line(cells)
    };
    let head = [
        line(headers.iter().map(|header| plain(header)).collect()),
        line(headers.iter().map(|_| "--".into()).collect()),
    ];
    let lines: Vec<String> = head.into_iter().chain(rows.iter().map(row)).collect();
    lines.chunks(ROWS).map(|lines| lines.join("\n")).collect()
}

fn function(position: usize, tool: &PageTool) -> String {
    let fields: Vec<String> = tool
        .fields
        .iter()
        .map(|(name, about)| format!("{} ({})", plain(name), plain(about)))
        .collect();
    let (name, about) = (plain(&tool.name), plain(&tool.description));
    format!("Function [{name}](tool:{position}): {about} Input: {}", fields.join(", "))
}

fn flow(words: &[Words]) -> String {
    words.iter().map(word).collect()
}

fn word(words: &Words) -> String {
    let text = plain(&words.text);
    match &words.link {
        Some(link) => format!("[{text}](link:{})", link.node),
        None => text,
    }
}

/// The words of a page don't look like something that can be used.
fn plain(text: &str) -> String {
    text.replace('[', "\\[").replace('|', "\\|")
}
