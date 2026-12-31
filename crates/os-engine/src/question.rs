//! The question that a person must answer before something destructive happens. It says who
//! wants what in one sentence, such as `The agent wants to run a shell command`.

mod callers;
mod desktop;
mod grants;
mod mail;
mod people;
mod read;
mod reading;
mod words;

use std::collections::{BTreeSet, VecDeque};
use std::iter;

use os_core::document::text_of;
use os_core::{Actor, Command, DiffKind, DiffLine, Message, OsError, Source, Step, UiNode, tr};

use self::grants::Until;
use self::words::Chosen;
use crate::callers::caller_of;
use crate::compare;
use crate::desktop::text;
use crate::effects::Request;
use crate::harness::agent;
use crate::runtime::Runtime;

pub use self::grants::Grant;

/// A command that waits for a person's answer.
pub struct Question {
    pub id: u64,
    pub request: Request,
    /// More texts that the same answer of the agent writes, or what else came of the same click. A yes counts
    /// for them too.
    also: Vec<Request>,
    /// What is in `also` came of the same click and waits for the answer, so it happens with a yes. Otherwise the
    /// agent writes it later.
    is_joined: bool,
    /// What was in the files when the person was asked.
    before: Vec<Option<String>>,
    /// What the person sees of the files.
    diff: Vec<DiffLine>,
    /// What the agent has read that is not from the person.
    foreign: Vec<Source>,
    /// It asks only because of `foreign`: without it, the command would be allowed.
    asks_only_for_foreign: bool,
    /// It is about a file that probably has keys or passwords.
    is_private: bool,
    /// The name of the agent outside of SalmOS that wants it, see [`crate::callers`]. Usually empty.
    outside: String,
}

impl Question {
    /// Everything that a yes counts for.
    fn requests(&self) -> impl Iterator<Item = &Request> {
        std::iter::once(&self.request).chain(&self.also)
    }

    /// How many files a yes would write. One of them can get several texts, one after the other.
    fn files_to_write(&self) -> usize {
        self.requests().filter_map(path_to_write).collect::<BTreeSet<_>>().len()
    }
}

/// What whoever asked gets to hear when the person says no.
pub fn refusal() -> OsError {
    OsError::Denied("the person said no".into())
}

