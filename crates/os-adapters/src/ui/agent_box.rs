//! What the agent box says: the last answer, the work that goes on, what the next request is
//! about, and the input. `layout::agent_box` decides where all of it goes.
//!
//! Only the OS makes this box. It is not in the desktop's tree, because every person has their own.

use os_core::ui::Stage;
use os_core::{ButtonKind, Desktop, IconName, UiNode, fill, tr, tr_with};
use os_core::{Outcome, Run};

use super::at_work::{place_of, work_line, working};
use super::card::{Card, covering, question, short};
use super::mode::{mode, mode_button, mode_rows, warning};
use super::on_copy::{self, DROP_COPY};
use super::talk::{Said, talk};
use super::view_state::{DESKTOP, ViewState};

// The ids of the buttons, on the window `desktop`.
pub const ASK: &str = "box.ask";
/// Beside the Ask button, while SalmOS covers the whole screen.
pub const LEAVE_FULL_SCREEN: &str = "leave_full_screen";
pub const CLOSE_ANSWER: &str = "box.close";
pub const SHOW_CHANGES: &str = "box.changes";
pub const UNDO: &str = "box.undo";
pub const SAVE: &str = "box.save";
pub const RETRY: &str = "box.retry";
pub const STOP: &str = "box.stop";
/// Shows every step in the app Agents: of the answer, or of the work that goes on.
pub const STEPS: &str = "box.steps";
pub const WORK_STEPS: &str = "box.work_steps";
/// Shows an app that the agent made in the background. The person decides there what happens with it.
pub const SEE_BUILD: &str = "box.build";
/// Asks what should be different each time, and then an app does the same as the request.
pub const MAKE_APP: &str = "box.make_app";
/// The chip with that request. A click goes back to the answer.
pub const MAKING: &str = "box.making";
pub const RESUME: &str = "box.resume";
pub const SETUP: &str = "box.setup";
/// What the next request is about. A click drops it, or takes the window back.
pub const WINDOW: &str = "box.window";
pub const WIDGET: &str = "box.widget";
pub const POINT: &str = "box.point";
/// Shows the conversation about the window, or puts it away.
pub const GROW: &str = "box.grow";
pub const SUGGESTION: &str = "box.suggestion";
/// A result of the search, with its number, such as `box.found:0`. A click opens it.
pub const FOUND: &str = "box.found";
/// The row that asks the agent instead of opening a result.
pub const ASK_ROW: &str = "box.ask_row";
/// The text of the answer, for scrolling.
pub const ANSWER: &str = "box.answer";

/// The suggestion at the corner of a window.
pub const ACCEPT_SUGGESTION: &str = "os.accept_ghost";

/// The steps of a request with more than this are worth a look.
const MANY_STEPS: usize = 4;
/// An answer with more lines than this is worth keeping.
const LONG_ANSWER: usize = 3;
const MAX_NAME: usize = 24;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoxContent {
    pub answer: Option<Answer>,
    /// The conversation about the window, oldest first. Instead of an answer.
    pub talk: Vec<Said>,
    /// There is a conversation, so the box can grow.
    pub can_grow: bool,
    /// What the search found, and below it the row that asks the agent. Instead of an answer.
    pub rows: Vec<UiNode>,
    /// What Enter does, when there are rows to choose from: `Open` or `Ask`.
    pub enter: &'static str,
    /// Such as `Working on Notes, 1 waiting`, and how it goes.
    pub work: Option<(Stage, String)>,
    /// What the button beside it says that shows more of the work.
    pub see_work: &'static str,
    /// A question of the agent, or the warning before YOLO.
    pub card: Option<Card>,
    /// Instead of everything below: why nothing can be asked now.
    pub notice: Option<(String, Option<UiNode>)>,
    /// What comes of the request, above its chips. There is nothing to point at then.
    pub note: Option<String>,
    pub chips: Vec<UiNode>,
    /// The mode of the conversation, at the end of the chips.
    pub mode: Option<UiNode>,
    pub hint: String,
    pub suggestion: Option<UiNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// The place and the request, when it is not from the conversation that goes on below it.
    pub about: Option<String>,
    pub text: String,
    /// The agent still writes it.
    pub is_growing: bool,
    pub failed: bool,
    pub buttons: Vec<UiNode>,
    /// Only for an answer with more than a few lines.
    pub save: UiNode,
}

impl Answer {
    pub fn buttons(&self, lines: usize) -> Vec<UiNode> {
        let save =
            (lines > LONG_ANSWER && !self.failed && !self.is_growing).then(|| self.save.clone());
        self.buttons.iter().cloned().chain(save).collect()
    }
}

