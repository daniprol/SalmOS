//! What a screen reader says although the keyboard is somewhere else: an answer of the agent, a question,
//! a notice, a new line in a conversation, what a command wrote, an error in the window in front, where rows go.

use std::collections::HashSet;

use os_core::ui::{ChatLine, LineStyle};
use os_core::{Desktop, Run, TextStyle, UiNode, tr, tr_with};

use super::names::joined;
use super::widget::said;
use crate::ui::agent_box::{conversation_id, ideas_here};
use crate::ui::card::question;
use crate::ui::events::find::front_window;
use crate::ui::view_state::ViewState;

/// Of a conversation in which many write at once, only the last lines are said.
const MOST_LINES: usize = 3;
/// The last lines that a command wrote. The others can be read in the terminal.
const MOST_OUTPUT: usize = 12;
/// So many are enough to find out which ones are new.
const TO_COMPARE: usize = 20;
/// The rest of a longer answer can be read in the box.
const MOST_LETTERS: usize = 600;

/// What was there at the last look, and what is new since then.
#[derive(Debug, Default)]
pub struct Heard {
    words: Option<String>,
    is_urgent: bool,
    turn: u64,
    before: Option<Seen>,
}

/// All that can be news.
#[derive(Debug, Clone, Default, PartialEq)]
struct Seen {
    finished: HashSet<String>,
    question: Option<String>,
    notices: HashSet<(String, u64)>,
    /// The last lines in the conversation of the window in front.
    chat: Option<(String, Vec<ChatLine>)>,
    /// The same for what a command wrote in its terminal.
    output: Option<(String, Vec<String>)>,
    errors: Option<(String, HashSet<String>)>,
    /// The highlighted row of the agent box. The keyboard stays in the input meanwhile.
    picked: Option<String>,
    /// What happens with the things under the mouse when the person lets go of them.
    held: Option<String>,
    pasted: Option<(u64, String)>,
}

impl Heard {
    pub fn words(&self) -> Option<&str> {
        self.words.as_deref()
    }

    pub fn is_urgent(&self) -> bool {
        self.is_urgent
    }

    /// Another number is something new to say.
    pub fn turn(&self) -> u64 {
        self.turn
    }

    /// Compares with the last look. What is there at the first one is no news.
    pub fn listen(&mut self, desktop: &Desktop, view: &ViewState) {
        let now = look(desktop, view);
        let Some(before) = self.before.replace(now) else { return };
        let Some(now) = &self.before else { return };
        if *now == before {
            return;
        }
        let mut news = Vec::new();
        let asks = now.question.clone().filter(|_| now.question != before.question);
        let is_urgent = asks.is_some();
        news.extend(asks);
        let is_answer = |run: &&Run| is_over(run) && !before.finished.contains(&run.id);
        news.extend(desktop.agent.runs.iter().filter(is_answer).map(answer));
        for notice in &desktop.notices {
            if !before.notices.contains(&(notice.window.clone(), notice.at_ms)) {
                news.push(joined([Some(&*notice.app), Some(&notice.title), Some(&notice.text)]));
            }
        }
        let window = front_window(desktop);
        if let Some((_, lines)) = window.and_then(chat_of) {
            let new = after(lines, &before.chat, &now.chat).iter().filter(|line| !line.own);
            news.extend(last(new, MOST_LINES).map(said));
        }
        if let Some((_, lines)) = window.and_then(output_of) {
            let new = after(&lines, &before.output, &now.output);
            news.extend(last(new.iter(), MOST_OUTPUT).cloned());
        }
        if let (Some((window, errors)), Some((old, known))) = (&now.errors, &before.errors)
            && window == old
        {
            let mut errors: Vec<_> = errors.difference(known).cloned().collect();
            errors.sort_unstable();
            news.extend(errors);
        }
        news.extend(now.picked.clone().filter(|_| now.picked != before.picked));
        news.extend(now.held.clone().filter(|_| now.held != before.held));
        let pasted = now.pasted.as_ref().filter(|_| now.pasted != before.pasted);
        news.extend(pasted.map(|(_, words)| words.clone()));
        if !news.is_empty() {
            self.words = Some(news.join(". "));
            self.is_urgent = is_urgent;
            self.turn += 1;
        }
    }
}