impl Runtime {
    /// A person answered a question. The id proves that they saw this one, and not another that
    /// took its place just before the click.
    pub(crate) fn answer(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "arg")?;
        let index = self.questions.iter().position(|question| question.id.to_string() == id);
        let Some(question) = index.and_then(|index| self.questions.remove(index)) else {
            return Err(OsError::Invalid(format!("there is no question `{id}`")));
        };
        if message.msg_type == "os.permit" {
            self.permit(question, message)
        } else {
            self.refuse_question(question)
        }
    }

    /// The person said yes. With `always` in the payload, the yes also counts for the next time.
    fn permit(&mut self, mut question: Question, message: &Message) -> Result<(), OsError> {
        if self.is_guest_in_the_past(&question.request) {
            for request in iter::once(question.request).chain(question.also) {
                self.refuse_in_the_past(request);
            }
            return Ok(());
        }
        let always = message.payload["always"] == true;
        if always && let Command::AnswerPerson { talk, .. } = &question.request.command {
            self.always_answer(&talk.clone());
        }
        // The person may have edited a file while the question was open.
        if question.requests().map(|it| self.old_text(it)).ne(question.before.iter().cloned()) {
            let Question { request, also, foreign, asks_only_for_foreign, is_joined, .. } =
                question;
            let question = self.question(request, also, foreign, asks_only_for_foreign);
            let question = Question { is_joined, ..question };
            self.questions.push_front(question);
            return Ok(());
        }
        if always && let Some((app, site)) = self.site_to_add(&question.request) {
            self.add_site(message, &app, &site)?;
        }
        if always && let Command::LetIn { all, .. } = &mut question.request.command {
            *all = true;
        }
        // From now on, this tool of an added server counts as one that only reads.
        if always && let Some(tool) = self.claim_of(&question.request) {
            self.believe(&tool)?;
        }
        let reading = self.reading_to_ask(&question.request);
        if always
            && let Some(reading) = &reading
            && let Some(app) = &reading.app
        {
            self.let_read(message, app, reading)?;
        }
        let grants: Vec<Grant> = if let Some(reading) = &reading {
            self.grants_to_read(&question.request, reading)
        } else if always {
            question.requests().filter_map(|it| self.lasting_grant(it)).collect()
        } else {
            // The other files that the agent's answer overwrites don't change now. The agent writes
            // them next, and each one may then go through once, with exactly the text that the
            // person saw.
            let later = question.also.iter().filter(|_| !question.is_joined);
            later.filter_map(|it| self.single_grant(it)).collect()
        };
        self.grants.extend(grants);
        if message.payload["trust"] == true
            && question.can_be_trusted()
            && let Some(run) = question.request.run()
        {
            self.trust(run, &question.foreign)?;
        }
        // Now the person knows what would happen, so it is their own decision.
        question.request.actor = Actor::Human;
        question.request.code_was_patched = false;
        // But the command is still not theirs, so it has a time limit and undo.
        if let Command::RunShell { ask_first, .. } = &mut question.request.command {
            *ask_first = true;
        }
        self.execute(question.request);
        // What else came of the same click happens now, as the person's own. The writes of an agent in
        // `also` wait for it, see the grants above.
        for other in question.also {
            if question.is_joined {
                self.execute(Request { actor: Actor::Human, code_was_patched: false, ..other });
            }
        }
        if reading.is_some() {
            self.read_on();
        }
        Ok(())
    }

    /// The person said no.
    fn refuse_question(&mut self, question: Question) -> Result<(), OsError> {
        if let Command::AnswerPerson { talk, .. } = &question.request.command {
            // Whoever asked hears of the no, and the agent must not try again.
            return self.refuse_answer(&talk.clone());
        }
        for other in &question.also {
            if question.is_joined {
                self.report_failure(other, &refusal());
            }
        }
        self.refuse(question.request);
        Ok(())
    }

    /// The person said yes to all that an app reads at a service. Its other questions about that are answered too.
    fn read_on(&mut self) {
        for question in std::mem::take(&mut self.questions) {
            let is_tool = matches!(question.request.command, Command::UseService { .. });
            if is_tool && self.use_grant(&question.request) {
                self.execute(Request { code_was_patched: false, ..question.request });
            } else {
                self.questions.push_back(question);
            }
        }
    }

    /// Puts a request before the person. An answer of the agent can overwrite several files. The
    /// person sees them all at once, and is asked once.
    ///
    /// `foreign` is what the agent has read, and whether that is the only reason to ask.
    pub(crate) fn ask_person(
        &mut self,
        request: Request,
        foreign: Vec<Source>,
        asks_only_for_foreign: bool,
    ) {
        if let Some(last) = self.questions.pop_back_if(|last| is_of_same_click(last, &request)) {
            let Question { request: first, mut also, foreign, asks_only_for_foreign, .. } = last;
            also.push(request);
            // It has a new id, so an answer to the shorter list does not count for this one.
            let question = self.question(first, also, foreign, asks_only_for_foreign);
            self.questions.push_back(Question { is_joined: true, ..question });
            return;
        }
        let mut also = self.next_writes(&request, asks_only_for_foreign);
        also.extend(self.foreseen_writes(&request));
        let question = self.question(request, also, foreign, asks_only_for_foreign);
        self.questions.push_back(question);
    }

    fn question(
        &mut self,
        request: Request,
        also: Vec<Request>,
        foreign: Vec<Source>,
        asks_only_for_foreign: bool,
    ) -> Question {
        let id = self.next_id();
        let (before, diff) = (Vec::new(), Vec::new());
        let workspace = self.workspace_of(&request);
        let is_private = workspace.is_ok_and(|it| it.reach(&request.command).is_private);
        let run = request.run().and_then(|run| self.harness.run(run));
        let outside = run.filter(|run| caller_of(&run.conversation).is_some());
        let outside = outside.map(|run| run.program.clone()).unwrap_or_default();
        let mut question = Question {
            id,
            request,
            also,
            is_joined: false,
            before,
            diff,
            foreign,
            asks_only_for_foreign,
            is_private,
            outside,
        };
        let mut diff = Vec::new();
        question.before = question.requests().map(|it| self.old_text(it)).collect();
        let requests: Vec<&Request> = question.requests().collect();
        let files = question.files_to_write();
        for (index, (request, before)) in requests.iter().zip(&question.before).enumerate() {
            if let Command::EditDocument { path, steps, .. } = &request.command {
                let texts = self.texts_around(path, steps);
                diff.extend(
                    texts.map(|(old, new)| compare::compare(&old, &new)).unwrap_or_default(),
                );
            }
            let Command::WriteFile { path, content } = &request.command else { continue };
            // Of a file that is written again and again, the last text is what stays.
            if requests[index + 1..].iter().any(|it| path_to_write(it) == Some(path)) {
                continue;
            }
            if files > 1 {
                diff.push(compare::line(DiffKind::File, path.clone()));
            }
            diff.extend(compare::compare(before.as_deref().unwrap_or_default(), content));
        }
        question.diff = compare::shorten(diff);
        question
    }

    /// The files that the agent's answer overwrites right after `request`, as requests. Usually a new
    /// file needs no question, so it is not one of them.
    fn next_writes(&self, request: &Request, with_new: bool) -> Vec<Request> {
        let Command::WriteFile { path, .. } = &request.command else { return Vec::new() };
        if request.ticket.is_none() || request.actor != agent() {
            return Vec::new();
        }
        let mut paths = vec![path.clone()];
        let mut writes = Vec::new();
        for command in self.next_file_writes(request.run()) {
            let Command::WriteFile { path, content } = &command else { break };
            // A second text for the same file is a new question.
            if paths.contains(path) {
                break;
            }
            paths.push(path.clone());
            let before = self.workspace_of(request).and_then(|workspace| workspace.read(path));
            if before.as_ref().map_or(with_new, |before| before != content) {
                writes.push(Request { command, ..request.clone() });
            }
        }
        writes
    }

    /// The text that a request would replace.
    fn old_text(&self, request: &Request) -> Option<String> {
        // Somebody can go on with the other lines of the document, and the answer still counts.
        if let Command::EditDocument { path, steps, .. } = &request.command {
            let old = |Step::Lines { old, .. }: &Step| text_of(old);
            return self.texts_around(path, steps).map(|_| steps.iter().map(old).collect());
        }
        let Command::WriteFile { path, .. } = &request.command else { return None };
        self.workspace_of(request).and_then(|workspace| workspace.read(path)).ok()
    }

    /// What the person has to decide, oldest first.
    pub(crate) fn question_views(&self) -> Vec<UiNode> {
        let chosen = Chosen {
            spelling: &self.spelling,
            shortcuts: &self.shortcuts(),
            settings: &self.settings,
            display: &self.display,
            circle: &self.circle,
            skills: &self.skill_shelf,
            spaces: &self.spaces,
        };
        let view = |question: &Question| {
            let from_site = tr("Always from this website");
            let is_fetch = matches!(question.request.command, Command::Fetch { .. });
            let lasting = match self.lasting_grant(&question.request).map(|grant| grant.until) {
                _ if self.site_to_add(&question.request).is_some() => from_site,
                Some(Until::OtherCode(_)) if is_fetch => from_site,
                Some(Until::OtherCode(_)) => tr("Always for this file"),
                Some(Until::EndOfTask(_)) => tr("Allow for this request"),
                None if self.claim_of(&question.request).is_some() => tr("Always allow this tool"),
                None => "",
            };
            let reading = self.reading_to_ask(&question.request);
            let view = question.view(
                self.confines,
                &self.windows,
                &self.schedule,
                &chosen,
                &self.links,
                lasting,
            );
            match reading {
                Some(reading) => question.reading_view(view, &self.windows, &reading),
                None => view,
            }
        };
        self.questions.iter().map(view).collect()
    }

    /// The tool of an added server that a question of the agent is about, when its server says that it only reads.
    /// An app gets a yes for itself alone, in the drawer.
    fn claim_of(&self, request: &Request) -> Option<String> {
        let Command::UseService { tool, .. } = &request.command else { return None };
        let is_of_agent = request.ticket.is_some() && request.actor == agent();
        self.claim(tool).filter(|_| is_of_agent).map(|(_, tool)| tool.id.clone())
    }

    /// The person said no. An app could just ask again, and as its question covers the desktop,
    /// nothing but a yes would end that. So its window, and the window whose code is behind it,
    /// can't ask until the person uses them again. An agent's tool hears the no and goes on.
    fn refuse(&mut self, request: Request) {
        if request.ticket.is_none() {
            self.refused.extend(self.askers(&request));
            let (refused, others): (VecDeque<Question>, _) = std::mem::take(&mut self.questions)
                .into_iter()
                .partition(|question| self.is_refused(&question.request));
            self.questions = others;
            refused.iter().for_each(|other| self.report_failure(&other.request, &refusal()));
        }
        self.report_failure(&request, &refusal());
    }

    /// The windows that are responsible for a request.
    fn askers(&self, request: &Request) -> Vec<String> {
        let mut askers = vec![request.window_id.clone()];
        if let Actor::Agent(name) = request.acting_as()
            && self.app(&name).is_some()
        {
            askers.push(name);
        }
        askers
    }

    pub(crate) fn is_refused(&self, request: &Request) -> bool {
        let is_known = |asker: &String| self.refused.contains(asker);
        request.ticket.is_none() && self.askers(request).iter().any(is_known)
    }
}

