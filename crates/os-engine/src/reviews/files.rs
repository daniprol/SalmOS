//! What the agent of a review can read: the code of the app, and what is new in it since the last review. They are
//! no files of the person and only have names like some.

use std::time::Duration;

use serde_json::{Value, json};
use similar::TextDiff;

use crate::question::visible;

/// What the agent has to read of an app, and of a skill, where it has every file.
pub const CODE: &str = "app.lua";
pub const SKILL: &str = "SKILL.md";
const CHANGES: &str = "changes.diff";
/// How much comes at once, in letters. A tool says no more than this.
const MAX_PART: usize = 18_000;
/// The rest of a longer line is left out, and the answer says so.
pub const MAX_LINE: usize = 2_000;
const AROUND: usize = 6;
const TIME_LIMIT: Duration = Duration::from_millis(300);

/// Each with its name and its lines. The first one is what the agent has to read to the end.
pub struct Files(Vec<(String, Vec<String>)>);

impl Files {
    pub fn new(name: &str, code: &str, before: Option<&str>) -> Self {
        let lines = |text: &str| text.lines().map(String::from).collect::<Vec<_>>();
        let mut files = vec![(name.to_string(), lines(code))];
        if let Some(before) = before {
            let diff = TextDiff::configure().timeout(TIME_LIMIT).diff_lines(before, code);
            let changes = diff.unified_diff().context_radius(AROUND).to_string();
            files.insert(0, (CHANGES.into(), lines(&changes)));
            files.push((format!("before/{name}"), lines(before)));
        }
        Files(files)
    }

    /// The names, and how many lines each has.
    pub fn names(&self) -> Value {
        self.0.iter().map(|(name, lines)| (name.clone(), json!(lines.len()))).collect()
    }

    fn lines(&self, path: &str) -> Result<&[String], String> {
        let path = path.trim_start_matches("./");
        let file = self.0.iter().find(|(name, _)| name == path);
        let names: Vec<&str> = self.0.iter().map(|(name, _)| name.as_str()).collect();
        file.map(|(_, lines)| lines.as_slice())
            .ok_or_else(|| format!("there is no file `{path}`, only {}", names.join(", ")))
    }

    /// Some lines of a file, and which ones they are. Without `wanted`, it begins at the first line. Each has its
    /// number, so that the agent can say where something is.
    pub fn read(
        &self,
        path: &str,
        wanted: Option<[usize; 2]>,
    ) -> Result<([usize; 2], Value), String> {
        let lines = self.lines(path)?;
        let [first, last] = wanted.unwrap_or([1, lines.len()]);
        let first = first.max(1);
        if first > lines.len() {
            return Err(format!("`{path}` has only {} lines", lines.len()));
        }
        let mut text = String::new();
        let mut end = first - 1;
        for (number, line) in (1..).zip(lines).skip(first - 1).take_while(|(it, _)| *it <= last) {
            let line = numbered(number, line);
            if !text.is_empty() && text.len() + line.len() > MAX_PART {
                break;
            }
            (text, end) = (text + &line, number);
        }
        let part = json!({ "lines": [first, end], "of": lines.len(), "content": text });
        Ok(([first, end], part))
    }

    /// Whoever has not read everything that is new can't say that nothing is odd about it.
    pub fn check_all_read(&self, read: &[(String, [usize; 2])]) -> Result<(), String> {
        let Some((name, lines)) = self.0.first() else { return Ok(()) };
        let was_read = |number: &usize| {
            read.iter().any(|(path, [first, last])| {
                path.trim_start_matches("./") == name && (*first..=*last).contains(number)
            })
        };
        match (1..=lines.len()).find(|number| !was_read(number)) {
            None => Ok(()),
            Some(missing) => Err(format!(
                "you have not read all of `{name}`: go on at line {missing} of {}, with `lines`, and then \
                 reply",
                lines.len()
            )),
        }
    }
}

fn numbered(number: usize, line: &str) -> String {
    let line = visible(line);
    let more = line.chars().count().saturating_sub(MAX_LINE);
    if more == 0 {
        return format!("{number}: {line}\n");
    }
    let start: String = line.chars().take(MAX_LINE).collect();
    format!("{number}: {start} [{more} more letters in this line, which you can't see]\n")
}