fn look(desktop: &Desktop, view: &ViewState) -> Seen {
    let window = front_window(desktop);
    let id = window.and_then(UiNode::id).unwrap_or_default().to_string();
    let runs = desktop.agent.runs.iter().filter(is_over);
    let chat =
        window.and_then(chat_of).map(|(widget, lines)| (format!("{id} {widget}"), end_of(lines)));
    let output = window.and_then(output_of);
    let output = output.map(|(widget, lines)| (format!("{id} {widget}"), end_of(&lines)));
    let mut errors = HashSet::new();
    window.into_iter().for_each(|window| collect_errors(window, &mut errors));
    Seen {
        finished: runs.map(|run| run.id.clone()).collect(),
        question: card_words(desktop, view),
        notices: desktop.notices.iter().map(|it| (it.window.clone(), it.at_ms)).collect(),
        chat,
        output,
        errors: window.map(|_| (id, errors)),
        picked: picked(desktop, view),
        held: view.held.as_ref().map(|held| joined(held.words.iter().map(|it| Some(&**it)))),
        pasted: view.pasted.clone(),
    }
}

fn is_over(run: &&Run) -> bool {
    !run.outcome.is_open() && run.parent.is_none() && !run.is_round()
}

fn answer(run: &Run) -> String {
    let words = match &run.outcome {
        os_core::Outcome::Failed(why) => joined([Some(tr("stage|failed")), Some(why)]),
        os_core::Outcome::Stopped => tr("stage|stopped").into(),
        _ if run.reply.trim().is_empty() => tr("stage|done").into(),
        _ => run.reply.trim().to_string(),
    };
    let start: String = words.chars().take(MOST_LETTERS).collect();
    let is_cut = start.len() < words.len();
    let start = if is_cut { format!("{start}…") } else { start };
    tr_with("The agent says: {words}", &[("words", &start)])
}

/// The question in the agent box. It never takes the keyboard, so nobody would notice it.
fn card_words(desktop: &Desktop, view: &ViewState) -> Option<String> {
    if !view.agent_box.open {
        return None;
    }
    let card = question(desktop, conversation_id(desktop, view))?;
    let sentences = card.sentences.iter().map(|(text, _)| Some(&**text));
    let words = joined([Some(&*card.title)].into_iter().chain(sentences));
    let words = joined([Some(&*words), Some(&card.detail)]);
    Some(tr_with("The agent asks: {words}", &[("words", &words)]))
}

fn picked(desktop: &Desktop, view: &ViewState) -> Option<String> {
    let it = Some(&view.agent_box).filter(|it| it.open)?;
    if let Some((ideas, here)) = ideas_here(desktop, view) {
        let os_core::IdeasState::Found(found) = &ideas.state else { return None };
        return found.get(here.picked).map(|idea| idea.label.clone());
    }
    it.found.get(it.picked?).map(|found| found.title.clone())
}

fn chat_of(node: &UiNode) -> Option<(&str, &[ChatLine])> {
    match node {
        UiNode::ChatLog { id, lines, .. } => Some((id, lines)),
        _ => node.children().into_iter().find_map(chat_of),
    }
}

/// What commands wrote in the terminal, without what the person entered. A program that has the whole terminal for
/// itself writes everywhere in it, so nothing is known about what is new.
fn output_of(node: &UiNode) -> Option<(&str, Vec<String>)> {
    match node {
        UiNode::Terminal { id, lines, cursor: None, .. } => {
            let lines = lines.iter().filter(|line| line.style != LineStyle::Command);
            let words = lines.map(|line| line.text.trim_end().to_string());
            Some((id, words.filter(|line| !line.is_empty()).collect()))
        }
        _ => node.children().into_iter().find_map(output_of),
    }
}

fn end_of<T: Clone>(lines: &[T]) -> Vec<T> {
    lines[lines.len().saturating_sub(TO_COMPARE)..].to_vec()
}

/// The lines that came since the last look at the same place. The oldest ones go away when there are many, so the
/// end of them is compared.
fn after<'l, T: PartialEq>(
    lines: &'l [T],
    before: &Option<(String, Vec<T>)>,
    now: &Option<(String, Vec<T>)>,
) -> &'l [T] {
    let (Some((place, _)), Some((old, known))) = (now, before) else { return &[] };
    let ends = || (0..=lines.len()).rev().find(|end| lines[..*end].ends_with(known));
    // Without any before, it was only loading.
    let end = if place == old && !known.is_empty() { ends() } else { None };
    end.map_or(&[], |end| &lines[end..])
}

fn last<'l, T: 'l>(
    lines: impl DoubleEndedIterator<Item = &'l T>,
    most: usize,
) -> impl Iterator<Item = &'l T> {
    let mut last: Vec<&T> = lines.rev().take(most).collect();
    last.reverse();
    last.into_iter()
}

fn collect_errors(node: &UiNode, into: &mut HashSet<String>) {
    match node {
        UiNode::Text { content, style: TextStyle::Error, .. } if !content.trim().is_empty() => {
            into.insert(content.trim().into());
        }
        _ => node.children().into_iter().for_each(|child| collect_errors(child, into)),
    }
}
