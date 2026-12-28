//! "Review with my agent": the person's own agent reads the code of an app or a skill that somebody else made, before or after
//! the person gets it, and says what it found.
//!
//! - It starts only when the person wants it, with the model and the key that they chose.
//! - The agent has nothing but the files in [`files`]. No other tool works, and the app doesn't run. So whatever the
//!   code tells it, the worst that can come of it is a wrong [`Review`], and that one gives the app no right.
//! - It has to read all that is new before it can answer, see [`answer`].
//! - The next version is reviewed from what changed. The agent can still read all of it.
//!
//! Its run is a conversation of its own, as when it answers somebody else's agent.

mod answer;
mod files;
#[cfg(test)]
mod tests;

use os_core::{
    May, Message, OsError, Outcome, Package, PackageKind, PackageSource, Review, ReviewState,
    Source, ToolCall, tr, tr_with,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::desktop::text;
use crate::drawer::{limited, part, read};
use crate::harness::AgentPrompt;
use crate::lua::pin::unpin;
use crate::question::visible;
use crate::runtime::Runtime;
use crate::skills::all_texts;
use crate::wasm::packages::program_in;
use crate::wasm::programs::{is_program, name_of};
use files::Files;

/// Before the id of the review, in the name of its conversation and of its window, which is none.
const CONVERSATION: &str = "review:";
/// Where the store keeps them.
const REVIEWS: &str = "reviews";
/// Those of an older version show what is new in the next one. More than two of an app are of no use.
const MAX_OF_ONE_APP: usize = 2;
const MAX_KEPT: usize = 40;
/// How often the model is asked for one review.
const MAX_TURNS: usize = 24;
/// The longest code in bytes. It costs about 100,000 tokens to read.
const MAX_CODE: usize = 400_000;

/// The review that a conversation is about.
pub(crate) fn review_of(conversation: &str) -> Option<&str> {
    conversation.strip_prefix(CONVERSATION)
}

/// Which code it is, and what it wants to do. Empty for a compiled app, which nobody can read.
pub(crate) fn code_id(code: &str, may: &May) -> String {
    if code.is_empty() || is_program(code) {
        return String::new();
    }
    name_of(format!("{}\n{}", may.words().join(", "), unpin(read(code).1)).as_bytes())
}

/// All that an agent could read in a skill, and which text it is.
pub(crate) fn skill_code(package: &Package) -> (String, String) {
    let text = all_texts(&package.files);
    let id = name_of(text.as_bytes());
    (text, id)
}

/// Every review on this computer, oldest first.
#[derive(Default)]
pub(crate) struct Reviews(Vec<Kept>);

/// A review, with what it is about.
#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    review: Review,
    /// The code without what the drawer writes at its top.
    code: String,
    /// It is a skill, and `code` has all of its files.
    #[serde(default)]
    is_skill: bool,
    /// What the app wants to do, as the words of a [`May`].
    may: Vec<String>,
    /// What its author says about it, and about this version.
    about: String,
    news: String,
    /// Which lines of which file the agent has read.
    #[serde(skip)]
    read: Vec<(String, [usize; 2])>,
}

impl Reviews {
    pub fn infos(&self) -> Vec<Review> {
        self.0.iter().map(|it| it.review.clone()).collect()
    }

    fn get(&self, id: &str) -> Option<&Kept> {
        self.0.iter().find(|it| it.review.id == id)
    }

    /// The latest finished review of another version of the same app.
    fn before(&self, new: &Review) -> Option<&Kept> {
        let is_before = |it: &&Kept| {
            let is_same_app = it.review.source.as_ref().zip(new.source.as_ref());
            it.review.is_done()
                && it.review.code != new.code
                && is_same_app.is_some_and(|(old, new)| old.is_same_app(new))
        };
        self.0.iter().rfind(is_before)
    }

    /// What the agent of a review can read.
    fn files(&self, id: &str) -> Result<Files, OsError> {
        let kept = self.get(id).ok_or_else(gone)?;
        // The person can have started it before another one ended.
        let before = self.before(&kept.review).filter(|it| it.review.version == kept.review.since);
        let name = if kept.is_skill { files::SKILL } else { files::CODE };
        Ok(Files::new(name, &kept.code, before.map(|it| it.code.as_str())))
    }

