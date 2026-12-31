//! Who sees which part of this desktop, and what they may do there.
//!
//! - A [`Invite`] is an open invitation. The person makes one with `os.share`, for the whole desktop, for one
//!   [`Space`] or for one window, and ends it with `os.unshare`.
//! - The person's own computers are no guests: they have the role [`Role::Owner`], and act as
//!   [`Actor::Device`].
//!
//! [`Scope`] is the only place that says what belongs to a part. The engine makes the desktop of a part with
//! [`Scope::part_of`], and the network asks [`Scope::allows`] about every message that comes from there.

use serde::{Deserialize, Serialize};

use crate::event::{Actor, Message};
use crate::remote::People;
use crate::ui::{Desktop, TITLE_MENU, UiNode};

/// A part of the desktop.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(tag = "of", rename_all = "snake_case")]
pub enum Scope {
    #[default]
    Desktop,
    /// All windows of a [`Space`].
    Space {
        id: String,
    },
    Window {
        id: String,
    },
}

/// What somebody at another computer may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Can watch.
    Viewer,
    /// Can use apps. Never answers permission questions.
    Editor,
    /// The person, at another computer of their own. Always sees the whole desktop, and answers questions.
    /// Settings, keys and modes stay with the computer that runs SalmOS.
    Owner,
}

/// An invitation to a part of the desktop. It is over when the person ends it, when its window closes and
/// when SalmOS ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    pub id: String,
    pub scope: Scope,
    pub role: Role,
    /// Whoever has it can come in, so it never goes to an agent or a guest. `None` until the network is
    /// ready.
    pub link: Option<String>,
}

/// A workspace: windows that belong together and are on the screen together.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Space {
    pub id: String,
    pub name: String,
    /// The ids of its windows, also of closed ones, because undo can open them again.
    pub windows: Vec<String>,
    /// Whose computer it is on. `None` for this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// Who else is there now, and at which window. Only in what system apps see.
    #[serde(default, skip_serializing_if = "People::is_empty")]
    pub people: People,
}

/// Another computer of the person, which can open this desktop at any time, and whose desktop opens here.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    /// Also the name in [`Actor::Device`]. No two devices have the same.
    pub name: String,
    pub added_ms: u64,
    /// When it was last connected.
    pub seen_ms: Option<u64>,
    /// The person doesn't want to see the questions of its agent here.
    #[serde(default)]
    pub is_quiet: bool,
}

/// How another computer of the person is, as far as this one knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DeviceNow {
    /// Its desktop can be opened here.
    pub is_on: bool,
    pub windows: usize,
    pub agent: DeviceAgent,
    /// It shows windows of this desktop.
    pub is_screen: bool,
    /// It has something that this SalmOS can't show, or it can't be shown at all.
    pub is_other_version: bool,
}

/// What the agent of another computer does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceAgent {
    #[default]
    Rests,
    Works,
    /// It waits for an answer of the person.
    Asks,
}

/// What the app People knows about the computers of the person.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// The name of this computer.
    pub own_name: String,
    /// The others, in the order in which they came.
    pub others: Vec<(Device, DeviceNow)>,
    pub pairing: Pairing,
    /// What came from another device last, for people.
    pub note: String,
}

/// How far a new device is.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Pairing {
    #[default]
    Nothing,
    /// This computer shows words, and the person types them on the other one. `address` is where this one is, for
    /// a computer in another network.
    Shows { words: String, address: String },
    /// Somebody typed the right words, and the person has to say if that computer is theirs.
    Asks { name: String, system: String, address: String },
    /// The person typed words here, and nobody has said yes on the other computer yet.
    Joins,
    /// They know each other now.
    Done { name: String },
    /// `reason` is for the person.
    Failed { reason: String },
}

/// What goes along to another computer of the person. Keys never do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Baggage {
    /// Theme, sizes, shortcuts, icons, bookmarks and the language.
    pub look: bool,
    /// The apps in the drawer, with what is in them.
    pub apps: bool,
    /// The files of the workspace.
    pub files: bool,
}

impl Baggage {
    pub fn is_empty(&self) -> bool {
        *self == Baggage::default()
    }
}

impl Scope {
    pub fn window(id: impl Into<String>) -> Scope {
        Scope::Window { id: id.into() }
    }

