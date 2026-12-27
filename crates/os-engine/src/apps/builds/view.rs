//! What the window shows. It changes nothing: which buttons there are follows from the state.

use os_core::ui::{Stage, StepItem};
use os_core::{
    Build, BuildState, ButtonKind, Capability, IconName, Run, TextStyle, UiNode, to_translate, tr,
    tr_with,
};

use super::code_view::{code_page, code_status, code_tools};
use super::{Builds, Question, can_remove, can_try, has_code};
use crate::apps::agents::plan;
use crate::apps::app_words::abilities;
use crate::apps::widgets::{
    button, dim, input, note, row, scroll, shorten, spaced, split, table, text,
};

/// The title is up to the agent, so it can be of any length.
const MAX_TITLE: usize = 40;
const NO_ABILITIES: &str = to_translate("It can't touch files, run commands or ask the agent.");
const STILL_ASKS: &str = to_translate(
    "As for every app of the agent, SalmOS still asks you before it overwrites \
                          or deletes a file, runs a command or uses a service.",
);
const AGREES: &str = to_translate(
    "If you install it, SalmOS lets it write files there and get data from there without a question each \
     time. It still asks you before it deletes a file, runs a command or uses a service.",
);
const HINT: &str = to_translate("Nothing installs itself: you try an app, and then you decide");
/// Shows the run of a build on the other page.
pub const ALL_STEPS: &str = "all_steps";
/// Shows the finished task that a build was made from, on the other page.
pub const THE_TASK: &str = "the_task";
const HOW_TO_START: &str = to_translate(
    "Press Ctrl+K and say what you need, for example “Build me an app for my \
                            trips”. The agent makes it in the background. It appears here, and you \
                            decide whether to install it.",
);

impl Builds {
    /// What stands in the toolbar after the names of the pages.
    pub fn tools(&self) -> Vec<UiNode> {
        match (self.selected(), &self.model.code) {
            (Some(build), Some(code)) => code_tools(build, code),
            _ => vec![note(self.status())],
        }
    }

    /// How many the person can install now.
    pub fn ready(&self) -> usize {
        self.builds.iter().filter(|build| build.state == BuildState::Ready).count()
    }

    /// What stands below the toolbar. The runs say how far the agent is.
    pub fn content(&self, runs: &[Run]) -> Vec<UiNode> {
        match (self.selected(), &self.model.code) {
            (None, _) => vec![
                scroll(
                    "about",
                    vec![text(tr("No apps yet"), TextStyle::Heading), said(tr(HOW_TO_START))],
                ),
                dim(tr(HINT)),
            ],
            (Some(build), Some(code)) => vec![code_page(build, code), dim(code_status(code))],
            (Some(build), None) => {
                let content = match &self.model.question {
                    Some(Question::Install { version, .. }) => self.install(build, *version),
                    Some(Question::Remove { .. }) => self.remove(build),
                    None => {
                        let run = runs.iter().find(|run| Some(&run.id) == build.run.as_ref());
                        let is_known = |id: &String| runs.iter().any(|run| run.id == *id);
                        let task = build.from_run.as_ref().map(is_known);
                        self.about(build, run, task)
                    }
                };
                vec![split(0.32, self.list(build), content), dim(tr(HINT))]
            }
        }
    }

    fn list(&self, selected: &Build) -> UiNode {
        let state = |build: &Build| match build.state {
            BuildState::Working if self.paused.contains(&build.id) => tr("Paused"),
            BuildState::Working => tr("Working"),
            BuildState::Ready => tr("Ready"),
            BuildState::Stopped { .. } => tr("Stopped"),
            BuildState::Installed { .. } => tr("Installed"),
        };
        let rows = self.builds.iter().map(|it| vec![title(it), state(it).into()]).collect();
        let icons = self.builds.iter().map(|build| build.icon).collect();
        let selected = self.builds.iter().position(|build| build.id == selected.id);
        table("pick", &[tr("App"), tr("State")], rows, icons, selected)
    }

    fn status(&self) -> String {
        let count = count(self.builds.len(), to_translate("1 app"), to_translate("{count} apps"));
        if self.ready() == 0 {
            count
        } else {
            tr_with(
                "{count}, {ready} ready to install",
                &[("count", &count), ("ready", &self.ready())],
            )
        }
    }

