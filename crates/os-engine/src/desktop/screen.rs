//! Builds the [`Desktop`] that people see and agents read: every app's view, plus the parts
//! that only the OS adds.

use os_core::ui::{LineStyle, PART, TerminalLine};
use os_core::{
    Actor, App, ButtonKind, Capability, Command, Desktop, IconName, Mode, OsError, Settings,
    SystemInfo, TextStyle, UiNode, WindowInfo, tr, tr_with,
};
use serde_json::Value;

use super::parts::check_part;
use super::{BAR_ID, Window, was_patched};
use crate::apps::AGENTS_ID;
use crate::builds::trial::check_trial_view;
use crate::permissions::{Access, Attempt, Limits, Reach, Verdict, check};
use crate::runtime::Runtime;
use crate::taking::check_takes;

/// One or two lines in a window of the usual size.
const MAX_ERROR: usize = 160;

impl Runtime {
    /// The whole screen as it is now.
    pub fn desktop(&mut self) -> Desktop {
        self.observe();
        // They are about the person's own desktop.
        let icons = if self.in_space.is_some() { Vec::new() } else { self.icons() };
        Desktop {
            theme: self.theme.clone(),
            sizes: self.settings.sizes,
            bar: self.bar_view(),
            menus: self.icon_menus(&icons),
            icons,
            windows: self.windows_on(None),
            trials: self.trials(),
            signs: self.signs(),
            changed: self.changed_windows(),
            outlined: self.outlined(),
            marks: self.all_marks(),
            news: self.all_news(),
            notices: self.notices.clone(),
            focused: self.windows.front().map(|window| window.id.clone()),
            questions: self.question_views(),
            agent: self.agent_status(),
            shortcuts: self.shortcuts(),
            second_screen: false,
            device: String::new(),
        }
    }

    /// The windows that can be seen on this screen, or on that of a device.
    pub(crate) fn windows_on(&self, screen: Option<&str>) -> Vec<UiNode> {
        let has_agent = self.has_agent();
        let view = |window: &Window| {
            self.with_title_menu(window, self.window_view(window, has_agent, false))
        };
        self.windows.iter().filter(|window| window.is_on(screen)).map(view).collect()
    }

    /// All windows, also those that are minimized here. Somebody else may be using them, and gets only some of them.
    pub(crate) fn all_windows(&mut self) -> Vec<UiNode> {
        self.observe();
        let has_agent = self.has_agent();
        self.windows.iter().map(|window| self.window_view(window, has_agent, true)).collect()
    }

    /// A window with the lines of its documents, and its parts that are other apps.
    pub(crate) fn window_view(&self, window: &Window, has_agent: bool, is_shared: bool) -> UiNode {
        let mut view = window_view(window, has_agent);
        self.fill_parts(window, is_shared, &mut view);
        self.fill_takes(window, &mut view);
        self.fill_documents(&window.id, &mut view);
        view
    }

    pub(super) fn trials(&self) -> Vec<String> {
        let trials = self.windows.iter().filter(|window| window.trial.is_some());
        trials.map(|window| window.id.clone()).collect()
    }

    /// Shows the system apps what changed. Their views need it.
    pub(crate) fn observe(&mut self) {
        if self.observed_version == self.version {
            return;
        }
        self.observed_version = self.version;
        self.load_documents();
        self.follow_main_windows();
        let system = self.system_info();
        for window in self.windows.iter_mut() {
            show_system(window.app.as_mut(), &system);
        }
        for part in self.windows.parts_mut() {
            show_system(part.app.as_mut(), &system);
        }
        let system = self.system_on(None);
        if let Some(bar) = &mut self.bar {
            show_system(bar.as_mut(), &system);
        }
    }