/// The window that a request would be about now. `None` for the whole desktop.
pub fn asked_about<'d>(desktop: &'d Desktop, view: &ViewState) -> Option<&'d UiNode> {
    let front = desktop.focused.as_deref().filter(|_| !view.agent_box.about_desktop)?;
    desktop.windows.iter().find(|window| window.id() == Some(front))
}

/// The id of the conversation that the next request belongs to. In the window in which the person
/// tries an app, it is that of the agent who makes the app.
pub fn conversation_id<'d>(desktop: &'d Desktop, view: &ViewState) -> &'d str {
    let window = asked_about(desktop, view).and_then(UiNode::id).unwrap_or(DESKTOP);
    let mut runs = desktop.agent.runs.iter();
    let build = runs.find(|run| trial_of(run, desktop) == Some(window));
    build.map_or(window, |run| &run.conversation)
}

/// The id of the app that a request is about, when the agent makes it in the background.
pub fn build_of(run: &Run) -> Option<&str> {
    run.conversation.strip_prefix("build:")
}

/// The window in which the person tries the app that a request is about.
pub fn trial_of<'d>(run: &Run, desktop: &'d Desktop) -> Option<&'d str> {
    let build = build_of(run)?;
    let mut trials = desktop.trials.iter().map(String::as_str);
    trials.find(|window| window.strip_prefix("trial-") == Some(build))
}

/// The requests about the same thing as the next one, oldest first.
pub fn conversation<'d>(
    desktop: &'d Desktop,
    view: &ViewState,
) -> impl DoubleEndedIterator<Item = &'d Run> {
    let about = conversation_id(desktop, view);
    let runs = desktop.agent.runs.iter();
    runs.filter(move |run| run.conversation == about && run.parent.is_none())
}

/// The request whose answer has its buttons in the box now.
pub fn shown<'d>(desktop: &'d Desktop, view: &ViewState) -> Option<&'d Run> {
    if view.agent_box.is_grown {
        return conversation(desktop, view).rfind(|run| !run.outcome.is_open());
    }
    let id = view.agent_box.answer.as_ref()?;
    desktop.agent.run(id)
}

pub fn content(desktop: &Desktop, view: &ViewState) -> BoxContent {
    let agent = &desktop.agent;
    let is_grown = view.agent_box.is_grown;
    let about = conversation_id(desktop, view);
    let mut content = BoxContent {
        answer: shown(desktop, view).and_then(|run| answer(run, desktop, view, about)),
        talk: if is_grown { talk(conversation(desktop, view)) } else { Vec::new() },
        can_grow: conversation(desktop, view).next().is_some(),
        work: work_line(desktop, about),
        see_work: match working(desktop, about) {
            Some(run) if build_of(run).is_some() => tr("Watch it grow"),
            _ => tr("Steps"),
        },
        ..BoxContent::default()
    };
    if is_grown && let Some(run) = conversation(desktop, view).next_back() {
        content.talk.extend(on_copy::line(run, desktop).map(Said::Did));
    }
    if covering(desktop).is_some() {
        content.notice = Some((tr("Waiting for your answer").into(), None));
        return content;
    }
    // While the person looks for something, there is only what they look for.
    if view.agent_box.found.is_empty() {
        content.card = question(desktop, about);
    }
    // The question comes from a later request of the same conversation than the answer.
    let is_asked_here = content.card.as_ref().is_some_and(|card| card.about == about);
    content.answer.take_if(|answer| is_asked_here && answer.about.is_none());
    if content.answer.is_none() && !is_asked_here && !is_grown {
        content.answer = conversation(desktop, view).find_map(growing_answer);
    }
    if !agent.connected && view.agent_box.can_search {
        content.answer = None;
        content.rows = found_rows(view, None);
        content.enter = picked_does(view).unwrap_or_default();
        content.hint = tr("Open an app, a window or a file").into();
        return content;
    }
    if !agent.connected {
        let setup = UiNode::button(SETUP, tr("How to connect one"), ButtonKind::Normal);
        content.notice = Some((tr("No agent is connected.").into(), Some(setup)));
        content.answer = None;
        return content;
    }

    if let Some(run) = making(desktop, view) {
        let BoxContent { work, see_work, card, .. } = content;
        return BoxContent { work, see_work, card, ..ask_for_app(run) };
    }
    if !view.agent_box.found.is_empty() {
        content.answer = None;
        content.rows = found_rows(
            view,
            Some(tr_with("Ask “{question}”", &[("question", &view.agent_box.draft.trim())])),
        );
    }
    content.enter = match view.agent_box.draft.trim() {
        "" => "",
        _ => picked_does(view).unwrap_or(tr("Ask")),
    };
    let window = asked_about(desktop, view);
    let title = window.and_then(title_of);
    content.chips.push(match &title {
        Some(title) => chip(WINDOW, title, icon_of(desktop, window)),
        None => UiNode::button(WINDOW, tr("Whole desktop"), ButtonKind::Plain),
    });
    let pointed = view.pointed.as_ref().and_then(|key| match window {
        Some(window) => window.find(&key.widget).filter(|_| window.id() == Some(&key.window)),
        None => desktop.icons.iter().find(|it| key.is("", it.id().unwrap_or_default())),
    });
    if let Some(widget) = pointed {
        content.chips.push(chip(WIDGET, &name_of(widget), None));
    }
    if let Some((label, icon)) = on_copy::chip_label(desktop, view, about) {
        content.chips.push(chip(DROP_COPY, label, Some(icon)));
    }
    let choosing = view.agent_box.choosing.as_ref();
    if let Some(now) = mode(desktop, view) {
        content.mode = Some(mode_button(now, choosing.is_some()));
        match choosing {
            Some(it) if it.is_warned => {
                content.answer = None;
                content.card = Some(warning(now, desktop, about));
            }
            Some(it) => content.rows = mode_rows(now, desktop, view, it),
            None => {}
        }
    }
    content.hint = match title {
        _ if on_copy::goes_on(desktop, view, about) => tr("Ask for a change on the copy").into(),
        Some(title) => tr_with("Ask about {title}, or change it", &[("title", &title)]),
        None => tr("Ask anything, or say what to make").into(),
    };
    content.suggestion = window.and_then(suggestion_of).map(|label| {
        // Tab accepts it here too.
        UiNode::button(SUGGESTION, label, ButtonKind::Ghost)
    });
    content
}