    /// The chosen build and what can be done with it. `task` says whether the task that it was made from
    /// is still there to look at.
    fn about(&self, build: &Build, run: Option<&Run>, task: Option<bool>) -> UiNode {
        let icon = UiNode::Icon { id: "picture".into(), name: build.icon, label: String::new() };
        let names = vec![text(title(build), TextStyle::Heading), dim(self.state(build))];
        let mut children = vec![row(vec![icon, spaced(2, names)])];
        if !self.model.news.is_empty() {
            children.push(text(self.model.news.clone(), TextStyle::Strong));
        }
        children.push(self.buttons(build, run.is_some()));
        if self.can_change(build) {
            let draft = self.model.draft.as_ref().filter(|(id, _)| *id == build.id);
            let words = draft.map_or("", |(_, words)| words);
            children.push(input("change", words, tr("Ask for a change, and press Enter")));
        }
        children.push(UiNode::Separator);
        if let Some(run) = run.filter(|_| build.state == BuildState::Working) {
            children.push(progress(run));
        }
        let is_installed = matches!(build.state, BuildState::Installed { .. });
        children.extend(self.old_app(build).filter(|_| !is_installed).map(|old| {
            said(tr_with(
                "This is a new version of {old}, which is in the app drawer.",
                &[("old", &old)],
            ))
        }));
        if !build.summary.trim().is_empty() {
            children.push(part(tr("What the agent says"), vec![said(&build.summary)]));
        }
        children.push(part(tr("You asked for"), vec![said(&build.goal)]));
        if let Some(is_there) = task {
            let look = button(THE_TASK, tr("Look at the task"), is_there);
            let about = said(tr("It does again what the agent did once."));
            children.push(part(tr("Made from a task"), vec![about, row(vec![look])]));
        }
        children.push(part(tr("Checks"), checks(build)));
        if is_known(build) {
            children.push(part(tr("What it may do"), vec![said(may_do(build))]));
        }
        if !build.foreign.is_empty() {
            let names: Vec<String> = build.foreign.iter().map(ToString::to_string).collect();
            children.push(part(tr("What the agent read elsewhere"), vec![said(names.join(", "))]));
        }
        if !build.parts.is_empty() {
            children.push(part(tr("Parts"), vec![parts(build)]));
        }
        scroll(&format!("about:{}", build.id), children)
    }

    fn state(&self, build: &Build) -> String {
        match &build.state {
            BuildState::Working if self.paused.contains(&build.id) => {
                tr("The agent is paused").into()
            }
            BuildState::Working => tr("The agent is working on it").into(),
            BuildState::Ready => tr("Ready. Try it, and install it if you like it").into(),
            BuildState::Stopped { why } => tr_with("Not finished: {why}", &[("why", &why)]),
            BuildState::Installed { app } if self.is_saved(app) => {
                tr("It is in the app drawer").into()
            }
            BuildState::Installed { .. } => tr("It is no longer in the app drawer").into(),
        }
    }

    /// The strongest button is the one for the next step. It is never Install, because Enter presses
    /// it, and pressing Enter twice must not install anything.
    fn buttons(&self, build: &Build, has_run: bool) -> UiNode {
        let primary = |id, label| UiNode::button(id, label, ButtonKind::Primary);
        let try_it = can_try(build).then(|| match build.state {
            BuildState::Ready => primary("try", tr("Try it")),
            // Its window gets every new version that starts.
            BuildState::Working => primary("try", tr("Watch it grow")),
            _ => button("try", tr("Try it"), true),
        });
        let mut buttons = Vec::new();
        match &build.state {
            BuildState::Working => {
                buttons.extend(try_it);
                buttons.push(button("stop", tr("Stop"), build.run.is_some()));
            }
            BuildState::Ready => {
                buttons.extend(try_it);
                buttons.push(button("install", tr("Install…"), true));
            }
            BuildState::Stopped { .. } => {
                let go_on = primary("go_on", tr("Continue"));
                buttons.extend(self.can_change(build).then_some(go_on));
                buttons.extend(try_it);
            }
            BuildState::Installed { app } => {
                buttons.extend(self.is_saved(app).then(|| primary("open", tr("Open"))));
            }
        }
        if has_code(build) {
            buttons.push(button("code", tr("Look at the code"), true));
        }
        if has_run {
            buttons.push(button(ALL_STEPS, tr("Every step"), true));
        }
        if can_remove(build) {
            buttons.push(UiNode::icon_button("remove", IconName::Trash, tr("Remove"), true));
        }
        row(buttons)
    }

    /// The question before an app gets into the drawer, with all that the person should know.
    fn install(&self, build: &Build, version: u64) -> UiNode {
        let place = match self.old_app(build) {
            Some(old) => tr_with("It replaces {old} in the app drawer.", &[("old", &old)]),
            None => tr("It goes into the app drawer, and you can open it from there.").into(),
        };
        let asks = tr(if build.may().has_places() { AGREES } else { STILL_ASKS });
        let mut children = vec![
            text(tr_with("Install {app}?", &[("app", &title(build))]), TextStyle::Heading),
            said(place),
            part(tr("What it may do"), vec![said(may_do(build)), said(asks)]),
        ];
        children.push(part(tr("Checks"), checks(build)));
        children.push(row(vec![
            UiNode::button(
                "confirm",
                &tr_with("Install version {version}", &[("version", &version)]),
                ButtonKind::Primary,
            ),
            button("code", tr("Look at the code"), true),
            button("back", tr("Not now"), true),
        ]));
        scroll("question", children)
    }

