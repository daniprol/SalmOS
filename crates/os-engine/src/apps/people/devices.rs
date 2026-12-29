//! The other computers of the person, on the page `You`: the list, and what can be done with each of them. The
//! pages that add one or bring something from one are in [`super::adding`].

use os_core::{
    ButtonKind, Command, Device, DeviceAgent, DeviceNow, IconName, Message, Pairing, SystemInfo,
    TextStyle, UiNode, tr, tr_with,
};
use serde::Serialize;
use serde_json::json;

use super::adding;
use crate::apps::file_manager::day_text;
use crate::apps::widgets::{button, checkbox, dim, input, row, send_to, spaced, table, text};
use crate::desktop::DESKTOP_ID;
use crate::lua::local_times;

#[derive(Default, Serialize)]
pub struct Model {
    pub page: Page,
    /// The chosen row. The first one is this computer.
    row: Option<usize>,
    /// The new name that the person types.
    name: Option<String>,
    /// The words of another computer, or a link to what somebody shares. Agents don't see them in the model.
    #[serde(skip)]
    pub words: String,
    pub along: Along,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    #[default]
    List,
    Add,
    Join,
    Bring,
}

/// What goes to a new computer.
#[derive(Clone, Copy, Serialize)]
pub struct Along {
    pub look: bool,
    pub apps: bool,
    pub files: bool,
}

impl Default for Along {
    fn default() -> Self {
        Along { look: true, apps: true, files: false }
    }
}

impl Model {
    pub fn update(&mut self, msg: &Message, system: &SystemInfo) -> Vec<Command> {
        let to_os = |msg_type, payload| vec![send_to(DESKTOP_ID, msg_type, payload)];
        let typed = || msg.text("value").map(String::from);
        let is_enter = msg.payload["submit"] == true;
        let checked = msg.payload["checked"] == true;
        let Along { look, apps, files } = self.along;
        match msg.msg_type.as_str() {
            "device_row" => (self.row, self.name) = (msg.index("index"), None),
            "device_add" => {
                (self.page, self.along) = (Page::Add, Along::default());
                return to_os("os.add_device", json!({}));
            }
            "device_join" => self.page = Page::Join,
            "device_bring" => (self.page, self.along) = (Page::Bring, Along::default()),
            "device_back" => {
                let was_adding = matches!(self.page, Page::Add | Page::Join);
                (self.page, self.words) = (Page::List, String::new());
                if was_adding {
                    return to_os("os.stop_pairing", json!({}));
                }
            }
            "device_words" | "device_go" => {
                self.words = typed().unwrap_or(std::mem::take(&mut self.words));
                if (is_enter || msg.msg_type == "device_go") && !self.words.trim().is_empty() {
                    if is_link(&self.words) {
                        (self.page, self.along) = (Page::List, Along::default());
                        let link = std::mem::take(&mut self.words);
                        return to_os("os.join", json!({ "link": link.trim() }));
                    }
                    return to_os("os.join_device", json!({ "words": self.words }));
                }
            }
            "device_look" => self.along.look = checked,
            "device_apps" => self.along.apps = checked,
            "device_files" => self.along.files = checked,
            "device_yes" => {
                let answer = json!({ "yes": true, "look": look, "apps": apps, "files": files });
                return to_os("os.answer_device", answer);
            }
            "device_no" => return to_os("os.answer_device", json!({ "yes": false })),
            "device_take" => {
                let Some((device, _)) = self.chosen(system) else { return Vec::new() };
                self.page = Page::List;
                let what = json!({ "id": device.id, "look": look, "apps": apps, "files": files });
                return to_os("os.take_from", what);
            }
            "device_rename" => {
                let name = match self.chosen(system) {
                    Some((device, _)) => device.name.clone(),
                    None => system.devices.own_name.clone(),
                };
                self.name = if self.name.is_none() { Some(name) } else { None };
            }
            "device_name" if !is_enter => self.name = typed(),
            "device_name" | "device_named" => {
                self.name = typed().or(self.name.take());
                let name = self.name.take().filter(|name| !name.trim().is_empty());
                let Some(name) = name else { return Vec::new() };
                let id = self.chosen(system).map(|(device, _)| device.id.as_str());
                return to_os("os.change_device", json!({ "id": id, "name": name }));
            }
            "device_asks" => {
                let Some((device, _)) = self.chosen(system) else { return Vec::new() };
                return to_os("os.change_device", json!({ "id": device.id, "quiet": !checked }));
            }
            _ => {}
        }
        Vec::new()
    }

    /// Whether it needs the whole page for something, such as adding a device.
    pub fn is_alone(&self) -> bool {
        self.page != Page::List
    }

