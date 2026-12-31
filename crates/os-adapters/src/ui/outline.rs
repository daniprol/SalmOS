//! The desktop as an indented outline. It has everything an agent needs to use an app, in few
//! tokens. Rows and columns are left out, because they only matter to the eye.

mod document;
mod feed;

use std::fmt::Write;

use document::{describe_document, write_document};
pub use feed::with_visible_rows;
use feed::write_feed;
use os_core::ui::{ChatLine, StepItem};
use os_core::{
    ButtonKind, Desktop, DiffKind, DiffLine, MenuItem, Notice, Series, TextStyle, Tone, UiNode,
    WidgetMenu,
};

use super::events::find::{keyboard_row, selected_rows};
use super::icons::icon_name;
use super::layout::feed::feed_total;

/// Longer texts and lists are cut, and say how much is missing.
const MAX_CHARS: usize = 400;
const MAX_ROWS: usize = 50;

pub fn outline(desktop: &Desktop) -> String {
    let mut out = format!("desktop theme={}\n", desktop.theme);
    desktop.questions.iter().for_each(|question| write_node(&mut out, question, 0, desktop));
    for Notice { window, app, title, text, .. } in &desktop.notices {
        let text = if text.is_empty() { String::new() } else { format!(" {}", quote(text)) };
        let _ = writeln!(out, "notice #{window} {}: {}{text}", one_line(app), quote(title));
    }
    if let Some(bar) = &desktop.bar {
        out.push_str("bar\n");
        write_node(&mut out, bar, 1, desktop);
    }
    if !desktop.icons.is_empty() {
        out.push_str("icons\n");
        desktop.icons.iter().for_each(|icon| write_node(&mut out, icon, 1, desktop));
    }
    let of_desktop = desktop.menus.iter().filter(|menu| menu.of.is_empty());
    of_desktop.for_each(|menu| write_menu(&mut out, "", menu));
    desktop.windows.iter().for_each(|window| write_node(&mut out, window, 0, desktop));
    out
}

fn write_node(out: &mut String, node: &UiNode, depth: usize, desktop: &Desktop) {
    let Some(line) = describe(node, desktop) else {
        node.children().into_iter().for_each(|child| write_node(out, child, depth, desktop));
        return;
    };
    let indent = "  ".repeat(depth);
    // Writing to a String can't fail.
    let _ = writeln!(out, "{indent}{line}");
    match node {
        UiNode::Window { id, .. } => {
            if let Some(sign) = desktop.signs.get(id) {
                let _ = writeln!(out, "{indent}  sign \"{}\"", one_line(&sign.text));
                sign.links.iter().for_each(|link| write_node(out, link, depth + 2, desktop));
            }
            if let Some(marks) = desktop.marks.get(id) {
                let _ = writeln!(out, "{indent}  marks {}", quote(&marks.words.join(", ")));
                for doubt in marks.marks.iter().filter_map(|mark| mark.doubt.as_ref()) {
                    let _ = writeln!(out, "{indent}    look at: {}", one_line(doubt));
                }
            }
            if let Some(mark) = desktop.changed.get(id) {
                let _ = writeln!(out, "{indent}  changed \"{}\"", one_line(mark));
            }
        }
        UiNode::List { items, notes, depths, .. } => {
            let rows = items.iter().enumerate().map(|(index, item)| {
                let indent = "  ".repeat(depths.get(index).copied().unwrap_or(0).into());
                indent
                    + &match notes.get(index) {
                        Some(note) if !note.is_empty() => one_line(&format!("{item} ({note})")),
                        _ => one_line(item),
                    }
            });
            write_rows(out, &indent, &chosen_rows(node), rows);
        }
        UiNode::Steps { items, .. } => {
            write_rows(out, &indent, &chosen_rows(node), items.iter().map(step));
        }
        UiNode::Document { seen: Some(seen), .. } => write_document(out, &indent, seen),
        UiNode::Feed { rows, first, selected_index, .. } => {
            write_feed(out, &indent, *first, rows, *selected_index);
        }
        UiNode::Table { headers, rows, .. } => {
            let _ = writeln!(out, "{indent}    {}", one_line(&headers.join(" | ")));
            let rows = rows.iter().map(|row| one_line(&row.join(" | ")));
            write_rows(out, &indent, &chosen_rows(node), rows);
        }
        UiNode::ChatLog { lines, .. } => {
            let earlier = lines.len().saturating_sub(MAX_ROWS);
            for ChatLine { time, who, text, .. } in &lines[earlier..] {
                let line = format!("{time} {who}: {text}");
                let _ = writeln!(out, "{indent}  | {}", one_line(line.trim_start_matches(": ")));
            }
        }
        UiNode::Terminal { lines, .. } => {
            // The last ones matter most.
            let earlier = lines.len().saturating_sub(MAX_ROWS);
            if earlier > 0 {
                let _ = writeln!(out, "{indent}  … {earlier} earlier");
            }
            for line in &lines[earlier..] {
                let _ = writeln!(out, "{indent}  | {}", one_line(&line.text));
            }
        }
        _ => {}
    }
    if !matches!(node, UiNode::Flow { .. }) {
        node.children().into_iter().for_each(|child| write_node(out, child, depth + 1, desktop));
    }
    if let UiNode::Window { menus, .. } = node {
        menus.iter().for_each(|menu| write_menu(out, "  ", menu));
    }
}

