//! What a person does to files: cut, copy, paste, move, delete, and give names.
//!
//! What is copied is in the desktop and not here, so that every window of Files can paste it.

use os_core::{Command, Message, UiNode, tr, tr_with};
use serde::Serialize;
use serde_json::json;

use super::{Model, ROOT};
use crate::apps::widgets::{input, send};
use crate::effects::next_name;

/// The person types a name.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Naming {
    pub name: String,
    pub what: Named,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Named {
    NewFile,
    NewFolder,
    /// The entry with this name gets another one.
    Rename(String),
}

impl Model {
    /// Handles what changes files. `None` for all other messages.
    pub fn update_files(&mut self, msg: &Message) -> Option<Vec<Command>> {
        match msg.msg_type.as_str() {
            "delete" => {
                let paths = self.chosen_paths().into_iter();
                Some(paths.map(|path| Command::DeletePath { path }).collect())
            }
            "cut" | "copy" => {
                let paths = self.chosen_paths();
                if paths.is_empty() {
                    return Some(Vec::new());
                }
                Some(vec![remember(paths, msg.msg_type == "cut")])
            }
            "paste" => Some(self.paste()),
            "pin" => {
                let pin = |path| send("os.pin", json!({ "arg": format!("os.open_path:{path}") }));
                Some(self.chosen_paths().into_iter().map(pin).collect())
            }

            "new_file" => self.ask_name(String::new(), Named::NewFile),
            "new_folder" => self.ask_name(String::new(), Named::NewFolder),
            "rename" => match self.only_chosen().map(|entry| entry.name.clone()) {
                Some(name) => self.ask_name(name.clone(), Named::Rename(name)),
                None => Some(Vec::new()),
            },
            "cancel" => {
                self.naming = None;
                Some(Vec::new())
            }
            "name" | "create" => {
                if let (Some(naming), Some(name)) = (&mut self.naming, msg.text("value")) {
                    naming.name = name.into();
                }
                let is_done = msg.msg_type == "create" || msg.payload.get("submit").is_some();
                Some(if is_done { self.finish_name() } else { Vec::new() })
            }

            "file_written" | "folder_made" | "path_renamed" | "path_copied" => {
                let path = msg.text("new_path").or(msg.text("path")).unwrap_or_default();
                // A long copy can end while the person types a name for something else.
                let is_named = |it: &Naming| self.path_of(&self.new_name(it)) == path;
                if self.naming.as_ref().is_some_and(is_named) {
                    self.naming = None;
                }
                self.arrives(path);
                None
            }
            _ => None,
        }
    }

    /// Each file is a command of its own, but all of them are one step for undo.
    fn paste(&mut self) -> Vec<Command> {
        let files = std::mem::take(&mut self.copied);
        let folder = self.folder.clone();
        self.arrived.clear();
        if !files.cut {
            let copy = |path: &String| Command::CopyPath {
                path: path.clone(),
                new_path: within(&folder, name_of(path)),
            };
            let commands = files.paths.iter().map(copy).collect();
            self.copied = files;
            return commands;
        }
        let mut commands = moves(&files.paths, &folder);
        self.give_free_names(&mut commands);
        // They are not where they were, so nobody can paste them again.
        commands.push(remember(Vec::new(), false));
        commands
    }

    /// Moves what is selected, because the person dropped it there.
    pub fn move_into(&mut self, folder: &str) -> Vec<Command> {
        self.arrived.clear();
        moves(&self.chosen_paths(), folder)
    }

    /// What has a name that is taken here gets another one, as a copy does.
    fn give_free_names(&self, commands: &mut [Command]) {
        let mut taken: Vec<String> = self.entries.iter().map(|it| self.path_of(&it.name)).collect();
        for command in commands {
            let Command::RenamePath { new_path, .. } = command else { continue };
            while taken.iter().any(|path| is_same_name(path, new_path)) {
                // A folder can't be told from here, and most have no dot in the name.
                *new_path = next_name(new_path, false);
            }
            taken.push(new_path.clone());
        }
    }

    fn ask_name(&mut self, name: String, what: Named) -> Option<Vec<Command>> {
        (self.naming, self.finding) = (Some(Naming { name, what }), None);
        self.arrived.clear();
        Some(Vec::new())
    }

