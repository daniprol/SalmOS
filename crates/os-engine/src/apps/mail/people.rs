//! The people that a letter goes to: a few letters of a name are enough.

use os_core::mail::{Draft, Person};
use os_core::{Command, IconName, MailAction, Message, UiNode};

use super::list::name_of;
use super::loads::Asked;
use super::model::{Model, mail};

/// How many people are offered.
const MAX_OFFERED: usize = 6;
const LINES: [&str; 3] = ["to", "cc", "bcc"];

/// People whose names fit to what the person writes.
#[derive(Default)]
pub struct Finding {
    /// The line that the person writes in: `to`, `cc` or `bcc`.
    pub line: &'static str,
    pub people: Vec<Person>,
    pub chosen: usize,
    asked: Asked,
}

pub fn line_of<'d>(draft: &'d mut Draft, name: &str) -> &'d mut String {
    match name {
        "cc" => &mut draft.cc,
        "bcc" => &mut draft.bcc,
        _ => &mut draft.to,
    }
}

impl Model {
    /// The person typed in one of these lines, or pressed a key in it.
    pub fn use_line(&mut self, msg: &Message) -> Vec<Command> {
        let line = LINES.into_iter().find(|line| *line == msg.msg_type).unwrap_or("to");
        let is_guest = self.is_guest;
        let Some(writing) = self.writing() else { return Vec::new() };
        let last = writing.finding.people.len().saturating_sub(1);
        match msg.text("key") {
            Some("down") => {
                writing.finding.chosen = (writing.finding.chosen + 1).min(last);
                return Vec::new();
            }
            Some("up") => {
                writing.finding.chosen = writing.finding.chosen.saturating_sub(1);
                return Vec::new();
            }
            Some(_) => return self.take_person(None),
            None => {}
        }
        if msg.payload["submit"] == true {
            return self.take_person(None);
        }
        let Some(value) = msg.text("value") else { return Vec::new() };
        *line_of(&mut writing.draft, line) = value.into();
        (writing.finding.line, writing.finding.chosen) = (line, 0);
        (writing.doubt, writing.shows_copies) = (None, writing.shows_copies || line != "to");
        if !is_guest {
            writing.is_read(line);
        }
        let saves = writing.save();
        [saves, self.find_people()].concat()
    }

    fn find_people(&mut self) -> Vec<Command> {
        let Some(writing) = self.writing() else { return Vec::new() };
        let words = last_part(line_of(&mut writing.draft, writing.finding.line)).to_string();
        if words.is_empty() {
            writing.finding.people.clear();
            return Vec::new();
        }
        let asks = writing.finding.asked.begin();
        asks.then(|| mail(MailAction::FindPeople { words })).into_iter().collect()
    }

    pub fn take_people(&mut self, words: &str, people: Vec<Person>) -> Vec<Command> {
        let Some(writing) = self.writing() else { return Vec::new() };
        let is_old = writing.finding.asked.end();
        let line = line_of(&mut writing.draft, writing.finding.line);
        if last_part(line) == words {
            // Somebody whose address is there already needs no offer.
            let is_new = |it: &Person| !line.contains(&it.address);
            writing.finding.people = people.into_iter().filter(is_new).take(MAX_OFFERED).collect();
            writing.finding.chosen = 0;
        }
        if is_old { self.find_people() } else { Vec::new() }
    }

    /// Puts the chosen one into the line, instead of the letters that found them.
    pub fn take_person(&mut self, index: Option<usize>) -> Vec<Command> {
        let Some(writing) = self.writing() else { return Vec::new() };
        let people = std::mem::take(&mut writing.finding.people);
        let Some(person) = people.get(index.unwrap_or(writing.finding.chosen)) else {
            return Vec::new();
        };
        let line = line_of(&mut writing.draft, writing.finding.line);
        let start = line.trim_end().len() - last_part(line).len();
        line.truncate(start);
        let gap = if line.is_empty() || line.ends_with(' ') { "" } else { " " };
        *line = format!("{line}{gap}{}, ", in_line(person));
        writing.save()
    }
}

impl Finding {
    /// Below the line that the person writes in.
    pub fn view(&self, line: &str) -> Option<UiNode> {
        (self.line == line && !self.people.is_empty()).then(|| UiNode::List {
            depths: Vec::new(),
            id: "people".into(),
            items: self.people.iter().map(|it| name_of(it).to_string()).collect(),
            icons: vec![IconName::Users; self.people.len()],
            notes: self.people.iter().map(|it| it.address.clone()).collect(),
            selected_index: Some(self.chosen),
            selected: None,
            drops: Vec::new(),
            gives: Vec::new(),
            tones: Vec::new(),
        })
    }
}

/// What stands after the last comma: the part that the person writes now.
fn last_part(line: &str) -> &str {
    line.rsplit([',', ';']).next().unwrap_or_default().trim()
}

/// Such as `Ana Lopez <ana@example.org>`. A name with signs that mean something there is left out.
fn in_line(person: &Person) -> String {
    let name = person.name.trim();
    let is_plain = !name.is_empty() && !name.contains(|it| ",;<>\"@()[]:\\".contains(it));
    if is_plain { format!("{name} <{}>", person.address) } else { person.address.clone() }
}