/// What a right click offers, in one line: `right_click #files [open "Open" | bin "Bin" disabled]`.
fn write_menu(out: &mut String, indent: &str, menu: &WidgetMenu) {
    let item = |item: &MenuItem| {
        let disabled = if item.disabled { " disabled" } else { "" };
        format!("{} {}{disabled}", item.id, quote(&item.label))
    };
    let items: Vec<_> = menu.items.iter().filter(|item| !item.is_line()).map(item).collect();
    let of = if menu.of.is_empty() { String::new() } else { format!("#{} ", menu.of) };
    let _ = writeln!(out, "{indent}right_click {of}[{}]", items.join(" | "));
}

/// The ids alone, because there are many icons, and all have much the same menu.
fn icon_menu(id: &str, desktop: &Desktop) -> String {
    let menu = desktop.menus.iter().find(|menu| menu.of == id);
    let items = menu.into_iter().flat_map(|menu| &menu.items);
    let ids: Vec<_> =
        items.filter(|item| !item.is_line() && !item.disabled).map(|item| &*item.id).collect();
    if ids.is_empty() { String::new() } else { format!(" [{}]", ids.join(" | ")) }
}

/// Such as `, 2 selected`, where a person can select several rows.
fn selected_count(selected: Option<&Vec<usize>>) -> String {
    selected.map_or(String::new(), |rows| format!(", {} selected", rows.len()))
}

fn chosen_rows(node: &UiNode) -> Vec<usize> {
    match selected_rows(node) {
        Some(rows) => rows.to_vec(),
        None => keyboard_row(node).into_iter().collect(),
    }
}

/// One line per row, with the index that picks it. `>` marks the selected ones.
fn write_rows(
    out: &mut String,
    indent: &str,
    selected: &[usize],
    rows: impl ExactSizeIterator<Item = String>,
) {
    let more = rows.len().saturating_sub(MAX_ROWS);
    for (index, row) in rows.take(MAX_ROWS).enumerate() {
        let mark = if selected.contains(&index) { '>' } else { ' ' };
        let _ = writeln!(out, "{indent} {mark}{index} {row}");
    }
    if more > 0 {
        let _ = writeln!(out, "{indent}  … {more} more");
    }
}

/// Such as `done Read a.txt (2 s)`. Lines that are below another one start further right.
fn step(item: &StepItem) -> String {
    let StepItem { stage, label, detail, depth } = item;
    let indent = "  ".repeat(usize::from(*depth));
    let detail = if detail.is_empty() { String::new() } else { format!(" ({detail})") };
    format!("{indent}{} {}", stage.word(), one_line(&format!("{label}{detail}")))
}

/// Such as `+3 -1`.
fn lines_changed(lines: &[DiffLine]) -> String {
    let count = |kind| lines.iter().filter(|line| line.kind == kind).count();
    format!("+{} -{}", count(DiffKind::Added), count(DiffKind::Removed))
}

