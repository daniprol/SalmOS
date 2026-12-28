//! The page of somebody whom the person knows, or who wants that.

use std::collections::BTreeMap;
use std::fmt::Display;

use os_core::{
    Answer, AnswerRule, ButtonKind, Card, Command, Contact, IconName, Lookup, Message, Person,
    SystemInfo, Talk, TalkKind, TextStyle, UiNode, tr, tr_with,
};
use serde::Serialize;
use serde_json::json;

use super::{folders, talks};
use crate::apps::widgets::{button, column, dim, input, row, section, send, send_to, spaced, text};
use crate::desktop::DESKTOP_ID;

/// In the order of the options.
const RULES: [AnswerRule; 3] = [AnswerRule::Never, AnswerRule::AskMe, AnswerRule::ByItself];

/// The tab with what the agent may do for this person.
const ANSWERS: usize = 1;

#[derive(Default, Serialize)]
pub struct Model {
    tab: usize,
    /// What the person types, by the id of the field and the person or question that it is for.
    #[serde(skip)]
    drafts: BTreeMap<String, String>,
}

impl Model {
    /// `key` is that of the card on the open page.
    pub fn update(&mut self, key: &str, msg: &Message, system: &SystemInfo) -> Vec<Command> {
        let Some(contact) = system.circle.contact(key) else { return Vec::new() };
        // The person, or the question that gets an answer.
        let about = msg.text("arg").unwrap_or(key).to_string();
        let is_sent = msg.payload.get("submit").is_some();
        let name = msg.msg_type.as_str();
        if let "person_write" | "person_ask" | "person_answer" | "person_path" = name {
            let value = msg.text("value").unwrap_or_default();
            self.drafts.insert(format!("{name}:{about}"), value.into());
            if !is_sent {
                return Vec::new();
            }
        }
        match name {
            "person_write" | "person_say" => self.send_draft("person_write", "os.say", key),
            "person_ask" | "person_question" => self.send_draft("person_ask", "os.ask_person", key),
            "person_answer" | "person_reply" => {
                self.send_draft("person_answer", "os.answer_person", &about)
            }
            "person_path" | "person_folder" => {
                let draft = self.drafts.remove(&format!("person_path:{key}")).unwrap_or_default();
                let folders = folders::chosen_after(msg, &draft, &contact.folders);
                vec![send("os.change_person", json!({ "person": key, "folders": folders }))]
            }
            "person_tab" => {
                self.tab = msg.index("index").unwrap_or_default();
                Vec::new()
            }
            "person_rule" => {
                let rule = msg.index("index").and_then(|index| RULES.get(index));
                let change = |rule| json!({ "person": key, "answers": rule });
                rule.map(|rule| send("os.change_person", change(rule))).into_iter().collect()
            }
            "person_join" => {
                let talk = system.circle.talk(&about).map(|it| &it.what);
                let Some(TalkKind::Invited { title, link }) = talk else { return Vec::new() };
                let invitation = json!({ "link": link, "title": title });
                vec![send_to(DESKTOP_ID, "os.join", invitation)]
            }
            "person_look" => {
                vec![send("os.look_at_gift", json!({ "talk": about }))]
            }
            _ => Vec::new(),
        }
    }

    fn send_draft(&mut self, field: &str, message: &str, about: &str) -> Vec<Command> {
        let draft = self.drafts.remove(&format!("{field}:{about}")).unwrap_or_default();
        if draft.trim().is_empty() {
            return Vec::new();
        }
        let whom = if field == "person_answer" { "talk" } else { "person" };
        vec![send(message, json!({ whom: about, "value": draft }))]
    }

    fn draft(&self, field: &str, about: &str) -> &str {
        self.drafts.get(&format!("{field}:{about}")).map_or("", String::as_str)
    }

    pub fn view(
        &self,
        key: &str,
        system: &SystemInfo,
        folders: &folders::Model,
        times: &talks::Times,
    ) -> Vec<UiNode> {
        let circle = &system.circle;
        let Some(contact) = circle.contact(key) else {
            return vec![dim(tr("Nobody yet."))];
        };
        let name = &contact.card.name;
        let names = &[("name", name as &dyn Display)];
        let remove = format!("os.remove_person:{key}");
        let remove = UiNode::icon_button(&remove, IconName::Trash, tr("Remove"), true);
        let mut parts =
            vec![card(&contact.card, circle.accounts.get(key).map(String::as_str), vec![remove])];
        if !contact.agreed {
            let again = button(&format!("os.add_person:{key}"), tr("Ask again"), true);
            let wait =
                tr_with("{name} has to say yes first. Then you can write to each other.", names);
            parts.push(spaced(8, vec![dim(wait), row(vec![again])]));
        } else {
            let line = |field: &str, hint: String, id: &str, label: &str| {
                let draft = self.draft(field, key);
                row(vec![input(field, draft, &hint), button(id, label, !draft.trim().is_empty())])
            };
            let write = tr_with("Write to {name}", names);
            let ask = tr_with("Ask {name}'s agent something", names);
            parts.push(spaced(
                8,
                vec![
                    line("person_write", write, "person_say", tr("Send")),
                    line("person_ask", ask, "person_question", tr("Ask")),
                ],
            ));
        }
        let waits = |it: &&Talk| !it.from_me && it.answer() == Some(&Answer::Waits);
        let mine = circle.talks.iter().filter(|it| it.with == key);
        parts.extend(mine.clone().filter(waits).map(|talk| self.question(talk, name)));
        let mut page = vec![talks::view(mine, circle, times)];
        if self.tab == ANSWERS {
            page = vec![rules(contact)];
            if contact.answers != AnswerRule::Never {
                let draft = self.draft("person_path", key);
                page.push(folders.view("person", draft, &contact.folders));
            }
        }
        parts.push(UiNode::Tabs {
            id: "person_tab".into(),
            labels: vec![tr("So far").into(), tr("What your agent answers").into()],
            selected_index: self.tab,
            children: vec![spaced(18, page)],
            closable: false,
        });
        vec![spaced(18, parts)]
    }

