//! Cuts a command line where it leaves the shell: `| ?` hands the output to the agent, and `| :` to a
//! piece of Lua. Everything else, also `| grep`, is for the shell.

use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    Shell(String),
    Lua(String),
    /// What the person wants to know, or wants done.
    Agent(String),
}

/// The stages in their order. The agent is always the last one: what is after `?` is a sentence, and
/// its answer never runs by itself.
pub fn stages(line: &str) -> VecDeque<Stage> {
    let mut stages = VecDeque::new();
    let mut rest = line.trim();
    let mut kind = match rest.chars().next() {
        Some('?') => Some('?'),
        // `: > file` is an old way to empty a file.
        Some(':') if !rest[1..].trim_start().starts_with('>') => Some(':'),
        _ => None,
    };
    loop {
        let code = if kind.is_some() { &rest[1..] } else { rest };
        if kind == Some('?') {
            stages.push_back(Stage::Agent(code.trim().into()));
            return stages;
        }
        let is_lua = kind == Some(':');
        let cut = next_cut(code, is_lua);
        let own = code[..cut.map_or(code.len(), |(pipe, _)| pipe)].trim().to_string();
        stages.push_back(if is_lua { Stage::Lua(own) } else { Stage::Shell(own) });
        let Some((_, next)) = cut else { return stages };
        rest = &code[next..];
        kind = rest.chars().next();
    }
}

/// The places of the next `|` that is followed by `?` or `:`, and of that sign. Neither counts
/// inside of quotes.
fn next_cut(code: &str, is_lua: bool) -> Option<(usize, usize)> {
    let mut quote = None;
    let mut before = ' ';
    let mut letters = code.char_indices();
    while let Some((at, letter)) = letters.next() {
        match (quote, letter) {
            // A shell takes everything between single quotes as it is.
            (Some('\''), '\\') if !is_lua => {}
            (_, '\\') => drop(letters.next()),
            (Some(open), _) => {
                if letter == open {
                    quote = None;
                }
            }
            (None, '\'' | '"') => quote = Some(letter),
            (None, '|') if before != '|' => {
                let after = &code[at + 1..];
                let sign = after.trim_start_matches([' ', '\t']);
                let has_more = sign.len() > 1 && !sign[1..].trim().is_empty();
                if sign.starts_with('?') || (sign.starts_with(':') && has_more) {
                    return Some((at, code.len() - sign.len()));
                }
            }
            _ => {}
        }
        before = letter;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_leaves_the_shell_only_at_these_two_signs() {
        let shell = |code: &str| Stage::Shell(code.into());
        let lua = |code: &str| Stage::Lua(code.into());
        let agent = |text: &str| Stage::Agent(text.into());
        for (line, expected) in [
            ("ls | grep a | wc -l", vec![shell("ls | grep a | wc -l")]),
            ("git diff | ? what's risky | : here", vec![
                shell("git diff"),
                agent("what's risky | : here"),
            ]),
            ("cat a.json |:ui.table()", vec![shell("cat a.json"), lua("ui.table()")]),
            (":os.windows() | ? close the rest", vec![
                lua("os.windows()"),
                agent("close the rest"),
            ]),
            ("ls | : #lines() | : it", vec![shell("ls"), lua("#lines()"), lua("it")]),
            ("? why", vec![agent("why")]),
            ("ls | ?", vec![shell("ls"), agent("")]),
            ("echo 'a | ? b' \"| : c\"", vec![shell("echo 'a | ? b' \"| : c\"")]),
            (r"echo '\' | ? b", vec![shell(r"echo '\'"), agent("b")]),
            (r":('\'| : x') | ? b", vec![lua(r"('\'| : x')"), agent("b")]),
            (r"echo \' | ? b", vec![shell(r"echo \'"), agent("b")]),
            // What these mean in a shell stays.
            ("make || : ignore", vec![shell("make || : ignore")]),
            ("make | :", vec![shell("make | :")]),
            (": > empty.txt", vec![shell(": > empty.txt")]),
        ] {
            assert_eq!(stages(line), expected, "{line}");
        }
    }
}