    fn finish_name(&mut self) -> Vec<Command> {
        let Some(naming) = self.naming.clone() else { return Vec::new() };
        let (name, what) = (self.new_name(&naming), naming.what);
        if what == Named::Rename(name.clone()) {
            self.naming = None;
        }
        if self.naming.is_none() || self.problem_with(&name, &what).is_some() {
            return Vec::new();
        }
        let path = self.path_of(&name);
        vec![match what {
            Named::NewFile => Command::WriteFile { path, content: String::new() },
            Named::NewFolder => Command::MakeFolder { path },
            Named::Rename(old) => Command::RenamePath { path: self.path_of(&old), new_path: path },
        }]
    }

    /// Who writes `plans` over `ideas.txt` wants `plans.txt`. The line at the bottom says so.
    fn new_name(&self, naming: &Naming) -> String {
        let name = naming.name.trim();
        let Named::Rename(old) = &naming.what else { return name.into() };
        let is_file = self.entries.iter().any(|entry| entry.name == *old && !entry.is_dir);
        let has_ending = |name: &str| name.trim_start_matches('.').contains('.');
        match old.rsplit_once('.') {
            Some((_, ending)) if is_file && !name.is_empty() && has_ending(old) => {
                if has_ending(name) { name.into() } else { format!("{name}.{ending}") }
            }
            _ => name.into(),
        }
    }

    /// Why nothing can have this name.
    fn problem_with(&self, name: &str, what: &Named) -> Option<&'static str> {
        let is_other = |other: &str| *what != Named::Rename(other.into());
        if name.is_empty() {
            Some(match what {
                Named::NewFile => tr("Type a name, such as ideas.txt"),
                _ => tr("Type a name"),
            })
        } else if name.contains('/') || name == ROOT || name == ".." {
            Some(tr("A name can't contain a slash"))
        } else if self.entries.iter().any(|it| is_same_name(&it.name, name) && is_other(&it.name)) {
            Some(tr("There is a file with this name"))
        } else {
            None
        }
    }

    /// The input for the name, and what Enter does.
    pub fn name_input(&self, naming: &Naming) -> UiNode {
        let hint = match naming.what {
            Named::NewFile => tr("Name of the new file"),
            Named::NewFolder => tr("Name of the new folder"),
            Named::Rename(_) => tr("New name"),
        };
        let mut input = input("name", &naming.name, hint);
        if let UiNode::Input { select_all, .. } = &mut input {
            *select_all = true;
        }
        input
    }

    pub fn name_status(&self, naming: &Naming) -> String {
        let name = self.new_name(naming);
        if let Some(problem) = self.problem_with(&name, &naming.what) {
            return problem.into();
        }
        match &naming.what {
            Named::NewFile => tr("Enter creates the file").into(),
            Named::NewFolder => tr("Enter creates the folder").into(),
            Named::Rename(old) if *old == name => tr("Type the new name").into(),
            Named::Rename(old) => {
                tr_with("Enter renames {name} to {new}", &[("name", old), ("new", &name)])
            }
        }
    }
}

/// Whether both are the same file for the computer.
fn is_same_name(one: &str, other: &str) -> bool {
    let ignores_case = cfg!(any(windows, target_os = "macos"));
    one == other || ignores_case && one.to_lowercase() == other.to_lowercase()
}

/// What is already there stays, and a folder can't go into itself.
fn moves(paths: &[String], folder: &str) -> Vec<Command> {
    let is_elsewhere = |path: &&String| {
        within(folder, name_of(path)) != **path
            && folder != path.as_str()
            && !folder.starts_with(&format!("{path}/"))
    };
    let go = |path: &String| Command::RenamePath {
        path: path.clone(),
        new_path: within(folder, name_of(path)),
    };
    paths.iter().filter(is_elsewhere).map(go).collect()
}

fn remember(paths: Vec<String>, cut: bool) -> Command {
    send("os.copy_files", json!({ "paths": paths, "cut": cut }))
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub fn within(folder: &str, name: &str) -> String {
    if folder == ROOT { name.into() } else { format!("{folder}/{name}") }
}