    /// A question that waits for the person.
    fn question(&self, talk: &Talk, name: &str) -> UiNode {
        let TalkKind::Asked { question, .. } = &talk.what else { return column(Vec::new()) };
        let id = &talk.id;
        let draft = self.draft("person_answer", id);
        let answers = row(vec![
            button(&format!("os.refuse_answer:{id}"), tr("Don't answer"), true),
            button(&format!("person_reply:{id}"), tr("Answer"), !draft.trim().is_empty()),
        ]);
        let asks =
            tr_with("{name}'s agent asks: {question}", &[("name", &name), ("question", question)]);
        UiNode::Group {
            label: String::new(),
            children: vec![
                text(asks, TextStyle::Strong),
                input(&format!("person_answer:{id}"), draft, tr("Your answer")),
                answers,
            ],
        }
    }
}

fn rules(contact: &Contact) -> UiNode {
    let options =
        [tr("It gets no answer"), tr("Show me each answer first"), tr("Answer by itself")];
    let rules = UiNode::Radio {
        id: "person_rule".into(),
        options: options.map(String::from).to_vec(),
        selected_index: RULES.iter().position(|it| *it == contact.answers).unwrap_or(1),
    };
    let when = tr_with("When {name}'s agent asks yours", &[("name", &contact.card.name)]);
    section(&when, vec![rules])
}

/// Who somebody is, on top of a page. `github` is what the server says about their account. What they write
/// about themselves comes after it and in quotes, so that nobody can fake this line.
pub fn card(card: &Card, github: Option<&str>, buttons: Vec<UiNode>) -> UiNode {
    let github = match github {
        Some(login) => {
            text(tr_with("✓ {login} on GitHub", &[("login", &login)]), TextStyle::Strong)
        }
        None => dim(tr("No account on GitHub")),
    };
    let mut lines =
        vec![text(&card.name, TextStyle::Heading), dim(format!("@{}", card.handle)), github];
    if !card.about.is_empty() {
        lines.push(dim(format!("“{}”", card.about)));
    }
    row([vec![spaced(3, lines)], buttons].concat())
}

/// Who fits the words that the person looked for.
pub fn found(system: &SystemInfo) -> Vec<UiNode> {
    let circle = &system.circle;
    let Lookup { words, people, is_done } = &circle.lookup;
    let names = &[("words", words as &dyn Display)];
    if people.is_empty() {
        let is_short = words.chars().count() < 2;
        return vec![dim(match (is_done, is_short) {
            (true, true) => tr("Type at least 2 letters.").into(),
            (true, false) => tr_with("Nobody fits “{words}”.", names),
            (false, _) => tr_with("Looking for “{words}”…", names),
        })];
    }
    let mut parts = Vec::new();
    if circle.me.is_none() {
        parts.push(dim(tr("Choose a @name for yourself first, on the page You.")));
    }
    for Person { card: them, github } in people {
        let next = if circle.contact(&them.key).is_some() {
            button(&format!("person_show:{}", them.key), tr("Open"), true)
        } else {
            button(&format!("person_add:{}", them.key), tr("Add"), circle.me.is_some())
        };
        parts.push(card(them, github.as_deref(), vec![next]));
        parts.push(UiNode::Separator);
    }
    parts.push(dim(tr("Whoever you add has to say yes first. Then you can write to each other.")));
    vec![spaced(14, parts)]
}

/// Somebody who wants to be a contact.
pub fn waiting(key: &str, system: &SystemInfo) -> Vec<UiNode> {
    let Some(them) = system.circle.waiting.iter().find(|it| it.key == key) else {
        return vec![dim(tr("Nobody yet."))];
    };
    let names = &[("name", &them.name as &dyn Display)];
    let yes = tr_with("Add {name}", names);
    let answers = row(vec![
        button(&format!("os.refuse_person:{key}"), tr("No, thanks"), true),
        UiNode::button(&format!("person_add:{key}"), &yes, ButtonKind::Primary),
    ]);
    let what = tr_with(
        "{name} wants to write to you. Their agent can ask yours then, and you see each answer first.",
        names,
    );
    let github = system.circle.accounts.get(key).map(String::as_str);
    vec![spaced(18, vec![card(them, github, Vec::new()), dim(what), answers])]
}
