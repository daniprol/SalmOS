//! Files from the computer around SalmOS, which a person drops on a window or pastes into it.
//!
//! A window says in its view what it takes, see [`Takes`], and [`what_happens`] is the only place that
//! decides from that. The screen asks it for the words to show while the person still holds the files, and the engine
//! asks it again when they let go. The engine then copies the files into the workspace, so no app ever hears of a
//! place outside of it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::language::{tr, tr_with};
use crate::ui::{Desktop, UiNode};

/// Where files go when nobody says anything else.
pub const DOWNLOADS: &str = "Downloads";

/// One thing that a window does with files. The first one that all of them fit counts.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Takes {
    /// The message that the app gets, with the `paths` of the copies.
    pub id: String,
    /// What it does with them, such as `Add the receipts`. For entries SalmOS has words of its own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// The endings of the names, such as `pdf`, or `*` for every file. Without any, it takes no files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub endings: Vec<String>,
    /// Where the copies go, only for an app of SalmOS itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
    /// Whether it also takes whole folders. Only for an app of SalmOS itself too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folders: bool,
    /// The app gets one message for each entry: for a row from another window, and for what a model finds in a file.
    /// What belongs into it is in the `fields` of the app. See [`crate::handing`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub entries: bool,
    /// The names of those fields. Only the OS sets them, so that the screen knows which rows fit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
}

/// The files that entries can be made of.
pub const READABLE: [&str; 13] = [
    "pdf", "png", "jpg", "jpeg", "webp", "gif", "bmp", "csv", "tsv", "txt", "md", "xlsx", "docx",
];

impl Takes {
    /// Rows in a file with the right names need no model. That shows only when somebody reads it.
    fn needs_agent(&self, files: &[Held]) -> bool {
        self.entries && !files.iter().all(|file| is_table(&file.name))
    }

    fn fits(&self, file: &Held) -> bool {
        if file.is_dir {
            return self.folders;
        }
        let ending = file.name.rsplit_once('.').map_or("", |(_, ending)| ending);
        let is_it = |it: &String| it.trim_start_matches('.').eq_ignore_ascii_case(ending);
        self.endings.iter().any(|it| it == "*" || is_it(it))
    }
}

/// Whether the name says that it is a table as plain text.
pub fn is_table(name: &str) -> bool {
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    ["csv", "tsv"].iter().any(|it| it.eq_ignore_ascii_case(ending))
}

/// Something that the person brings.
#[derive(Debug, Clone, PartialEq)]
pub enum Handed {
    /// A file or folder, anywhere on this computer.
    Path(PathBuf),
    /// A picture that is in no file, such as a screenshot. These are the bytes of a PNG.
    Picture(Vec<u8>),
}

impl Handed {
    /// What it looks like from outside. Asks the disk whether it is a folder.
    pub fn look(&self) -> Held {
        match self {
            Handed::Path(path) => Held {
                name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                is_dir: path.is_dir(),
            },
            Handed::Picture(_) => Held { name: format!("{}.png", tr("Picture")), is_dir: false },
        }
    }
}

/// What the person sees of a file before anything happens to it.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub name: String,
    pub is_dir: bool,
}

/// Where the person holds the files, or pastes them.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Window(String),
    /// Between the windows.
    Desktop,
    /// The box for a question to the agent.
    Agent,
}

/// What happens with the files.
#[derive(Debug, Clone, PartialEq)]
pub enum Taking {
    /// The app in the window gets them. `title` is that of the window.
    ByWindow { takes: Takes, title: String },
    /// They go to [`DOWNLOADS`] and show there, or a single one in the app for it.
    Shown,
    /// They become icons on the desktop.
    Pinned,
    /// They go along with the question.
    Asked,
}

pub fn what_happens(target: &Target, desktop: &Desktop, files: &[Held]) -> Taking {
    match target {
        Target::Agent => Taking::Asked,
        // A workspace has no icons.
        Target::Desktop if desktop.icons.is_empty() => Taking::Shown,
        Target::Desktop => Taking::Pinned,
        Target::Window(id) => {
            let window = desktop.windows.iter().find(|window| window.id() == Some(id));
            let Some(UiNode::Window { takes, title, .. }) = window else { return Taking::Shown };
            let can = |takes: &&Takes| {
                files.iter().all(|file| takes.fits(file))
                    && (desktop.agent.connected || !takes.needs_agent(files))
            };
            match takes.iter().find(can) {
                Some(takes) => Taking::ByWindow { takes: takes.clone(), title: title.clone() },
                None => Taking::Shown,
            }
        }
    }
}

