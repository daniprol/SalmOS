//! Takes a command for `sh` apart, as far as that is possible without running it. Everything that could
//! mean something else than it says, such as a variable or a substitution, makes the answer `None`.

/// Whether the last program worked, as a number.
const LAST_CODE: &str = "$?";

/// A command as `sh` would see it.
#[derive(Debug, Default, PartialEq)]
pub struct Line {
    /// The folder of a `cd` at the start. Empty without one. When the line is vague, a part of it may
    /// run in the workspace itself.
    pub folder: String,
    /// The words of each program, in order, without quotes.
    pub programs: Vec<Vec<String>>,
    /// It has a redirect, a pattern such as `*`, or more than one line. The words don't show which
    /// files that means.
    pub is_vague: bool,
}

impl Line {
    pub fn parse(command: &str) -> Option<Line> {
        let mut line = Line { programs: vec![Vec::new()], ..Line::default() };
        let mut word: Option<String> = None;
        let (command, has_texts) = without_texts(command)?;
        line.is_vague = has_texts;
        // Any other blank belongs to a name.
        let command = command.trim_matches([' ', '\t', '\n']);
        let mut separators = Vec::new();
        let mut rest = command;
        while let Some(letter) = rest.chars().next() {
            let mut used = letter.len_utf8();
            match letter {
                ' ' | '\t' => line.end_word(&mut word),
                '\'' | '"' => {
                    let end = rest[1..].find(letter)?;
                    let mut text = rest[1..=end].to_string();
                    if letter == '"' && text.contains(LAST_CODE) {
                        text = text.replace(LAST_CODE, "0");
                        line.is_vague = true;
                    }
                    let is_plain = letter == '\'' || is_plain(&text);
                    if !is_plain || text.contains(char::is_control) {
                        return None;
                    }
                    word.get_or_insert_default().push_str(&text);
                    used = end + 2;
                }
                '|' | ';' | '&' => {
                    line.end_word(&mut word);
                    used = if rest.starts_with("&&") || rest.starts_with("||") { 2 } else { 1 };
                    // One `&` starts something in the background.
                    if letter == '&' && used == 1 {
                        return None;
                    }
                    separators.push(&rest[..used]);
                    line.programs.push(Vec::new());
                }
                '\n' => {
                    line.end_word(&mut word);
                    line.is_vague = true;
                    if line.programs.last().is_some_and(|program| !program.is_empty()) {
                        separators.push(";");
                        line.programs.push(Vec::new());
                    }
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
                '$' if rest.starts_with(LAST_CODE) => {
                    word.get_or_insert_default().push('0');
                    line.is_vague = true;
                    used = LAST_CODE.len();
                }
                // Such as `HEAD~1`. At the start of a word it is the folder of somebody.
                '~' | '^' if word.as_ref().is_some_and(|it| it.ends_with(is_letter)) => {
                    word.get_or_insert_default().push(letter);
                    line.is_vague = true;
                }
                // Some shells split the other letters.
                _ if letter.is_ascii_alphanumeric() || "_-./:,+=@%".contains(letter) => {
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
            separators.pop();
        }
        if let [first, _, ..] = &line.programs[..]
            && let [program, folder] = &first[..]
            && program == "cd"
            && !folder.starts_with('-')
        {
            line.folder = folder.clone();
            // If it fails, or runs beside the rest, the rest is not in this folder.
            line.is_vague |=
                separators[0] != "&&" || separators.iter().any(|it| [";", "||"].contains(it));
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

fn is_letter(letter: char) -> bool {
    letter.is_ascii_alphanumeric()
}

/// Whether the shell takes a text in double quotes as it is.
fn is_plain(text: &str) -> bool {
    let mut next = text.chars().skip(1);
    !text.contains(['$', '`', '!'])
        && text.chars().all(|letter| {
            let next = next.next();
            letter != '\\' || next.is_some_and(|next| !"\\\n".contains(next))
        })
}

/// Takes out the texts that `<<'END'` passes to a program, and says whether there were any.
fn without_texts(command: &str) -> Option<(String, bool)> {
    let mut lines = command.split('\n');
    let mut kept = Vec::new();
    let mut has_texts = false;
    while let Some(line) = lines.next() {
        let Some((before, after)) = line.split_once("<<") else {
            kept.push(line.to_string());
            continue;
        };
        let after = after.trim_start_matches('-').trim_start();
        let is_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
        let quote = after.chars().next().filter(|letter| ['\'', '"'].contains(letter));
        let after = after.trim_start_matches(['\'', '"']);
        let name = after.split(|letter| !is_name(letter)).next()?;
        let rest = after[name.len()..].trim_start_matches(['\'', '"']);
        let text: Vec<&str> = lines.by_ref().take_while(|line| line.trim() != name).collect();
        // Without quotes around the name, the shell looks for variables and commands in the text.
        if name.is_empty() || quote.is_none() && text.iter().any(|line| line.contains(['$', '`'])) {
            return None;
        }
        has_texts = true;
        kept.push(format!("{before} {rest}"));
    }
    Some((kept.join("\n"), has_texts))
}

/// How long a redirect at the start of `rest` is that only puts messages together or away.
fn quiet(rest: &str) -> Option<usize> {
    let known = ["2>&1", "2>/dev/null", "2> /dev/null", ">/dev/null", "> /dev/null"];
    let known = known.into_iter().find(|known| rest.starts_with(known))?;
    let next = rest[known.len()..].chars().next();
    next.is_none_or(|next| " |;&\n".contains(next)).then_some(known.len())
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
    #[test]
    fn a_text_for_a_program_is_left_out() {
        let line = Line::parse("cat > a.md <<'END'\nrm $(x) `y`\nEND\ncat a.md\n").unwrap();
        assert_eq!(line.programs, [vec!["cat", "a.md"], vec!["cat", "a.md"]]);
        assert!(line.is_vague);
        assert!(Line::parse("cat <<END\nhi\nEND").is_some());
        assert_eq!(Line::parse("cat <<END\n$(rm a)\nEND"), None);
    }

    #[test]
    fn a_folder_counts_only_when_the_rest_needs_it() {
        for (command, is_vague) in [
            ("cd a && ls | cat && ls", false),
            ("cd a; ls", true),
            ("cd a | ls", true),
            ("cd a || ls", true),
            ("cd a && ls; ls", true),
            ("cd a\nls", true),
        ] {
            let line = Line::parse(command).unwrap();
            assert_eq!((line.folder.as_str(), line.is_vague), ("a", is_vague), "{command}");
        }
    }

    #[test]
    fn blanks_that_the_shell_does_not_know_belong_to_a_name() {
        for command in ["cat a\u{a0}", "cat a\r", "\u{a0}ls", "cat ni\u{f1}o"] {
            assert_eq!(Line::parse(command), None, "{command:?}");
        }
        assert_eq!(Line::parse("cat 'ni\u{f1}o'").unwrap().programs[0][1], "ni\u{f1}o");
        assert_eq!(Line::parse(r#"grep "a\|b" c"#).unwrap().programs[0][1], r"a\|b");
        for command in [r#"cat "a\""#, r#"cat "a\$b""#, r#"cat "a\\b""#] {
            assert_eq!(Line::parse(command), None, "{command}");
        }
    }
}
