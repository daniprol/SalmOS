//! The questions of the agent. Those about a request wait in the agent box, on a card above the
//! input, and the person can go on with something else. All others cover the desktop, see
//! `layout::permission`.

use os_core::{
    AnswerWords, ButtonKind, Desktop, DiffLine, IconName, Run, TextStyle, UiNode, tr, tr_with,
};

use super::at_work::place_of;
use super::view_state::DESKTOP;

// The ids of the answers, on the window `desktop`.
pub const BOX_DENY: &str = "box.deny";
pub const BOX_ALLOW: &str = "box.allow";
/// A yes that counts for more than this one time.
pub const BOX_ALWAYS: &str = "box.always";
/// A yes that also ends the questions about where the agent's knowledge is from.
pub const BOX_TRUST: &str = "box.trust";
/// Stops the request that asks.
pub const BOX_STOP: &str = "box.stop_asker";

const MAX_REQUEST: usize = 60;

/// What needs an answer before anything goes on.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub sign: IconName,
    /// The id of the conversation that it comes from.
    pub about: String,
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

/// The question that the agent box shows: one from the conversation `about`, or the oldest.
pub fn next_question<'d>(desktop: &'d Desktop, about: &str) -> Option<&'d UiNode> {
    let is_about = |question: &&UiNode| {
        request_of(question, desktop).is_some_and(|run| run.conversation == about)
    };
    waiting(desktop).find(is_about).or_else(|| waiting(desktop).next())
}

/// The card for [`next_question`].
pub fn question(desktop: &Desktop, about: &str) -> Option<Card> {
    let asked = next_question(desktop, about)?;
    let UiNode::Permission {
        id, run, action, because, detail, words, lasting, trust, diff, ..
    } = asked
    else {
        return None;
    };
    // A question with its own words says by itself what it is for.
    let from = request_of(asked, desktop).filter(|_| words.is_none());
    let from_elsewhere = from.filter(|run| run.conversation != about);
    let mut sentences = Vec::new();
    if !because.is_empty() {
        sentences.push((because.clone(), TextStyle::Normal));
    }
    // Beside changes it is only a remark.
    let (remark, detail) = if diff.is_empty() { ("", detail.as_str()) } else { (&**detail, "") };
    if !remark.is_empty() {
        sentences.push((remark.into(), TextStyle::Normal));
    }
    if let (Some(run), Some(request)) = (desktop.agent.run(run), from) {
        let request = short(&request.request);
        // A helper has a name, and the person only knows their own request.
        let mut whose = match run.name.as_str() {
            "" => tr_with("For “{request}”", &[("request", &request)]),
            name => tr_with("{name}, for “{request}”", &[("name", &name), ("request", &request)]),
        };
        if let Some(request) = from_elsewhere.filter(|it| it.conversation != DESKTOP) {
            whose += &tr_with(" in {place}", &[("place", &place_of(request, desktop))]);
        }
        sentences.push((whose, TextStyle::Dim));
    }
    let more = waiting(desktop).count() - 1;
    if more > 0 {
        let wait = match more {
            1 => tr("1 more question waits").into(),
            _ => tr_with("{count} more questions wait", &[("count", &more)]),
        };
        sentences.push((wait, TextStyle::Dim));
    }
    let mut answers = Vec::new();
    if id.is_empty() {
        let note = tr("The person at that computer is being asked.");
        sentences.push((note.into(), TextStyle::Dim));
    } else {
        let (allow, deny) = yes_and_no(words);
        answers.push(UiNode::button(BOX_DENY, deny, ButtonKind::Primary));
        answers.push(UiNode::button(BOX_ALLOW, allow, ButtonKind::Normal));
        if !lasting.is_empty() {
            answers.push(UiNode::button(BOX_ALWAYS, lasting, ButtonKind::Normal));
        }
        if !trust.is_empty() {
            answers.push(UiNode::button(BOX_TRUST, trust, ButtonKind::Normal));
        }
    }
    let stop = UiNode::button(BOX_STOP, tr("Stop"), ButtonKind::Plain);
    // Work on another computer can only be denied here.
    let stop = (!id.is_empty() && from.is_some()).then_some(stop);
    let (title, detail, diff) = (action.clone(), detail.into(), diff.clone());
    let about = from.map_or(about, |run| &run.conversation).to_string();
    let sign = IconName::Question;
    Some(Card { sign, about, title, sentences, detail, diff, answers, stop })
}

/// The request that [`next_question`] is about.
pub fn asking_run<'d>(desktop: &'d Desktop, about: &str) -> Option<&'d Run> {
    request_of(next_question(desktop, about)?, desktop)
}

/// The run that asks, or the one that it helps.
fn request_of<'d>(question: &UiNode, desktop: &'d Desktop) -> Option<&'d Run> {
    let asker = desktop.agent.run(run_of(question))?;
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

/// The words of the two answers that every question has.
pub fn yes_and_no(own: &Option<Box<AnswerWords>>) -> (&str, &str) {
    let usual = (tr("Allow once"), tr("Deny"));
    own.as_ref().map_or(usual, |own| (&own.allow, &own.deny))
}

/// The first line of a request, or its beginning.
pub fn short(request: &str) -> String {
    let line = request.lines().next().unwrap_or_default();
    let mut short: String = line.chars().take(MAX_REQUEST).collect();
    if short.len() < request.len() {
        short.push('…');
    }
    short
}
