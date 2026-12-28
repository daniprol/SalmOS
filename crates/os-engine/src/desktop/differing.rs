//! What is different between two views of the same window, the way a person would say it: this button is new, that
//! heading changed. What only moved because something else came is no difference.
//!
//! Both views become a list of what can be seen, in reading order. The two lists are laid beside each other so that
//! as much as possible fits, like the lines of two texts. Rows and columns are only arrangement, so they are not in
//! the lists.

use std::mem::discriminant;

use os_core::{OutlinedPart, UiNode};

#[derive(Debug, Default, PartialEq)]
pub(super) struct Difference {
    /// What is new or changed, in reading order. A container in which all is new is one part.
    pub parts: Vec<OutlinedPart>,
    pub new: usize,
    pub changed: usize,
    pub removed: usize,
}

/// Something that can be seen, and the way to it.
struct Seen<'a> {
    node: &'a UiNode,
    path: Vec<usize>,
}

/// How much two widgets have to be alike to be the same one at another place.
const SAME: usize = 5;

pub(super) fn difference(before: &UiNode, after: &UiNode) -> Difference {
    let (mut old, mut new) = (Vec::new(), Vec::new());
    see(before, &mut Vec::new(), &mut old);
    see(after, &mut Vec::new(), &mut new);
    let mut twins = beside_each_other(&old, &new);
    let mut left: Vec<usize> = (0..old.len()).filter(|i| !twins.contains(&Some(*i))).collect();
    // What moved to another place is not new.
    for (twin, seen) in twins.iter_mut().zip(&new).filter(|(twin, _)| twin.is_none()) {
        *twin = left.iter().copied().find(|i| likeness(old[*i].node, seen.node) >= SAME);
        left.retain(|i| Some(*i) != *twin);
    }

    let mut found = Difference { removed: count_removed(&left), ..Difference::default() };
    for (j, seen) in new.iter().enumerate() {
        match twins[j].map(|i| old[i].node) {
            Some(twin) if looks_same(twin, seen.node) => {}
            Some(twin) => match new_columns(twin, seen.node) {
                columns if columns.is_empty() => {
                    found.changed += 1;
                    found.parts.push(OutlinedPart { path: seen.path.clone(), column: None });
                }
                columns => {
                    found.new += columns.len();
                    let part = |column| OutlinedPart { path: seen.path.clone(), column };
                    found.parts.extend(columns.into_iter().map(|column| part(Some(column))));
                }
            },
            None => {
                let path = largest_new(j, &new, &twins);
                if !found.parts.iter().any(|part| part.path == path) {
                    found.new += 1;
                    found.parts.push(OutlinedPart { path, column: None });
                }
            }
        }
    }
    found
}

/// Puts what can be seen in `node` into `seen`.
fn see<'a>(node: &'a UiNode, path: &mut Vec<usize>, seen: &mut Vec<Seen<'a>>) {
    let children = node.children();
    let is_empty = matches!(node, UiNode::Text { content, .. } if content.is_empty());
    let is_seen = matches!(node, UiNode::Group { .. }) || children.is_empty() && !is_empty;
    if is_seen {
        seen.push(Seen { node, path: path.clone() });
    }
    for (index, child) in children.into_iter().enumerate() {
        path.push(index);
        see(child, path, seen);
        path.pop();
    }
}

/// For each thing in `new` its twin in `old`, so that the twins are in the same order and as much alike as possible.
fn beside_each_other(old: &[Seen], new: &[Seen]) -> Vec<Option<usize>> {
    // How well the rest of both lists fits, from each place on.
    let mut best = vec![vec![0; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            let like = likeness(old[i].node, new[j].node);
            let both = if like > 0 { like + best[i + 1][j + 1] } else { 0 };
            best[i][j] = both.max(best[i + 1][j]).max(best[i][j + 1]);
        }
    }
    let mut twins = vec![None; new.len()];
    let (mut i, mut j) = (0, 0);
    while i < old.len() && j < new.len() {
        let like = likeness(old[i].node, new[j].node);
        if like > 0 && best[i][j] == like + best[i + 1][j + 1] {
            twins[j] = Some(i);
            (i, j) = (i + 1, j + 1);
        } else if best[i][j] == best[i + 1][j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    twins
}

/// Zero when one can't have become the other.
fn likeness(old: &UiNode, new: &UiNode) -> usize {
    if discriminant(old) != discriminant(new) {
        return 0;
    }
    match (old, new) {
        (UiNode::Group { .. }, _) => {
            if looks_same(old, new) {
                3
            } else {
                1
            }
        }
        _ if old == new => 6,
        _ if old.id().is_some() || new.id().is_some() => {
            if old.id() == new.id() {
                SAME
            } else {
                0
            }
        }
        (UiNode::Text { content: a, style: b, .. }, UiNode::Text { content: x, style: y, .. }) => {
            let is_same = !first_word(a).is_empty() && first_word(a) == first_word(x);
            if b == y && is_same { 3 } else { 0 }
        }
        _ => 1,
    }
}

/// `Notes` of `Notes: 3`.
fn first_word(text: &str) -> &str {
    text.split(|letter: char| !letter.is_alphabetic()).next().unwrap_or_default()
}

fn looks_same(old: &UiNode, new: &UiNode) -> bool {
    match (old, new) {
        // What is inside is in the list too.
        (UiNode::Group { label: a, .. }, UiNode::Group { label: b, .. }) => a == b,
        _ => old == new,
    }
}

fn new_columns(old: &UiNode, new: &UiNode) -> Vec<usize> {
    match (old, new) {
        (UiNode::Table { headers: old, .. }, UiNode::Table { headers: new, .. }) => {
            (0..new.len()).filter(|column| !old.contains(&new[*column])).collect()
        }
        _ => Vec::new(),
    }
}

/// The way to the largest container around `new[j]` that has nothing old in it, or to `new[j]` itself.
fn largest_new(j: usize, new: &[Seen], twins: &[Option<usize>]) -> Vec<usize> {
    let path = &new[j].path;
    let is_new = |length: &usize| {
        let inside = new.iter().zip(twins).filter(|(it, _)| it.path.starts_with(&path[..*length]));
        inside.into_iter().all(|(_, twin)| twin.is_none())
    };
    let length = (0..path.len()).find(is_new).unwrap_or(path.len());
    path[..length].to_vec()
}

/// Things that were beside each other count as one.
fn count_removed(left: &[usize]) -> usize {
    left.iter().enumerate().filter(|(at, i)| *at == 0 || left[at - 1] + 1 != **i).count()
}

#[cfg(test)]
#[path = "differing_tests.rs"]
mod tests;
