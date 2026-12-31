//! What the page shows: the tasks at the left, and at the right what the agent changed for one of them.

use os_core::{
    Branch, BranchChange, BranchFile, BranchState, ButtonKind, DiffKind, DiffLine, IconName, Run,
    TextStyle, UiNode, to_translate, tr, tr_with,
};

use super::{Copies, state_of};
use crate::apps::agents::builds::ALL_STEPS;
use crate::apps::history::ago;
use crate::apps::widgets::{
    button, checkbox, dim, note, row, scroll, shorten, spaced, split, table, text,
};
use crate::question::visible;

const MAX_TITLE: usize = 60;
const MAX_PATH: usize = 60;
/// How many of the files that were not copied have their name on the page.
const MAX_LEFT_OUT: usize = 5;
const HOW_TO_START: &str = to_translate(
    "Click on the mode in the agent box and choose “Work on a copy”. The agent then works on a \
     copy of your files, and you see here what it changed.",
);
const CONFLICTS: &str = to_translate(
    "You changed the files at the top too, since the copy was made. If you keep the agent's version of \
     one, yours goes into the history.",
);

impl Copies {
    /// What stands in the toolbar after the names of the pages.
    pub fn tools(&self) -> Vec<UiNode> {
        vec![note(tr("Nothing changes until you press Keep"))]
    }

    /// What stands below the toolbar. The runs have what the agents said.
    pub fn content(&self, runs: &[Run]) -> Vec<UiNode> {
        let content = match self.shown() {
            Some(branch) => split(0.3, self.list(branch), self.chosen_copy(branch, runs)),
            None => scroll(
                "about",
                vec![
                    text(tr("No copies yet"), TextStyle::Heading),
                    text(tr(HOW_TO_START), TextStyle::Normal),
                ],
            ),
        };
        vec![content, dim(tr("Discarded copies can be brought back for a week"))]
    }

    /// A few words about where a run worked. `None` for the files of the person.
    pub fn about(&self, run: &Run) -> Option<String> {
        let id = run.branch.as_ref()?;
        let branch = self.branches.iter().find(|it| it.id == *id);
        Some(match branch.and_then(|it| Some((it.kept?, it.changed.files()))) {
            Some((kept, files)) => tr_with(
                "On a copy, kept {kept} of {files}",
                &[("kept", &kept), ("files", &count_files(files))],
            ),
            None => tr("On a copy").into(),
        })
    }

    fn list(&self, shown: &Branch) -> UiNode {
        let tasks = self.tasks();
        let rows = tasks.iter().map(|task| vec![title(task[0]), state(task)]).collect();
        let icon = |task: &Vec<&Branch>| match task.len() {
            1 => IconName::File,
            _ => IconName::Shapes,
        };
        let icons = tasks.iter().map(icon).collect();
        let selected = tasks.iter().position(|task| task.iter().any(|it| it.id == shown.id));
        table("copy", &[tr("Task"), tr("State")], rows, icons, selected)
    }

    fn chosen_copy(&self, branch: &Branch, runs: &[Run]) -> UiNode {
        let attempts = self.attempts();
        let run = runs.iter().find(|run| run.id == branch.run);
        let heading = text(title(branch), TextStyle::Heading);
        // Each copy starts at its top.
        let id = format!("about:{}", branch.id);
        if attempts.len() == 1 {
            return scroll(&id, [vec![heading], self.page(branch, run, false)].concat());
        }
        let number = |it: &&Branch| it.attempt.as_ref().map_or(1, |it| it.number);
        let labels = attempts.iter().map(number);
        let labels = labels.map(|number| tr_with("Attempt {number}", &[("number", &number)]));
        let tabs = UiNode::Tabs {
            id: "attempt".into(),
            labels: labels.collect(),
            selected_index: attempts.iter().position(|it| it.id == branch.id).unwrap_or_default(),
            children: self.page(branch, run, true),
            closable: false,
        };
        scroll(&id, vec![heading, tabs])
    }

    fn page(&self, branch: &Branch, run: Option<&Run>, is_attempt: bool) -> Vec<UiNode> {
        let mut children = Vec::new();
        let reply = run.map(|run| run.reply.trim()).filter(|reply| is_attempt && !reply.is_empty());
        children.extend(reply.map(|reply| text(reply, TextStyle::Normal)));
        children.push(dim(self.facts(branch)));
        children.push(self.buttons(branch, run.is_some(), is_attempt));
        if branch.state != BranchState::Ready {
            return children;
        }
        children.push(UiNode::Separator);
        let Some(looked_at) = &self.model.looked_at else {
            children.push(dim(tr("Looking at the changes…")));
            return children;
        };
        let conflicts = looked_at.files.iter().any(|file| file.is_conflict);
        children.extend(conflicts.then(|| text(tr(CONFLICTS), TextStyle::Strong)));
        let rows = looked_at.files.iter().map(|file| self.file(file));
        children.push(spaced(6, rows.collect()));
        if looked_at.more > 0 {
            let more = [("count", &looked_at.more as &dyn std::fmt::Display)];
            children.push(dim(tr_with(
                "And {count} more files, too many to show. Keep takes them too",
                &more,
            )));
        }
        children.extend(left_out(branch).map(dim));
        let lines: Vec<DiffLine> = looked_at.files.iter().flat_map(diff).collect();
        children.extend((!lines.is_empty()).then_some(UiNode::Diff { lines }));
        children
    }

