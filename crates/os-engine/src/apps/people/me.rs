//! The person's own card, on the page `You`: how others find them.

use os_core::{ButtonKind, Card, Command, Message, SystemInfo, TextStyle, UiNode, tr};
use serde::Serialize;
use serde_json::json;

use super::{github, person::card};
use crate::apps::widgets::{button, change_setting, dim, input, row, section, send, spaced, text};

#[derive(Default, Serialize)]
pub struct Model {
    /// What the person types, while they change the card. Without a key.
    draft: Option<Card>,
    /// The draft is on its way to the server. It stays here in case somebody else has the name.
    is_sent: bool,
    /// Asks whether the card should really go.
    deletes: bool,
    /// The address that the person types, while they choose another server.
    server: Option<String>,
}

impl Model {
    pub fn update(&mut self, msg: &Message, system: &SystemInfo) -> Vec<Command> {
        let value = msg.text("value").unwrap_or_default().to_string();
        let is_sent = msg.payload.get("submit").is_some();
        let draft = || system.circle.me.clone().unwrap_or_default();
        match msg.msg_type.as_str() {
            "me_server" if !is_sent => self.server = Some(value),
            "me_server" | "me_use_server" => {
                let server = self.server.take().unwrap_or(value);
                return vec![change_setting("online.server", json!(server.trim()))];
            }
            "me_other_server" => self.server = Some(system.settings.online.server.clone()),
            "me_no_server" => {
                self.server = None;
                return vec![change_setting("online.server", json!(""))];
            }
            "me_delete" => self.deletes = !self.deletes,
            "me_delete_yes" => {
                (self.deletes, self.draft) = (false, None);
                return vec![send("os.delete_card", json!({}))];
            }
            "me_change" => (self.draft, self.is_sent) = (Some(draft()), false),
            "me_cancel" => self.draft = None,
            "me_handle" => self.draft.get_or_insert_with(draft).handle = value,
            "me_name" => self.draft.get_or_insert_with(draft).name = value,
            "me_about" => self.draft.get_or_insert_with(draft).about = value,
            "me_keep" => {
                let Card { handle, name, about, .. } = self.draft.clone().unwrap_or_default();
                self.is_sent = true;
                let card = json!({ "handle": handle, "name": name, "about": about });
                return vec![send("os.introduce", card)];
            }
            _ => {}
        }
        Vec::new()
    }

    pub fn view(&self, system: &SystemInfo) -> Vec<UiNode> {
        let mut parts = match &system.circle.me {
            _ if self.server.is_some() || system.settings.online.server.is_empty() => {
                vec![self.choose_server(system)]
            }
            Some(me) if self.draft.as_ref().is_none_or(|it| self.is_sent && is_same(it, me)) => {
                let buttons = vec![
                    button("me_change", tr("Change…"), true),
                    button("me_delete", tr("Delete my card"), true),
                ];
                let mut parts = vec![card(me, system.circle.github.as_deref(), buttons)];
                if self.deletes {
                    parts.push(ask_to_delete());
                }
                parts
            }
            me => vec![self.form(me.as_ref())],
        };
        if let Some(problem) = &system.circle.problem {
            parts.push(text(problem, TextStyle::Error));
        }
        if !system.settings.online.server.is_empty() {
            let why = tr(
                "With it, others find you by your account and know that it is you. You need it to \
 publish apps, and for nothing else. SalmOS sees only what is public.",
            );
            parts.push(github::view(&system.circle, why));
            if self.server.is_none() {
                parts.push(row(vec![button("me_other_server", tr("Another server"), true)]));
            }
        }
        parts.push(UiNode::Separator);
        parts
    }

    fn choose_server(&self, system: &SystemInfo) -> UiNode {
        let known = &system.settings.online.server;
        let server = self.server.as_ref().unwrap_or(known);
        let mut choice = vec![
            input("me_server", server, "https://…"),
            button("me_use_server", tr("Use this server"), !server.trim().is_empty()),
        ];
        if !known.is_empty() {
            choice.push(button("me_no_server", tr("Use no server"), true));
        }
        section(
            tr("Meet others"),
            vec![
                dim(tr(
                    "People find each other on a small server. It knows your @name, and to whom \
 you send something and when. It can't read it.",
                )),
                row(choice),
            ],
        )
    }

    fn form(&self, me: Option<&Card>) -> UiNode {
        let empty = Card::default();
        let draft = self.draft.as_ref().or(me).unwrap_or(&empty);
        let is_ready = !draft.handle.trim().is_empty();
        let mut keep = UiNode::button("me_keep", tr("Use this card"), ButtonKind::Primary);
        if let UiNode::Button { disabled, .. } = &mut keep {
            *disabled = !is_ready;
        }
        let mut buttons = vec![keep];
        if me.is_some() {
            buttons.insert(0, button("me_cancel", tr("Cancel"), true));
        }
        let fields = vec![
            input("me_handle", &draft.handle, tr("Your @name, such as ana-maria")),
            input("me_name", &draft.name, tr("What people call you")),
            input(
                "me_about",
                &draft.about,
                tr("What to ask your agent about, such as the Lisbon trip"),
            ),
            row(buttons),
        ];
        section(
            tr("Your card for others"),
            vec![dim(tr("Everybody can find and see it.")), spaced(8, fields)],
        )
    }
}

fn ask_to_delete() -> UiNode {
    let why = tr(
        "Nobody finds you then, what others send doesn't reach you, and somebody else can take your @name. \
 Whom you know stays on this computer.",
    );
    let yes = button("me_delete_yes", tr("card|Delete it"), true);
    let no = UiNode::button("me_delete", tr("card|Keep it"), ButtonKind::Primary);
    section(tr("Delete your card?"), vec![dim(why), row(vec![yes, no])])
}

/// Whether the server has what the person typed.
fn is_same(draft: &Card, me: &Card) -> bool {
    let handle = draft.handle.trim().trim_start_matches('@').to_lowercase();
    let name = draft.name.trim();
    handle == me.handle && (name == me.name || name.is_empty()) && draft.about.trim() == me.about
}
