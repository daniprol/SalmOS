//! The page of the settings that says what SalmOS is.

use os_core::{IconName, SystemInfo, TextStyle, UiNode, to_translate, tr, tr_with};

use crate::apps::widgets::{button, column, dim, press_to_ask, row, section, table, text};

const WHAT_IT_IS: &str = to_translate(
    "A desktop where every window is live data. You see widgets, and AI \
                          agents read and use the same ones.",
);
/// The shortcuts that everybody needs first.
const FIRST: [&str; 7] =
    ["ask", "switch", "open:drawer", "undo", "close", "full_screen", "shortcuts"];

pub fn view(system: &SystemInfo) -> Vec<UiNode> {
    let logo = UiNode::Icon { id: "logo".into(), name: IconName::Salmos, label: String::new() };
    let version = tr_with("Version {number}", &[("number", &env!("CARGO_PKG_VERSION"))]);
    let ask = tr_with(
        "{keys} and tell the agent what to change, in any window.",
        &[("keys", &press_to_ask(system))],
    );
    let shortcuts = system.shortcuts.0.iter();
    let first = shortcuts.filter(|it| FIRST.contains(&it.action.as_str())).filter_map(|it| {
        let keys = system.shortcuts.hint(&it.action)?;
        Some(vec![keys, it.name.clone()])
    });
    let mut rows: Vec<Vec<String>> = first.collect();
    rows.push(vec![tr("Tab").into(), tr("Accept a suggestion").into()]);
    vec![
        row(vec![logo, column(vec![text("SalmOS", TextStyle::Heading), dim(version)])]),
        text(format!("{} {ask}", tr(WHAT_IT_IS)), TextStyle::Normal),
        table("keys", &[tr("Keys"), tr("What they do")], rows, Vec::new(), None),
        section(
            tr("Take SalmOS to another computer"),
            vec![
                dim(tr(
                    "Add it in the app People. Or save the look, the settings and the apps in the drawer as a file, and put it into the SalmOS folder there. Keys never go along.",
                )),
                UiNode::Flow {
                    children: vec![
                        button("os.save_settings", tr("Save my settings as a file"), true),
                        button("os.use_settings", tr("Use settings.salmos"), true),
                    ],
                },
                dim(&system.devices.note),
            ],
        ),
    ]
}
