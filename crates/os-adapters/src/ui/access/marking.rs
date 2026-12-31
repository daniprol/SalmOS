//! What an agent did, said at the place where it did it. A colored edge around a cell is a word here.

use accesskit::{Node, Point, Rect, Role};
use os_core::{AgentMark, MarkKind, tr};

use super::names::joined;
use super::writer::Writer;
use crate::ui::layout::MarkBox;

/// More than that at one place, such as in a long letter, is too much to listen to.
const MOST: usize = 5;

/// What only holds others. Those inside have the words.
const HOLDERS: [Role; 12] = [
    Role::Dialog,
    Role::Grid,
    Role::Group,
    Role::List,
    Role::ListBox,
    Role::RadioGroup,
    Role::Row,
    Role::TabList,
    Role::TabPanel,
    Role::TextRun,
    Role::Tree,
    Role::Window,
];

impl Writer<'_> {
    /// The marks of a window go to its nodes, which are all from this one on.
    pub fn say_marks(&mut self, window: &str, from: usize) {
        let marks: Vec<&MarkBox> =
            self.layout.marks.iter().filter(|mark| mark.window == window).collect();
        if marks.is_empty() {
            return;
        }
        for (_, node) in &mut self.nodes[from..] {
            if HOLDERS.contains(&node.role()) {
                continue;
            }
            let mut said: Vec<String> = Vec::new();
            // Those with a doubt are the last ones, because they are on top.
            for mark in marks.iter().rev().filter(|mark| is_at(mark, node)) {
                let words = words_of(mark.mark);
                if said.len() < MOST && !said.contains(&words) {
                    said.push(words);
                }
            }
            if !said.is_empty() {
                let said = said.join(", ");
                node.set_description(joined([Some(&*said), node.description()]));
            }
        }
    }
}

/// The middle of one is in the other: a mark can be around several rows, or on a few letters of a text.
fn is_at(mark: &MarkBox, node: &Node) -> bool {
    let Some(place) = node.bounds() else { return false };
    mark.areas.iter().any(|area| {
        let area = super::bounds(*area);
        place.contains(middle(area)) || area.contains(middle(place))
    })
}

fn middle(rect: Rect) -> Point {
    Point::new((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
}

fn words_of(mark: &AgentMark) -> String {
    let old = |old: &str| match old.trim() {
        "" => tr("It was empty").to_string(),
        old => format!("{} {old}", tr("Before:")),
    };
    let what = match &mark.kind {
        MarkKind::New => tr("entry|new").to_string(),
        MarkKind::Note { words } => words.clone(),
        MarkKind::Changed { old: words } | MarkKind::Gone { old: words } => old(words),
    };
    joined([mark.doubt.as_deref(), Some(&*what)])
}
