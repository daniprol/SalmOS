//! One conversation: a channel, a private chat, or what the server itself says.

use os_core::ui::{ChatKind, ChatLine};
use os_core::{tr, tr_with};

use super::people::Person;

/// How many lines a conversation has at most, and how many of the oldest go at once.
const MAX_LINES: usize = 500;
const FEWER: usize = 100;
/// So many names are in one line about who came and went.
const MAX_NAMES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomKind {
    Server,
    Channel,
    Private,
}

pub struct Line {
    /// Such as `2026-12-26`.
    pub day: String,
    pub shown: ChatLine,
    /// Somebody came or went. Many of these in a row are shown as one line.
    pub coming: Option<(Coming, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coming {
    Came,
    Went,
}

pub struct Room {
    pub name: String,
    pub kind: RoomKind,
    /// A channel that the person wants to be in, also after the next start.
    pub is_wanted: bool,
    /// Whether they are in it now.
    pub is_in: bool,
    pub topic: String,
    pub people: Vec<Person>,
    /// The server is telling who is there, and these names replace the old ones.
    pub names: Option<Vec<Person>>,
    pub lines: Vec<Line>,
    pub unread: usize,
    /// Those of them that are for the person.
    pub calls: usize,
    /// The first line that the person has not seen.
    new_at: Option<usize>,
    /// What the server calls the last message, to ask for those after it.
    pub last_id: Option<String>,
    /// What the person has typed and not sent.
    pub draft: String,
    /// The person lets the agent read here.
    pub has_agent: bool,
    /// They are being asked whether it may.
    pub asks_agent: bool,
}

impl Room {
    pub fn new(name: &str, kind: RoomKind) -> Room {
        Room {
            name: name.into(),
            kind,
            is_wanted: false,
            is_in: false,
            topic: String::new(),
            people: Vec::new(),
            names: None,
            lines: Vec::new(),
            unread: 0,
            calls: 0,
            new_at: None,
            last_id: None,
            draft: String::new(),
            has_agent: false,
            asks_agent: false,
        }
    }

    pub fn add(&mut self, line: Line, is_seen: bool) {
        let ChatLine { kind, own, calls, .. } = line.shown;
        self.lines.push(line);
        if own {
            self.new_at = None;
        } else if matches!(kind, ChatKind::Said | ChatKind::Did | ChatKind::Notice) && !is_seen {
            self.unread += 1;
            self.calls += usize::from(calls || self.kind == RoomKind::Private);
            self.new_at.get_or_insert(self.lines.len() - 1);
        }
        if self.lines.len() > MAX_LINES {
            self.lines.drain(..FEWER);
            self.new_at = self.new_at.map(|at| at.saturating_sub(FEWER));
        }
    }

    /// The person looks at it. The line above the new messages stays until they go on.
    pub fn see(&mut self) {
        (self.unread, self.calls) = (0, 0);
    }

    pub fn leave(&mut self) {
        self.new_at = None;
        self.asks_agent = false;
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.new_at = None;
    }

    /// The connection is gone, or the person was thrown out.
    pub fn go_out(&mut self) {
        self.is_in = false;
        self.people.clear();
        self.names = None;
    }

    /// `3` for new messages, and `@1` when some of them are for the person.
    pub fn note(&self) -> String {
        let short = |count: usize| if count > 99 { "99+".into() } else { count.to_string() };
        match (self.calls, self.unread) {
            (_, 0) => String::new(),
            (0, unread) => short(unread),
            (calls, _) => format!("@{}", short(calls)),
        }
    }

    /// The lines as the window shows them, with the days between them.
    pub fn shown(&self, hides_comings: bool) -> Vec<ChatLine> {
        let mut shown: Vec<ChatLine> = Vec::new();
        let mut day = "";
        let mut comings: Vec<&Line> = Vec::new();
        for (at, line) in self.lines.iter().enumerate() {
            let is_new = self.new_at == Some(at);
            let is_other_day = !line.day.is_empty() && line.day != day;
            if is_new || is_other_day || line.coming.is_none() {
                shown.extend(together(&comings));
                comings.clear();
            }
            if is_other_day {
                day = &line.day;
                shown.push(divider(day));
            }
            if is_new {
                shown.push(divider(tr("New messages")));
            }
            match line.coming {
                Some(_) if hides_comings => {}
                Some(_) => comings.push(line),
                None => shown.push(line.shown.clone()),
            }
        }
        shown.extend(together(&comings));
        shown
    }
}

fn divider(text: &str) -> ChatLine {
    ChatLine { text: text.into(), kind: ChatKind::Divider, ..ChatLine::default() }
}

/// One line for all who came and went one after the other.
fn together(lines: &[&Line]) -> Option<ChatLine> {
    let last = lines.last()?;
    if lines.len() == 1 {
        return Some(last.shown.clone());
    }
    let names = |wanted: Coming| {
        let of_kind = lines.iter().filter_map(|it| it.coming.as_ref());
        let mut names: Vec<&str> = of_kind
            .filter(|(coming, _)| *coming == wanted)
            .map(|(_, nick)| nick.as_str())
            .collect();
        names.dedup();
        let more = names.len().saturating_sub(MAX_NAMES);
        names.truncate(MAX_NAMES);
        match (names.is_empty(), more) {
            (true, _) => String::new(),
            (_, 0) => names.join(", "),
            _ => format!("{} +{more}", names.join(", ")),
        }
    };
    let (came, went) = (names(Coming::Came), names(Coming::Went));
    let parts = [
        (!came.is_empty()).then(|| tr_with("Came: {names}", &[("names", &came)])),
        (!went.is_empty()).then(|| tr_with("Left: {names}", &[("names", &went)])),
    ];
    let text = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    Some(ChatLine { text, marks: Vec::new(), ..last.shown.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(day: &str, text: &str, coming: Option<Coming>) -> Line {
        let kind = if coming.is_some() { ChatKind::News } else { ChatKind::Said };
        let shown = ChatLine { text: text.into(), kind, ..ChatLine::default() };
        Line { day: day.into(), shown, coming: coming.map(|it| (it, text.into())) }
    }

    fn texts(room: &Room, hides_comings: bool) -> Vec<String> {
        room.shown(hides_comings).into_iter().map(|line| line.text).collect()
    }

    #[test]
    fn days_and_new_messages_have_a_line_above_them() {
        let mut room = Room::new("#a", RoomKind::Channel);
        room.add(line("1", "a", None), true);
        room.add(line("1", "ana", Some(Coming::Came)), true);
        room.add(line("1", "luis", Some(Coming::Came)), false);
        room.add(line("1", "ana", Some(Coming::Went)), false);
        room.add(line("2", "b", None), false);
        room.add(line("2", "c", None), false);
        let all = ["1", "a", "Came: ana, luis · Left: ana", "2", "New messages", "b", "c"];
        assert_eq!(texts(&room, false), all);
        assert_eq!(texts(&room, true), ["1", "a", "2", "New messages", "b", "c"]);
        assert_eq!(room.note(), "2");

        room.see();
        assert_eq!((room.note().as_str(), texts(&room, true).len()), ("", 6));
        room.leave();
        assert_eq!(texts(&room, true), ["1", "a", "2", "b", "c"]);
    }

    #[test]
    fn a_long_conversation_loses_its_oldest_lines() {
        let mut room = Room::new("ana", RoomKind::Private);
        for number in 0..=MAX_LINES {
            room.add(line("1", &number.to_string(), None), number < 300);
        }
        assert_eq!(room.lines.len(), MAX_LINES + 1 - FEWER);
        let shown = texts(&room, false);
        let new = shown.iter().position(|text| text == "New messages").unwrap();
        assert_eq!(shown[new + 1], "300");
        assert_eq!(room.note(), "@99+", "everything in a private chat is for the person");
    }
}
