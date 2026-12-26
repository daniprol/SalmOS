//! The desktop as an indented outline. It has everything an agent needs to use an app, in few
//! tokens. Rows and columns are left out, because they only matter to the eye.

mod feed;

use std::fmt::Write;

pub use feed::with_visible_rows;
use feed::write_feed;
use os_core::ui::{ChatLine, StepItem};
use os_core::{ButtonKind, Desktop, DiffKind, DiffLine, TextStyle, UiNode};

use super::icons::icon_name;
use super::layout::feed::feed_total;

/// Longer texts and lists are cut, and say how much is missing.
const MAX_CHARS: usize = 400;
const MAX_ROWS: usize = 50;

pub fn outline(desktop: &Desktop) -> String {
    let mut out = format!("desktop theme={}\n", desktop.theme);
    desktop.questions.iter().for_each(|question| write_node(&mut out, question, 0, desktop));
    if let Some(bar) = &desktop.bar {
        out.push_str("bar\n");
        write_node(&mut out, bar, 1, desktop);
    }
    if !desktop.icons.is_empty() {
        out.push_str("icons\n");
        desktop.icons.iter().for_each(|icon| write_node(&mut out, icon, 1, desktop));
    }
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
        UiNode::List { items, notes, selected_index, .. } => {
            let rows = items.iter().enumerate().map(|(index, item)| match notes.get(index) {
                Some(note) if !note.is_empty() => one_line(&format!("{item} ({note})")),
                _ => one_line(item),
            });
            write_rows(out, &indent, *selected_index, rows);
        }
        UiNode::Steps { items, selected_index, .. } => {
            write_rows(out, &indent, *selected_index, items.iter().map(step));
        }
        UiNode::Feed { rows, first, selected_index, .. } => {
            write_feed(out, &indent, *first, rows, *selected_index);
        }
        UiNode::Table { headers, rows, selected_index, .. } => {
            let _ = writeln!(out, "{indent}    {}", one_line(&headers.join(" | ")));
            let rows = rows.iter().map(|row| one_line(&row.join(" | ")));
            write_rows(out, &indent, *selected_index, rows);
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
}

/// One line per row, with the index that picks it. `>` marks the selected one.
fn write_rows(
    out: &mut String,
    indent: &str,
    selected: Option<usize>,
    rows: impl ExactSizeIterator<Item = String>,
) {
    let more = rows.len().saturating_sub(MAX_ROWS);
    for (index, row) in rows.take(MAX_ROWS).enumerate() {
        let mark = if selected == Some(index) { '>' } else { ' ' };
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
        UiNode::SplitPane { ratio, .. } => format!("split_pane {ratio}"),
        UiNode::Group { label, .. } => format!("group {}", quote(label)),
        UiNode::Scroll { id, .. } => format!("scroll #{id}"),
        UiNode::Tabs { id, labels, selected_index, .. } => {
            format!("tabs #{id} {}", choices(labels, *selected_index))
        }
        UiNode::Text { content, style, .. } => match style {
            TextStyle::Error => format!("error {}", quote(content)),
            TextStyle::Heading => format!("heading {}", quote(content)),
            _ => format!("text {}", quote(content)),
        },
        UiNode::Icon { id, name, label } => {
            format!("icon #{id} {} {}", quote(label), icon_name(*name))
        }
        UiNode::Progress { value, max } => format!("progress {value}/{max}"),
        UiNode::Chart { values, labels, limit, .. } => {
            let limit = limit.map(|limit| format!(" limit={limit}")).unwrap_or_default();
            format!("chart {}{limit}", numbers(values, labels))
        }
        UiNode::Diff { lines } => format!("diff {}", lines_changed(lines)),
        UiNode::Separator => "separator".into(),
        UiNode::BitmapBox { w, h, .. } => format!("bitmap {w}x{h}"),
        UiNode::Button { id, label, kind, disabled, icon, tip, active } => {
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
            format!("button #{id} {}{icon}{kind}{active}{disabled}", quote(label))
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
        UiNode::Menu { id, label, items, .. } => {
            format!("menu #{id} {} [{}]", quote(label), one_line(&items.join(" | ")))
        }
        UiNode::List { id, items, .. } => format!("list #{id} {} items", items.len()),
        UiNode::Table { id, rows, .. } => format!("table #{id} {} rows", rows.len()),
        UiNode::Steps { id, items, .. } => format!("steps #{id} {} items", items.len()),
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
            let diff = match diff.is_empty() {
                true => String::new(),
                false => format!(" diff {}", lines_changed(diff)),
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