    /// Such as `On a copy, 3 minutes ago. 5 files, +6 −4. Your files are as before.`
    fn facts(&self, branch: &Branch) -> String {
        let when = ago(self.now_ms.saturating_sub(branch.decided_ms.unwrap_or(branch.at_ms)));
        let changed = &branch.changed;
        let lines = plus_minus(changed.lines_added, changed.lines_removed);
        let files = [count_files(changed.files())].into_iter().chain(lines).collect::<Vec<_>>();
        let files = files.join(", ");
        match branch.state {
            BranchState::Working => tr("This copy is still being worked on").into(),
            BranchState::Ready => tr_with(
                "On a copy, {when}. {files}. Your files are as before.",
                &[("when", &when), ("files", &files)],
            ),
            BranchState::Kept => tr_with(
                "You kept {kept} of {files}, {when}. Undo takes it back.",
                &[
                    ("kept", &branch.kept.unwrap_or_default()),
                    ("files", &count_files(changed.files())),
                    ("when", &when),
                ],
            ),
            BranchState::Discarded => tr_with(
                "You discarded it {when}. {files}. Your files are as before.",
                &[("when", &when), ("files", &files)],
            ),
        }
    }

    fn buttons(&self, branch: &Branch, has_run: bool, is_attempt: bool) -> UiNode {
        let mut buttons = Vec::new();
        match branch.state {
            BranchState::Ready => {
                let chosen = self.chosen();
                let is_all = self.files().all(|file| self.is_kept(file));
                let label = match chosen {
                    _ if is_attempt && is_all => tr("Keep this attempt").into(),
                    1 => tr("Keep 1 file").into(),
                    count => tr_with("Keep {count} files", &[("count", &count)]),
                };
                let mut keep = UiNode::button("keep", &label, ButtonKind::Primary);
                if let UiNode::Button { disabled, .. } = &mut keep {
                    *disabled = chosen == 0;
                }
                buttons.push(keep);
                buttons.push(if is_attempt {
                    button("discard_all", tr("Discard all"), true)
                } else {
                    button("discard", tr("Discard"), true)
                });
            }
            BranchState::Discarded => {
                let label = tr("Bring it back");
                buttons.push(UiNode::button("reopen", label, ButtonKind::Primary));
            }
            BranchState::Working | BranchState::Kept => {}
        }
        if has_run {
            buttons.push(button(ALL_STEPS, tr("Every step"), true));
        }
        row(buttons)
    }

    fn file(&self, file: &BranchFile) -> UiNode {
        let label = shorten(&visible(&file.path), MAX_PATH);
        let checkbox = checkbox(&format!("choose:{}", file.path), &label, self.is_kept(file));
        let mut cells = vec![checkbox, note(what_changed(file))];
        if !file.is_folder && !file.lines.is_empty() && file.change != BranchChange::Removed {
            cells.push(button(&format!("review:{}", file.path), tr("Open in Code"), true));
        }
        row(cells)
    }
}

fn state(task: &Vec<&Branch>) -> String {
    let open = task.iter().filter(|it| it.state == BranchState::Ready).count();
    match state_of(task) {
        BranchState::Working => tr("Working").into(),
        BranchState::Ready if open > 1 => tr_with("{count} attempts", &[("count", &open)]),
        BranchState::Ready => tr("Waits").into(),
        BranchState::Kept => tr("Kept").into(),
        BranchState::Discarded => tr("Discarded").into(),
    }
}

/// The first line of the request.
fn title(branch: &Branch) -> String {
    shorten(branch.request.trim().lines().next().unwrap_or_default(), MAX_TITLE)
}

pub fn count_files(count: usize) -> String {
    match count {
        1 => tr("1 file").into(),
        _ => tr_with("{count} files", &[("count", &count)]),
    }
}

/// Such as `+6 −4`. `None` when no line changed.
fn plus_minus(added: usize, removed: usize) -> Option<String> {
    let added = (added > 0).then(|| format!("+{added}"));
    let removed = (removed > 0).then(|| format!("−{removed}"));
    let parts: Vec<String> = added.into_iter().chain(removed).collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// A few words at the end of its row.
fn what_changed(file: &BranchFile) -> String {
    let what = match (file.change, &file.was) {
        _ if file.is_conflict => tr("you too").into(),
        (_, Some(was)) => tr_with("was {path}", &[("path", &shorten(&visible(was), MAX_PATH))]),
        (BranchChange::Added, _) => tr("new").into(),
        (BranchChange::Removed, _) => tr("deleted").into(),
        (BranchChange::Changed, _) => {
            plus_minus(file.lines_added, file.lines_removed).unwrap_or_else(|| tr("changed").into())
        }
    };
    if file.files > 1 { format!("{what}, {}", count_files(file.files)) } else { what }
}

/// Its lines below its name.
fn diff(file: &BranchFile) -> Vec<DiffLine> {
    if file.lines.is_empty() {
        return Vec::new();
    }
    let name = DiffLine { kind: DiffKind::File, text: visible(&file.path), number: None };
    let line = |line: &DiffLine| DiffLine { text: visible(&line.text), ..line.clone() };
    [name].into_iter().chain(file.lines.iter().map(line)).collect()
}

fn left_out(branch: &Branch) -> Option<String> {
    let names = branch.left_out.iter().take(MAX_LEFT_OUT).map(|path| visible(path));
    let mut names: Vec<String> = names.collect();
    match branch.left_out.len() {
        0 => return None,
        all if all > names.len() => names.push("…".into()),
        _ => {}
    }
    Some(tr_with(
        "Not copied, because they are private or very large: {files}",
        &[("files", &names.join(", "))],
    ))
}
