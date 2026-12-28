//! The search in the Ctrl+K box: apps, windows, files and the history.
//!
//! [`Runtime::search`] knows the answer for names at once. It lists the files and looks into them
//! on background threads, so [`Runtime::new_found`] can have more a moment later. Nothing of it is
//! a message, because the words are the person's own until they press Enter.

pub mod files;
mod people;
pub(crate) mod skills;
mod words;

use std::cmp::Reverse;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use os_core::{Actor, Found, IconName, Message, tr, tr_with};
use serde_json::{Value, json};

use crate::apps::{HISTORY_ID, file_icon, opens_path};
use crate::desktop::DESKTOP_ID;
use crate::jobs::JobResult;
use crate::lua::local_times;
use crate::runtime::Runtime;
use files::{FileHit, FileName};
use words::Words;

const MAX_FOUND: usize = 6;
/// So that one kind doesn't take the place of the others.
const MAX_OF_A_KIND: usize = 3;
/// The rest is for texts and the history.
const MAX_NAMED: usize = 4;
/// Fewer letters are in almost every text.
const LEAST_LETTERS_IN_TEXT: usize = 3;

pub struct Search {
    words: Words,
    /// What was in the workspace when we last looked.
    files: Arc<Vec<FileName>>,
    /// Something changed since then.
    is_old: bool,
    is_listing: bool,
    /// The texts that have the words.
    lines: Vec<FileHit>,
    /// Counts the searches, so that one that nobody waits for ends early.
    latest: Arc<AtomicU64>,
    news: Option<Vec<Found>>,
    /// The people whose `@name` or the skills whose `/name` the person begins to type.
    named: Vec<Found>,
}

impl Default for Search {
    fn default() -> Self {
        Search {
            words: Words::new(""),
            files: Arc::default(),
            is_old: true,
            is_listing: false,
            lines: Vec::new(),
            latest: Arc::default(),
            // Tells the screen that there is a search.
            news: Some(Vec::new()),
            named: Vec::new(),
        }
    }
}

impl Runtime {
    /// Looks for the words. Without words it only gets ready, so call it when the box opens.
    pub fn search(&mut self, words: &str) {
        let named = self.found_skills(words).or_else(|| self.found_people(words));
        // A name is a part of a request, and no file has it.
        self.search.words = Words::new(if named.is_some() { "" } else { words });
        self.search.named = named.unwrap_or_default();
        self.search.lines.clear();
        self.search.latest.fetch_add(1, Ordering::Relaxed);
        if self.search.is_old && !self.search.is_listing {
            self.list_files();
        } else {
            self.look_into_files();
        }
        self.search.news = Some(self.found());
    }

    /// What the search has found, when that is more than at the last call.
    pub fn new_found(&mut self) -> Option<Vec<Found>> {
        self.search.news.take()
    }

    /// The next search has to look again which files there are.
    pub(crate) fn forget_files(&mut self) {
        self.search.is_old = true;
    }

    fn list_files(&mut self) {
        (self.search.is_old, self.search.is_listing) = (false, true);
        let root = self.workspace.root().to_path_buf();
        let report = |files: Result<_, String>| JobResult::Files(files.unwrap_or_default());
        self.jobs.spawn(move || files::list(&root), report);
    }

    pub(crate) fn take_files(&mut self, files: Vec<FileName>) {
        (self.search.files, self.search.is_listing) = (Arc::new(files), false);
        self.look_into_files();
        self.search.news = Some(self.found());
    }

    fn look_into_files(&mut self) {
        let text = self.search.words.as_str().to_string();
        if self.search.is_listing || text.chars().count() < LEAST_LETTERS_IN_TEXT {
            return;
        }
        let (files, latest) = (self.search.files.clone(), self.search.latest.clone());
        let (root, number) = (self.workspace.root().to_path_buf(), latest.load(Ordering::Relaxed));
        let work = move || {
            let is_over = || latest.load(Ordering::Relaxed) != number;
            files::find_lines(&root, &files, &Words::new(&text), MAX_FOUND, is_over)
        };
        let report = move |lines: Result<_, String>| JobResult::Lines {
            number,
            lines: lines.unwrap_or_default(),
        };
        self.jobs.spawn(work, report);
    }

    pub(crate) fn take_lines(&mut self, number: u64, lines: Vec<FileHit>) {
        if number == self.search.latest.load(Ordering::Relaxed) && !lines.is_empty() {
            self.search.lines = lines;
            self.search.news = Some(self.found());
        }
    }

    /// Names first, and the ones that the words mean before all others. Then the texts and a step in
    /// the history.
    fn found(&mut self) -> Vec<Found> {
        if self.search.words.is_empty() {
            return self.search.named.clone();
        }
        let mut named = Vec::new();
        for mut kind in [self.found_windows(), self.found_apps(), self.found_files()] {
            // The sort is stable, so equal ones keep their order.
            kind.sort_by_key(rank);
            named.extend(kind.into_iter().take(MAX_OF_A_KIND));
        }
        named.sort_by_key(rank);
        let mut found: Vec<Found> = named.into_iter().map(|(_, found)| found).collect();
        found.truncate(MAX_NAMED);
        let step = self.found_step();
        let room = MAX_FOUND - found.len() - step.iter().len();
        let lines = self.search.lines.iter().map(found_line);
        let is_new = |line: &Found| found.iter().all(|known| known.message != line.message);
        let lines: Vec<Found> = lines.filter(is_new).take(room).collect();
        found.into_iter().chain(lines).chain(step).collect()
    }

