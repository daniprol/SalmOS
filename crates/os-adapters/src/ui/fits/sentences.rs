//! Sentences about what is wrong, each with the reason and with what helps.

use super::{Fault, Finding, Why};

/// So many widgets are named for one problem, and so many sentences are enough to start with.
const MOST_NAMES: usize = 3;
const MOST_SENTENCES: usize = 8;

/// One sentence for all widgets that have a problem for the same reason, because the same change
/// helps them all.
pub fn sentences(found: &[Finding]) -> Vec<String> {
    let mut groups: Vec<(Why, Vec<&Finding>)> = Vec::new();
    for finding in found {
        match groups.iter_mut().find(|(why, _)| *why == finding.why) {
            Some((_, group)) => group.push(finding),
            None => groups.push((finding.why, vec![finding])),
        }
    }
    let shown = groups.iter().take(MOST_SENTENCES);
    let mut all: Vec<_> = shown.map(|(why, group)| sentence(*why, group)).collect();
    if groups.len() > MOST_SENTENCES {
        let more = groups.len() - MOST_SENTENCES;
        all.push(format!("there are problems like these at {more} more places in the window"));
    }
    all
}

fn sentence(why: Why, group: &[&Finding]) -> String {
    let mut faults: Vec<(Fault, Vec<&str>)> = Vec::new();
    for Finding { who, fault, .. } in group {
        match faults.iter_mut().find(|(known, _)| known == fault) {
            Some((_, names)) => names.push(who),
            None => faults.push((*fault, vec![who])),
        }
    }
    faults.sort_by_key(|(fault, _)| *fault);
    let what: Vec<_> = faults.iter().map(|(fault, names)| problem(*fault, names)).collect();
    let (reason, help) = reason(why, if group.len() == 1 { "its" } else { "their" });
    format!("{}: {reason}. {help}", what.join("; "))
}

/// Such as `the button "Delete" is cut off at the right`.
fn problem(fault: Fault, names: &[&str]) -> String {
    let (one, many) = match fault {
        Fault::LeftOut => ("is left out", "are left out"),
        Fault::CutOff => ("is cut off at the right", "are cut off at the right"),
        Fault::Below => ("is too far down to be seen", "are too far down to be seen"),
        Fault::Over => ("overlaps what is beside it", "overlap what is beside them"),
        Fault::Short => ("shows only a part of its text", "show only a part of their text"),
        Fault::Broken => (
            "is so narrow that a word or number breaks",
            "are so narrow that words or numbers break",
        ),
        Fault::Thin => ("has almost no width", "have almost no width"),
    };
    if names.len() > MOST_NAMES {
        let more = names.len() - MOST_NAMES;
        return format!("{} and {more} more {many}", names[..MOST_NAMES].join(", "));
    }
    match names {
        [first @ .., last] if !first.is_empty() => {
            format!("{} and {last} {many}", first.join(", "))
        }
        _ => format!("{} {one}", names.concat()),
    }
}

/// Why it is so, and what the app can do.
fn reason(why: Why, its: &str) -> (String, &'static str) {
    match why {
        Why::Window { w } => (
            format!("the window is {w} pixels wide"),
            "Make it shorter, or the window wider with w",
        ),
        Why::Row { needs, has, .. } if needs > has => (
            format!("{its} Row needs at least {needs} pixels and has {has}"),
            "Use two rows, a Flow, or shorter labels",
        ),
        Why::Row { has, count, .. } => (
            format!("{its} Row has {has} pixels for {count} widgets"),
            "Use two rows or fewer widgets, or make the window wider with w",
        ),
        Why::MenuBar { needs, has } => (
            format!("the menu bar needs {needs} pixels and has {has}"),
            "Use fewer menus, or shorter texts at its end",
        ),
        Why::Tabs { needs, has } => (
            format!("the Tabs need {needs} pixels and have {has}"),
            "Use fewer or shorter labels, or make the window wider with w",
        ),
        Why::Grid { cols, cell_w } => (
            format!("each of the {cols} columns of the Grid is {cell_w} pixels wide"),
            "Use fewer columns or shorter labels, or make the window wider with w",
        ),
        Why::Side { w } => (
            format!("this side of the SplitPane is {w} pixels wide"),
            "Change its ratio, use shorter labels, or make the window wider with w",
        ),
        Why::Table { columns, w } => (
            format!("the table has {columns} columns in {w} pixels"),
            "Leave out columns, use shorter headers, or make the window wider with w",
        ),
        Why::StatusLine { w } => (
            format!(
                "the last Text of a window with flush is its status line, one line of {w} pixels"
            ),
            "Use fewer words, or put the text in a Scroll or a Column",
        ),
        Why::Toolbar => (
            "a toolbar and a menu bar are one line high".into(),
            "Put it below the first Row of the window, or make it one short line",
        ),
        Why::Floor => (
            "this part of the window does not scroll".into(),
            "Put it in a Scroll, make the window higher with h, or show less at once",
        ),
        Why::Beside => (
            "a table with something beside it needs a wider window".into(),
            "Make the window wider with w, or show one side at a time",
        ),
    }
}
