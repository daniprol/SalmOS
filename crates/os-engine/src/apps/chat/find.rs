//! The channels of a network, to look for one.

use os_core::{ButtonKind, Command, IconName, Message, TextStyle, UiNode, tr, tr_with};

use super::model::{Model, Page};
use crate::apps::widgets::{button, column, dim, input, note, row, table, text};

/// A network can have ten thousands of them.
const MAX_KEPT: usize = 20_000;
const MAX_SHOWN: usize = 200;

#[derive(Default)]
pub struct Finding {
    /// What the person looks for.
    words: String,
    channels: Vec<Channel>,
    is_done: bool,
    picked: Option<usize>,
}

struct Channel {
    name: String,
    people: usize,
    topic: String,
}

impl Finding {
    pub fn begin(&mut self) {
        *self = Finding { words: std::mem::take(&mut self.words), ..Finding::default() };
    }

    pub fn add(&mut self, name: &str, people: &str, topic: &str) {
        if self.channels.len() < MAX_KEPT {
            let people = people.parse().unwrap_or_default();
            self.channels.push(Channel { name: name.into(), people, topic: topic.into() });
        }
    }

    /// The largest ones first.
    pub fn end(&mut self) {
        self.is_done = true;
        self.channels.sort_by(|one, other| {
            other.people.cmp(&one.people).then_with(|| one.name.cmp(&other.name))
        });
    }

    pub fn tools(&self, network: &str) -> UiNode {
        row(vec![
            text(tr_with("Channels on {network}", &[("network", &network)]), TextStyle::Strong),
            input("words", &self.words, tr("What do you want to talk about?")),
            UiNode::icon_button("back", IconName::Close, tr("Back to the chat"), true),
        ])
    }

    fn found(&self) -> Vec<&Channel> {
        let words = self.words.to_lowercase();
        let words: Vec<&str> = words.split_whitespace().collect();
        let fits = |channel: &&Channel| {
            let text = format!("{} {}", channel.name, channel.topic).to_lowercase();
            words.iter().all(|word| text.contains(word))
        };
        self.channels.iter().filter(fits).collect()
    }
}

impl Model {
    pub fn view_channels(&self) -> UiNode {
        let Some(place) = self.place() else { return dim("") };
        let finding = &place.finding;
        let found = if finding.is_done { finding.found() } else { Vec::new() };
        let status = match (finding.is_done, found.len()) {
            (false, _) => {
                tr_with("{count} channels so far…", &[("count", &finding.channels.len())])
            }
            (true, 1) => tr("1 channel").into(),
            (true, 0) => tr("No channel has these words").into(),
            (true, count) if count > MAX_SHOWN => tr_with(
                "The largest {shown} of {count} channels. Write a word to find others",
                &[("shown", &MAX_SHOWN), ("count", &count)],
            ),
            (true, count) => tr_with("{count} channels", &[("count", &count)]),
        };
        let rows = found.iter().take(MAX_SHOWN).map(|channel| {
            vec![channel.name.clone(), channel.people.to_string(), channel.topic.clone()]
        });
        let headers = [tr("Channel"), tr("People"), tr("Topic")];
        let list = table("channel", &headers, rows.collect(), Vec::new(), finding.picked);
        let content = if finding.channels.is_empty() && !finding.is_done {
            dim(tr("The server is sending its list"))
        } else {
            list
        };
        let go = match finding.picked {
            Some(_) => UiNode::button("go_there", tr("Go there"), ButtonKind::Primary),
            None => button("go_there", tr("Go there"), false),
        };
        column(vec![content, row(vec![go, note(status)])])
    }

    pub fn use_channels(&mut self, msg: &Message) -> Vec<Command> {
        let at = self.at.place;
        let Some(place) = self.places.get_mut(at) else { return Vec::new() };
        match msg.msg_type.as_str() {
            "words" => {
                place.finding.words = msg.text("value").unwrap_or_default().into();
                place.finding.picked = None;
            }
            "back" => self.page = Page::Talk,
            "channel" | "go_there" => {
                let picked = msg.index("index").or(place.finding.picked);
                place.finding.picked = picked;
                let name =
                    picked.and_then(|index| Some(place.finding.found().get(index)?.name.clone()));
                let is_chosen = msg.msg_type == "go_there" || msg.payload["open"] == true;
                if let Some(name) = name.filter(|_| is_chosen) {
                    self.page = Page::Talk;
                    return self.join(at, &name, "");
                }
            }
            _ => {}
        }
        Vec::new()
    }
}
