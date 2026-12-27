//! What the person shares: a page with everything that somebody else can see now, and one for each workspace.
//!
//! The links are not here, because agents and guests can see this window too.

use os_core::{
    ButtonKind, Command, IconName, Invite, Message, Role, Scope, Space, SystemInfo, TextStyle,
    UiNode, tr, tr_with,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::Row;
use crate::apps::widgets::{button, column, dim, icon_list, input, row, section, send_to, text};
use crate::desktop::{DESKTOP_ID, folder_of};

#[derive(Default, Serialize)]
pub struct Model {
    /// The link that the person types. It is a secret, so an agent doesn't see it in the model.
    #[serde(skip)]
    link: String,
    /// The name of the next workspace.
    name: String,
}

impl Model {
    /// The rows for the list of pages: everything that is shared, and then the workspaces.
    pub fn rows(&self, system: &SystemInfo) -> Vec<Row> {
        let space = |space: &Space| Row {
            note: match space.people.len() {
                0 => String::new(),
                count => count.to_string(),
            },
            ..Row::new(IconName::Globe, &space.name)
        };
        let first = Row::new(IconName::Share, tr("Shared"));
        [first].into_iter().chain(system.spaces.iter().map(space)).collect()
    }

    /// The page of the row `index`.
    pub fn view(&self, index: usize, system: &SystemInfo) -> Vec<UiNode> {
        match index.checked_sub(1).and_then(|index| system.spaces.get(index)) {
            Some(space) => space_page(space, system),
            None => self.shared_page(system),
        }
    }

    fn shared_page(&self, system: &SystemInfo) -> Vec<UiNode> {
        let mut page = vec![text(tr("Shared"), TextStyle::Heading)];
        if system.invites.is_empty() {
            page.push(dim(tr("Nothing is shared now.")));
        }
        page.extend(system.invites.iter().map(|invite| shared(invite, system)));
        let link = input("space_link", &self.link, tr("The link that somebody sent you"));
        let join = button("space_join", tr("Join"), !self.link.trim().is_empty());
        page.push(section(tr("Join somebody else"), vec![row(vec![link, join])]));
        let name = input("space_name", &self.name, tr("Such as Lisbon trip"));
        let make = button("space_new", tr("Create"), !self.name.trim().is_empty());
        let about = tr(
            "Windows that belong together, with a folder of their own. Only you have it until you share it.",
        );
        page.push(section(tr("New workspace"), vec![dim(about), row(vec![name, make])]));
        page
    }

    pub fn update(&mut self, msg: &Message, _system: &SystemInfo) -> Vec<Command> {
        let words = msg.text("value");
        let is_done = msg.payload["submit"] == true;
        let id = msg.text("arg").unwrap_or_default();
        let to_desktop =
            |msg_type: &str, payload: Value| vec![send_to(DESKTOP_ID, msg_type, payload)];
        match msg.msg_type.as_str() {
            "space_link" | "space_join" => {
                self.link = words.map_or(std::mem::take(&mut self.link), String::from);
                if is_done || msg.msg_type == "space_join" {
                    let link = std::mem::take(&mut self.link);
                    return to_desktop("os.join", json!({ "link": link.trim() }));
                }
            }
            "space_name" | "space_new" => {
                self.name = words.map_or(std::mem::take(&mut self.name), String::from);
                if is_done || msg.msg_type == "space_new" {
                    let name = std::mem::take(&mut self.name);
                    return to_desktop("os.new_space", json!({ "name": name }));
                }
            }
            "space_go" => return to_desktop("os.go_space", json!({ "id": id })),
            "space_share" => return vec![send_to(id, "os.offer", json!({}))],
            "space_stop" => return vec![send_to(id, "os.unshare", json!({}))],
            "space_remove" => return to_desktop("os.remove_space", json!({ "id": id })),
            _ => {}
        }
        Vec::new()
    }
}

fn space_page(space: &Space, system: &SystemInfo) -> Vec<UiNode> {
    let id = &space.id;
    let place = match &space.host {
        Some(host) => tr_with("A workspace on {name}'s computer", &[("name", host)]),
        None => tr("A workspace on this computer").into(),
    };
    let go = UiNode::button(&format!("space_go:{id}"), tr("Go there"), ButtonKind::Primary);
    let mut buttons = vec![go];
    let scope = Scope::Space { id: id.clone() };
    if space.host.is_none() {
        buttons.push(button(&format!("space_share:{id}"), tr("Share…"), true));
        if system.invites.iter().any(|invite| invite.scope == scope) {
            buttons.push(button(&format!("space_stop:{id}"), tr("Stop sharing"), true));
        }
    }
    let leave = if space.host.is_some() { tr("Leave") } else { tr("Remove") };
    buttons.push(button(&format!("space_remove:{id}"), leave, true));

    let title = |id: &String| system.windows.iter().find(|window| window.id == *id);
    let mut people = vec![tr("You").to_string()];
    people.extend(space.people.iter().map(|(name, at)| match at.as_ref().and_then(title) {
        Some(window) => format!("{name} · {}", window.title),
        None => name.clone(),
    }));
    let who = icon_list("", people.into_iter().map(|name| (IconName::Person, name)), None);
    let windows = space.windows.iter().filter_map(title);
    let what = icon_list("", windows.map(|window| (window.icon, window.title.clone())), None);
    let mut page = vec![
        text(&space.name, TextStyle::Heading),
        dim(place),
        row(buttons),
        section(tr("Who is in it"), vec![who]),
        section(tr("What is in it"), vec![what]),
    ];
    if let Some(folder) = folder_of(space) {
        page.push(dim(tr_with("Its files are in the folder {folder}", &[("folder", &folder)])));
    }
    page
}

fn shared(invite: &Invite, system: &SystemInfo) -> UiNode {
    let what = match &invite.scope {
        Scope::Desktop => tr("Whole desktop").to_string(),
        Scope::Space { id } => {
            let space = system.spaces.iter().find(|space| space.id == *id);
            space.map_or(id, |space| &space.name).clone()
        }
        Scope::Window { id } => {
            let window = system.windows.iter().find(|window| window.id == *id);
            window.map_or(id, |window| &window.title).clone()
        }
    };
    let how = match invite.role {
        Role::Viewer => tr("Others can look at it."),
        Role::Editor | Role::Owner => tr("Others can use it."),
    };
    let stop = button(&format!("os.unshare:{}", invite.id), tr("Stop sharing"), true);
    column(vec![row(vec![text(what, Default::default()), stop]), dim(how)])
}