/// The last numbers of a chart, each with its label when all have one.
fn numbers(values: &[f64], labels: &[String]) -> String {
    let left_out = values.len().saturating_sub(MAX_ROWS);
    let number = |(index, value): (usize, &f64)| {
        let short = (value * 100.0).round() / 100.0;
        match labels.get(index) {
            Some(label) if labels.len() == values.len() => format!("{}={short}", one_line(label)),
            _ => short.to_string(),
        }
    };
    let shown: Vec<_> = values.iter().enumerate().skip(left_out).map(number).collect();
    let more = if left_out > 0 { "… " } else { "" };
    format!("{more}{}", shown.join(" "))
}

/// The words of a `Flow`, with its links as `[label](#id)`. `None` when it has other widgets too.
fn sentence(children: &[UiNode]) -> Option<String> {
    let words = children.iter().map(|child| match child {
        UiNode::Text { content, .. } => Some(content.clone()),
        UiNode::Link { id, label, .. } => Some(format!("[{label}](#{id})")),
        _ => None,
    });
    words.collect()
}

/// The type, id, text and state of a widget. `None` for widgets that only arrange others.
fn describe(node: &UiNode, desktop: &Desktop) -> Option<String> {
    let line = match node {
        UiNode::Row { .. } | UiNode::Column { .. } => return None,
        UiNode::Window { id, title, x, y, w, h, modal, .. } => {
            let modal = if *modal { " modal" } else { "" };
            let focused = if desktop.focused.as_ref() == Some(id) { " focused" } else { "" };
            format!("window #{id} {} {x},{y} {w}x{h}{modal}{focused}", quote(title))
        }
        UiNode::Flow { children } => format!("flow \"{}\"", one_line(&sentence(children)?)),
        UiNode::Link { id, label, .. } => format!("link #{id} {}", quote(label)),
        UiNode::SplitPane { id, ratio, .. } if id.is_empty() => format!("split_pane {ratio}"),
        UiNode::SplitPane { id, ratio, .. } => format!("split_pane #{id} {ratio}"),
        UiNode::Group { label, .. } => format!("group {}", quote(label)),
        UiNode::Scroll { id, .. } => format!("scroll #{id}"),
        UiNode::Tabs { id, labels, selected_index, .. } => {
            format!("tabs #{id} {}", choices(labels, *selected_index))
        }
        UiNode::Text { content, style, tone, .. } => {
            let kind = match style {
                TextStyle::Error => "error",
                TextStyle::Heading => "heading",
                TextStyle::Badge => "badge",
                _ => "text",
            };
            format!("{kind} {}{}", quote(content), meaning(*tone))
        }
        UiNode::Icon { id, name, label } => {
            let menu = icon_menu(id, desktop);
            format!("icon #{id} {} {}{menu}", quote(label), icon_name(*name))
        }
        UiNode::Progress { value, max, tone } => {
            format!("progress {value}/{max}{}", meaning(*tone))
        }
        UiNode::Chart { id, values, series, labels, limit, .. } => {
            let id = if id.is_empty() { String::new() } else { format!("#{id} ") };
            let limit = limit.map(|limit| format!(" limit={limit}")).unwrap_or_default();
            let row = |it: &Series| format!("{} {}", quote(&it.label), numbers(&it.values, labels));
            let rows: Vec<_> = series.iter().map(row).collect();
            let numbers = if rows.is_empty() { numbers(values, labels) } else { rows.join(", ") };
            format!("chart {id}{numbers}{limit}")
        }
        UiNode::Diff { lines } => format!("diff {}", lines_changed(lines)),
        UiNode::Separator => "separator".into(),
        UiNode::BitmapBox { w, h, .. } => format!("bitmap {w}x{h}"),
        UiNode::Button { id, label, kind, disabled, icon, tip, active, tone } => {
            let kind = match kind {
                ButtonKind::Normal => "",
                ButtonKind::Primary => " primary",
                ButtonKind::Ghost => " ghost",
                ButtonKind::Fix => " fix",
                ButtonKind::Plain => " plain",
                ButtonKind::Accent => " accent",
                ButtonKind::Quiet => " quiet",
            };
            let label = if label.is_empty() { tip } else { label };
            let icon = icon.map(|icon| format!(" {}", icon_name(icon))).unwrap_or_default();
            let active = if *active { " active" } else { "" };
            let disabled = if *disabled { " disabled" } else { "" };
            let tone = meaning(*tone);
            format!("button #{id} {}{icon}{kind}{tone}{active}{disabled}", quote(label))
        }
        UiNode::Input { id, value, placeholder, .. } => {
            let hint = if value.is_empty() && !placeholder.is_empty() {
                format!(" hint={}", quote(placeholder))
            } else {
                String::new()
            };
            format!("input #{id} {}{hint}", quote(value))
        }
        UiNode::Checkbox { id, label, checked, .. } => {
            format!("checkbox #{id} {} {}", quote(label), if *checked { "on" } else { "off" })
        }
        UiNode::Slider { id, value, min, max, .. } => {
            format!("slider #{id} {value} ({min} to {max})")
        }
        UiNode::Radio { id, options, selected_index } => {
            format!("radio #{id} {}", choices(options, *selected_index))
        }
        UiNode::Select { id, options, selected_index } => {
            format!("select #{id} {}", choices(options, *selected_index))
        }
        UiNode::DateInput { id, value, min, max, .. } => {
            let from = min.as_ref().map(|min| format!(" from {min}")).unwrap_or_default();
            let to = max.as_ref().map(|max| format!(" to {max}")).unwrap_or_default();
            format!("date_input #{id} {}{from}{to}", quote(value))
        }
        UiNode::Menu { id, label, items, .. } => {
            format!("menu #{id} {} [{}]", quote(label), one_line(&items.join(" | ")))
        }
        UiNode::List { id, items, selected, .. } => {
            format!("list #{id} {} items{}", items.len(), selected_count(selected.as_ref()))
        }
        UiNode::Table { id, rows, selected, .. } => {
            format!("table #{id} {} rows{}", rows.len(), selected_count(selected.as_ref()))
        }
        UiNode::Steps { id, items, .. } => format!("steps #{id} {} items", items.len()),
        UiNode::Part { id, app, show, .. } => format!("part #{id} of {app} {}", quote(show)),
        UiNode::Document { id, path, seen, .. } => describe_document(id, path, seen.as_deref()),
        UiNode::Feed { id, first, rows, total, .. } => {
            format!("feed #{id} {} rows", feed_total(*first, rows, *total))
        }
        UiNode::ChatLog { id, lines } => format!("chat_log #{id} {} lines", lines.len()),
        UiNode::Grid { .. } => return None,
        UiNode::Preview { id, theme, selected, .. } => {
            format!("preview #{id} {theme}{}", if *selected { " selected" } else { "" })
        }
        UiNode::Terminal { id, program: true, .. } => {
            format!("terminal #{id} busy, a program has the keyboard")
        }
        UiNode::Terminal { id, prompt, value, busy, fix, .. } => {
            let state = if *busy { " busy" } else { "" };
            let fix = if *fix { " fix" } else { "" };
            format!("terminal #{id} {}{state}{fix}", quote(format!("{prompt} {value}").trim_end()))
        }
        UiNode::Permission { id, action, because, detail, diff, .. } => {
            let diff = if diff.is_empty() {
                String::new()
            } else {
                format!(" diff {}", lines_changed(diff))
            };
            let because = match because.as_str() {
                "" => String::new(),
                because => format!(" because {}", quote(because)),
            };
            format!("permission #{id} {} {}{because}{diff}", quote(action), quote(detail))
        }
    };
    Some(line)
}

/// Such as ` bad`, for what a person sees as a color.
fn meaning(tone: Tone) -> &'static str {
    match tone {
        Tone::Neutral => "",
        Tone::Good => " good",
        Tone::Warning => " warning",
        Tone::Bad => " bad",
    }
}

/// `[Small | *Medium | Large]`
fn choices(options: &[String], selected: usize) -> String {
    let marked: Vec<_> = options
        .iter()
        .enumerate()
        .map(|(index, option)| format!("{}{option}", if index == selected { "*" } else { "" }))
        .collect();
    format!("[{}]", one_line(&marked.join(" | ")))
}

fn quote(text: &str) -> String {
    format!("\"{}\"", one_line(text))
}

fn one_line(text: &str) -> String {
    let count = text.chars().count();
    let mut line: String = text.chars().take(MAX_CHARS).collect();
    if count > MAX_CHARS {
        let _ = write!(line, "… {} more characters", count - MAX_CHARS);
    }
    line.replace('\n', "\\n")
}