    /// What system apps can see, also the windows that are minimized.
    pub fn system_info(&self) -> SystemInfo {
        let front = self.windows.front().map(|window| &window.id);
        let windows = self.windows.iter().map(|window| WindowInfo {
            id: window.id.clone(),
            title: window.title(),
            icon: self.icon_of(window),
            focused: front == Some(&window.id),
            minimized: window.place.minimized,
            away: window.is_away,
            unsaved: self.is_unsaved(window),
            news: self.news_in(window),
        });
        SystemInfo {
            theme: self.theme.clone(),
            agent: self.brain_name(),
            themes: self.themes.clone(),
            added_themes: self.added_themes(),
            apps: self.registry.infos(),
            saved_apps: self.saved_apps(),
            skills: self.skills(),
            checks: self.checked_apps(),
            reviews: self.reviews.infos(),
            builds: self.shown_builds(),
            branches: self.branches.all(),
            windows: windows.collect(),
            invites: self.invites.clone(),
            devices: self.device_info(),
            spaces: self.spaces_with_people(),
            cards: self.cards(),
            space: self.in_space.clone(),
            person: self.person_name(),
            circle: self.circle.clone(),
            events: self.events.iter().cloned().collect(),
            changes: self.history.infos(),
            position: self.history.position(),
            settings: self.shown_settings(),
            display: self.display,
            copied_files: self.copied_files.clone(),
            computer_language: self.computer_language,
            shortcuts: self.shortcuts(),
            usage: self.harness.ledger.report.clone(),
            agent_setup: self.agent_setup(),
            other_agents: self.other_agents.clone(),
            outside: self.outside(),
            suggestion_problem: self.harness.suggestion_problem.clone(),
            secrets: self.secrets.as_ref().map(|it| it.names.clone()).unwrap_or_default(),
            schedule: self.schedule.tasks.clone(),
            matters: self.matters.all.clone(),
            work: self.work(),
            runs: self.runs_in_detail(),
            services: self.service_infos(),
            adding: self.links.adding.clone(),
            readings: self.readings.iter().copied().collect(),
        }
    }

    /// Without a server when this SalmOS has no way to one, such as the demo in a web page.
    fn shown_settings(&self) -> Settings {
        let mut settings = self.settings.clone();
        if self.go_online.is_none() {
            settings.online.server.clear();
        }
        settings
    }

    pub(crate) fn icon_of(&self, window: &Window) -> IconName {
        let mut known = self.registry.infos().into_iter();
        let known = known.find(|info| info.id == window.app_id && window.source.is_none());
        known.map_or(window.app.icon(), |info| info.icon)
    }

    /// The bar as it is with these windows. It keeps what it saw last.
    pub(crate) fn bar_with(&mut self, system: &SystemInfo) -> Option<UiNode> {
        if let Some(bar) = &mut self.bar {
            show_system(bar.as_mut(), system);
        }
        self.bar_view()
    }

    /// The first row in the bar app's window.
    fn bar_view(&self) -> Option<UiNode> {
        let bar = self.bar.as_ref()?;
        let view = bar.view();
        check_view(&view, BAR_ID, &bar.capabilities(), was_patched(bar.as_ref())).ok()?;
        let UiNode::Window { children, .. } = view else {
            return None;
        };
        children.into_iter().next().filter(|node| matches!(node, UiNode::Row { .. }))
    }
}

/// An app that crashed at this gets one new start.
fn show_system(app: &mut dyn App, system: &SystemInfo) {
    app.observe(system);
    if app.crash().is_some() && app.restore(&app.snapshot()).is_ok() {
        app.observe(system);
    }
}

/// Checks what an app wants to show. The root must be a window, and nothing in it may pretend
/// to be the OS with a widget that only the OS creates.
///
/// A widget whose id starts with `os.` sends that message in the name of whoever clicks on it,
/// without a command. So it is only shown when the app could send the same message as a command
/// and nobody would be asked: otherwise an agent could write `os.undo` behind the label `Save`.
pub(crate) fn check_view(
    view: &UiNode,
    window_id: &str,
    capabilities: &[Capability],
    code_was_patched: bool,
) -> Result<(), OsError> {
    if !matches!(view, UiNode::Window { .. }) {
        return Err(OsError::Invalid("the view must return a window".into()));
    }
    if view.contains_os_only() {
        return Err(OsError::Denied("only the OS can show this widget".into()));
    }
    check_takes(view)?;
    check_secrets(view)?;
    check_parts(view, capabilities)?;
    let mut ids = Vec::new();
    collect_os_ids(view, &mut ids);
    for id in ids {
        let msg_type = id.split(':').next().unwrap_or_default().to_string();
        // A click on it would count as one on a letter.
        if msg_type == PART {
            return Err(OsError::Denied(format!("only the OS can show the widget `{id}`")));
        }
        let command = Command::Send { window_id: None, msg_type, payload: Value::Null };
        let verdict = check(&Attempt {
            actor: &Actor::Human,
            window_id,
            command: &command,
            capabilities,
            code_was_patched,
            overwrites: false,
            mode: Mode::Ask,
            has_foreign: false,
            is_for_person: false,
            reach: Reach::default(),
            limits: Limits::default(),
            stays_on_copy: false,
            is_expected: false,
            access: Access::default(),
        });
        match verdict {
            Verdict::Allow => {}
            Verdict::Ask => {
                return Err(OsError::Denied(format!(
                    "code from an agent can't show the widget `{id}`. Give it another id and \
                     return `cmd.send` from `update`, so that the person is asked"
                )));
            }
            Verdict::Deny(reason) => {
                return Err(OsError::Denied(format!("the widget `{id}`: {reason}")));
            }
        }
    }
    Ok(())
}