impl Taking {
    /// What to tell the person while they hold the files: what happens, and with what. The second line is
    /// always the words of SalmOS, because the first one can be from whoever wrote the app.
    pub fn words(&self, files: &[Held]) -> [String; 2] {
        let names = names(files);
        let copies = || tr_with("A copy goes to {folder}", &[("folder", &DOWNLOADS)]);
        match self {
            Taking::ByWindow { takes, title } => {
                let usual = || tr_with("Add what is in {files}", &[("files", &names)]);
                let label = if takes.label.is_empty() { usual() } else { takes.label.clone() };
                let with = if takes.needs_agent(files) { tr("with AI") } else { "" };
                let more = if with.is_empty() { "" } else { " · " };
                [label, format!("{names} · {title}{more}{with}")]
            }
            Taking::Shown if files.len() == 1 => {
                [tr_with("Open {files}", &[("files", &names)]), copies()]
            }
            Taking::Shown => {
                let words = [("files", &names as &dyn std::fmt::Display), ("folder", &DOWNLOADS)];
                [tr_with("Put {files} in {folder}", &words), tr("They show in Files").into()]
            }
            Taking::Pinned => {
                [tr_with("Put {files} on the desktop", &[("files", &names)]), copies()]
            }
            Taking::Asked => [tr_with("Ask about {files}", &[("files", &names)]), copies()],
        }
    }
}

/// The name of one file, or how many there are.
fn names(files: &[Held]) -> String {
    match files {
        [file] => file.name.clone(),
        _ => tr_with("{count} files", &[("count", &files.len())]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(names: &[&str]) -> Vec<Held> {
        let held = |name: &&str| Held { name: name.to_string(), is_dir: !name.contains('.') };
        names.iter().map(held).collect()
    }

    fn desktop() -> Desktop {
        let mut window = UiNode::window("Trip", Vec::new());
        if let UiNode::Window { id, takes, .. } = &mut window {
            *id = "trip".into();
            let takes_of = |id: &str, endings: &[&str]| Takes {
                id: id.into(),
                label: format!("Add {id}"),
                endings: endings.iter().map(ToString::to_string).collect(),
                ..Takes::default()
            };
            *takes = vec![takes_of("receipts", &["pdf", ".JPG"]), takes_of("photos", &["jpg"])];
        }
        let icon = UiNode::Icon {
            id: "os.open:notes".into(),
            name: crate::ui::IconName::Notes,
            label: "Notes".into(),
        };
        Desktop { windows: vec![window], icons: vec![icon], ..Desktop::default() }
    }

    fn at_trip(names: &[&str]) -> Taking {
        what_happens(&Target::Window("trip".into()), &desktop(), &held(names))
    }

    #[test]
    fn the_first_one_that_all_files_fit_counts() {
        let id = |names: &[&str]| match at_trip(names) {
            Taking::ByWindow { takes, .. } => takes.id,
            other => format!("{other:?}"),
        };
        assert_eq!(id(&["a.pdf", "b.JPG"]), "receipts");
        assert_eq!(id(&["b.jpg"]), "receipts");
        assert_eq!(id(&["a.pdf", "b.txt"]), "Shown");
        assert_eq!(id(&["folder"]), "Shown");
    }

    #[test]
    fn the_words_name_the_files_and_the_window_whatever_the_app_says() {
        let words = |taking: Taking, names: &[&str]| taking.words(&held(names));
        assert_eq!(words(at_trip(&["a.pdf"]), &["a.pdf"]), ["Add receipts", "a.pdf · Trip"]);
        let two = ["a.pdf", "b.txt"];
        assert_eq!(words(at_trip(&two), &two), ["Put 2 files in Downloads", "They show in Files"]);
        let pinned = what_happens(&Target::Desktop, &desktop(), &held(&["a.txt"]));
        assert_eq!(words(pinned, &["a.txt"])[0], "Put a.txt on the desktop");
    }

    #[test]
    fn without_icons_the_desktop_shows_the_files_in_a_window() {
        let desktop = Desktop { icons: Vec::new(), ..desktop() };
        assert_eq!(what_happens(&Target::Desktop, &desktop, &held(&["a.txt"])), Taking::Shown);
    }
}