    /// What somebody sees who gets only this part of `desktop`. Everything that is not clearly a part of it
    /// is left out: the taskbar, the icons, questions, and what the agent does elsewhere.
    ///
    /// `spaces` says which windows a workspace has.
    pub fn part_of(&self, desktop: Desktop, spaces: &[Space]) -> Desktop {
        let is_in = |id: &str| self.has_window(id, spaces);
        if *self == Scope::Desktop {
            return desktop;
        }
        // Each field is named here, so that nobody adds one without a decision.
        let Desktop {
            theme,
            sizes,
            bar: _,
            icons: _,
            menus: _,
            windows,
            trials: _,
            // They speak to the person here, about who else uses a window.
            signs: _,
            // It says what the person here can do about it.
            changed: _,
            outlined,
            // What was there before, and the files that something is from, are only for the person here.
            marks: _,
            news,
            // They call the person here back to a window.
            notices: _,
            focused,
            questions: _,
            // What the person and the agent say to each other can be about anything, also about private files.
            agent: _,
            shortcuts: _,
            second_screen: _,
            device: _,
        } = desktop;
        Desktop {
            theme,
            sizes,
            windows: windows
                .into_iter()
                .filter(|it| it.id().is_some_and(is_in))
                .map(for_a_guest)
                .collect(),
            outlined: outlined.into_iter().filter(|(id, _)| is_in(id)).collect(),
            news: news.into_iter().filter(|(id, _)| is_in(id)).collect(),
            focused: focused.filter(|id| is_in(id)),
            ..Desktop::default()
        }
    }

    pub fn has_window(&self, window_id: &str, spaces: &[Space]) -> bool {
        match self {
            Scope::Desktop => true,
            Scope::Space { id } => {
                let space = spaces.iter().find(|space| space.id == *id);
                space.is_some_and(|space| space.windows.iter().any(|it| it == window_id))
            }
            Scope::Window { id } => id == window_id,
        }
    }

    /// Whether somebody with this part may send a message. `part` is what they see. Outside of the whole
    /// desktop they use the apps, with the documents in them, and nothing of the OS around them.
    pub fn allows(&self, message: &Message, part: &Desktop) -> bool {
        if *self == Scope::Desktop {
            return true;
        }
        let is_there = |window: &&UiNode| window.id() == Some(&message.window_id);
        let Some(window) = part.windows.iter().find(is_there) else { return false };
        match message.msg_type.as_str() {
            // The app says which file that is, and the rules for changing it are the same as for an app.
            "os.edit" | "os.fill" | "os.look" => {
                let document = message.text("id").and_then(|id| window.find(id));
                matches!(document, Some(UiNode::Document { .. }))
            }
            msg_type => !msg_type.starts_with("os."),
        }
    }
}

/// What the OS offers for a window is only for the person, and so are the words that they have not sent yet.
fn for_a_guest(mut window: UiNode) -> UiNode {
    if let UiNode::Window { menus, .. } = &mut window {
        menus.retain(|menu| menu.of != TITLE_MENU);
    }
    window.each(&mut |node| {
        if let UiNode::Input { value, own: true, .. } = node {
            value.clear();
        }
        // Values that nobody sees, for windows that are not here.
        match node {
            UiNode::List { gives, .. } | UiNode::Table { gives, .. } => gives.clear(),
            UiNode::Feed { rows, .. } => rows.iter_mut().for_each(|row| row.gives.clear()),
            _ => {}
        }
    });
    window
}