    fn found_windows(&mut self) -> Vec<Named> {
        let windows = self.windows.iter().map(|window| {
            let detail =
                if window.place.minimized { tr("Hidden window") } else { tr("Open window") };
            let message = Message::new(Actor::Human, &window.id, "os.focus", json!({}));
            let names = [window.app.title(), &window.app_id].map(String::from);
            (names, self.icon_of(window), detail, message)
        });
        let windows: Vec<_> = windows.collect();
        let windows = windows.into_iter().filter_map(|(names, icon, detail, message)| {
            named(&mut self.search.words, names, &[], icon, detail.into(), message)
        });
        windows.collect()
    }

    fn found_apps(&mut self) -> Vec<Named> {
        // An app that is open is found as its window.
        let is_open = |id: &str, code| self.windows.latest_of(id, code).is_some();
        let installed = self.registry.infos().into_iter().filter(|app| !is_open(&app.id, None));
        let installed = installed.map(|app| (app, tr("App").to_string(), Vec::new()));
        let saved = self.drawer.apps();
        let saved = saved.filter(|app| !is_open(&app.info.id, self.drawer.code(&app.info.id)));
        let saved = saved.map(|app| {
            let tags = app.tags.iter().map(|tag| format!(", {tag}")).collect::<String>();
            (app.info.clone(), format!("{}{tags}", tr("Your app")), app.tags.clone())
        });
        let apps = installed.chain(saved).collect::<Vec<_>>().into_iter();
        let apps = apps.filter_map(|(app, detail, tags)| {
            let message = to_desktop("os.open", json!({ "app": app.id }));
            named(&mut self.search.words, [app.title, app.id], &tags, app.icon, detail, message)
        });
        apps.collect()
    }

    fn found_files(&mut self) -> Vec<Named> {
        let files = files::by_name(&self.search.files, &mut self.search.words).into_iter();
        let files = files.take(MAX_OF_A_KIND).map(|(file, by_name, score)| {
            let found = Found {
                icon: file_icon(file.name(), file.is_dir),
                title: file.name().into(),
                detail: match file.folder() {
                    _ if file.is_dir => tr("Folder").into(),
                    Some(folder) => tr_with("in {folder}", &[("folder", &folder)]),
                    None => tr("File").into(),
                },
                by_name,
                message: message_to_open(&file.path, file.is_dir),
                fill: None,
            };
            (score, found)
        });
        files.collect()
    }

    /// The latest step whose label has the words. It opens the history there, and changes nothing.
    fn found_step(&self) -> Option<Found> {
        let words = &self.search.words;
        if words.as_str().chars().count() < LEAST_LETTERS_IN_TEXT {
            return None;
        }
        let steps = self.history.infos();
        let step = steps.into_iter().rfind(|step| words.are_all_in(&step.label))?;
        let time = local_times(&[step.at_ms]).ok().and_then(|times| times.into_iter().next());
        let first = json!({ "msg_type": "find", "payload": { "value": words.as_str() } });
        let payload = json!({ "app": HISTORY_ID, "reuse": true, "message": first });
        Some(Found {
            icon: IconName::Clock,
            title: step.label,
            detail: tr_with("History, {time}", &[("time", &time.unwrap_or_default())]),
            by_name: false,
            message: to_desktop("os.open", payload),
            fill: None,
        })
    }
}

/// How well the name fits, and the result.
type Named = (u32, Found);

/// The ones that the words mean come first, then the better ones.
fn rank((score, found): &Named) -> impl Ord + use<> {
    Reverse((found.by_name, *score))
}

/// A result for something with a title and an id, if one of them or a tag fits. A tag is no name, so
/// Enter doesn't open what was found by it.
fn named(
    words: &mut Words,
    names: [String; 2],
    tags: &[String],
    icon: IconName,
    detail: String,
    message: Message,
) -> Option<Named> {
    let score = names.iter().chain(tags).filter_map(|name| words.score(name)).max()?;
    let by_name = names.iter().any(|name| words.start_a_word_of(name));
    let [title, _] = names;
    Some((score, Found { icon, title, detail, by_name, message, fill: None }))
}

fn found_line(hit: &FileHit) -> Found {
    let name = hit.path.rsplit('/').next().unwrap_or_default();
    Found {
        icon: file_icon(name, false),
        title: name.into(),
        detail: hit.text.clone(),
        by_name: false,
        message: message_to_open(&hit.path, false),
        fill: None,
    }
}

fn message_to_open(path: &str, is_dir: bool) -> Message {
    to_desktop("os.open", opens_path(path, is_dir))
}

fn to_desktop(msg_type: &str, payload: Value) -> Message {
    Message::new(Actor::Human, DESKTOP_ID, msg_type, payload)
}

#[cfg(test)]
mod tests;
