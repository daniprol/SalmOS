//! The page of the settings that says what SalmOS is.

use os_core::{IconName, SystemInfo, TextStyle, UiNode};

use crate::apps::widgets::{column, dim, press_to_ask, row, table, text};

const WHAT_IT_IS: &str = "A desktop where every window is live data. You see widgets, and AI \
                          agents read and use the same ones.";
/// The shortcuts that everybody needs first.
const FIRST: [&str; 7] =
    ["ask", "switch", "open:drawer", "undo", "close", "full_screen", "shortcuts"];

pub fn view(system: &SystemInfo) -> Vec<UiNode> {
    let logo = UiNode::Icon { id: "logo".into(), name: IconName::Agent, label: String::new() };
    let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
    let ask = format!("{} and tell the agent what to change, in any window.", press_to_ask(system));
    let shortcuts = system.shortcuts.0.iter();
    let first = shortcuts.filter(|it| FIRST.contains(&it.action.as_str())).filter_map(|it| {
        let keys = system.shortcuts.hint(&it.action)?;
        Some(vec![keys, it.name.clone()])
    });
    let mut rows: Vec<Vec<String>> = first.collect();
    rows.push(vec!["Tab".into(), "Accept a suggestion".into()]);
    vec![
        row(vec![logo, column(vec![text("SalmOS", TextStyle::Heading), dim(version)])]),
        text(format!("{WHAT_IT_IS} {ask}"), TextStyle::Normal),
        table("keys", &["Keys", "What they do"], rows, Vec::new(), None),
    ]
}
