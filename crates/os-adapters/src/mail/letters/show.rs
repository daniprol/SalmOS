//! Text of a letter for another letter: as plain text and as a simple page.

use os_core::mail::{LetterPart, LetterWords};

use super::escape::escape;
use super::flow::words;

const QUOTE: &str = "<blockquote type=\"cite\" style=\"margin:0 0 0 0.8ex;\
    border-left:1px solid #cccccc;padding-left:1ex\">";

/// The parts as plain text, with an empty line between paragraphs.
pub fn as_text(parts: &[LetterPart]) -> String {
    let mut text = String::new();
    let mut before: Option<&LetterPart> = None;
    for part in parts {
        let is_item = |it: &LetterPart| matches!(it, LetterPart::Item { .. });
        if let Some(before) = before {
            text += if is_item(before) && is_item(part) { "\n" } else { "\n\n" };
        }
        before = Some(part);
        text += &match part {
            LetterPart::Heading { words } | LetterPart::Paragraph { words } => plain(words),
            LetterPart::Item { depth, mark, words } => {
                let mark = if mark == "•" { "-" } else { mark };
                format!("{}{mark} {}", "  ".repeat(*depth), plain(words).replace('\n', "\n  "))
            }
            LetterPart::Code { text } => text.clone(),
            LetterPart::Quote { parts } => quoted(&as_text(parts)),
            LetterPart::Line => "-".repeat(20),
        };
    }
    text
}

/// With `>` in front of every line.
pub fn quoted(text: &str) -> String {
    let quoted = |line: &str| match line {
        "" => ">".into(),
        line if line.starts_with('>') => format!(">{line}"),
        line => format!("> {line}"),
    };
    text.split('\n').map(quoted).collect::<Vec<String>>().join("\n")
}

/// The words, with the address of a link that doesn't show it.
fn plain(words: &[LetterWords]) -> String {
    let mut text = String::new();
    for piece in words {
        text += &piece.text;
        if let Some(link) = &piece.link {
            let shown = piece.text.trim().trim_end_matches('/');
            let bare = link.trim_end_matches('/').trim_start_matches("mailto:");
            let bare = bare.trim_start_matches("https://").trim_start_matches("http://");
            if !shown.to_lowercase().ends_with(&bare.to_lowercase()) {
                text += &format!(" <{link}>");
            }
        }
    }
    text
}

pub fn as_html(parts: &[LetterPart]) -> String {
    let mut html = String::new();
    for part in parts {
        match part {
            LetterPart::Heading { words } => html += &format!("<h3>{}</h3>", linked(words)),
            LetterPart::Paragraph { words } => html += &format!("<p>{}</p>", linked(words)),
            LetterPart::Item { depth, mark, words } => {
                html += &format!("<div style=\"margin-left:{}em\">", 1 + depth * 2);
                escape(mark, &mut html);
                html += &format!(" {}</div>", linked(words));
            }
            LetterPart::Code { text } => {
                html += "<pre>";
                escape(text, &mut html);
                html += "</pre>";
            }
            LetterPart::Quote { parts } => {
                html += &format!("{QUOTE}{}</blockquote>", as_html(parts));
            }
            LetterPart::Line => html += "<hr>",
        }
    }
    html
}

/// What the person typed: its lines stay as they are, and its links can be clicked.
pub fn typed_html(text: &str) -> String {
    format!("<div>{}</div>", linked(&words(text, false)))
}

fn linked(words: &[LetterWords]) -> String {
    let mut html = String::new();
    for piece in words {
        let mut text = String::new();
        escape(&piece.text, &mut text);
        // A page shows only one of many spaces.
        let mut text = text.replace("  ", "&nbsp; ").replace('\n', "<br>\r\n");
        if piece.strong {
            text = format!("<b>{text}</b>");
        }
        if let Some(link) = &piece.link {
            let mut address = String::new();
            escape(link, &mut address);
            text = format!("<a href=\"{address}\">{text}</a>");
        }
        html += &text;
    }
    html
}
