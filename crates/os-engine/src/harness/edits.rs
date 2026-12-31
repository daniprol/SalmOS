//! `fs_ops edit`: an agent puts a text in the place of another one in a file. It knows only the text that it read, also of
//! a Word file, so everything else about the lines stays as it is.

use os_core::document::columns::table_around;
use os_core::document::{lines_of, text_of};
use os_core::{Command, Line, LineKind, OsError, Step};

use crate::builds::replace_once;
use crate::documents::{is_table, plain};
use crate::runtime::Runtime;

impl Runtime {
    /// The command for it. The person can have the same file open, so only the lines count that are new.
    pub(super) fn edit_of_file(
        &self,
        id: &str,
        path: String,
        old: &str,
        new: &str,
    ) -> Result<Command, String> {
        let in_words = |error: OsError| error.to_string();
        let workspace = self.workspace_of_run(Some(id)).map_err(in_words)?;
        // Whether a text is in it says something about the file, and nobody was asked.
        if workspace.reach(&Command::ReadFile { path: path.clone(), lines: None }).is_private {
            return Err(format!(
                "`{path}` is private. Read it first, and then write all of it: the person is asked both times"
            ));
        }
        let is_in_copy = self.branch_of(Some(id)).is_some();
        if self.has_format(&path) {
            let lines = if is_in_copy { None } else { self.lines_to_edit(&plain(&path)) };
            let lines = lines.ok_or_else(|| {
                format!(
                    "`{path}` is no text. Open it in its app, and change it with the messages there"
                )
            })?;
            return edit_of_lines(path, &lines, old, new);
        }
        let text = workspace.read_document(&path).map_err(in_words)?.0;
        let content = replace_once(&path, &text, old, new).map_err(in_words)?;
        match Step::between(&lines_of(&text), &lines_of(&content)) {
            Some(step) if !is_in_copy => {
                // A formula in the text names cells, which can be other ones by now.
                if is_table(&path) {
                    let checked =
                        self.check_rows(Some(id), &plain(&path), std::slice::from_ref(&step));
                    checked.map_err(in_words)?;
                }
                Ok(edit(path, step))
            }
            _ => Ok(Command::WriteFile { path, content }),
        }
    }
}

/// The same for a Word file, in the words that `fs_ops read` has for its lines.
fn edit_of_lines(path: String, lines: &[Line], old: &str, new: &str) -> Result<Command, String> {
    let words: Vec<Line> = lines.iter().map(|line| Line::from(&*line.in_words())).collect();
    let text = replace_once(&path, &text_of(&words), old, new);
    let text = text.map_err(|error| error.to_string())?;
    let step = Step::between(&words, &lines_of(&text));
    let step = step.ok_or("the new text is the same as the old one")?;
    let Step::Lines { at, old, new } = &step;
    let rows = lines[*at..at + old.len()].iter().take_while(|line| line.kind == LineKind::Row);
    if old.is_empty() || rows.count() < old.len() {
        return Ok(edit(path, step));
    }
    let cells = |line: &Line| line.text.matches('\t').count() + 1;
    // Whoever writes all rows of a table can give it other columns.
    let is_all = table_around(lines, *at) == Some(*at..*at + old.len());
    let wanted = if is_all && !new.is_empty() { cells(&new[0]) } else { cells(&old[0]) };
    match new.iter().find(|line| cells(line) != wanted) {
        Some(line) => Err(format!(
            "a row of this table has {wanted} cells, with a tab between them, and `{}` has {}. For other columns, write all rows of the table at once",
            line.text,
            cells(line)
        )),
        None => Ok(edit(path, step)),
    }
}

fn edit(path: String, step: Step) -> Command {
    edit_all(path, vec![step])
}

pub(super) fn edit_all(path: String, steps: Vec<Step>) -> Command {
    Command::EditDocument {
        path,
        steps,
        replace: None,
        table: Vec::new(),
        take_back: None,
        style: None,
        comment: None,
        seen: None,
    }
}

#[cfg(test)]
mod tests {
    use os_core::document::cells::CELL;
    use os_core::{Mark, MarkLook};

    use super::*;

    /// A bold title and a table with two columns.
    fn document() -> Vec<Line> {
        let row = |text: &str| Line {
            kind: LineKind::Row,
            ..Line::from(&*text.replace('|', &CELL.to_string()))
        };
        let marks = vec![Mark { from: 0, to: 8, look: MarkLook::Bold }];
        vec![Line { marks, ..Line::from("61 people") }, row("May|61"), row("All|61")]
    }

    fn after(old: &str, new: &str) -> Result<Vec<Line>, String> {
        let mut lines = document();
        let command = edit_of_lines("a.docx".into(), &lines, old, new)?;
        let Command::EditDocument { steps, .. } = command else { panic!("{command:?}") };
        steps[0].clone().filled_in(&lines).apply(&mut lines).unwrap();
        Ok(lines)
    }

    #[test]
    fn an_agent_changes_the_words_of_a_word_file_and_nothing_else() {
        let lines = after("61 people", "95 people").unwrap();
        assert_eq!((&*lines[0].text, &lines[0].marks), ("95 people", &document()[0].marks));
        let lines = after("All\t61", "June\t34\nAll\t95").unwrap();
        let text = text_of(&lines).replace(CELL, "|");
        assert_eq!(text, "61 people\nMay|61\nJune|34\nAll|95");
        assert!(lines[1..].iter().all(|line| line.kind == LineKind::Row));
    }

    #[test]
    fn a_row_has_as_many_cells_as_the_others() {
        let refused = after("All\t61", "June\t34\t1\nAll\t95").unwrap_err();
        assert!(refused.contains("has 2 cells") && refused.contains("has 3"), "{refused}");
        let lines = after("May\t61\nAll\t61", "May\t61\t2\nAll\t61\t2").unwrap();
        assert_eq!(text_of(&lines).replace(CELL, "|"), "61 people\nMay|61|2\nAll|61|2");
        assert!(after("May\t61\nAll\t61", "May\t61\t2\nAll\t61").is_err());
        assert!(after("61", "95").unwrap_err().contains("3 times"));
    }
}
