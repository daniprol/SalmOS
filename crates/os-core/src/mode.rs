//! How much the agent may do without a question, and what it has read that is not from the person.

use std::collections::BTreeSet;
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::language::{to_translate, tr, tr_with};

/// Belongs to one conversation or one of its agents, never to the whole OS. Only the person at this
/// computer changes it, with `os.mode`. `os-engine/src/permissions.rs` has the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    // The more it allows, the later it is here.
    #[default]
    Ask,
    Auto,
    /// Ends with the conversation, and is not kept over a restart.
    Yolo,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Ask, Mode::Auto, Mode::Yolo];

    /// For people.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Ask => to_translate("Ask"),
            Mode::Auto => to_translate("Auto"),
            Mode::Yolo => "YOLO",
        }
    }

    /// What it means, in one line.
    pub fn about(self) -> &'static str {
        match self {
            Mode::Ask => {
                to_translate("Asks before it changes your files, runs a command or sends something")
            }
            Mode::Auto => {
                to_translate("Edits files and runs commands that only read. Asks about the rest")
            }
            Mode::Yolo => to_translate("Does everything without asking, also commands of any kind"),
        }
    }
}

/// What the person must read before YOLO begins. Every place that offers it shows these sentences.
/// `is_confined` tells whether this computer keeps the commands in the workspace.
pub fn yolo_warning(is_confined: bool) -> [&'static str; 5] {
    let commands = if is_confined {
        tr(
            "Commands are confined to your SalmOS folder. They can read, change and delete everything in \
         it, and use the network.",
        )
    } else {
        tr(
            "This computer can't confine commands to your SalmOS folder. They can read, change and delete \
         every file that you can, and use the network.",
        )
    };
    [
        commands,
        tr(
            "Undo brings back files in your SalmOS folder, except very large ones. It can't bring back \
         files anywhere else, and nothing that was sent or uploaded.",
        ),
        tr(
            "It still asks after it has read something that is not from you, such as a web page, and \
         about private files that it recognises. That helps against mistakes, but it is no wall.",
        ),
        tr(
            "It also asks before it changes or sends something with a service that you connected, such as \
         GitHub.",
        ),
        tr(
            "It is only for this conversation and the agents that it starts. It ends when you clear the \
         conversation, close its window or restart SalmOS.",
        ),
    ]
}

/// Content that did not come from the person at this computer, so it may try to give orders. An
/// agent that has read some asks before it changes files or sends something, in every mode.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum Source {
    /// A website, such as `a.example`.
    Page { site: String },
    /// The output of a command that may have used the network, or that nobody knows.
    Command { command: String },
    /// A file that such content went into.
    File { path: String },
    /// The same for a window.
    Window { id: String, title: String },
    /// What a request was about, such as the output that `| ?` passed on. The next three have a
    /// number for their text, because trust in one text is not trust in the next one.
    Input {
        #[serde(default)]
        text: u64,
    },
    Clipboard {
        #[serde(default)]
        text: u64,
    },
    /// Somebody at another computer.
    Guest { name: String },
    /// Answers of an outside service, such as `GitHub`. Others wrote most of what is in them, so trust
    /// covers only these texts, by their numbers.
    Service { name: String, texts: BTreeSet<u64> },
    /// The agent's own suggestion that the person accepted. They saw only its label.
    Suggestion {
        #[serde(default)]
        text: u64,
    },
}

impl Source {
    pub fn input(text: &str) -> Source {
        Source::Input { text: number_of(text) }
    }

    pub fn clipboard(text: &str) -> Source {
        Source::Clipboard { text: number_of(text) }
    }

    pub fn service(name: &str, text: &str) -> Source {
        Source::Service { name: name.into(), texts: [number_of(text)].into() }
    }

    pub fn suggestion(text: &str) -> Source {
        Source::Suggestion { text: number_of(text) }
    }

    /// Whether somebody who trusts this one trusts the other one too. A window can change its title,
    /// and a folder is trusted with everything in it.
    pub fn covers(&self, other: &Source) -> bool {
        match (self, other) {
            (Source::Window { id, .. }, Source::Window { id: other, .. }) => id == other,
            (Source::File { path }, Source::File { path: other }) => {
                // Some disks don't know upper and lower case apart.
                Path::new(&other.to_lowercase()).starts_with(path.to_lowercase())
            }
            (
                Source::Service { name, texts },
                Source::Service { name: other, texts: other_texts },
            ) => name == other && texts.is_superset(other_texts),
            _ => self == other,
        }
    }

