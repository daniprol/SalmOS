//! The line that is being typed, and the earlier commands that Up brings back.

use serde::{Deserialize, Serialize};

const MAX_RECENT: usize = 50;

#[derive(Default, Serialize, Deserialize)]
pub struct Line {
    pub draft: String,
    /// The person at this computer wrote all of the draft. Anybody else can write there too, and
    /// Enter is no consent to their words, so then the OS asks.
    #[serde(default)]
    draft_is_own: bool,
    /// The person's last commands, newest first.
    #[serde(default)]
    recent: Vec<String>,
    /// How many commands Up went back.
    #[serde(skip)]
    steps: usize,
    /// The draft from before the first Up, and whose it was.
    #[serde(skip)]
    kept: (String, bool),
}

impl Line {
    /// One word of somebody else makes the line theirs, until it was empty once.
    pub fn write(&mut self, text: &str, is_person: bool) {
        let was_own = self.draft_is_own || self.draft.is_empty() || text.is_empty();
        self.draft_is_own = is_person && was_own;
        self.draft = text.into();
    }

    /// Empties the line. Returns what was on it, and whether it is the person's own.
    pub fn take(&mut self) -> (String, bool) {
        (self.steps, self.kept) = (0, Default::default());
        (std::mem::take(&mut self.draft), std::mem::take(&mut self.draft_is_own))
    }

    pub fn remember(&mut self, command: &str) {
        self.recent.retain(|earlier| earlier != command);
        self.recent.insert(0, command.into());
        self.recent.truncate(MAX_RECENT);
    }

    /// Up and Down. After the newest command, Down brings back what was on the line before.
    pub fn recall(&mut self, back: bool, is_person: bool) {
        let steps = if back { self.steps + 1 } else { self.steps.saturating_sub(1) };
        if steps == self.steps || steps > self.recent.len() {
            return;
        }
        if self.steps == 0 {
            self.kept = (std::mem::take(&mut self.draft), self.draft_is_own);
        }
        let (text, is_own) = match steps {
            0 => std::mem::take(&mut self.kept),
            steps => (self.recent[steps - 1].clone(), true),
        };
        (self.draft, self.draft_is_own) = (text, is_own && is_person);
        self.steps = steps;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_and_down_go_through_the_commands_and_keep_the_draft() {
        let mut line = Line::default();
        ["one", "two", "one"].into_iter().for_each(|command| line.remember(command));
        line.write("dra", true);
        for (back, expected) in
            [(true, "one"), (true, "two"), (true, "two"), (false, "one"), (false, "dra")]
        {
            line.recall(back, true);
            assert_eq!((line.draft.as_str(), line.draft_is_own), (expected, true));
        }
        line.recall(false, true);
        assert_eq!(line.take(), ("dra".into(), true));
        line.recall(true, true);
        line.take();
        line.recall(true, true);
        assert_eq!(line.draft, "one", "a new line starts at the newest command");
    }

    #[test]
    fn the_words_of_others_stay_theirs_until_the_line_was_empty() {
        let mut line = Line::default();
        line.remember("mine");
        line.write("rm x", false);
        line.write("rm xy", true);
        assert!(!line.draft_is_own);
        line.recall(true, true);
        assert!(line.draft_is_own);
        line.recall(false, true);
        assert!(!line.draft_is_own, "it is their draft again");
        line.write("", true);
        line.write("ls", true);
        assert_eq!(line.take(), ("ls".into(), true));
        line.recall(true, false);
        assert!(!line.draft_is_own, "somebody else chose it");
    }
}
