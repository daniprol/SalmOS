//! The page of a group: people whose agents the person asks all at once.

use std::collections::BTreeMap;

use os_core::{
    ButtonKind, Command, IconName, Message, SystemInfo, Talk, TalkKind, TextStyle, UiNode, tr,
};
use serde::Serialize;
use serde_json::json;

use super::{folders, talks};
use crate::apps::widgets::{button, dim, input, row, section, send, spaced, text};
use crate::people::group_handle;

#[derive(Default, Serialize)]
pub struct Model {
    /// The new group.
    name: String,
    #[serde(skip)]
    people: Vec<String>,
    /// What the person types on the page of a group, by the field and the group.
    #[serde(skip)]
    drafts: BTreeMap<String, String>,
}

impl Model {
    /// On the page of a new group.
    pub fn update_new(&mut self, msg: &Message) -> Vec<Command> {
        match msg.msg_type.as_str() {
            "group_name" => self.name = msg.text("value").unwrap_or_default().into(),
            "group_person" => toggle(&mut self.people, msg),
            _ => {}
        }
        Vec::new()
    }

    /// Makes the new group. Also returns the handle that it gets.
    pub fn make(&mut self) -> (String, Vec<Command>) {
        let (name, people) = (std::mem::take(&mut self.name), std::mem::take(&mut self.people));
        let handle = group_handle(&name);
        (handle, vec![send("os.group", json!({ "name": name, "people": people }))])
    }

    pub fn update(&mut self, handle: &str, msg: &Message, system: &SystemInfo) -> Vec<Command> {
        let Some(group) = system.circle.group(handle) else { return Vec::new() };
        let value = msg.text("value").unwrap_or_default();
        let is_sent = msg.payload.get("submit").is_some();
        let name = msg.msg_type.as_str();
        if let "group_ask" | "group_path" = name {
            self.drafts.insert(format!("{name}:{handle}"), value.into());
        }
        let mut take = |field| self.drafts.remove(&format!("{field}:{handle}")).unwrap_or_default();
        match name {
            "group_ask" if !is_sent => Vec::new(),
            "group_ask" | "group_question" => {
                let question = json!({ "person": handle, "value": take("group_ask") });
                vec![send("os.ask_person", question)]
            }
            "group_path" if !is_sent => Vec::new(),
            "group_path" | "group_folder" => {
                let folders = folders::chosen_after(msg, &take("group_path"), &group.folders);
                vec![send("os.change_group", json!({ "group": handle, "folders": folders }))]
            }
            "group_person" => {
                let mut people = group.people.clone();
                toggle(&mut people, msg);
                vec![send("os.change_group", json!({ "group": handle, "people": people }))]
            }
            _ => Vec::new(),
        }
    }

    pub fn view_new(&self, system: &SystemInfo) -> Vec<UiNode> {
        let mut make = UiNode::button("group_make", tr("Make the group"), ButtonKind::Primary);
        if let UiNode::Button { disabled, .. } = &mut make {
            *disabled = self.name.trim().is_empty() || self.people.is_empty();
        }
        let about =
            tr("You can ask the agents of everybody in it at once. Only you know of the group.");
        let name = input("group_name", &self.name, tr("Its name, such as Lisbon trip"));
        vec![spaced(
            18,
            vec![
                spaced(3, vec![text(tr("New group"), TextStyle::Heading), dim(about)]),
                name,
                who(&self.people, system),
                row(vec![make]),
            ],
        )]
    }

    pub fn view(
        &self,
        handle: &str,
        system: &SystemInfo,
        folders: &folders::Model,
        times: &talks::Times,
    ) -> Vec<UiNode> {
        let circle = &system.circle;
        let Some(group) = circle.group(handle) else {
            return vec![dim(tr("This group is gone."))];
        };
        let draft =
            |field| self.drafts.get(&format!("{field}:{handle}")).map_or("", String::as_str);
        let question = draft("group_ask");
        let can_ask = !question.trim().is_empty() && !group.people.is_empty();
        let remove = format!("os.remove_group:{handle}");
        let remove = UiNode::icon_button(&remove, IconName::Trash, tr("Remove"), true);
        let title = text(&group.name, TextStyle::Heading);
        let about = dim(format!("@{handle}"));
        // Only the questions that went to all of them have an answer from several.
        let is_here = |it: &&Talk| {
            it.from_me
                && matches!(it.what, TalkKind::Asked { .. })
                && group.people.contains(&it.with)
        };
        let asked = circle.talks.iter().filter(is_here);
        vec![spaced(
            18,
            vec![
                row(vec![spaced(3, vec![title, about]), remove]),
                row(vec![
                    input("group_ask", question, tr("Ask everybody's agent something")),
                    button("group_question", tr("Ask"), can_ask),
                ]),
                section(tr("What they answered"), vec![talks::view(asked, circle, times)]),
                UiNode::Separator,
                who(&group.people, system),
                folders.view("group", draft("group_path"), &group.folders),
            ],
        )]
    }
}

/// A checkbox for everybody whom the person knows.
fn who(chosen: &[String], system: &SystemInfo) -> UiNode {
    let boxes = system.circle.contacts.iter().map(|contact| UiNode::Checkbox {
        id: format!("group_person:{}", contact.card.key),
        label: contact.card.name.clone(),
        checked: chosen.contains(&contact.card.key),
        done_style: false,
    });
    let boxes: Vec<UiNode> = boxes.collect();
    let nobody = || vec![dim(tr("You know nobody yet. Type a @name above."))];
    section(tr("Who is in it"), if boxes.is_empty() { nobody() } else { vec![spaced(6, boxes)] })
}

fn toggle(people: &mut Vec<String>, msg: &Message) {
    let key = msg.text("arg").unwrap_or_default();
    people.retain(|it| it != key);
    if msg.payload["checked"] == true {
        people.push(key.into());
    }
}
