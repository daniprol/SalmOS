//! What the window shows. It changes nothing: which buttons there are follows from the state.

use os_core::ui::{Stage, StepItem};
use os_core::{Build, BuildState, ButtonKind, DiffLine, IconName, Run, TextStyle, UiNode};

use super::code::{Code, CodeText};
use super::{Builds, Question, can_remove, can_try, has_code};
use crate::apps::agents::plan;
use crate::apps::app_words::{abilities, shown_code};
use crate::apps::widgets::{
    button, dim, icon_list, input, note, row, scroll, shorten, spaced, split, table, text,
};

/// The title is up to the agent, so it can be of any length.
const MAX_TITLE: usize = 40;
const NO_ABILITIES: &str = "It can't touch files, run commands or ask the agent.";
const STILL_ASKS: &str = "As for every app of the agent, SalmOS still asks you before it overwrites \
                          or deletes a file or runs a command.";
const HINT: &str = "Nothing installs itself: you try an app, and then you decide";
/// Shows the run of a build on the other page.
pub const ALL_STEPS: &str = "all_steps";
const HOW_TO_START: &str = "Press Ctrl+K and say what you need, for example “Build me an app for my \
                            trips”. The agent makes it in the background. It appears here, and you \
                            decide whether to install it.";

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
                scroll("about", vec![text("No apps yet", TextStyle::Heading), said(HOW_TO_START)]),
                dim(HINT),
            ],
            (Some(build), Some(code)) => vec![code_page(build, code), dim(code_status(code))],
            (Some(build), None) => {
                let content = match &self.model.question {
                    Some(Question::Install { version, .. }) => self.install(build, *version),
                    Some(Question::Remove { .. }) => self.remove(build),
                    None => {
                        let run = runs.iter().find(|run| Some(&run.id) == build.run.as_ref());
                        self.about(build, run)
                    }
                };
                vec![split(0.32, self.list(build), content), dim(HINT)]
            }
        }
    }

    fn list(&self, selected: &Build) -> UiNode {
        let state = |build: &Build| match build.state {
            BuildState::Working if self.paused.contains(&build.id) => "Paused",
            BuildState::Working => "Working",
            BuildState::Ready => "Ready",
            BuildState::Stopped { .. } => "Stopped",
            BuildState::Installed { .. } => "Installed",
        };
        let rows = self.builds.iter().map(|it| vec![title(it), state(it).into()]).collect();
        let icons = self.builds.iter().map(|build| build.icon).collect();
        let selected = self.builds.iter().position(|build| build.id == selected.id);
        table("pick", &["App", "State"], rows, icons, selected)
    }

    fn status(&self) -> String {
        let count = count(self.builds.len(), "app");
        if self.ready() == 0 {
            count
        } else {
            format!("{count}, {} ready to install", self.ready())
        }
    }

    /// The chosen build and what can be done with it.
    fn about(&self, build: &Build, run: Option<&Run>) -> UiNode {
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
            children.push(input("change", words, "Ask for a change, and press Enter"));
        }
        children.push(UiNode::Separator);
        if let Some(run) = run.filter(|_| build.state == BuildState::Working) {
            children.push(progress(run));
        }
        let is_installed = matches!(build.state, BuildState::Installed { .. });
        children.extend(self.old_app(build).filter(|_| !is_installed).map(|old| {
            said(format!("This is a new version of {old}, which is in the app drawer."))
        }));
        if !build.summary.trim().is_empty() {
            children.push(part("What the agent says", vec![said(&build.summary)]));
        }
        children.push(part("You asked for", vec![said(&build.goal)]));
        children.push(part("Checks", checks(build)));
        if is_known(build) {
            children.push(part("What it may do", vec![said(may_do(build))]));
        }
        if !build.foreign.is_empty() {
            let names: Vec<String> = build.foreign.iter().map(ToString::to_string).collect();
            children.push(part("What the agent read elsewhere", vec![said(names.join(", "))]));
        }
        if !build.parts.is_empty() {
            children.push(part("Parts", vec![parts(build)]));
        }
        scroll(&format!("about:{}", build.id), children)
    }

    fn state(&self, build: &Build) -> String {
        match &build.state {
            BuildState::Working if self.paused.contains(&build.id) => "The agent is paused".into(),
            BuildState::Working => "The agent is working on it".into(),
            BuildState::Ready => "Ready. Try it, and install it if you like it".into(),
            BuildState::Stopped { why } => format!("Not finished: {why}"),
            BuildState::Installed { app } if self.is_saved(app) => "It is in the app drawer".into(),
            BuildState::Installed { .. } => "It is no longer in the app drawer".into(),
        }
    }

    /// The strongest button is the one for the next step. It is never Install, because Enter presses
    /// it, and pressing Enter twice must not install anything.
    fn buttons(&self, build: &Build, has_run: bool) -> UiNode {
        let primary = |id, label| UiNode::button(id, label, ButtonKind::Primary);
        let try_it = can_try(build).then(|| match build.state {
            BuildState::Ready => primary("try", "Try it"),
            // Its window gets every new version that starts.
            BuildState::Working => primary("try", "Watch it grow"),
            _ => button("try", "Try it", true),
        });
        let mut buttons = Vec::new();
        match &build.state {
            BuildState::Working => {
                buttons.extend(try_it);
                buttons.push(button("stop", "Stop", build.run.is_some()));
            }
            BuildState::Ready => {
                buttons.extend(try_it);
                buttons.push(button("install", "Install…", true));
            }
            BuildState::Stopped { .. } => {
                let go_on = primary("go_on", "Continue");
                buttons.extend(self.can_change(build).then_some(go_on));
                buttons.extend(try_it);
            }
            BuildState::Installed { app } => {
                buttons.extend(self.is_saved(app).then(|| primary("open", "Open")));
            }
        }
        if has_code(build) {
            buttons.push(button("code", "Look at the code", true));
        }
        if has_run {
            buttons.push(button(ALL_STEPS, "Every step", true));
        }
        if can_remove(build) {
            buttons.push(UiNode::icon_button("remove", IconName::Trash, "Remove", true));
        }
        row(buttons)
    }

    /// The question before an app gets into the drawer, with all that the person should know.
    fn install(&self, build: &Build, version: u64) -> UiNode {
        let place = match self.old_app(build) {
            Some(old) => format!("It replaces {old} in the app drawer."),
            None => "It goes into the app drawer, and you can open it from there.".into(),
        };
        let mut children = vec![
            text(format!("Install {}?", title(build)), TextStyle::Heading),
            said(place),
            part("What it may do", vec![said(may_do(build)), said(STILL_ASKS)]),
        ];
        children.push(part("Checks", checks(build)));
        children.push(row(vec![
            UiNode::button("confirm", &format!("Install version {version}"), ButtonKind::Primary),
            button("code", "Look at the code", true),
            button("back", "Not now", true),
        ]));
        scroll("question", children)
    }

    fn remove(&self, build: &Build) -> UiNode {
        let work =
            "This deletes the agent's work on it: the code, the tests and the practice files.";
        let what = match &build.state {
            BuildState::Installed { app } if self.is_saved(app) => {
                format!("The app stays in the app drawer. {work}")
            }
            _ => work.into(),
        };
        let children = vec![
            text(format!("Remove {}?", title(build)), TextStyle::Heading),
            said(what),
            row(vec![button("confirm", "Remove it", true), button("back", "Keep it", true)]),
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

fn title(build: &Build) -> String {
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

/// Such as `1 test` or `12 tests`.
fn count(number: usize, name: &str) -> String {
    format!("{number} {name}{}", if number == 1 { "" } else { "s" })
}

/// Without a good check, an empty list says nothing about what the app may do.
fn is_known(build: &Build) -> bool {
    let is_fine = build.checks.as_ref().is_some_and(|checks| checks.problems.is_empty());
    is_fine || !build.capabilities.is_empty()
}

fn may_do(build: &Build) -> String {
    match build.capabilities.as_slice() {
        [] => NO_ABILITIES.into(),
        capabilities => format!("It can {}.", abilities(capabilities)),
    }
}

/// The plan of the agent, and what it does now.
fn progress(run: &Run) -> UiNode {
    let plan = plan(run);
    let mut lines = Vec::new();
    if !plan.is_empty() {
        lines.push(steps("plan", plan));
    }
    lines.push(dim(run.now().map_or("Thinking", |step| &step.label)));
    part("How far it is", lines)
}

fn steps(id: &str, items: Vec<StepItem>) -> UiNode {
    UiNode::Steps { id: id.into(), items, selected_index: None, follow: false }
}

fn checks(build: &Build) -> Vec<UiNode> {
    let line = |stage, label: String| StepItem { stage, label, ..StepItem::default() };
    let Some(checks) = &build.checks else {
        let label = "Not checked since the last change".into();
        return vec![steps("checks", vec![line(Stage::Waiting, label)])];
    };
    let passed = match checks.passed {
        0 => line(Stage::Failed, "No test passed".into()),
        passed => line(Stage::Done, format!("{} passed", count(passed, "test"))),
    };
    let problems = checks.problems.iter().map(|problem| line(Stage::Failed, problem.clone()));
    vec![steps("checks", [passed].into_iter().chain(problems).collect())]
}

fn parts(build: &Build) -> UiNode {
    let size = |lines| match lines {
        0 => "not written yet".into(),
        lines => count(lines, "line"),
    };
    let rows = build.parts.iter().map(|part| vec![part.name.clone(), size(part.lines)]);
    let icons = build.parts.iter().map(|_| IconName::File).collect();
    table("part", &["File", "Size"], rows.collect(), icons, None)
}

fn code_tools(build: &Build, code: &Code) -> Vec<UiNode> {
    let mut children = vec![
        UiNode::icon_button("back", IconName::Back, "Back to the app", true),
        text(format!("The code of {}", title(build)), TextStyle::Normal),
    ];
    if code.text.as_ref().is_some_and(|text| text.version != build.version) {
        children.push(UiNode::button("reload", "Show the new version", ButtonKind::Primary));
    }
    children
}

fn code_page(build: &Build, code: &Code) -> UiNode {
    let Some(text) = &code.text else { return dim("Looking at the code…") };
    let everything = if build.replaces.is_some() { "What is new" } else { "The whole app" };
    let names = text.files.iter().map(|file| (IconName::File, file.name.clone()));
    let rows = [(IconName::Apps, everything.into())].into_iter().chain(names);
    let shown = code.shown();
    let row = text.files.iter().position(|file| shown.is_some_and(|it| it.name == file.name));
    let content = match shown {
        Some(file) => code_text(file.text.as_str()),
        None => UiNode::Diff { lines: all_lines(text) },
    };
    // The place where one stopped to read belongs to the file.
    let id = format!("code:{}", shown.map_or("", |file| &file.name));
    let list = icon_list("file", rows, Some(row.map_or(0, |row| row + 1)));
    split(0.25, list, scroll(&id, vec![content]))
}

fn code_text(code: &str) -> UiNode {
    text(shown_code(code), TextStyle::Mono)
}

fn all_lines(text: &CodeText) -> Vec<DiffLine> {
    let shown = |line: &DiffLine| DiffLine { text: shown_code(&line.text), ..line.clone() };
    text.lines.iter().map(shown).collect()
}

fn code_status(code: &Code) -> String {
    match (&code.text, code.shown()) {
        (None, _) => String::new(),
        (Some(text), Some(file)) => {
            format!("Version {}, {}", text.version, count(file.text.lines().count(), "line"))
        }
        (Some(text), None) => format!("Version {}, all parts together", text.version),
    }
}