/// A key only ever goes to the OS, and an input for one always shows stars. So no app can ask for a
/// password and get it.
fn check_secrets(node: &UiNode) -> Result<(), OsError> {
    let is_for_key = node.id().is_some_and(|id| id.starts_with("os.secret:"));
    if let UiNode::Input { secret, rows, .. } = node
        && (*secret != is_for_key || (*secret && *rows > 1))
    {
        let text = "an input with `secret` has one line and the id `os.secret:<name>`";
        return Err(OsError::Denied(text.into()));
    }
    node.children().into_iter().try_for_each(check_secrets)
}

fn check_parts(node: &UiNode, capabilities: &[Capability]) -> Result<(), OsError> {
    check_part(node, capabilities)?;
    node.children().into_iter().try_for_each(|child| check_parts(child, capabilities))
}

fn collect_os_ids<'a>(node: &'a UiNode, ids: &mut Vec<&'a str>) {
    let items = node.menu_items().map(|item| &*item.id);
    ids.extend(node.id().into_iter().chain(items).filter(|id| id.starts_with("os.")));
    node.children().into_iter().for_each(|child| collect_os_ids(child, ids));
}

/// Checks what a patch made of the taskbar. The rest of its window would never be seen.
pub(crate) fn check_bar(view: &UiNode) -> Result<(), OsError> {
    if matches!(view.children()[..], [UiNode::Row { .. }]) {
        return Ok(());
    }
    Err(OsError::Invalid(
        "the taskbar shows one Row and nothing else. Add widgets to `children[1].children` of its \
         window"
            .into(),
    ))
}

/// An app's view in its place on the screen, with its error at the end when there is one. Only
/// an agent can fix it.
pub(super) fn window_view(window: &Window, has_agent: bool) -> UiNode {
    let mut view = window.app.view();
    let id = &window.id;
    let capabilities = window.app.capabilities();
    let checked = match window.trial {
        Some(_) => check_trial_view(&view, id, &capabilities),
        None => check_view(&view, id, &capabilities, window.runs_agent_code()),
    };
    if let Err(problem) = checked {
        let text = tr_with("This app can't be shown. {problem}", &[("problem", &problem)]);
        view = UiNode::window(window.app.title(), vec![error_text(text)]);
    }
    let UiNode::Window { id, title, x, y, w, h, takes, children, .. } = &mut view else {
        return view;
    };
    if window.trial.is_some() {
        // It has no files of the person.
        takes.clear();
    }
    *id = window.id.clone();
    if let Some(name) = window.name_of_view() {
        *title = format!("{title} · {name}");
    }
    let place = window.place.rect;
    (*x, *y, *w, *h) = (place.x, place.y, place.w, place.h);

    let mut terminals = children.iter_mut().filter_map(|child| match child {
        UiNode::Terminal { lines, fix, .. } => Some((lines, fix)),
        _ => None,
    });
    if let Some((lines, fix)) = terminals.next() {
        *fix = window.error.is_some() && has_agent;
        lines.extend(window.error.as_deref().and_then(|error| missing_line(lines, error)));
    } else if let Some(error) = &window.error {
        let mut line = vec![error_text(first_line(error))];
        // An error there is about a build or a run, and not a mistake in the app Agents.
        if has_agent && window.app_id != AGENTS_ID {
            line.push(UiNode::button("os.fix", tr("Fix"), ButtonKind::Fix));
        }
        line.push(UiNode::icon_button("os.dismiss_error", IconName::Close, tr("Dismiss"), true));
        children.push(UiNode::Row { gives: Default::default(), gap: None, children: line });
    }
    view
}

/// A terminal shows its errors in its output. The app has written most of them there already: then
/// its last line is a part of the error. The others get a line from the OS.
fn missing_line(lines: &[TerminalLine], error: &str) -> Option<TerminalLine> {
    let is_told = lines.last().is_some_and(|line| {
        !matches!(line.style, LineStyle::Output | LineStyle::Command)
            && !line.text.is_empty()
            && error.contains(&line.text)
    });
    (!is_told).then(|| TerminalLine::new(first_line(error), LineStyle::Error))
}

/// The start of an error. The agent gets all of it, and with it the output of a program that the
/// person can read in the window anyway.
fn first_line(error: &str) -> String {
    let line = error.lines().next().unwrap_or_default();
    let short: String = line.chars().take(MAX_ERROR).collect();
    if short.len() < error.trim_end().len() { format!("{short}…") } else { short }
}

fn error_text(content: String) -> UiNode {
    UiNode::text(content, TextStyle::Error)
}