/// The request that the person makes an app from.
pub fn making<'d>(desktop: &'d Desktop, view: &ViewState) -> Option<&'d Run> {
    desktop.agent.run(view.agent_box.making.as_ref()?)
}

/// The one question before an agent makes an app from a finished request.
fn ask_for_app(run: &Run) -> BoxContent {
    let label = tr_with("App from “{request}”", &[("request", &short(&run.request))]);
    let mut chip = chip(MAKING, &label, Some(IconName::Apps));
    if let UiNode::Button { tip, .. } = &mut chip {
        *tip = tr("Back to the answer").into();
    }
    let note =
        tr("An agent builds it from the steps and copies of the files. Private files stay out.");
    BoxContent {
        chips: vec![chip],
        note: Some(note.into()),
        hint: tr("What should be different each time? Such as the month").into(),
        // It can stay empty, and then the agent decides.
        enter: tr("Make"),
        ..BoxContent::default()
    }
}

/// What Enter does with the highlighted result.
fn picked_does(view: &ViewState) -> Option<&'static str> {
    let picked = view.agent_box.found.get(view.agent_box.picked?);
    let is_fill = picked.is_some_and(|it| it.fill.is_some());
    Some(if is_fill { tr("Insert") } else { tr("Open") })
}

/// The results, and last the row that asks the agent. Without one it leads to the explanation of how
/// to connect one, and is a plain button.
fn found_rows(view: &ViewState, ask: Option<String>) -> Vec<UiNode> {
    let it = &view.agent_box;
    let row = |id: String, label: &str, kind, icon, chosen| {
        let mut row = UiNode::button(&id, label, kind);
        if let UiNode::Button { icon: shown, active, .. } = &mut row {
            (*shown, *active) = (Some(icon), chosen);
        }
        row
    };
    let found = it.found.iter().enumerate().map(|(index, found)| {
        let id = format!("{FOUND}:{index}");
        row(id, &found.title, ButtonKind::Normal, found.icon, it.picked == Some(index))
    });
    let asks = it.picked.is_none() && !it.found.is_empty();
    let (ask, kind) = match &ask {
        Some(ask) => (ask.as_str(), ButtonKind::Normal),
        None => (tr("No agent is connected"), ButtonKind::Plain),
    };
    found.chain([row(ASK_ROW.into(), ask, kind, IconName::Agent, asks)]).collect()
}

/// The label of the OS's suggestion on a window.
pub fn suggestion_of(window: &UiNode) -> Option<&str> {
    match window.children().last()? {
        UiNode::Button { id, label, .. } if id == ACCEPT_SUGGESTION => Some(label),
        _ => None,
    }
}

