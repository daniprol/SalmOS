//! The page for the accounts that are connected: names, signatures, and saying goodbye.

use os_core::mail::{AccountStatus, MailAccount, MailState, mail_key};
use os_core::{ButtonKind, Command, MailAction, Message, TextStyle, UiNode, tr, tr_with};
use serde_json::json;

use super::model::{Model, Page, mail};
use super::setup::Form;
use super::view::state_in_words;
use crate::apps::widgets::{button, column, dim, input, row, scroll, section, send, spaced, text};

/// For how many days the texts of the letters are here, see [`MailAccount::days`].
const DAYS: [u32; 4] = [30, 90, 365, 0];

/// What the person changed and did not save yet.
#[derive(Default)]
pub struct Accounts {
    chosen: usize,
    changed: Option<MailAccount>,
    /// Asks whether the account should really go.
    removes: bool,
}

impl Model {
    pub fn show_accounts(&mut self) -> Vec<Command> {
        self.leave_for(Page::Accounts(Box::default()))
    }

    pub fn view_accounts(&self, page: &Accounts) -> UiNode {
        let mut parts = vec![text(tr("Accounts"), TextStyle::Heading)];
        if self.accounts.len() > 1 {
            parts.push(UiNode::Radio {
                id: "account".into(),
                options: self.accounts.iter().map(|it| it.account.address.clone()).collect(),
                selected_index: page.chosen,
            });
        }
        if let Some(status) = self.accounts.get(page.chosen) {
            parts.extend(view_account(status, page));
        }
        parts.push(dim(tr(
            "The copy of your letters on this computer is a file that only you can read. It is not encrypted.",
        )));
        let buttons = row(vec![
            UiNode::button("close", tr("Back to the letters"), ButtonKind::Primary),
            button("add_account", tr("Add an account"), true),
        ]);
        spaced(8, vec![scroll("accounts", vec![spaced(16, parts)]), column(vec![buttons])])
    }

    pub fn use_accounts(&mut self, msg: &Message) -> Vec<Command> {
        if msg.msg_type == "add_account" {
            return self.show_setup();
        }
        let Page::Accounts(page) = &mut self.page else { return Vec::new() };
        let Some(known) = self.accounts.get(page.chosen).map(|it| &it.account) else {
            return Vec::new();
        };
        let mut account = page.changed.clone().unwrap_or_else(|| known.clone());
        let value = || msg.text("value").unwrap_or_default().to_string();
        match msg.msg_type.as_str() {
            "account" => {
                let chosen = msg.index("index").unwrap_or_default();
                **page = Accounts { chosen, ..Accounts::default() };
                return Vec::new();
            }
            "account_name" => account.name = value(),
            "signature" => account.signature = value(),
            "days" => {
                account.days = msg.index("index").and_then(|at| DAYS.get(at).copied()).unwrap_or(0);
            }
            "save_account" => {
                page.changed = None;
                return vec![mail(MailAction::ChangeAccount { account })];
            }
            "sign_in_again" => {
                let form = Form::of(known);
                return self.leave_for(Page::Setup(Box::new(form)));
            }
            "remove" => page.removes = !page.removes,
            "remove_yes" => {
                let account = known.id.clone();
                **page = Accounts::default();
                let key = json!({ "name": mail_key(&account), "value": "" });
                return vec![mail(MailAction::RemoveAccount { account }), send("os.secret", key)];
            }
            _ => return Vec::new(),
        }
        page.changed = (account != *known).then_some(account);
        Vec::new()
    }
}

fn view_account(status: &AccountStatus, page: &Accounts) -> Vec<UiNode> {
    let account = page.changed.as_ref().unwrap_or(&status.account);
    let state = state_in_words(&status.state).unwrap_or_else(|| tr("connected").into());
    let is_bad = matches!(status.state, MailState::Refused { .. });
    let state = tr_with("{address}: {state}", &[("address", &account.address), ("state", &state)]);
    let mut signature =
        input("signature", &account.signature, tr("Below each letter that you write"));
    if let UiNode::Input { rows, .. } = &mut signature {
        *rows = 4;
    }
    let mut parts = vec![
        text(state, if is_bad { TextStyle::Error } else { TextStyle::Normal }),
        section(
            tr("Your name"),
            vec![input("account_name", &account.name, tr("As others see it, such as Ana Lopez"))],
        ),
        section(tr("Signature"), vec![signature]),
        section(
            tr("Letters on this computer"),
            vec![
                UiNode::Select {
                    id: "days".into(),
                    options: DAYS.map(|days| days_in_words(days).to_string()).to_vec(),
                    selected_index: DAYS.iter().position(|days| *days == account.days).unwrap_or(1),
                },
                dim(tr(
                    "Of older letters you see who wrote, when and about what. The text comes when you open one.",
                )),
            ],
        ),
        row(vec![
            button("save_account", tr("Save"), page.changed.is_some()),
            button("sign_in_again", tr("Password and servers"), true),
            button("remove", tr("Remove this account"), true),
        ]),
    ];
    if page.removes {
        let question =
            tr("Its copy on this computer goes away, with drafts that were not sent. Nothing \
             changes on the server.");
        parts.push(UiNode::Group {
            label: String::new(),
            children: vec![spaced(
                8,
                vec![
                    text(question, TextStyle::Normal),
                    row(vec![
                        button("remove_yes", tr("account|Remove it"), true),
                        UiNode::button("remove", tr("account|Keep it"), ButtonKind::Primary),
                    ]),
                ],
            )],
        });
    }
    parts
}

fn days_in_words(days: u32) -> &'static str {
    match days {
        30 => tr("The texts of the last month"),
        90 => tr("The texts of the last three months"),
        365 => tr("The texts of the last year"),
        _ => tr("The texts of all letters"),
    }
}
