//! Files that the person drops on a window or pastes: they are copied into the workspace, and then the app gets
//! their paths there.
//!
//! What happens with them is decided in [`os_core::taking`], for every window in the same way. An app only says
//! in its view what it takes, and hears of the files with a message of its own, as if the person had pressed a button.
//!
//! - Nobody else can start this. A message or a command with a path outside of the workspace would let an agent or
//!   a guest read every file of the person, so this is a function that only the screen calls.
//! - The copies count as foreign: the person has them, but others can have written what is in them.
//! - The copies and what the app does with them are one step for undo.

use os_core::{
    Actor, Command, DOWNLOADS, Handed, Held, Message, OsError, Source, Takes, Taking, Target,
    UiNode, tr, what_happens,
};
use serde_json::{Value, json};

use crate::apps::FILES_ID;
use crate::desktop::{DESKTOP_ID, folder_of};
use crate::effects::space_files::inside;
use crate::effects::{Brought, Destination, Request};
use crate::history::Step;
use crate::jobs::JobResult;
use crate::lua::local_times;
use crate::runtime::{Cause, Runtime};

/// Files on their way into the workspace.
pub struct Arrival {
    target: Target,
    taking: Taking,
    step: Step,
}

impl Runtime {
    /// The person at this computer dropped files here, or pasted them.
    pub fn take_in(&mut self, target: Target, files: Vec<Handed>) {
        let window_id = window_of(&target).to_string();
        if !files.is_empty()
            && let Err(error) = self.begin_taking(target, files)
        {
            self.show_error(&window_id, error.to_string());
        }
    }

    fn begin_taking(&mut self, target: Target, files: Vec<Handed>) -> Result<(), OsError> {
        let held: Vec<Held> = files.iter().map(Handed::look).collect();
        let taking = what_happens(&target, &self.desktop(), &held);
        let window_id = window_of(&target);
        let count = json!({ "count": files.len() });
        let event = self.log(Message::new(Actor::Human, window_id, "os.take_in", count))?;
        let [label, _] = taking.words(&held);
        let step = Step { label, ..Step::new(&event, "", false) };
        self.history.end_future(self.store.as_mut())?;
        self.copying += 1;
        let (workspace, to) = (self.workspace.clone(), self.destination(&target, &taking));
        let arrival = Arrival { target, taking, step };
        self.jobs.spawn(
            move || workspace.bring(&files, &to),
            move |result| {
                let result = result.unwrap_or_else(|crash| Err(OsError::Invalid(crash)));
                JobResult::Brought { arrival: Box::new(arrival), result }
            },
        );
        Ok(())
    }

    /// The files that the person gave to the agent box, once.
    pub fn files_for_agent(&mut self) -> Option<Vec<String>> {
        self.for_agent.take()
    }

    fn destination(&self, target: &Target, taking: &Taking) -> Destination {
        let window_id = window_of(target);
        let space = match target {
            Target::Window(id) => self.folder_of_window(id),
            _ => self.current_space().and_then(folder_of),
        };
        let within = |folder: &str| match &space {
            Some(space) if matches!(folder, "" | ".") => space.clone(),
            Some(space) => format!("{space}/{folder}"),
            None => folder.to_string(),
        };
        let own = self.app_that_takes(window_id, taking).map(|app| app.folders());
        let own = own.unwrap_or_default();
        let (folder, reach) = match taking {
            Taking::ByWindow { takes, .. } if !takes.folder.is_empty() => {
                (within(&takes.folder), Vec::new())
            }
            // An app that keeps to some folders could not use a file anywhere else.
            Taking::ByWindow { .. } if !own.is_empty() => {
                (within(&own[0]), own.iter().map(|folder| within(folder)).collect())
            }
            _ => (within(DOWNLOADS), vec![within("")]),
        };
        let now = local_times(&[(self.clock)()]).unwrap_or_default();
        let now = now.first().map(|now| now.replace(':', ".")).unwrap_or_default();
        Destination { folder, reach, picture: format!("{} {now}.png", tr("Picture")) }
    }

    /// The app that hears of the files. It can be a part of the window.
    fn app_that_takes(&self, window_id: &str, taking: &Taking) -> Option<&dyn os_core::App> {
        let Taking::ByWindow { takes, .. } = taking else { return None };
        let message = self.for_part(takes_message(window_id, takes, Vec::new())).ok()?;
        self.app(&message.window_id)
    }

    /// The copies are there, or not.
    pub(crate) fn brought(&mut self, arrival: Arrival, result: Result<Vec<Brought>, OsError>) {
        self.copying -= 1;
        self.version += 1;
        let result = result.and_then(|all| self.use_brought(&arrival, all));
        if let Err(error) = result {
            self.show_error(window_of(&arrival.target), error.to_string());
        }
    }

