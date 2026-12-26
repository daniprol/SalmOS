//! The page of the settings about how large everything is: the scale of the desktop, and the size of the
//! texts, the icons and more.

use os_core::display::{PARTS, SizePart};
use os_core::{Command, Message, Sizes, SystemInfo, TextStyle, UiNode, to_translate, tr, tr_with};
use serde_json::{Value, json};

use crate::apps::widgets::{button, dim, row, section, send, spaced, text};
use crate::runtime::sizes::{automatic, percent};

const SCALE: &str = "scale";
/// The list of a part: `size:text`.
const SIZE: &str = "size";
/// The buttons that change all parts at once: `sizes:0`.
const ALL: &str = "sizes";

/// Sizes that go well together.
const TOGETHER: [(&str, Sizes); 3] = [
    (
        to_translate("Compact"),
        Sizes {
            text: 90,
            code: 90,
            icons: 90,
            desktop_icons: 75,
            controls: 80,
            spacing: 80,
            taskbar: 80,
        },
    ),
    (
        to_translate("Usual"),
        Sizes {
            text: 100,
            code: 100,
            icons: 100,
            desktop_icons: 100,
            controls: 100,
            spacing: 100,
            taskbar: 100,
        },
    ),
    (
        to_translate("Large"),
        Sizes {
            text: 125,
            code: 125,
            icons: 125,
            desktop_icons: 125,
            controls: 125,
            spacing: 110,
            taskbar: 125,
        },
    ),
];

pub fn view(system: &SystemInfo) -> Vec<UiNode> {
    let sizes = system.settings.sizes;
    let together = TOGETHER.iter().enumerate();
    let together = together.map(|(index, (name, all))| {
        let mut button = button(&format!("{ALL}:{index}"), tr(name), true);
        if let UiNode::Button { active, .. } = &mut button {
            *active = sizes == *all;
        }
        button
    });
    let mut parts = vec![row(together.collect())];
    parts.extend(PARTS.iter().map(|part| {
        let now = sizes.of(part.key).unwrap_or(100);
        let steps = steps(part, now);
        let list = UiNode::Select {
            id: format!("{SIZE}:{}", part.key),
            options: steps.iter().copied().map(percent).collect(),
            selected_index: steps.iter().position(|step| *step == now).unwrap_or(0),
        };
        row(vec![text(tr(part.name), TextStyle::Normal), list])
    }));
    vec![spaced(22, vec![section(tr("Scale"), scale(system)), section(tr("Sizes"), parts)])]
}

/// What the list of a part offers. An agent can propose something between two steps.
fn steps(part: &SizePart, now: u16) -> Vec<u16> {
    with_own(part.steps.to_vec(), Some(now))
}

fn scales(system: &SystemInfo) -> Vec<u16> {
    with_own(system.display.choices().collect(), system.settings.scale)
}

fn with_own(mut all: Vec<u16>, own: Option<u16>) -> Vec<u16> {
    all.extend(own.filter(|own| !all.contains(own)));
    all.sort_unstable();
    all
}

fn scale(system: &SystemInfo) -> Vec<UiNode> {
    let display = &system.display;
    let scales = scales(system);
    let chosen = |scale| scales.iter().position(|it| *it == scale);
    let list = UiNode::Select {
        id: SCALE.into(),
        options: std::iter::once(automatic(display))
            .chain(scales.iter().copied().map(percent))
            .collect(),
        selected_index: system.settings.scale.and_then(chosen).map_or(0, |place| place + 1),
    };
    let size = |(w, h): (i32, i32)| format!("{w}×{h}");
    let pixels = size((display.pixels.0 as i32, display.pixels.1 as i32));
    let room = tr_with(
        "SalmOS has {pixels} pixels here. At {scale} that is as much room as {room}.",
        &[("pixels", &pixels), ("scale", &percent(display.scale)), ("room", &size(display.room()))],
    );
    let keys = ["larger", "smaller", "usual_size"].map(|action| system.shortcuts.hint(action));
    let hint = match keys {
        [Some(larger), Some(smaller), Some(usual)] => Some(dim(tr_with(
            "{larger} makes everything larger, {smaller} makes it smaller, and {usual} goes back.",
            &[("larger", &larger), ("smaller", &smaller), ("usual", &usual)],
        ))),
        _ => None,
    };
    [list, dim(room)].into_iter().chain(hint).collect()
}

pub fn update(system: &SystemInfo, msg: &Message) -> Vec<Command> {
    let set =
        |key: &str, value: Value| vec![send("os.setting", json!({ "key": key, "value": value }))];
    let index = msg.index("index").unwrap_or(0);
    match msg.msg_type.as_str() {
        SCALE => {
            let scale = index.checked_sub(1).and_then(|index| scales(system).get(index).copied());
            set("scale", json!(scale))
        }
        SIZE => {
            let part = PARTS.iter().find(|part| msg.text("arg") == Some(part.key));
            let Some(part) = part else { return Vec::new() };
            let now = system.settings.sizes.of(part.key).unwrap_or(100);
            let step = steps(part, now).get(index).copied();
            step.map_or(Vec::new(), |step| set(&format!("sizes.{}", part.key), json!(step)))
        }
        ALL => {
            let index = msg.text("arg").and_then(|index| index.parse::<usize>().ok());
            let all = index.and_then(|index| TOGETHER.get(index));
            all.map_or(Vec::new(), |(_, sizes)| set("sizes", json!(sizes)))
        }
        _ => Vec::new(),
    }
}
