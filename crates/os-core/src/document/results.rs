//! What cells show instead of their words: the results of formulas, and numbers in their format. They come from the
//! lines, like the colors of code, and are never stored in the document.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::Line;
use super::cells::cells_of;
use crate::error::OsError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownCell {
    pub column: usize,
    pub text: String,
    #[serde(default)]
    pub kind: ShownKind,
    /// The number with all of its digits, when the text has only some of them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub exact: String,
}

impl ShownCell {
    /// What a calculation can go on with.
    pub fn value(&self) -> &str {
        if self.exact.is_empty() { &self.text } else { &self.exact }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShownKind {
    #[default]
    Words,
    /// Also a day. It ends at the right edge of its cell.
    Number,
    /// Such as `#DIV/0!`.
    Error,
}

/// The cells of each line that show something else than their words. A row with several lines has them at its first.
pub type Results = Vec<Vec<ShownCell>>;

/// Works out the results for all lines of a table. It gives one list for each line.
pub type Calculator = Arc<dyn Fn(&[Line]) -> Result<Results, OsError> + Send + Sync>;

/// Moves the results along when the lines `new` take the place of `old`, until there are new results. So nothing on
/// the screen flickers. A cell with new words shows them.
pub fn follow(results: &mut Results, at: usize, old: &[Line], new: &[Line], separator: char) {
    let end = at + old.len();
    if end > results.len() {
        return results.clear();
    }
    let mut kept = vec![Vec::new(); new.len()];
    if old.len() == new.len() {
        for ((kept, results), (old, new)) in
            kept.iter_mut().zip(&mut results[at..end]).zip(old.iter().zip(new))
        {
            let (old, new) = (cells_of(&old.text, separator), cells_of(&new.text, separator));
            let is_same = |cell: &ShownCell| old.get(cell.column) == new.get(cell.column);
            *kept = std::mem::take(results).into_iter().filter(is_same).collect();
        }
    }
    results.splice(at..end, kept);
}

/// What one cell shows.
pub fn shown_in(results: &[ShownCell], column: usize) -> Option<&ShownCell> {
    results.iter().find(|cell| cell.column == column)
}

#[cfg(test)]
mod tests {
    use super::super::lines_of;
    use super::*;

    #[test]
    fn results_stay_with_their_rows_until_there_are_new_ones() {
        let shown = |column: usize, text: &str| ShownCell {
            column,
            text: text.into(),
            kind: ShownKind::Number,
            exact: String::new(),
        };
        let mut results = vec![vec![], vec![shown(0, "1"), shown(1, "2")], vec![shown(0, "3")]];
        follow(&mut results, 0, &[], &lines_of("new"), ',');
        assert_eq!(results.len(), 4);
        follow(&mut results, 2, &lines_of("=A,=B"), &lines_of("=A,=C"), ',');
        assert_eq!(results, [vec![], vec![], vec![shown(0, "1")], vec![shown(0, "3")]]);
        assert_eq!(shown_in(&results[2], 0).unwrap().text, "1");
        assert_eq!(shown_in(&results[2], 1), None);
    }
}
