//! The text of a letter with the widgets of SalmOS: every theme and every text size fits, nothing of it
//! runs, and nothing is loaded.

use os_core::mail::{LetterPart, LetterWords};
use os_core::{TextStyle, UiNode, tr, tr_with};

use crate::apps::widgets::{spaced, text};

/// So many paragraphs of a very long letter show at first.
const MAX_PARTS: usize = 300;

/// What the person wants to see of a letter.
#[derive(Clone, Copy)]
pub struct Shown {
    pub letter: i64,
    pub has_quotes: bool,
    pub is_whole: bool,
}

pub fn view_parts(parts: &[LetterPart], shown: Shown) -> Vec<UiNode> {
    let max = if shown.is_whole { usize::MAX } else { MAX_PARTS };
    let mut links = 0;
    let mut nodes: Vec<UiNode> = Vec::new();
    for part in parts.iter().take(max) {
        nodes.push(view_part(part, shown, &mut links));
    }
    if parts.is_empty() {
        nodes.push(text(tr("There is no text in it."), TextStyle::Dim));
    }
    if parts.len() > max {
        let more = tr_with("Show {count} more paragraphs", &[("count", &(parts.len() - max))]);
        nodes.push(link(format!("whole:{}", shown.letter), more, TextStyle::Normal));
    }
    nodes
}

/// `links` counts the links on the way, so that each has the same number as in [`links_of`].
fn view_part(part: &LetterPart, shown: Shown, links: &mut usize) -> UiNode {
    match part {
        LetterPart::Heading { words } => view_words(None, words, true, shown, links),
        LetterPart::Paragraph { words } => view_words(None, words, false, shown, links),
        LetterPart::Item { depth, mark, words } => {
            let start = format!("{}{mark}", "    ".repeat((*depth).min(6)));
            view_words(Some(start), words, false, shown, links)
        }
        LetterPart::Code { text: code } => text(code.clone(), TextStyle::Mono),
        LetterPart::Line => UiNode::Separator,
        LetterPart::Quote { parts } if shown.has_quotes => {
            let parts = parts.iter().map(|part| view_part(part, shown, links)).collect();
            UiNode::Group { label: String::new(), children: vec![spaced(8, parts)] }
        }
        LetterPart::Quote { parts } => {
            *links += links_of(parts).len();
            let id = format!("quotes:{}", shown.letter);
            link(id, tr("Show what the older letter said").into(), TextStyle::Dim)
        }
    }
}

/// A paragraph, which can have several lines. Words without links are one text, because that is faster.
fn view_words(
    start: Option<String>,
    words: &[LetterWords],
    is_heading: bool,
    shown: Shown,
    links: &mut usize,
) -> UiNode {
    let style = |it: &LetterWords| match is_heading || it.strong {
        true => TextStyle::Strong,
        false => TextStyle::Normal,
    };
    let is_plain = words.iter().all(|it| it.link.is_none() && style(it) == style(&words[0]));
    if is_plain && start.is_none() {
        let all: String = words.iter().map(|it| it.text.as_str()).collect();
        return text(all, words.first().map_or(TextStyle::Normal, style));
    }
    let mut lines: Vec<Vec<UiNode>> = vec![Vec::new()];
    lines[0].extend(start.map(|start| text(start, TextStyle::Normal)));
    for it in words {
        let number = *links;
        *links += usize::from(it.link.is_some());
        for (at, piece) in it.text.split('\n').enumerate() {
            if at > 0 {
                lines.push(Vec::new());
            }
            let Some(line) = lines.last_mut().filter(|_| !piece.trim().is_empty()) else {
                continue;
            };
            line.push(match it.link {
                Some(_) => link(format!("link:{}.{number}", shown.letter), piece.into(), style(it)),
                None => text(piece, style(it)),
            });
        }
    }
    let flow = |children| UiNode::Flow { children };
    match lines.len() {
        1 => flow(lines.remove(0)),
        _ => spaced(2, lines.into_iter().map(flow).collect()),
    }
}

/// All links of a letter with their texts, in the order in which they stand there.
pub fn links_of(parts: &[LetterPart]) -> Vec<(&str, &str)> {
    let mut links = Vec::new();
    for part in parts {
        match part {
            LetterPart::Heading { words }
            | LetterPart::Paragraph { words }
            | LetterPart::Item { words, .. } => {
                let linked = words.iter().filter_map(|it| Some((&*it.text, it.link.as_deref()?)));
                links.extend(linked);
            }
            LetterPart::Quote { parts } => links.extend(links_of(parts)),
            LetterPart::Code { .. } | LetterPart::Line => {}
        }
    }
    links
}

fn link(id: String, label: String, style: TextStyle) -> UiNode {
    UiNode::Link { id, label, style }
}
