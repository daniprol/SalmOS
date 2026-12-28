//! What a file or a piece of code was, and what it becomes.

use serde::{Deserialize, Serialize};

/// One line of a comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: DiffKind,
    #[serde(default)]
    pub text: String,
    /// Where the line is in its file, from 1. For a removed line that is the old file, for all
    /// others the new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    /// In both, shown so that one can see where the change is.
    Same,
    Added,
    Removed,
    /// Lines without a change that are left out. The text says how many, such as `12 lines`.
    Skipped,
    /// A new file starts here. The text is its path.
    File,
}

/// How many items are the same at the start of both lists, and how many after that at their ends.
///
/// The two never overlap: the end is counted only in what is left after the start, so `start + end` is at most
/// the length of the shorter list. What is different is then `old[start..old.len() - end]`, and it became
/// `new[start..new.len() - end]`.
pub fn same_ends<T>(old: &[T], new: &[T], is_same: impl Fn(&T, &T) -> bool) -> (usize, usize) {
    let shorter = old.len().min(new.len());
    let mut start = 0;
    while start < shorter && is_same(&old[start], &new[start]) {
        start += 1;
    }
    let mut end = 0;
    while start + end < shorter && is_same(&old[old.len() - 1 - end], &new[new.len() - 1 - end]) {
        end += 1;
    }
    (start, end)
}

/// Which item of the old list an item of the new list takes the place of, after [`same_ends`]. `old_end` and
/// `new_end` are where the same items at the end begin in each list.
///
/// Those at the end belong to the ones at the end of the old list. All others to the one at the same place, when
/// the old list has a different item there. `None` for an item that the new list has more.
pub fn old_index(index: usize, old_end: usize, new_end: usize) -> Option<usize> {
    if index >= new_end {
        Some(old_end + index - new_end)
    } else if index < old_end {
        Some(index)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_ends_never_overlap() {
        let same = |a: &char, b: &char| a == b;
        let letters = |text: &str| text.chars().collect::<Vec<_>>();
        assert_eq!(same_ends(&letters("abcd"), &letters("abXd"), same), (2, 1));
        assert_eq!(same_ends(&letters("aaa"), &letters("aa"), same), (2, 0));
        assert_eq!(same_ends(&letters("abc"), &letters("abc"), same), (3, 0));
        assert_eq!(same_ends(&letters(""), &letters("ab"), same), (0, 0));
    }

    #[test]
    fn new_items_take_the_place_of_old_ones() {
        // Old `a b c`, new `a X Y c`: one the same at the end, which begins at 2 in the old list and at 3 in the new.
        let old = (0..4).map(|index| old_index(index, 2, 3)).collect::<Vec<_>>();
        assert_eq!(old, [Some(0), Some(1), None, Some(2)]);
    }
}
