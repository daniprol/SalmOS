//! The conversation in the agent box: what the person asked, what the agent did, and what it said.

use os_core::ui::{Exchange, Outcome};

#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    ByPerson(String),
    /// Something that the agent did, such as `Changed Notes`.
    Did(String),
    ByAgent(String),
    /// Why the agent could not do it.
    Problem(String),
}

/// Oldest first. What the agent does just now is not in it: the box has a line of its own for that.
pub fn talk<'d>(exchanges: impl Iterator<Item = &'d Exchange>) -> Vec<Said> {
    let mut said = Vec::new();
    for exchange in exchanges {
        said.push(Said::ByPerson(exchange.request.clone()));
        let goes_on = usize::from(exchange.outcome.is_open());
        let finished = exchange.steps.len().saturating_sub(goes_on);
        said.extend(exchange.steps[..finished].iter().cloned().map(Said::Did));
        let reply = exchange.reply.trim_end();
        if !reply.is_empty() {
            said.push(Said::ByAgent(reply.into()));
        }
        match &exchange.outcome {
            Outcome::Failed(problem) => said.push(Said::Problem(problem.clone())),
            Outcome::Stopped => said.push(Said::Did("Stopped".into())),
            Outcome::Done if exchange.steps.is_empty() && reply.is_empty() => {
                said.push(Said::Did("Done".into()));
            }
            Outcome::Done | Outcome::Waiting | Outcome::Working => {}
        }
    }
    said
}