    /// Makes room. The latest stay.
    fn forget_old(&mut self) {
        let mut kept: Vec<Kept> = Vec::new();
        for it in std::mem::take(&mut self.0).into_iter().rev() {
            let is_same = |other: &&Kept| match (&it.review.source, &other.review.source) {
                (Some(one), Some(other)) => one.is_same_app(other),
                _ => false,
            };
            let is_open = it.review.is_working();
            let count = kept.iter().filter(is_same).count();
            if is_open || count < MAX_OF_ONE_APP && kept.len() < MAX_KEPT {
                kept.push(it);
            }
        }
        kept.reverse();
        self.0 = kept;
    }
}

fn gone() -> OsError {
    OsError::Invalid("this review is gone".into())
}

impl Runtime {
    pub(crate) fn load_reviews(&mut self) -> Result<(), OsError> {
        let known = self.store.value(REVIEWS)?;
        let mut kept: Vec<Kept> =
            known.and_then(|it| serde_json::from_value(it).ok()).unwrap_or_default();
        for it in kept.iter_mut().filter(|it| it.review.is_working()) {
            // Its run ended with the last session.
            let problem = tr("SalmOS was closed before it was done").into();
            it.review.state = ReviewState::Failed { problem };
        }
        self.reviews = Reviews(kept);
        Ok(())
    }

    fn save_reviews(&mut self) {
        self.reviews.forget_old();
        self.version += 1;
        let kept = self.store.set_value(REVIEWS, &json!(self.reviews.0));
        self.show_problem(kept);
    }

    /// `os.review_app`: the agent reads a saved app, or one that the person only looks at.
    pub(crate) fn review_app(&mut self, message: &Message) -> Result<(), OsError> {
        let (mut kept, foreign) = if message.payload.get("package").is_some() {
            self.package_to_review(part(message, "package")?, part(message, "source")?)?
        } else {
            self.app_to_review(text(message, "app")?)?
        };
        if kept.review.code.is_empty() {
            return Err(OsError::Invalid(tr("nobody can read a compiled program").into()));
        }
        if kept.code.len() > MAX_CODE {
            return Err(OsError::Invalid(tr("its code is too long for a review").into()));
        }
        let is_same = |it: &Kept| it.review.code == kept.review.code;
        if self.reviews.0.iter().any(|it| is_same(it) && it.review.is_working()) {
            return Ok(());
        }
        self.reviews.0.retain(|it| !is_same(it));
        let before = self.reviews.before(&kept.review);
        kept.review.since = before.map(|it| it.review.version.clone()).unwrap_or_default();
        kept.review.id = format!("{}-{}", self.last_seq(), self.next_id());
        let id = kept.review.id.clone();
        let name = visible(&kept.review.name);
        let prompt = if kept.is_skill {
            tr_with("Review the skill {name}", &[("name", &name)])
        } else {
            tr_with("Review the app {name}", &[("name", &name)])
        };
        self.reviews.0.push(kept);
        let prompt = AgentPrompt {
            window_id: format!("{CONVERSATION}{id}"),
            prompt,
            by_person: true,
            foreign,
            max_turns: Some(MAX_TURNS),
            ..AgentPrompt::default()
        };
        let run = self.ask_agent(prompt, false)?;
        // Without an agent it is over already.
        if let Some(ReviewState::Working { run: known }) = self.review_state(&id) {
            *known = run;
        }
        self.save_reviews();
        Ok(())
    }

    fn package_to_review(
        &self,
        package: Package,
        source: PackageSource,
    ) -> Result<(Kept, Vec<Source>), OsError> {
        if package.kind == PackageKind::Skill {
            let foreign = self.marks_of_package(&source);
            let (code, id) = skill_code(&package);
            let Package { name, version, about, news, .. } = package;
            let review = self.new_review(name, version, Some(source), id);
            let may = Vec::new();
            let kept = Kept { review, code, is_skill: true, may, about, news, read: Vec::new() };
            return Ok((kept, foreign));
        }
        let code = match program_in(&package) {
            Some(_) => String::new(),
            None => self.code_in(&package)?,
        };
        let code = unpin(read(&code).1).to_string();
        let may = if code.is_empty() {
            May::default()
        } else {
            limited(&package, self.check_app(&package.name, &code)?.1)
        };
        let foreign = self.marks_of_package(&source);
        let Package { name, version, about, news, .. } = package;
        let review = self.new_review(name, version, Some(source), code_id(&code, &may));
        Ok((
            Kept { review, code, is_skill: false, may: may.words(), about, news, read: Vec::new() },
            foreign,
        ))
    }

