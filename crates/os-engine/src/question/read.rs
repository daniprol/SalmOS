//! What the agent has read that is not from the person, in the words of a question: why it asks first, and the answer
//! that ends these questions.

use os_core::package::{Address, PackageSource};
use os_core::{Source, tr, tr_with};

use super::Question;
use crate::skills::SkillShelf;

/// How many of these things are in a question by name.
const MAX_NAMED: usize = 12;

impl Question {
    /// Only an agent has a conversation to trust something in, and the person has to see all of it.
    pub(super) fn can_be_trusted(&self) -> bool {
        self.asks_only_for_foreign
            // SalmOS doesn't know what else an agent outside has read, so nobody could see all of it.
            && self.outside.is_empty()
            && self.request.run().is_some()
            && (1..=MAX_NAMED).contains(&self.foreign.len())
    }

    pub(super) fn because_of_foreign(&self, skills: &SkillShelf) -> String {
        if !self.outside.is_empty() {
            return tr("It runs outside of SalmOS, so it always asks first.").into();
        }
        if let [source] = self.foreign.as_slice()
            && let Some(skill) = skill_of(source, skills)
        {
            let skill = [("skill", &skill as &dyn std::fmt::Display)];
            return if self.asks_only_for_foreign {
                tr_with("It uses the skill {skill}, so it asks first.", &skill)
            } else {
                tr_with("It uses the skill {skill}.", &skill)
            };
        }
        let read = self.what_was_read(skills);
        match self.foreign.is_empty() {
            true => String::new(),
            false if self.asks_only_for_foreign => {
                tr_with("It has read {read}, so it asks first.", &[("read", &read)])
            }
            false => tr_with("It has read {read}.", &[("read", &read)]),
        }
    }

    /// The answer that trusts all of it for this conversation. Empty when there is none.
    pub(super) fn trust_words(&self, skills: &SkillShelf) -> String {
        match self.foreign.as_slice() {
            _ if !self.can_be_trusted() => String::new(),
            [source] if skill_of(source, skills).is_some() => {
                tr("Allow, and trust this skill here").into()
            }
            [source] => tr_with("Allow, and trust {source} here", &[("source", &source)]),
            _ => tr("Allow, and trust all of these here").into(),
        }
    }

    /// `a.example, b.example and notes.md`.
    fn what_was_read(&self, skills: &SkillShelf) -> String {
        let name = |source: &Source| match skill_of(source, skills) {
            Some(skill) => tr_with("the skill {skill}", &[("skill", &skill)]),
            None => source.to_string(),
        };
        let mut names: Vec<String> = self.foreign.iter().map(name).collect();
        names.dedup();
        if names.len() > MAX_NAMED {
            let more = names.len() - 1;
            names.truncate(1);
            names.push(tr_with("{more} other things that are not from you", &[("more", &more)]));
        }
        let last = names.pop().unwrap_or_default();
        if names.is_empty() {
            last
        } else {
            tr_with("{names} and {last}", &[("names", &names.join(", ")), ("last", &last)])
        }
    }
}

/// Such as `Meeting notes by ana`, when these are the words of a skill from a repository. Nothing in it is what the
/// skill says about itself: the title comes from its id, which has only letters, digits and hyphens, and the owner is
/// the one of the repository. Trust in a skill from a link would cover the whole website, so that one keeps its address.
fn skill_of(source: &Source, skills: &SkillShelf) -> Option<String> {
    let Source::Page { site } = source else { return None };
    let place = site.strip_prefix("github.com/")?;
    let skill = skills.skills().find(|skill| match &skill.source {
        Some(PackageSource::Repo { repo, .. }) => {
            Address::read(repo).is_some_and(|address| address.place() == place)
        }
        _ => false,
    })?;
    let owner = place.split('/').next()?;
    Some(tr_with("{name} by {owner}", &[("name", &skill.title), ("owner", &owner)]))
}
