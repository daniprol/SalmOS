//! The page Copies of the app Agents: what agents changed on copies of the files. The person looks at
//! it, and keeps or discards it.
//!
//! The page only asks. What is on the screen is what gets kept, so only the person at this computer
//! chooses something here, and only the OS says what changed.

mod view;

use os_core::{Actor, Branch, BranchChange, BranchFile, BranchState, Command, Message, SystemInfo};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::widgets::send;

/// `branch_read` has the files, and with `files_changed` they may be different now. All others come from
/// the page.
pub const MESSAGES: [&str; 10] = [
    "copy",
    "attempt",
    "choose",
    "review",
    "keep",
    "discard",
    "discard_all",
    "reopen",
    "branch_read",
    "files_changed",
];

#[derive(Default)]
pub struct Copies {
    model: Model,
    /// The latest first.
    branches: Vec<Branch>,
    now_ms: u64,
}

#[derive(Default, Serialize)]
struct Model {
    /// The id of the chosen copy, also when it is one of several attempts.
    picked: Option<String>,
    /// The files that the person wants as they are.
    left: Vec<String>,
    /// The files that the person changed too, and wants to have from the copy all the same.
    replaced: Vec<String>,
    /// Not for `state_json`, because it is long.
    #[serde(skip)]
    looked_at: Option<LookedAt>,
}

/// The fields of `branch_read`.
#[derive(Deserialize)]
struct LookedAt {
    branch: String,
    files: Vec<BranchFile>,
    /// How many are left out of `files`, because there are too many.
    more: usize,
}

impl Copies {
    /// With the copies, but without what changed in them.
    pub fn state_json(&self) -> Value {
        let mut state = json!(self.model);
        state["branches"] = json!(self.branches);
        state
    }

    /// The latest run that worked on the copy on the page.
    pub fn run(&self) -> Option<String> {
        self.shown().map(|branch| branch.run.clone())
    }

    pub fn observe(&mut self, system: &SystemInfo) {
        let before = self.shown().cloned();
        self.branches = system.branches.iter().rev().cloned().collect();
        self.now_ms = system.work.now_ms;
        let is_same = |old: &Branch, new: &Branch| {
            (&old.id, &old.run, old.state) == (&new.id, &new.run, new.state)
        };
        // An agent worked on it again, or the person decided. Nothing old may be kept by mistake.
        if !before.as_ref().zip(self.shown()).is_some_and(|(old, new)| is_same(old, new)) {
            self.forget();
        }
    }

    /// `show` and `copies` open the page.
    pub fn change(&mut self, msg: &Message) -> Vec<Command> {
        let is_from_os = matches!(msg.msg_type.as_str(), "branch_read" | "files_changed");
        let is_right = if is_from_os { msg.actor == Actor::System } else { msg.actor.is_owner() };
        if !is_right {
            return Vec::new();
        }
        let index = msg.index("index");
        let id = self.shown().map(|branch| branch.id.clone()).unwrap_or_default();
        match msg.msg_type.as_str() {
            "branch_read" => {
                let new = serde_json::from_value::<LookedAt>(msg.payload.clone()).ok();
                let is_ready = self.shown().is_some_and(|it| it.state == BranchState::Ready);
                if let Some(new) = new.filter(|new| is_ready && new.branch == id) {
                    self.model.looked_at = Some(new);
                }
                return Vec::new();
            }
            "copies" | "files_changed" => return self.look(),
            "show" => {
                let picked = msg.text("copy").map(String::from);
                // A window that has just opened for it doesn't know the copies yet.
                let ask = picked.clone().filter(|_| self.branches.is_empty());
                let ask = ask.map(|branch| Command::ReadBranch { branch });
                return ask.into_iter().chain(self.pick(picked)).collect();
            }
            "copy" => {
                let tasks = self.tasks();
                let task = index.and_then(|index| tasks.get(index));
                let picked = task.map(|task| task[0].id.clone());
                return self.pick(picked);
            }
            "attempt" => {
                let attempts = self.attempts();
                let picked = index.and_then(|index| attempts.get(index)).map(|it| it.id.clone());
                return self.pick(picked);
            }
            _ => {}
        }
        let open = || self.attempts().into_iter().filter(|it| it.state == BranchState::Ready);
        let discard = |branch: &Branch| send("os.discard_branch", json!({ "branch": branch.id }));
        match msg.msg_type.as_str() {
            "keep" if self.chosen() > 0 => {
                let replaced = self.files().filter(|file| file.is_conflict && self.is_kept(file));
                let replaced: Vec<&str> = replaced.map(|file| &*file.path).collect();
                let left = self.files().filter(|file| !self.is_kept(file));
                let left: Vec<&str> = left.map(|file| &*file.path).collect();
                let keep = json!({ "branch": id, "leave": left, "replace": replaced });
                return vec![send("os.keep_branch", keep)];
            }
            "discard" => return open().filter(|it| it.id == id).map(discard).collect(),
            "discard_all" => return open().map(discard).collect(),
            "reopen" => return vec![send("os.reopen_branch", json!({ "branch": id }))],
            "choose" => {
                if let Some(path) = msg.text("arg") {
                    self.choose(path, msg.payload["checked"] == true);
                }
            }
            // There the person can write in it too, and the copy has that when they keep it.
            "review" => {
                let file = self.files().find(|file| Some(&*file.path) == msg.text("arg"));
                return file.map(|file| review(&id, file)).into_iter().collect();
            }
            _ => {}
        }
        Vec::new()
    }

