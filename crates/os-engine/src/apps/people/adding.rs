//! The pages of People for a new device of the person, and for what goes from one device to another.

use os_core::ui::{Stage, StepItem};
use os_core::{ButtonKind, IconName, Pairing, SystemInfo, TextStyle, UiNode, tr, tr_with};

use super::devices::{Model, is_busy};
use crate::apps::widgets::{button, checkbox, dim, input, row, section, spaced, text};

/// This computer shows the words.
pub fn add(model: &Model, system: &SystemInfo) -> Vec<UiNode> {
    let how = tr("On the other computer, open People and choose Join");
    let mut all = vec![head(tr("Add a device"), how)];
    match &system.devices.pairing {
        Pairing::Shows { words, address } => {
            all.push(UiNode::Group {
                label: String::new(),
                children: vec![
                    dim(tr("Type this there")),
                    text(words, TextStyle::Heading),
                    dim(tr("For 10 minutes, and only once")),
                ],
            });
            let from_far = format!("{words} at {address}");
            let words = tr(
                "If it doesn't find this one, or is in another network that can reach it, type: {words}",
            );
            all.push(dim(words.replace("{words}", &from_far)));
        }
        Pairing::Asks { name, system: its_system, address } => {
            let place = address.rsplit_once(':').map_or(address.as_str(), |(place, _)| place);
            let known = [
                ("name", name as &dyn std::fmt::Display),
                ("system", its_system),
                ("address", &place),
            ];
            let step = |stage, label| StepItem { stage, label, ..StepItem::default() };
            all.push(UiNode::Steps {
                id: "device_steps".into(),
                items: vec![
                    step(Stage::Done, tr_with("{name} knows the words", &known[..1])),
                    step(
                        Stage::Asking,
                        tr_with("Is “{name}” yours? It runs {system} and is at {address}", &known),
                    ),
                ],
                selected_index: None,
                follow: false,
            });
            // Not the main button, because Enter must not press it.
            let yes = tr_with("Yes, add {name}", &known[..1]);
            all.push(row(vec![
                button("device_no", tr("Not mine"), true),
                UiNode::button("device_yes", &yes, ButtonKind::Accent),
            ]));
            all.push(section(tr("Take along to it"), along(model, Some(system.saved_apps.len()))));
        }
        other => all.extend(result(other)),
    }
    if let Pairing::Failed { .. } = &system.devices.pairing {
        all.push(row(vec![button("device_add", tr("Show new words"), true)]));
    }
    all
}

/// The other computer shows them.
pub fn join(model: &Model, system: &SystemInfo) -> Vec<UiNode> {
    let pairing = &system.devices.pairing;
    let how = tr("On the other computer, open People and choose Add a device");
    let mut all = vec![head(tr("Join another device"), how)];
    if !matches!(pairing, Pairing::Done { .. }) {
        let field = input("device_words", &model.words, "river otter 42");
        let can_go = !model.words.trim().is_empty() && !is_busy(pairing);
        let mut go = button("device_go", tr("Join"), can_go);
        if let UiNode::Button { kind, .. } = &mut go {
            *kind = ButtonKind::Primary;
        }
        all.push(section(tr("The words that it shows"), vec![row(vec![field, go])]));
    }
    all.extend(result(pairing));
    all
}

/// The settings of another device come here.
pub fn bring(model: &Model, system: &SystemInfo) -> Vec<UiNode> {
    let Some((device, now)) = model.chosen(system) else {
        return vec![head(tr("Bring my settings here"), tr("Choose a device in the list first"))];
    };
    let title = tr_with("Bring my settings here from {name}", &[("name", &device.name)]);
    let mut take = button("device_take", tr("Bring them here"), now.is_on);
    if let UiNode::Button { kind, .. } = &mut take {
        *kind = ButtonKind::Primary;
    }
    let stays = tr("Apps and files that are here stay as they are.");
    vec![head(&title, stays), spaced(8, along(model, None)), row(vec![take])]
}

/// What came of it, in both directions.
fn result(pairing: &Pairing) -> Vec<UiNode> {
    match pairing {
        Pairing::Joins => {
            vec![dim(tr("Looking for it. Then say there that this computer is yours."))]
        }
        Pairing::Done { name } => vec![
            text(
                tr_with("{name} is one of your devices now.", &[("name", name)]),
                TextStyle::Strong,
            ),
            dim(tr(
                "Keys never go along. Enter the key of your agent once on each computer, in Settings.",
            )),
            row(vec![button("device_back", tr("Done"), true)]),
        ],
        Pairing::Failed { reason } => vec![text(reason, TextStyle::Error)],
        _ => Vec::new(),
    }
}

/// `apps` is how many there are, when it is known.
fn along(model: &Model, apps: Option<usize>) -> Vec<UiNode> {
    let apps = match apps {
        Some(count) if count > 0 => {
            tr_with("The apps in the drawer, with what is in them: {count}", &[("count", &count)])
        }
        _ => tr("The apps in the drawer, with what is in them").into(),
    };
    vec![
        checkbox("device_look", tr("Theme, sizes and shortcuts"), model.along.look),
        checkbox("device_apps", &apps, model.along.apps),
        checkbox(
            "device_files",
            tr("The files in my SalmOS folder, up to 40 MB"),
            model.along.files,
        ),
    ]
}

fn head(title: &str, about: &str) -> UiNode {
    row(vec![
        UiNode::icon_button("device_back", IconName::Back, tr("Back"), true),
        spaced(2, vec![text(title, TextStyle::Heading), dim(about)]),
    ])
}