    /// The other device whose row is chosen. At first it is the first one.
    pub fn chosen<'s>(&self, system: &'s SystemInfo) -> Option<&'s (Device, DeviceNow)> {
        let row = self.row.unwrap_or(1).min(system.devices.others.len());
        row.checked_sub(1).and_then(|index| system.devices.others.get(index))
    }

    pub fn view(&self, system: &SystemInfo) -> Vec<UiNode> {
        match self.page {
            Page::List => self.list(system),
            Page::Add => adding::add(self, system),
            Page::Join => adding::join(self, system),
            Page::Bring => adding::bring(self, system),
        }
    }

    fn list(&self, system: &SystemInfo) -> Vec<UiNode> {
        let info = &system.devices;
        let mut rows = vec![vec![info.own_name.clone(), tr("this one").into(), String::new()]];
        let mut icons = vec![IconName::Computer];
        for (device, now) in &info.others {
            rows.push(vec![device.name.clone(), how_it_is(device, now), what_it_does(now)]);
            icons.push(if now.is_screen { IconName::Cast } else { IconName::Laptop });
        }
        let chosen = self.chosen(system);
        let index = chosen.map_or(0, |_| self.row.unwrap_or(1).min(info.others.len()));
        let headers = [tr("Name"), tr("Now"), tr("Its agent")];
        let mut devices = vec![
            text(tr("Your devices"), TextStyle::Strong),
            table("device_row", &headers, rows, icons, Some(index)),
        ];
        let rename =
            UiNode::icon_button("device_rename", IconName::Pencil, tr("Another name"), true);
        match chosen {
            Some((device, now)) => {
                let id = &device.id;
                let mut open = button(&format!("os.visit:{id}"), tr("Open its desktop"), now.is_on);
                if let UiNode::Button { kind, .. } = &mut open {
                    *kind = ButtonKind::Primary;
                }
                let screen = if now.is_screen {
                    button(&format!("os.end_screen:{id}"), tr("End the second screen"), true)
                } else {
                    let words = tr("Use as second screen");
                    button(&format!("os.second_screen:{id}"), words, now.is_on)
                };
                let remove = format!("os.remove_device:{id}");
                let remove = UiNode::icon_button(&remove, IconName::Trash, tr("Remove"), true);
                devices.push(UiNode::Flow { children: vec![open, screen, rename, remove] });
                devices.extend(self.naming());
                if now.is_other_version {
                    devices.push(dim(tr_with(
                        "{name} has another version of SalmOS. Update both to see everything",
                        &[("name", &device.name)],
                    )));
                }
                let asks = tr("Its agent asks me here too");
                devices.push(checkbox("device_asks", asks, !device.is_quiet));
            }
            None => {
                devices.push(row(vec![rename]));
                devices.extend(self.naming());
            }
        }
        let mut add = button("device_add", tr("Add a device"), true);
        if let UiNode::Button { icon, .. } = &mut add {
            *icon = Some(IconName::Plus);
        }
        let can_bring = info.others.iter().any(|(_, now)| now.is_on);
        let mut more = vec![add];
        if !info.others.is_empty() {
            more.push(button("device_bring", tr("Bring my settings here…"), can_bring));
        }
        let mut all = vec![spaced(8, devices), UiNode::Separator, UiNode::Flow { children: more }];
        if !info.note.is_empty() {
            all.push(text(&info.note, TextStyle::Normal));
        }
        all.push(dim(tr("Your devices see your desktop and can answer your agent. Keys and settings stay where they are.")));
        all
    }

    fn naming(&self) -> Option<UiNode> {
        let name = self.name.as_ref()?;
        let field = input("device_name", name, tr("Another name"));
        Some(row(vec![field, button("device_named", tr("Save"), !name.trim().is_empty())]))
    }
}

/// Whether something is on its way with another computer.
pub fn is_busy(pairing: &Pairing) -> bool {
    matches!(pairing, Pairing::Shows { .. } | Pairing::Asks { .. } | Pairing::Joins)
}

fn how_it_is(device: &Device, now: &DeviceNow) -> String {
    if now.is_screen {
        return tr("second screen").into();
    }
    if now.is_on {
        return match now.windows {
            1 => tr("on, 1 window").into(),
            count => tr_with("on, {count} windows", &[("count", &count)]),
        };
    }
    if now.is_other_version {
        return tr("another version of SalmOS").into();
    }
    let seen = device.seen_ms.and_then(|at| local_times(&[at]).ok()?.pop());
    seen.map_or(tr("off").into(), |time| tr_with("off since {time}", &[("time", &day_text(&time))]))
}

fn what_it_does(now: &DeviceNow) -> String {
    match now.agent {
        DeviceAgent::Asks => tr("asks you something"),
        DeviceAgent::Works => tr("works"),
        DeviceAgent::Rests => "",
    }
    .into()
}

/// Whether it is not from a device, but from somebody who shares a window.
fn is_link(words: &str) -> bool {
    ["ws://", "quic://"].iter().any(|start| words.trim_start().starts_with(start))
}

#[cfg(test)]
mod tests {
    use os_core::Actor;

    use super::*;

    #[test]
    fn the_field_for_the_words_takes_a_link_too() {
        let mut model = Model::default();
        let mut sent = |words: &str| {
            let go = json!({ "value": words, "submit": true });
            let message = Message::new(Actor::Human, "people", "device_words", go);
            match model.update(&message, &SystemInfo::default()).remove(0) {
                Command::Send { msg_type, payload, .. } => (msg_type, payload),
                other => panic!("{other:?}"),
            }
        };
        let words = ("os.join_device".into(), json!({ "words": "river otter 42" }));
        assert_eq!(sent("river otter 42"), words);
        let link = "quic://10.0.0.2:7070/?token=a#cert=b";
        assert_eq!(sent(&format!(" {link}\n")), ("os.join".into(), json!({ "link": link })));
    }
}