    fn app_to_review(&self, id: &str) -> Result<(Kept, Vec<Source>), OsError> {
        let app = self.drawer.apps().find(|app| app.info.id == id);
        let app = app.ok_or_else(|| OsError::UnknownApp(id.into()))?;
        let code = self.drawer.code(id).map(unpin).unwrap_or_default().to_string();
        let installed = app.installed.as_ref();
        let version = installed.map(|it| it.version.clone()).unwrap_or_default();
        let source = installed.map(|it| it.source.clone());
        let review = self.new_review(app.info.title.clone(), version, source, app.code.clone());
        let about = installed.map(|it| it.about.clone()).unwrap_or_default();
        let (may, news) = (app.asks.words(), String::new());
        let kept = Kept { review, code, is_skill: false, may, about, news, read: Vec::new() };
        Ok((kept, self.marks.of_app(id)))
    }

    fn new_review(
        &self,
        name: String,
        version: String,
        source: Option<PackageSource>,
        code: String,
    ) -> Review {
        Review {
            id: String::new(),
            name,
            version,
            source,
            code,
            at_ms: (self.clock)(),
            by: self.brain_name().unwrap_or_default(),
            since: String::new(),
            state: ReviewState::Working { run: String::new() },
        }
    }

    fn review_state(&mut self, id: &str) -> Option<&mut ReviewState> {
        let kept = self.reviews.0.iter_mut().find(|it| it.review.id == id)?;
        Some(&mut kept.review.state)
    }

    /// For the person, who sees the run in the agent box.
    pub(crate) fn title_of_review(&self, id: &str) -> String {
        self.reviews.get(id).map(|it| visible(&it.review.name)).unwrap_or_default()
    }

    /// What the agent sees at first: what the author says, what the app wants to do, and which files there are.
    pub(crate) fn look_at_review(&self, id: &str) -> Result<Value, OsError> {
        let kept = self.reviews.get(id).ok_or_else(gone)?;
        let what = if kept.is_skill { "skill" } else { "app" };
        let mut state = json!({
            what: kept.review.name,
            "version": kept.review.version,
            "from": kept.review.source.as_ref().map(ToString::to_string),
            "author_says": { "about": kept.about, "new_in_this_version": kept.news },
            "wants": kept.may,
            "files": self.reviews.files(id)?.names(),
        });
        let before = self.reviews.before(&kept.review).filter(|_| !kept.review.since.is_empty());
        if let Some(before) = before {
            state["your_review_of_the_version_before"] = json!({
                "version": before.review.version,
                "wanted": before.may,
                "found": before.review.state,
            });
        }
        Ok(state)
    }

    /// Runs a tool call of the agent that reviews. There is no other tool than these two.
    pub(crate) fn run_review_tool(&mut self, id: &str, call: &ToolCall) -> Result<Value, String> {
        use os_core::agent::FsOp;
        let files = self.reviews.files(id).map_err(|error| error.to_string())?;
        let kept = self.reviews.0.iter_mut().find(|it| it.review.id == id);
        let kept = kept.ok_or_else(|| gone().to_string())?;
        match call {
            ToolCall::FsOps { op: FsOp::List, .. } => Ok(files.names()),
            ToolCall::FsOps { op: FsOp::Read, path, lines, .. } => {
                let (shown, part) = files.read(path, *lines)?;
                kept.read.push((path.clone(), shown));
                Ok(part)
            }
            ToolCall::Reply { text } => {
                files.check_all_read(&kept.read)?;
                kept.review.state = answer::read(text, &kept.code)?;
                kept.review.at_ms = (self.clock)();
                Ok(json!("the person can read it"))
            }
            _ => Err("you do a review now, and can only read its files with `fs_ops`, `list` \
                      and `read`, and end with `reply`"
                .into()),
        }
    }

    /// The run is over, with an answer or without.
    pub(crate) fn review_ended(&mut self, id: &str, outcome: &Outcome) {
        if let Some(state) = self.review_state(id)
            && matches!(state, ReviewState::Working { .. })
        {
            let problem = match outcome {
                Outcome::Failed(problem) => problem.clone(),
                _ => tr("your agent gave no answer").into(),
            };
            *state = ReviewState::Failed { problem };
        }
        if *outcome == Outcome::Stopped {
            self.reviews.0.retain(|it| it.review.id != id || it.review.is_done());
        }
        self.save_reviews();
        // The app drawer has it from now on. Its steps were about somebody else's words.
        self.forget_conversation(&format!("{CONVERSATION}{id}"));
    }
}