    /// Takes in more texts of the same service, so that many answers are still one source. Returns
    /// false when they are not of the same one.
    pub fn join(&mut self, other: &Source) -> bool {
        const MAX_TEXTS: usize = 100;
        match (self, other) {
            (
                Source::Service { name, texts },
                Source::Service { name: other, texts: other_texts },
            ) if name == other => {
                texts.extend(other_texts);
                if texts.len() > MAX_TEXTS {
                    // One number for all of them. Nobody trusted that one yet.
                    *texts = [number_of(&format!("{texts:?}"))].into();
                }
                true
            }
            _ => false,
        }
    }
}

fn number_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// In words that go after `It has read`.
impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Source::Page { site } => write!(f, "{}", short(site)),
            Source::Command { command } => {
                f.write_str(&tr_with("the output of {command}", &[("command", &short(command))]))
            }
            Source::File { path } => write!(f, "{}", short(path)),
            Source::Window { title, .. } => {
                f.write_str(&tr_with("the window {title}", &[("title", &short(title))]))
            }
            Source::Input { .. } => f.write_str(tr("what you passed on")),
            Source::Clipboard { .. } => f.write_str(tr("what you copied")),
            Source::Guest { name } => {
                f.write_str(&tr_with("the words of {name}", &[("name", &short(name))]))
            }
            Source::Service { name, .. } => write!(f, "{}", short(name)),
            Source::Suggestion { .. } => f.write_str(tr("a suggestion")),
        }
    }
}

/// One line that fits in a question. Somebody else may have chosen the text.
fn short(text: &str) -> String {
    const MAX: usize = 40;
    // Some letters nobody sees, and they can turn the rest of the sentence around.
    let is_hidden = |letter: char| {
        letter.is_control()
            || matches!(letter, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
            || matches!(letter, '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let mut line: String =
        text.chars().map(|letter| if is_hidden(letter) { ' ' } else { letter }).take(MAX).collect();
    if text.chars().nth(MAX).is_some() {
        line.push('…');
    }
    line
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_mode_is_one_word() {
        assert_eq!(json!(Mode::ALL), json!(["ask", "auto", "yolo"]));
        assert_eq!(Mode::default(), Mode::Ask);
    }

    #[test]
    fn trust_covers_a_folder_and_a_window_under_any_title() {
        let file = |path: &str| Source::File { path: path.into() };
        assert!(file("site").covers(&file("site/a.md")) && !file("site").covers(&file("site2")));
        let window = |id: &str, title: &str| Source::Window { id: id.into(), title: title.into() };
        assert!(window("notes", "Notes").covers(&window("notes", "Plans")));
        assert!(!window("notes", "Notes").covers(&window("notes-2", "Notes")));
        let answer = |text: &str| Source::service("GitHub", text);
        let mut both = answer("a");
        assert!(both.join(&answer("b")) && !both.join(&Source::service("Gmail", "a")));
        assert!(both.covers(&answer("b")) && !answer("b").covers(&both));
        assert!(Source::input("a").covers(&Source::input("a")));
        assert!(!Source::input("a").covers(&Source::input("b")));
        assert!(!Source::input("a").covers(&Source::clipboard("a")));
    }

    #[test]
    fn a_source_fits_in_a_sentence() {
        let page = Source::Page { site: "a.example".into() };
        assert_eq!(page.to_string(), "a.example");
        let command = Source::Command { command: format!("curl a.example\n{}", "x".repeat(99)) };
        let words = command.to_string();
        assert!(words.starts_with("the output of curl a.example xxx") && words.ends_with('…'));
        assert!(!words.contains('\n'));
        let turned = Source::File { path: "a\u{202e}txt.b".into() };
        assert_eq!(turned.to_string(), "a txt.b");
        let stored = json!(page);
        assert_eq!(stored, json!({ "from": "page", "site": "a.example" }));
        assert_eq!(serde_json::from_value::<Source>(stored).unwrap(), page);
    }
}
