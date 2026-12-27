//! The page with the ways in which an app leaves this computer.

use os_core::{Command, IconName, Message, SavedApp, TextStyle, UiNode, tr, tr_with};
use serde::Serialize;
use serde_json::json;

use super::Drawer;
use super::mine::titled;
use crate::apps::widgets::{button, dim, row, scroll, spaced, text};

#[derive(Default, Serialize)]
pub struct Sharing {
    /// What the app remembers goes along. Nobody finds that out too late, so it is off at first.
    with_data: bool,
}

impl Drawer {
    pub fn share(&mut self, msg: &Message) -> Vec<Command> {
        let Some(sharing) = &mut self.model.sharing else { return Vec::new() };
        match msg.msg_type.as_str() {
            "with_data" => sharing.with_data = msg.payload["checked"] == true,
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
    pub fn view(&self, app: &SavedApp, has_market: bool) -> UiNode {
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
}

/// One way out, as a card.
fn way(icon: IconName, title: &str, about: &str, action: UiNode) -> UiNode {
    let picture = UiNode::Icon { id: format!("picture:{title}"), name: icon, label: String::new() };
    let title = row(vec![picture, text(title, TextStyle::Strong)]);
    UiNode::Group { label: String::new(), children: vec![title, dim(about), row(vec![action])] }
}