    fn remove(&self, build: &Build) -> UiNode {
        let work =
            tr("This deletes the agent's work on it: the code, the tests and the practice files.");
        let what = match &build.state {
            BuildState::Installed { app } if self.is_saved(app) => {
                format!("{} {work}", tr("The app stays in the app drawer."))
            }
            _ => work.into(),
        };
        let children = vec![
            text(tr_with("Remove {app}?", &[("app", &title(build))]), TextStyle::Heading),
            said(what),
            row(vec![
                button("confirm", tr("Remove it"), true),
                button("back", tr("Keep it"), true),
            ]),
        ];
        scroll("question", children)
    }

    fn is_saved(&self, app: &str) -> bool {
        self.saved.iter().any(|saved| saved.id == app)
    }

    /// The name of the app in the drawer that this replaces.
    fn old_app(&self, build: &Build) -> Option<String> {
        let id = build.replaces.as_ref()?;
        let old = self.saved.iter().find(|saved| saved.id == *id)?;
        Some(shorten(&old.title, MAX_TITLE))
    }
}

pub fn title(build: &Build) -> String {
    let title = build.title.trim();
    shorten(if title.is_empty() { &build.id } else { title }, MAX_TITLE)
}

fn said(words: impl Into<String>) -> UiNode {
    text(words, TextStyle::Normal)
}

/// Some words with their name close above them.
fn part(name: &str, children: Vec<UiNode>) -> UiNode {
    spaced(4, [vec![text(name, TextStyle::Strong)], children].concat())
}

/// Such as `1 line` or `12 lines`, from a text for one and a text for all other numbers.
fn count(number: usize, one: &'static str, many: &'static str) -> String {
    if number == 1 { tr(one).into() } else { tr_with(many, &[("count", &number)]) }
}

pub fn count_lines(number: usize) -> String {
    count(number, to_translate("1 line"), to_translate("{count} lines"))
}

/// Without a good check, an empty list says nothing about what the app may do.
fn is_known(build: &Build) -> bool {
    let is_fine = build.checks.as_ref().is_some_and(|checks| checks.problems.is_empty());
    is_fine || !build.may().is_nothing()
}

fn may_do(build: &Build) -> String {
    let may = build.may();
    if may.is_nothing() {
        return tr(NO_ABILITIES).into();
    }
    let can = tr_with("It can {abilities}.", &[("abilities", &abilities(&may))]);
    if may.folders.is_empty() {
        return can;
    }
    let folders = may.folders.join(", ");
    format!("{can} {}", tr_with("It uses only the files in {folders}.", &[("folders", &folders)]))
}

/// The plan of the agent, and what it does now.
fn progress(run: &Run) -> UiNode {
    let plan = plan(run);
    let mut lines = Vec::new();
    if !plan.is_empty() {
        lines.push(steps("plan", plan));
    }
    lines.push(dim(run.now().map_or(tr("Thinking"), |step| &step.label)));
    part(tr("How far it is"), lines)
}

fn steps(id: &str, items: Vec<StepItem>) -> UiNode {
    UiNode::Steps { id: id.into(), items, selected_index: None, follow: false }
}

fn checks(build: &Build) -> Vec<UiNode> {
    let line = |stage, label: String| StepItem { stage, label, ..StepItem::default() };
    let Some(checks) = &build.checks else {
        let label = tr("Not checked since the last change").into();
        return vec![steps("checks", vec![line(Stage::Waiting, label)])];
    };
    let passed = match checks.passed {
        0 => line(Stage::Failed, tr("No test passed").into()),
        passed => {
            let (one, many) = (to_translate("1 test passed"), to_translate("{count} tests passed"));
            line(Stage::Done, count(passed, one, many))
        }
    };
    let mut lines = Vec::new();
    if build.from_run.is_some() && checks.problems.is_empty() {
        if !checks.same_as_task.is_empty() {
            let files = checks.same_as_task.join(", ");
            let same = tr_with("Writes the same as the task: {files}", &[("files", &files)]);
            lines.push(line(Stage::Done, same));
        }
        let asks = build.capabilities.contains(&Capability::AskAgent);
        let who =
            if asks { tr("Asks the agent when you use it") } else { tr("Runs without the agent") };
        lines.push(line(Stage::Done, who.into()));
    }
    lines.push(passed);
    let problems = checks.problems.iter().map(|problem| line(Stage::Failed, problem.clone()));
    lines.extend(problems);
    vec![steps("checks", lines)]
}

fn parts(build: &Build) -> UiNode {
    let size = |lines| match lines {
        0 => tr("not written yet").into(),
        lines => count_lines(lines),
    };
    let rows = build.parts.iter().map(|part| vec![part.name.clone(), size(part.lines)]);
    let icons = build.parts.iter().map(|_| IconName::File).collect();
    table("part", &[tr("File"), tr("Size")], rows.collect(), icons, None)
}