fn path_to_write(request: &Request) -> Option<&String> {
    if let Command::WriteFile { path, .. } = &request.command { Some(path) } else { None }
}

fn is_delete(request: &Request) -> bool {
    matches!(request.command, Command::DeletePath { .. })
}

/// Whether an app wants one more thing because of the same click: to delete something else, or to write the same file
/// again, because it saves after each of several new entries.
fn is_of_same_click(question: &Question, request: &Request) -> bool {
    let first = &question.request;
    let step = |request: &Request| request.step.as_ref().map(|step| step.seq);
    let is_next = match path_to_write(first) {
        Some(path) => path_to_write(request) == Some(path),
        None => is_delete(first) && is_delete(request),
    };
    is_next
        && (question.is_joined || question.also.is_empty())
        && request.ticket.is_none()
        && step(request).is_some()
        && step(first) == step(request)
        && Request { command: first.command.clone(), step: first.step.clone(), ..request.clone() }
            == *first
}

/// The text with a mark for each character that nobody could see, so that nothing can hide in it. These
/// are the ones that Unicode calls "default ignorable", and some more that look like nothing.
pub fn visible(text: &str) -> String {
    let is_hidden = |it: char| {
        matches!(
            it,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
        ) || matches!(it, '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
            || matches!(it, '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}')
            || matches!(it, '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}')
            || matches!(it, '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}')
            || matches!(it, '\u{e0000}'..='\u{e0fff}')
            || it.is_control() && !matches!(it, '\n' | '\t')
    };
    let text = text.replace("\r\n", "\n");
    text.chars().map(|it| if is_hidden(it) { char::REPLACEMENT_CHARACTER } else { it }).collect()
}

pub(crate) fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|letter| letter.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}
