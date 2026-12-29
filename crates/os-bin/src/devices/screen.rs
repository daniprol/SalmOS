//! What is on this screen: the own desktop with the questions of the other agents, the desktop of another
//! device, or what another device moved here as its second screen. And who gets what the person does there.

use os_adapters::net::Stay;
use os_adapters::ui::Themes;
use os_core::{ButtonKind, Desktop, Display, IconName, Message, Rect, TextStyle, UiNode, tr_with};
use os_engine::runtime::Runtime;
use serde_json::json;

use super::Devices;
use crate::start::area_of;

/// The id of a question or a request on another device: `far/<device>/<id there>`.
const FAR: &str = "far/";
/// The button that ends a visit.
const BACK: &str = "os.visit:";
const MAX_REQUEST: usize = 60;

impl Devices {
    /// The device whose desktop is here now. One that uses this computer as its second screen comes first.
    pub(super) fn shown_device(&self) -> Option<&str> {
        let is_screen = |stay: &Stay| stay.desktop().is_some_and(|desktop| desktop.second_screen);
        let screen_of = self.links.iter().find(|(_, stay)| is_screen(stay));
        screen_of.map(|(id, _)| id).or(self.visited.as_ref().map(|(id, _)| id)).map(String::as_str)
    }

    pub fn is_away(&self) -> bool {
        self.shown_device().is_some()
    }

    /// Passes on what is for another device. Returns what is for this one.
    pub fn send(&mut self, message: Message) -> Option<Message> {
        let argument = message.text("arg").or_else(|| message.text("id")).unwrap_or_default();
        if let Some(id) = self.shown_device().map(String::from) {
            // How large everything is here is nobody else's business.
            if message.msg_type == "os.scale" {
                return Some(message);
            }
            if message.msg_type == "os.visit" && argument.is_empty() {
                self.leave();
            } else {
                self.pass_on(&id, message);
            }
            return None;
        }
        let Some((id, there)) = argument.strip_prefix(FAR).and_then(|far| far.split_once('/'))
        else {
            return Some(message);
        };
        let (id, there) = (id.to_string(), there.to_string());
        let mut message = message;
        message.payload["arg"] = json!(there);
        if message.payload.get("id").is_some() {
            message.payload["id"] = json!(there);
        }
        self.pass_on(&id, message);
        None
    }

    /// While the device doesn't answer, the person sees that, and nothing happens.
    fn pass_on(&mut self, id: &str, message: Message) {
        if let Some(stay) = self.links.get_mut(id) {
            let _ = stay.send(message);
        }
    }

    /// The desktop for this screen. `own` is the one of this computer.
    pub fn shown(
        &self,
        mut own: Desktop,
        runtime: &Runtime,
        themes: &Themes,
        display: Display,
    ) -> Desktop {
        let name_of = |id: &str| {
            let device = runtime.devices().iter().find(|device| device.id == id);
            device.map(|device| device.name.clone()).unwrap_or_default()
        };
        let Some(id) = self.shown_device() else {
            for device in runtime.devices().iter().filter(|device| !device.is_quiet) {
                if let Some(desktop) = self.links.get(&device.id).and_then(Stay::desktop) {
                    own.questions.extend(far_questions(desktop, &device.id, &device.name));
                }
            }
            return own;
        };
        let live = self.links.get(id).and_then(Stay::desktop);
        let last = self.visited.as_ref().filter(|(visited, _)| visited == id);
        let Some(shown) = live.or(last.map(|(_, picture)| picture)) else { return own };
        let mut shown = Desktop { device: id.into(), ..shown.clone() };
        if !shown.second_screen {
            say_where(&mut shown, &name_of(id), runtime.device_name(), live.is_some());
        }
        let area = area_of(themes, &shown.theme, shown.sizes, display);
        shown.windows.iter_mut().for_each(|window| fit(window, area));
        shown
    }
}

/// The questions of an agent on another device, as this screen shows them.
fn far_questions(desktop: &Desktop, id: &str, name: &str) -> Vec<UiNode> {
    let mut questions = desktop.questions.clone();
    for question in &mut questions {
        let UiNode::Permission { id: own_id, run, action, because, .. } = question else {
            continue;
        };
        // The person can't see that conversation here.
        if let Some(run) = desktop.agent.run(run) {
            let request: String = run.request.chars().take(MAX_REQUEST).collect();
            let whose = tr_with("For “{request}”", &[("request", &request)]);
            *because = format!("{whose}. {because}").trim().into();
        }
        // Without an id, it can't be answered here.
        if !own_id.is_empty() {
            *own_id = format!("{FAR}{id}/{own_id}");
        }
        // It waits in the agent box, also when it is about an app there.
        *run = format!("{FAR}{id}/{run}");
        *action = format!("{name}: {action}");
    }
    questions
}

/// The person must always know that this is not the computer in front of them.
fn say_where(desktop: &mut Desktop, name: &str, own_name: &str, is_on: bool) {
    let Some(UiNode::Row { children, .. }) = &mut desktop.bar else { return };
    for child in children.iter_mut() {
        if let UiNode::Menu { label, .. } = child {
            *label = name.into();
            break;
        }
    }
    if !is_on {
        let words = tr_with("{device} doesn't answer", &[("device", &name)]);
        children.push(UiNode::text(words, TextStyle::Strong));
    }
    let label = tr_with("Back to {device}", &[("device", &own_name)]);
    let mut back = UiNode::button(BACK, &label, ButtonKind::Primary);
    if let UiNode::Button { icon, tip, .. } = &mut back {
        *icon = Some(IconName::Laptop);
        *tip = tr_with("You are on {device}", &[("device", &name)]);
    }
    children.push(back);
}

/// The other screen may be larger than this one.
fn fit(window: &mut UiNode, area: Rect) {
    let UiNode::Window { x, y, w, h, .. } = window else { return };
    (*w, *h) = ((*w).min(area.w), (*h).min(area.h));
    *x = (*x).clamp(area.x, area.x + area.w - *w);
    *y = (*y).clamp(area.y, area.y + area.h - *h);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_that_nobody_can_answer_here_stays_like_that() {
        let question = |id: &str| {
            let question = json!({ "type": "permission", "id": id, "actor": "Agent",
                "action": "Delete a.txt?", "detail": "" });
            serde_json::from_value(question).unwrap()
        };
        let questions = vec![question("permission-1"), question("")];
        let desktop = Desktop { questions, ..Desktop::default() };
        let far = far_questions(&desktop, "abc", "Laptop");
        let ids: Vec<_> = far.iter().filter_map(UiNode::id).collect();
        assert_eq!(ids, ["far/abc/permission-1", ""]);
    }
}