    fn pick(&mut self, id: Option<String>) -> Vec<Command> {
        if self.model.picked != id {
            self.model.picked = id;
            self.forget();
        }
        self.look()
    }

    fn forget(&mut self) {
        self.model = Model { picked: self.model.picked.take(), ..Model::default() };
    }

    /// Asks for what changed in the copy on the page. What is known stays there until the answer comes.
    fn look(&self) -> Vec<Command> {
        let shown = self.shown().filter(|it| it.state == BranchState::Ready);
        shown.map(|it| Command::ReadBranch { branch: it.id.clone() }).into_iter().collect()
    }

    /// The person clicked on the checkbox of a file.
    fn choose(&mut self, path: &str, checked: bool) {
        let Some(file) = self.files().find(|file| file.path == path) else { return };
        let (path, is_conflict) = (file.path.clone(), file.is_conflict);
        let listed = if is_conflict { &mut self.model.replaced } else { &mut self.model.left };
        listed.retain(|known| *known != path);
        // Both lists have only what is different from how it begins.
        if checked == is_conflict {
            listed.push(path);
        }
    }

    /// Everything is kept, but only the person decides about a file that they changed too.
    fn is_kept(&self, file: &BranchFile) -> bool {
        match file.is_conflict {
            true => self.model.replaced.contains(&file.path),
            false => !self.model.left.contains(&file.path),
        }
    }

    fn files(&self) -> impl Iterator<Item = &BranchFile> {
        self.model.looked_at.iter().flat_map(|it| &it.files)
    }

    /// How many files the person would keep now.
    fn chosen(&self) -> usize {
        let more = self.model.looked_at.as_ref().map_or(0, |it| it.more);
        let kept = self.files().filter(|file| self.is_kept(file));
        kept.map(|file| file.files.max(1)).sum::<usize>() + more
    }

    /// How many tasks wait for the person.
    pub fn waiting(&self) -> usize {
        let waits = |task: &&Vec<&Branch>| state_of(task) == BranchState::Ready;
        self.tasks().iter().filter(waits).count()
    }

    /// The latest first. Several attempts at the same request are one task.
    fn tasks(&self) -> Vec<Vec<&Branch>> {
        let mut tasks: Vec<Vec<&Branch>> = Vec::new();
        for branch in &self.branches {
            match tasks.iter_mut().find(|task| is_same_task(task[0], branch)) {
                Some(task) => task.push(branch),
                None => tasks.push(vec![branch]),
            }
        }
        for task in &mut tasks {
            task.sort_by_key(|it| it.attempt.as_ref().map(|it| it.number));
        }
        tasks
    }

    /// The copy at the right side of the window. Without a choice it is the latest that waits.
    fn shown(&self) -> Option<&Branch> {
        let picked = self.branches.iter().find(|it| Some(&it.id) == self.model.picked.as_ref());
        picked.or_else(|| {
            let tasks = self.tasks();
            let open = tasks.iter().find(|task| state_of(task) == BranchState::Ready);
            open.or(tasks.first()).map(|task| task[0])
        })
    }

    /// All copies of the task on the page.
    fn attempts(&self) -> Vec<&Branch> {
        let Some(shown) = self.shown() else { return Vec::new() };
        let tasks = self.tasks();
        tasks.into_iter().find(|task| is_same_task(task[0], shown)).unwrap_or_default()
    }
}

/// Opens a file of a copy in Code, which shows what is different from the person's own file.
fn review(copy: &str, file: &BranchFile) -> Command {
    let mut payload = json!({ "path": format!("{copy}:/{}", file.path) });
    if file.change != BranchChange::Added {
        payload["against"] = json!(file.was.as_ref().unwrap_or(&file.path));
    }
    let message = json!({ "msg_type": "open_file", "payload": payload });
    send("os.open", json!({ "app": "code", "reuse": true, "message": message }))
}

fn is_same_task(a: &Branch, b: &Branch) -> bool {
    a.id == b.id || a.attempt.as_ref().zip(b.attempt.as_ref()).is_some_and(|(a, b)| a.of == b.of)
}

fn state_of(task: &[&Branch]) -> BranchState {
    let has = |state| task.iter().any(|it| it.state == state);
    let states = [BranchState::Working, BranchState::Ready, BranchState::Kept];
    states.into_iter().find(|state| has(*state)).unwrap_or(BranchState::Discarded)
}
