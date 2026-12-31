//! What the agent box says: the last answer, the work that goes on, what the next request is
//! about, and the input. `layout::agent_box` decides where all of it goes.
//!
//! Only the OS makes this box. It is not in the desktop's tree, because every person has their own.

use os_core::ui::Stage;
use os_core::{ButtonKind, Desktop, IconName, Ideas, IdeasState, Run, UiNode, tr, tr_with};

use super::at_work::{work_line, working};
use super::card::{Card, covering, question, short};
use super::mode::{mode, mode_button, mode_rows, warning};
use super::on_copy;
use super::talk::{Said, talk};
use super::view_state::{DESKTOP, IdeasHere, ViewState};
use super::with_other::can_ask;
pub use answer::{Answer, MAKE_A_SKILL};
use answer::{answer, growing_answer};
pub use chips::chip;
use chips::{chips, title_of};
pub use going_on::offers_to_go_on;
// The ids of the buttons, such as `ASK`, are in `ids.rs`.
pub use ids::*;

mod answer;
mod chips;
mod going_on;
mod ids;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoxContent {
    pub answer: Option<Answer>,
    /// The conversation about the window, oldest first. Instead of an answer.
    pub talk: Vec<Said>,
    /// There is a conversation, so the box can grow.
    pub can_grow: bool,
    /// What the search found, and below it the row that asks the agent, or the ideas. Instead of an answer.
    pub rows: Vec<UiNode>,
    /// Instead of ideas: that the model still looks for some, or why there are none. `true` for a failure.
    pub no_ideas: Option<(String, bool)>,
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
}

/// The window that a request would be about now. `None` for the whole desktop.
pub fn asked_about<'d>(desktop: &'d Desktop, view: &ViewState) -> Option<&'d UiNode> {
    let front = desktop.focused.as_deref().filter(|_| !view.agent_box.about_desktop)?;
    desktop.windows.iter().find(|window| window.id() == Some(front))
}

/// The id of that window, or `desktop`.
pub fn about_window<'d>(desktop: &'d Desktop, view: &ViewState) -> &'d str {
    asked_about(desktop, view).and_then(UiNode::id).unwrap_or(DESKTOP)
}

/// The ideas that the person asked for on this screen, as long as the box is about the same window.
pub fn ideas_here<'a>(
    desktop: &'a Desktop,
    view: &'a ViewState,
) -> Option<(&'a Ideas, &'a IdeasHere)> {
    let here = view.agent_box.ideas.as_ref()?;
    let ideas = desktop.agent.ideas.as_ref()?;
    (ideas.window_id == about_window(desktop, view)).then_some((ideas, here))
}

/// The id of the conversation that the next request belongs to. In the window in which the person
/// tries an app, it is that of the agent who makes the app, and in the window of a work the one about that work.
pub fn conversation_id<'d>(desktop: &'d Desktop, view: &ViewState) -> &'d str {
    let window = about_window(desktop, view);
    let mut runs = desktop.agent.runs.iter();
    let build = runs.find(|run| trial_of(run, desktop) == Some(window));
    if let Some(run) = build {
        return &run.conversation;
    }
    let mut known = desktop.agent.conversations.iter();
    known.find(|it| it.window == window).map_or(window, |it| &it.id)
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
    // The steps below are in this order on purpose: each one can end the box, or take away what the
    // ones before it put in.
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
    if !can_ask(desktop, view) {
        return without_agent(content, view);
    }
    if let Some(run) = making(desktop, view) {
        let BoxContent { work, see_work, card, .. } = content;
        return BoxContent { work, see_work, card, ..ask_for_app(run) };
    }
    if !view.agent_box.found.is_empty() {
        content.answer = None;
        let draft = view.agent_box.draft.trim();
        content.rows = found_rows(view, Some(tr_with("Ask “{question}”", &[("question", &draft)])));
    }
    content.enter = match view.agent_box.draft.trim() {
        "" => "",
        _ => picked_does(view).unwrap_or(tr("Ask")),
    };
    let window = asked_about(desktop, view);
    let title = window.and_then(title_of);
    content.chips = chips(desktop, view, window, title.as_deref(), about);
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
    content.hint = hint(desktop, view, title.as_deref(), about);
    if offers_to_go_on(desktop, view) {
        (content.rows, content.enter) = (vec![going_on::row()], tr("Go on"));
    }
    if let Some((ideas, here)) = ideas_here(desktop, view) {
        show_ideas(&mut content, ideas, here);
    }
    content
}

/// The ideas in the place of an answer or of what the search found.
fn show_ideas(content: &mut BoxContent, ideas: &Ideas, here: &IdeasHere) {
    (content.answer, content.enter) = (None, "");
    content.rows.clear();
    content.hint = if ideas.for_selection {
        tr("For the selected text. Or ask something else").into()
    } else {
        tr("Or ask something else").into()
    };
    let found = match &ideas.state {
        IdeasState::Found(found) if !found.is_empty() => found,
        IdeasState::Found(_) => {
            content.no_ideas = Some((tr("Nothing to suggest here").into(), false));
            return;
        }
        IdeasState::Looking => {
            content.no_ideas = Some((tr("Looking for ideas…").into(), false));
            return;
        }
        IdeasState::Failed(why) => {
            content.no_ideas = Some((why.clone(), true));
            return;
        }
    };
    let rows = found.iter().enumerate().map(|(index, idea)| {
        let mut row = UiNode::button(&numbered(IDEA, index), &idea.label, ButtonKind::Normal);
        if let UiNode::Button { icon, active, tip, .. } = &mut row {
            (*icon, *active) = (Some(IconName::Agent), index == here.picked);
            // The row has only the beginning of it.
            *tip = idea.request.clone();
        }
        row
    });
    content.rows = rows.collect();
    let asks_agent = found.get(here.picked).is_some_and(|idea| !idea.request.is_empty());
    content.enter = if asks_agent { tr("Ask") } else { tr("Do it") };
}

/// Without an agent, the person can still look for apps, windows and files. A guest's screen cannot
/// search, and says how to connect an agent instead.
fn without_agent(mut content: BoxContent, view: &ViewState) -> BoxContent {
    content.answer = None;
    if view.agent_box.can_search {
        content.rows = found_rows(view, None);
        content.enter = picked_does(view).unwrap_or_default();
        content.hint = tr("Open an app, a window or a file").into();
    } else {
        let setup = UiNode::button(SETUP, tr("How to connect one"), ButtonKind::Normal);
        content.notice = Some((tr("No agent is connected.").into(), Some(setup)));
    }
    content
}

/// What the input says before the person writes.
fn hint(desktop: &Desktop, view: &ViewState, title: Option<&str>, about: &str) -> String {
    if on_copy::goes_on(desktop, view, about) {
        return tr("Ask for a change on the copy").into();
    }
    match title {
        Some(title) => tr_with("Ask about {title}, or change it", &[("title", &title)]),
        None => tr("Ask anything, or say what to make").into(),
    }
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
        let id = numbered(FOUND, index);
        row(id, &found.title, ButtonKind::Normal, found.icon, it.picked == Some(index))
    });
    let asks = it.picked.is_none() && !it.found.is_empty();
    let (ask, kind) = match &ask {
        Some(ask) => (ask.as_str(), ButtonKind::Normal),
        None => (tr("No agent is connected"), ButtonKind::Plain),
    };
    found.chain([row(ASK_ROW.into(), ask, kind, IconName::Agent, asks)]).collect()
}