/// What the agent wrote so far.
fn growing_answer(run: &Run) -> Option<Answer> {
    let is_growing = run.outcome == Outcome::Working && !run.reply.is_empty();
    let save = UiNode::button(SAVE, tr("Save as note"), ButtonKind::Normal);
    let text = run.reply.trim_end().into();
    is_growing.then(|| Answer {
        about: None,
        text,
        is_growing,
        failed: false,
        buttons: Vec::new(),
        save,
    })
}

/// `None` while the agent still works on it.
fn answer(run: &Run, desktop: &Desktop, view: &ViewState, about: &str) -> Option<Answer> {
    let (text, failed) = match &run.outcome {
        Outcome::Waiting | Outcome::Working => return None,
        Outcome::Failed(problem) => (problem.clone(), true),
        Outcome::Stopped if run.reply.is_empty() => (tr("Stopped.").into(), false),
        Outcome::Stopped | Outcome::Done => (run.said(), false),
    };
    let mut buttons = Vec::new();
    if build_of(run).is_some() {
        buttons.push(UiNode::button(SEE_BUILD, tr("See the app"), ButtonKind::Normal));
    } else if failed {
        buttons.push(UiNode::button(RETRY, tr("Try again"), ButtonKind::Normal));
    }
    if run.changed.is_some() && run.can_undo {
        buttons.push(UiNode::button(SHOW_CHANGES, tr("Show changes"), ButtonKind::Normal));
    }
    if run.can_undo {
        buttons.push(UiNode::button(UNDO, tr("Undo"), ButtonKind::Normal));
    }
    let on_copy = on_copy::line(run, desktop);
    // Only the person at this computer decides about a copy.
    if view.agent_box.can_search {
        buttons.extend(on_copy::buttons(run, desktop));
    }
    let has_helpers = desktop.agent.runs.iter().any(|it| it.parent.as_ref() == Some(&run.id));
    // The page with the copy has a button for them.
    if on_copy.is_none() && (has_helpers || run.steps.len() > MANY_STEPS) {
        buttons.push(UiNode::button(STEPS, tr("Steps"), ButtonKind::Normal));
    }
    if run.build.is_some() {
        buttons.push(UiNode::button(SEE_BUILD, tr("See the app"), ButtonKind::Normal));
    } else if run.can_be_app() && view.agent_box.can_search && on_copy.is_none() {
        // Not on a guest's screen: the app gets copies of the person's files.
        buttons.push(UiNode::button(MAKE_APP, tr("Make an app"), ButtonKind::Normal));
    }
    let save = UiNode::button(SAVE, tr("Save as note"), ButtonKind::Normal);
    let about = (run.conversation != about)
        .then(|| format!("{}: “{}”", place_of(run, desktop), short(&run.request)));
    let text = [Some(text.trim_end().to_string()), on_copy];
    let text = text.into_iter().flatten().collect::<Vec<_>>().join("\n\n");
    Some(Answer { about, text, is_growing: false, failed, buttons, save })
}

fn chip(id: &str, label: &str, icon: Option<IconName>) -> UiNode {
    let mut chip = UiNode::button(id, label, ButtonKind::Normal);
    if let UiNode::Button { icon: shown, tip, .. } = &mut chip {
        *shown = icon;
        *tip = tr("Leave this out").into();
    }
    chip
}

fn title_of(window: &UiNode) -> Option<String> {
    match window {
        UiNode::Window { title, .. } => Some(title.clone()),
        _ => None,
    }
}

/// The taskbar knows the icons of the windows.
fn icon_of(desktop: &Desktop, window: Option<&UiNode>) -> Option<IconName> {
    let id = format!("window:{}", window?.id()?);
    match desktop.bar.as_ref()?.find(&id)? {
        UiNode::Button { icon, .. } => *icon,
        _ => None,
    }
}

/// What a person would call a widget, such as `Save button`.
fn name_of(widget: &UiNode) -> String {
    let (name, kind) = match widget {
        UiNode::Button { label, tip, .. } => {
            (if label.is_empty() { tip } else { label }, tr("{name} button"))
        }
        UiNode::Input { placeholder, .. } => (placeholder, tr("{name} text")),
        UiNode::Checkbox { label, .. } => (label, tr("{name} checkbox")),
        UiNode::Menu { label, .. } => (label, tr("{name} menu")),
        UiNode::Icon { label, .. } => (label, tr("{name} icon")),
        _ => (&String::new(), tr("{name} part")),
    };
    let name = if name.is_empty() { widget.id().unwrap_or(DESKTOP) } else { name };
    let short: String = name.chars().take(MAX_NAME).collect();
    fill(kind, &[("name", &short)])
}
