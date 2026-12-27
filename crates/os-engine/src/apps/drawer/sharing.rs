//! The page with the ways in which an app leaves this computer.

use os_core::{
    Circle, Command, Contact, IconName, Message, SavedApp, TalkKind, TextStyle, UiNode, tr, tr_with,
};
use serde::Serialize;
use serde_json::json;

use super::Drawer;
use super::mine::titled;
use crate::apps::PEOPLE_ID;
use crate::apps::widgets::{button, dim, row, scroll, spaced, text};

#[derive(Default, Serialize)]
pub struct Sharing {
    /// What the app remembers goes along. Nobody finds that out too late, so it is off at first.
    with_data: bool,
    /// The one of [`friends`] who gets it.
    whom: usize,
}

/// Who can get an app: a contact who said yes.
fn friends(circle: &Circle) -> Vec<&Contact> {
    circle.contacts.iter().filter(|it| it.agreed).collect()
}

impl Drawer {
    pub fn share(&mut self, msg: &Message) -> Vec<Command> {
        let Some(sharing) = &mut self.model.sharing else { return Vec::new() };
        match msg.msg_type.as_str() {
            "with_data" => sharing.with_data = msg.payload["checked"] == true,
            "whom" => sharing.whom = msg.index("index").unwrap_or_default(),
            "send_app" => {
                let with_data = sharing.with_data;
                let friends = friends(&self.system.circle);
                let Some(friend) = friends.get(sharing.whom) else { return Vec::new() };
                let payload = json!({ "person": friend.card.key, "with_data": with_data });
                return self.about_app("os.send_app", payload);
            }
            "export_folder" => {
                return self.about_app("os.export_app", json!({ "as_folder": true }));
            }
            _ => {
                let with_data = sharing.with_data;
                return self.about_app("os.export_app", json!({ "with_data": with_data }));
            }
        }
        Vec::new()
    }
}

impl Sharing {
    /// `has_market`: there is a server to publish it on.
    pub fn view(&self, app: &SavedApp, has_market: bool, circle: &Circle) -> UiNode {
        let title = tr_with("Share {title}", &[("title", &app.info.title)]);
        let names = vec![
            text(title, TextStyle::Heading),
            dim(tr("Whoever gets it has a copy of their own")),
        ];
        let back = UiNode::icon_button("back", IconName::Back, tr("Back"), true);
        let mut parts = vec![row(vec![back, spaced(2, names)])];
        if !app.holds.is_empty() {
            let label = tr_with("What is in it: {data}", &[("data", &app.holds)]);
            let checkbox = UiNode::Checkbox {
                id: "with_data".into(),
                label,
                checked: self.with_data,
                done_style: false,
            };
            let warning = tr("Everybody who opens it can read this data. Your files, keys and \
                              talks with your agent never go along.");
            parts.push(titled(tr("What goes along with the app"), vec![checkbox, dim(warning)]));
        }
        let mut ways = vec![
            self.to_somebody(app, circle),
            way(
                IconName::Save,
                tr("A file"),
                tr("One file for a mail, a chat or a website. Others open it in SalmOS."),
                button("export", tr("Write the file"), true),
            ),
            way(
                IconName::Folder,
                tr("A repository on GitHub"),
                tr("A folder to put there, without your data. Others get the app and its \
                        updates as owner/repo."),
                button("export_folder", tr("Write the folder"), true),
            ),
        ];
        if has_market {
            let about = match self.with_data {
                true => tr("Discover never takes your data"),
                false => tr("Everybody can find it there. Its code stays in your repository."),
            };
            let publish = button("publish", tr("Publish…"), !self.with_data);
            ways.push(way(IconName::Store, tr("Discover"), about, publish));
        }
        parts.push(UiNode::Grid { cols: 2, gap: None, children: ways });
        scroll("sharing", parts)
    }

    /// The way to a contact, with what came of the last time.
    fn to_somebody(&self, app: &SavedApp, circle: &Circle) -> UiNode {
        let title = tr("Somebody you know");
        let friends = friends(circle);
        let Some(friend) = friends.get(self.whom) else {
            let about = tr("Add somebody in People, and you can send it right to their SalmOS.");
            let open = button(&format!("os.open:{PEOPLE_ID}"), tr("Open People"), true);
            return way(IconName::Person, title, about, open);
        };
        let names = friends.iter().map(|it| it.card.name.clone()).collect();
        let whom = UiNode::Select { id: "whom".into(), options: names, selected_index: self.whom };
        let is_this = |what: &TalkKind| matches!(what, TalkKind::Gave { package } if package.name == app.info.title);
        let sent = circle.talks.iter().rev().filter(|it| it.from_me && it.with == friend.card.key);
        let line = match sent.into_iter().find(|it| is_this(&it.what)) {
            None => dim(tr("It appears on your page in their People.")),
            Some(talk) => match &talk.problem {
                None => dim(tr_with("Sent to {name}", &[("name", &friend.card.name)])),
                Some(problem) => text(
                    tr_with("It did not get there: {reason}", &[("reason", problem)]),
                    TextStyle::Error,
                ),
            },
        };
        card(
            IconName::Person,
            title,
            vec![line, row(vec![whom, button("send_app", tr("Send"), true)])],
        )
    }
}

/// One way out, as a card.
fn way(icon: IconName, title: &str, about: &str, action: UiNode) -> UiNode {
    card(icon, title, vec![dim(about), row(vec![action])])
}

fn card(icon: IconName, title: &str, parts: Vec<UiNode>) -> UiNode {
    let picture = UiNode::Icon { id: format!("picture:{title}"), name: icon, label: String::new() };
    let title = row(vec![picture, text(title, TextStyle::Strong)]);
    UiNode::Group { label: String::new(), children: [vec![title], parts].concat() }
}