    fn use_brought(&mut self, arrival: &Arrival, all: Vec<Brought>) -> Result<(), OsError> {
        let Arrival { target, taking, step } = arrival;
        let window_id = window_of(target);
        let mut step = step.clone();
        let paths: Vec<String> = all.iter().map(|it| it.path.clone()).collect();
        let entries = match taking {
            Taking::ByWindow { takes, .. } if self.still_takes(window_id, takes) => takes.entries,
            _ => false,
        };
        let mut rows = None;
        if let (true, Taking::ByWindow { takes, .. }) = (entries, taking) {
            rows = self.rows_in_files(takes, &paths);
            if rows.is_none() {
                // What the model finds and the copies are one step.
                step.run = Some(self.ask_about_files(window_id, takes, &paths, &step.label)?);
            }
        }
        for Brought { path, change, made_folder } in all {
            let Some(change) = change else { continue };
            self.mark_files([path.as_str()], &[Source::File { path: path.clone() }]);
            let request = Request {
                actor: Actor::Human,
                window_id: window_id.into(),
                command: Command::CopyPath { path: path.clone(), new_path: path },
                code_was_patched: false,
                step: Some(step.clone()),
                ticket: None,
            };
            if let Some(path) = made_folder {
                let folder = os_core::ChangeKind::PathMade { path, kept: None };
                self.record_file_change(&request, folder)?;
            }
            self.record_file_change(&request, change)?;
        }
        self.announce_changed_files();
        match taking {
            Taking::ByWindow { takes, .. } if entries => {
                let rows = rows.unwrap_or_default();
                self.mark_window(window_id, &paths_as_sources(&paths));
                self.add_entries(window_id, takes, &rows, &step)?;
            }
            Taking::ByWindow { takes, .. } if self.still_takes(window_id, takes) => {
                let folder = self.folder_of_window(window_id);
                let inner = |path: &String| {
                    let inner = folder.as_deref().and_then(|folder| inside(folder, path));
                    inner.unwrap_or(path).to_string()
                };
                let paths = paths.iter().map(inner).collect();
                let message = self.for_part(takes_message(window_id, takes, paths))?;
                self.enqueue(message, Cause::PartOf(Some(step.clone())));
            }
            Taking::ByWindow { .. } | Taking::Shown => self.show_brought(&paths)?,
            Taking::Pinned => {
                for path in paths {
                    let icon = json!({ "arg": format!("os.open_path:{path}") });
                    let pin = Message::new(Actor::Human, DESKTOP_ID, "os.pin", icon);
                    self.enqueue(pin, Cause::PartOf(Some(step.clone())));
                }
            }
            Taking::Asked => self.for_agent.get_or_insert_default().extend(paths),
        }
        Ok(())
    }

    /// Whether the window goes on taking them. The person can have sent the letter while the files were copied.
    fn still_takes(&self, window_id: &str, wanted: &Takes) -> bool {
        self.windows.get(window_id).is_some_and(|window| {
            let view = self.window_view(window, false, false);
            matches!(view, UiNode::Window { takes, .. } if takes.iter().any(|it| it.id == wanted.id))
        })
    }

    /// Opens one file in the app for it, and shows several in Files.
    fn show_brought(&mut self, paths: &[String]) -> Result<(), OsError> {
        let open = if let [path] = paths {
            let path = json!({ "path": path });
            self.opening(&Message::new(Actor::Human, DESKTOP_ID, "os.open", path))?
        } else {
            let folder = self.current_space().and_then(folder_of);
            let inner = |path: &String| inside(folder.as_deref()?, path).map(String::from);
            let inner: Option<Vec<String>> = paths.iter().map(inner).collect();
            if inner.is_none() && folder.is_some() {
                self.go_to(None);
            }
            let paths = json!({ "paths": inner.unwrap_or(paths.to_vec()) });
            let show = json!({ "msg_type": "show", "payload": paths });
            json!({ "app": FILES_ID, "reuse": true, "message": show })
        };
        self.enqueue(Message::new(Actor::Human, DESKTOP_ID, "os.open", open), Cause::PartOf(None));
        Ok(())
    }
}

/// The copies count as foreign, and so does a window that shows what is in them.
fn paths_as_sources(paths: &[String]) -> Vec<Source> {
    paths.iter().map(|path| Source::File { path: path.clone() }).collect()
}

/// Only an app of SalmOS itself chooses the folder. A patch of such an app gets a view without it, and what it leaves
/// of the `original` view goes where that said. An app from elsewhere has no original view.
pub(crate) fn keep_folders(view: &mut UiNode, original: Option<&UiNode>) {
    let UiNode::Window { takes, .. } = view else { return };
    let own = match original {
        Some(UiNode::Window { takes, .. }) => takes.as_slice(),
        _ => &[],
    };
    for takes in takes {
        let own = own.iter().find(|own| own.id == takes.id).cloned().unwrap_or_default();
        (takes.folder, takes.folders) = (own.folder, own.folders);
    }
}

/// An app hears of the files with a message of its own. So it can't be one to the OS, which would come from the
/// person then.
pub(crate) fn check_takes(view: &UiNode) -> Result<(), OsError> {
    let UiNode::Window { takes, .. } = view else { return Ok(()) };
    match takes.iter().find(|takes| takes.id.is_empty() || takes.id.starts_with("os.")) {
        Some(Takes { id, .. }) => Err(OsError::Denied(format!(
            "`takes` needs the `id` of a message to the app itself, and that is not `{id}`"
        ))),
        None => Ok(()),
    }
}

fn window_of(target: &Target) -> &str {
    match target {
        Target::Window(id) => id,
        Target::Desktop | Target::Agent => DESKTOP_ID,
    }
}

/// The part of an id behind `:` is the `arg`, as for a widget.
fn takes_message(window_id: &str, takes: &Takes, paths: Vec<String>) -> Message {
    let (msg_type, arg) =
        takes.id.split_once(':').map_or((&*takes.id, None), |(a, b)| (a, Some(b)));
    let mut payload = json!({ "paths": paths });
    if let Some(arg) = arg {
        payload["arg"] = Value::from(arg);
    }
    Message::new(Actor::Human, window_id, msg_type, payload)
}