impl Role {
    /// Whom the host sees behind a message.
    pub fn actor(self, name: &str) -> Actor {
        match self {
            Role::Owner => Actor::Device(name.into()),
            Role::Viewer | Role::Editor => Actor::Remote(name.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn desktop() -> Desktop {
        let window = |id: &str| json!({ "type": "window", "id": id, "title": id });
        let run = |window: &str, conversation: &str| json!({ "id": conversation, "window_id": window, "conversation": conversation });
        serde_json::from_value(json!({
            "theme": "win95",
            "bar": { "type": "row", "children": [] },
            "icons": [{ "type": "icon", "id": "os.open:notes", "label": "Notes", "name": "notes" }],
            "windows": [window("notes"), window("mail"), window("files")],
            "trials": ["mail"],
            "signs": {
                "mail": { "icon": "link", "text": "Ana can use this window" },
                "notes": { "icon": "link", "text": "Ben can use this window" },
            },
            "news": { "mail": 3, "notes": 1 },
            "focused": "mail",
            "questions": [{
                "type": "permission", "id": "1", "actor": "agent:a", "action": "x", "detail": "",
            }],
            "agent": {
                "connected": true,
                "conversations": [{ "id": "desktop", "title": "" }, { "id": "notes", "title": "" }],
                "runs": [run("notes", "notes"), run("notes", "desktop"), run("mail", "mail")],
            },
        }))
        .unwrap()
    }

    fn ids(desktop: &Desktop) -> Vec<&str> {
        desktop.windows.iter().filter_map(UiNode::id).collect()
    }

    #[test]
    fn who_gets_one_window_sees_nothing_else() {
        let part = Scope::window("notes").part_of(desktop(), &[]);
        assert_eq!(ids(&part), ["notes"]);
        assert_eq!((part.theme.as_str(), &part.focused), ("win95", &None));
        assert_eq!(part.news, [("notes".to_string(), 1)].into());
        let rest =
            Desktop { windows: Vec::new(), news: Default::default(), theme: String::new(), ..part };
        assert_eq!(rest, Desktop::default());
        assert_eq!(Scope::Desktop.part_of(desktop(), &[]), desktop());
    }

    #[test]
    fn a_workspace_has_the_windows_that_it_names() {
        let windows = vec!["notes".into(), "files".into(), "closed".into()];
        let spaces =
            [Space { id: "launch".into(), name: "Launch".into(), windows, ..Space::default() }];
        let part = |id: &str| Scope::Space { id: id.into() }.part_of(desktop(), &spaces);
        assert_eq!(ids(&part("launch")), ["notes", "files"]);
        assert!(part("other").windows.is_empty());
    }

    #[test]
    fn who_gets_a_part_uses_its_apps_and_not_the_os() {
        let message = |window: &str, msg_type: &str| {
            Message::new(Actor::Human, window, msg_type, Value::Null)
        };
        let scope = Scope::window("notes");
        let part = scope.part_of(desktop(), &[]);
        assert!(scope.allows(&message("notes", "save"), &part));
        for (window, msg_type) in [
            ("mail", "save"),
            ("desktop", "save"),
            ("notes", "os.close"),
            ("notes", "os.ask"),
            ("desktop", "os.undo"),
        ] {
            assert!(!scope.allows(&message(window, msg_type), &part), "{window} {msg_type}");
        }
        assert!(Scope::Desktop.allows(&message("desktop", "os.undo"), &desktop()));
        assert!(!scope.allows(&message("notes", "save"), &Desktop::default()), "it closed");
    }

    #[test]
    fn who_gets_a_part_writes_in_its_documents() {
        let mut desktop = desktop();
        let children = json!([
            { "type": "document", "id": "text", "path": "a.md" },
            { "type": "input", "id": "title", "value": "" },
        ]);
        let window = json!({ "type": "window", "id": "notes", "title": "a", "children": children });
        desktop.windows[0] = serde_json::from_value(window).unwrap();
        let scope = Scope::window("notes");
        let part = scope.part_of(desktop, &[]);
        let allows = |window: &str, msg_type: &str, id: &str| {
            let message = Message::new(Actor::Human, window, msg_type, json!({ "id": id }));
            scope.allows(&message, &part)
        };
        assert!(
            allows("notes", "os.edit", "text")
                && allows("notes", "os.fill", "text")
                && allows("notes", "os.look", "text")
        );
        assert!(!allows("notes", "os.edit", "title") && !allows("notes", "os.edit", "other"));
        assert!(!allows("files", "os.edit", "text"), "another window");
        assert!(!allows("notes", "os.copy_lines", "text"), "the clipboard is the person's");
    }

    #[test]
    fn a_part_is_short_as_json() {
        assert_eq!(json!(Scope::window("notes")), json!({ "of": "window", "id": "notes" }));
        assert_eq!(json!(Scope::Desktop), json!({ "of": "desktop" }));
    }
}
