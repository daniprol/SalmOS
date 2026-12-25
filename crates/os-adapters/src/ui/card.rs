//! The questions of the agent. Those about a request wait in the agent box, on a card above the
//! input, and the person can go on with something else. All others cover the desktop, see
//! `layout::permission`.

use os_core::{ButtonKind, Desktop, DiffLine, IconName, Run, TextStyle, UiNode};

// The ids of the answers, on the window `desktop`.
pub const BOX_DENY: &str = "box.deny";
pub const BOX_ALLOW: &str = "box.allow";
/// A yes that counts for more than this one time.
pub const BOX_ALWAYS: &str = "box.always";
/// Stops the request that asks.
pub const BOX_STOP: &str = "box.stop_asker";

const MAX_REQUEST: usize = 60;

/// What needs an answer before anything goes on.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub sign: IconName,
    pub title: String,
    /// More about it, in sentences.
    pub sentences: Vec<(String, TextStyle)>,
    /// Such as a command, to be read letter by letter.
    pub detail: String,
    pub diff: Vec<DiffLine>,
    /// The first one is the safe answer.
    pub answers: Vec<UiNode>,
    /// Beside the title.
    pub stop: Option<UiNode>,
}

/// The question that covers the desktop.
pub fn covering(desktop: &Desktop) -> Option<&UiNode> {
    desktop.questions.iter().find(|question| run_of(question).is_empty())
}

/// The questions that wait in the agent box, oldest first.
pub fn waiting(desktop: &Desktop) -> impl Iterator<Item = &UiNode> {
    desktop.questions.iter().filter(|question| !run_of(question).is_empty())
}

/// Whether the person at this screen has to answer in the agent box. A guest can't.
pub fn is_asked(desktop: &Desktop) -> bool {
    waiting(desktop).any(|question| question.id().is_some_and(|id| !id.is_empty()))
}

/// Whether a run can't go on before the person answered, or one of its helpers.
pub fn is_waiting(run: &Run, desktop: &Desktop) -> bool {
    waiting(desktop).any(|question| {
        let asker = run_of(question);
        let parent = desktop.agent.run(asker).and_then(|asker| asker.parent.as_deref());
        asker == run.id || parent == Some(&run.id)
    })
}

/// The oldest question in the agent box.
pub fn question(desktop: &Desktop) -> Option<Card> {
    let UiNode::Permission { id, run, action, because, detail, lasting, diff, .. } =
        waiting(desktop).next()?
    else {
        return None;
    };
    let mut sentences = Vec::new();
    if !because.is_empty() {
        sentences.push((because.clone(), TextStyle::Normal));
    }
    // Beside changes it is only a remark.
    let (remark, detail) = if diff.is_empty() { ("", detail.as_str()) } else { (&**detail, "") };
    if !remark.is_empty() {
        sentences.push((remark.into(), TextStyle::Normal));
    }
    if let Some(run) = desktop.agent.run(run) {
        sentences.push((format!("For “{}”", short(&run.request)), TextStyle::Dim));
    }
    let more = waiting(desktop).count() - 1;
    if more > 0 {
        let wait = if more == 1 { "question waits" } else { "questions wait" };
        sentences.push((format!("{more} more {wait}"), TextStyle::Dim));
    }
    let mut answers = Vec::new();
    if id.is_empty() {
        let note = "The person at that computer is being asked.";
        sentences.push((note.into(), TextStyle::Dim));
    } else {
        answers.push(UiNode::button(BOX_DENY, "Deny", ButtonKind::Primary));
        answers.push(UiNode::button(BOX_ALLOW, "Allow once", ButtonKind::Normal));
        if !lasting.is_empty() {
            answers.push(UiNode::button(BOX_ALWAYS, lasting, ButtonKind::Normal));
        }
    }
    let stop = UiNode::button(BOX_STOP, "Stop", ButtonKind::Plain);
    let stop = (!id.is_empty()).then_some(stop);
    let (title, detail, diff) = (action.clone(), detail.into(), diff.clone());
    let sign = IconName::Question;
    Some(Card { sign, title, sentences, detail, diff, answers, stop })
}

/// The run that asks the oldest question, or the one that it helps.
pub fn asking_run(desktop: &Desktop) -> Option<&Run> {
    let asker = desktop.agent.run(run_of(waiting(desktop).next()?))?;
    let parent = asker.parent.as_deref().and_then(|parent| desktop.agent.run(parent));
    Some(parent.unwrap_or(asker))
}

/// The id of the [`Run`] that asks. Empty for apps.
fn run_of(question: &UiNode) -> &str {
    match question {
        UiNode::Permission { run, .. } => run,
        _ => "",
    }
}

fn short(request: &str) -> String {
    let line = request.lines().next().unwrap_or_default();
    let mut short: String = line.chars().take(MAX_REQUEST).collect();
    if short.len() < request.len() {
        short.push('…');
    }
    short
}
