//! The person shows the server which account on GitHub is theirs: they get a code, and type it at GitHub.

use os_core::{GitHubSignIn, GitHubState, GitHubStep, Message, OsError};

use super::limited;
use super::post::{MAX_NAME, PeopleNews, or_crash};
use crate::desktop::text;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

impl Runtime {
    /// `os.github`
    pub(super) fn use_github(&mut self, message: &Message) -> Result<(), OsError> {
        let step = match text(message, "step")? {
            "begin" => GitHubStep::Begin,
            "look" => GitHubStep::Look,
            "forget" => GitHubStep::Forget,
            // The code on the server ends by itself.
            "cancel" => {
                (self.circle.sign_in, self.post.github_ms) = (GitHubSignIn::None, None);
                return Ok(());
            }
            other => return Err(OsError::Invalid(format!("there is no step `{other}`"))),
        };
        self.way_to_server()?;
        if step == GitHubStep::Begin {
            self.circle.sign_in = GitHubSignIn::Asking;
        }
        self.ask_github(step);
        Ok(())
    }

    /// Part of every tick: whether the person has typed the code.
    pub(super) fn look_at_github(&mut self) {
        if self.post.github_ms.is_some_and(|due| due <= (self.clock)()) {
            self.ask_github(GitHubStep::Look);
        }
    }

    /// The person may have signed in at another computer, or may do more by now.
    pub(crate) fn look_at_account(&mut self) {
        if self.circle.github.is_some() && self.circle.sign_in == GitHubSignIn::None {
            self.ask_github(GitHubStep::Look);
        }
    }

    fn ask_github(&mut self, step: GitHubStep) {
        self.post.github_ms = None;
        let Some(ask) = self.online.as_ref().map(|online| online.github.clone()) else { return };
        self.jobs.spawn(
            move || ask(step),
            move |result| JobResult::People(PeopleNews::GitHub { step, result: or_crash(result) }),
        );
    }

    pub(super) fn github_answered(
        &mut self,
        step: GitHubStep,
        result: Result<GitHubState, OsError>,
    ) {
        self.version += 1;
        let is_open = self.circle.sign_in != GitHubSignIn::None;
        let (login, can_check) = match result {
            Ok(GitHubState::Waits { code, address, pause_ms }) => {
                // Not after the person cancelled it.
                if is_open {
                    if step == GitHubStep::Begin {
                        // So they only have to paste it.
                        self.to_copy = Some(code.clone());
                    }
                    self.circle.sign_in = GitHubSignIn::Code { code, address };
                    self.post.github_ms = Some((self.clock)() + pause_ms);
                }
                return;
            }
            Ok(GitHubState::Known { login, can_check }) => {
                (Some(limited(&login, MAX_NAME)), can_check)
            }
            Ok(GitHubState::Nobody) => (None, false),
            Err(error) => {
                // A look by the way is nothing that the person waits for.
                if is_open || step == GitHubStep::Forget {
                    self.circle.sign_in = GitHubSignIn::Failed(error.to_string());
                }
                return;
            }
        };
        self.circle.sign_in = GitHubSignIn::None;
        if self.circle.github != login || self.circle.can_check != can_check {
            (self.circle.github, self.circle.can_check) = (login, can_check);
            self.save_people();
        }
    }
}
