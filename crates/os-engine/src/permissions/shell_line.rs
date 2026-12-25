//! Takes a shell command apart, as far as that is possible without running it. Everything that could
//! mean something else than it says, such as a variable or a substitution, makes the answer `None`.

/// A command as `sh` would see it.
#[derive(Debug, Default, PartialEq)]
pub struct Line {
    /// The folder of a `cd` at the start. Empty without one.
    pub folder: String,
    /// The words of each program, in order, without quotes.
    pub programs: Vec<Vec<String>>,
    /// It has a redirect or a pattern such as `*`. The words don't show which files that means.
    pub is_vague: bool,
}

impl Line {
    pub fn parse(command: &str) -> Option<Line> {
        let mut line = Line { programs: vec![Vec::new()], ..Line::default() };
        let mut word: Option<String> = None;
        let command = command.trim();
        let mut rest = command;
        while let Some(letter) = rest.chars().next() {
            let mut used = letter.len_utf8();
            match letter {
                ' ' | '\t' => line.end_word(&mut word),
                '\'' | '"' => {
                    let end = rest[1..].find(letter)?;
                    let text = &rest[1..=end];
                    let is_plain = letter == '\'' || !text.contains(['$', '`', '\\', '!']);
                    if !is_plain || text.contains(char::is_control) {
                        return None;
                    }
                    word.get_or_insert_default().push_str(text);
                    used = end + 2;
                }
                '|' | ';' | '&' => {
                    line.end_word(&mut word);
                    used = if rest.starts_with("&&") || rest.starts_with("||") { 2 } else { 1 };
                    // One `&` starts something in the background.
                    if letter == '&' && used == 1 {
                        return None;
                    }
                    line.programs.push(Vec::new());
                }
                '2' | '>' if word.is_none() && quiet(rest).is_some() => used = quiet(rest)?,
                '>' | '<' => {
                    line.end_word(&mut word);
                    line.is_vague = true;
                }
                '*' | '?' | '[' | ']' => {
                    word.get_or_insert_default().push(letter);
                    line.is_vague = true;
                }
                _ if letter.is_alphanumeric() || "_-./:,+=@%".contains(letter) => {
                    word.get_or_insert_default().push(letter);
                }
                _ => return None,
            }
            rest = &rest[used..];
        }
        line.end_word(&mut word);
        // A `;` may be at the end.
        if line.programs.len() > 1 && command.ends_with(';') {
            line.programs.pop();
        }
        if let [first, _, ..] = &line.programs[..]
            && let [program, folder] = &first[..]
            && program == "cd"
            && !folder.starts_with('-')
        {
            line.folder = folder.clone();
            line.programs.remove(0);
        }
        (!line.programs.iter().any(Vec::is_empty)).then_some(line)
    }

    fn end_word(&mut self, word: &mut Option<String>) {
        if let (Some(word), Some(program)) = (word.take(), self.programs.last_mut()) {
            program.push(word);
        }
    }

    /// A path of this command, from the workspace.
    pub fn path(&self, word: &str) -> String {
        if self.folder.is_empty() || word.starts_with('/') {
            return word.into();
        }
        format!("{}/{word}", self.folder)
    }
}

/// How long a redirect at the start of `rest` is that only puts messages together or away.
fn quiet(rest: &str) -> Option<usize> {
    let known = ["2>&1", "2>/dev/null", "2> /dev/null", ">/dev/null", "> /dev/null"];
    let known = known.into_iter().find(|known| rest.starts_with(known))?;
    let next = rest[known.len()..].chars().next();
    next.is_none_or(|next| " |;&".contains(next)).then_some(known.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_command_has_its_words() {
        let line = Line::parse("cd app && grep -n 'a b' \"x y.txt\" 2>&1 | head -5;").unwrap();
        assert_eq!(line.folder, "app");
        assert_eq!(line.programs, [vec!["grep", "-n", "a b", "x y.txt"], vec!["head", "-5"]]);
        assert!(!line.is_vague);
        assert_eq!(line.path("x"), "app/x");
        assert_eq!(line.path("/etc"), "/etc");
        // One word can have several parts, and an empty one is a word too.
        assert_eq!(Line::parse("echo a'b'\"c\" ''").unwrap().programs, [vec!["echo", "abc", ""]]);
    }

    #[test]
    fn patterns_and_redirects_are_vague() {
        for command in ["cat *.txt", "echo a > b", "sort < a", "ls [ab]", "ls 2>/dev/nullx"] {
            assert!(Line::parse(command).unwrap().is_vague, "{command}");
        }
    }

    #[test]
    fn what_could_mean_something_else_is_not_read() {
        for command in [
            "",
            ";",
            "ls &",
            "ls & rm a",
            "ls\nrm a",
            "echo $HOME",
            "echo `id`",
            "echo $(id)",
            "echo \"$(id)\"",
            "echo \"`id`\"",
            "echo 'a",
            "cat ~/.ssh/id_rsa",
            "cat a\\ b",
            "(ls)",
            "{ ls; }",
            "ls || | cat",
            "! ls",
            "ls # a",
            "cat <<< a | (b)",
            "echo 'a\nb'",
            "a;;b",
        ] {
            assert_eq!(Line::parse(command), None, "{command}");
        }
    }
}
