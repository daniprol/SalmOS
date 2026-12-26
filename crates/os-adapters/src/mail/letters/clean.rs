//! Takes out of a text what nobody can see, and what makes it look like another one: marks that turn the
//! direction, letters without a width, control characters.

/// The longest name of a file, in letters. Every system takes this.
const LONGEST_NAME: usize = 120;

/// Names that mean a device on Windows, also with an extension.
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];

/// Letters that have no width, turn the text around, or control a terminal.
pub fn is_hidden(letter: char) -> bool {
    matches!(letter,
        '\0'..='\u{8}' | '\u{b}'..='\u{1f}' | '\u{7f}'..='\u{9f}'
        | '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
        | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
        | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// Letters that join their neighbours. Persian words, Indian scripts and emoji need them.
fn is_joiner(letter: char) -> bool {
    matches!(letter, '\u{200c}' | '\u{200d}')
}

/// Marks that turn the direction. Arabic and Hebrew letters need them in their text, but in a name they
/// can make it look like another one.
pub fn is_turn(letter: char) -> bool {
    matches!(letter,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// They choose one of the forms of the letter before them, in Chinese, Japanese and Mongolian.
fn is_selector(letter: char) -> bool {
    matches!(letter, '\u{180b}'..='\u{180d}' | '\u{180f}' | '\u{e0100}'..='\u{e01ef}')
}

/// The text without hidden letters. Its spaces and lines stay.
pub fn clean(text: &str) -> String {
    without_hidden(text, false)
}

/// The same for the text of a letter, in which the marks for the direction stay.
pub fn clean_text(text: &str) -> String {
    without_hidden(text, true)
}

fn without_hidden(text: &str, keeps_turns: bool) -> String {
    let mut cleaned = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\r' => {
                if letters.peek() != Some(&'\n') {
                    cleaned.push('\n');
                }
            }
            '\u{2028}' | '\u{2029}' | '\u{85}' => cleaned.push('\n'),
            '\u{2800}' => cleaned.push(' '),
            joiner if is_joiner(joiner) => {
                let joins = |it: char| !it.is_ascii() && !it.is_whitespace() && !is_hidden(it);
                if cleaned.chars().next_back().is_some_and(joins)
                    && letters.peek().copied().is_some_and(joins)
                {
                    cleaned.push(joiner);
                }
            }
            turn if keeps_turns && is_turn(turn) => cleaned.push(turn),
            selector if is_selector(selector) => {
                if cleaned.chars().next_back().is_some_and(char::is_alphabetic)
                    && !cleaned.ends_with(|it: char| it.is_ascii())
                {
                    cleaned.push(selector);
                }
            }
            letter if is_hidden(letter) => {}
            letter => cleaned.push(letter),
        }
    }
    cleaned
}

/// The text in one line, with one space between its words.
pub fn clean_line(text: &str) -> String {
    let cleaned = clean(text);
    let mut line = String::with_capacity(cleaned.len());
    for word in cleaned.split_whitespace() {
        if !line.is_empty() {
            line.push(' ');
        }
        line += word;
    }
    line
}

/// An address for mail, or the id of a letter: without spaces and without the marks around it.
pub fn clean_address(text: &str) -> String {
    let is_part = |it: &char| {
        !it.is_whitespace()
            && !is_hidden(*it)
            && !matches!(it, '<' | '>' | '"' | ',' | ';' | '\u{fe00}'..='\u{fe0f}')
    };
    text.chars().filter(is_part).collect()
}

/// The first `count` letters.
pub fn cut(text: &str, count: usize) -> &str {
    text.char_indices().nth(count).map_or(text, |(end, _)| &text[..end])
}

/// A name that is safe in every folder. `kind` is such as `application/pdf`, for a file without a name.
pub fn file_name(name: &str, kind: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = clean_line(name)
        .chars()
        .filter(|it| !is_joiner(*it))
        .map(|it| if matches!(it, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { it })
        .collect();
    let name = name.trim_matches(|it: char| it == '.' || it.is_whitespace());
    if name.is_empty() {
        return format!("file{}", extension_of(kind));
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if extension.chars().count() <= 10 && !stem.is_empty() => {
            (stem, format!(".{extension}"))
        }
        _ => (name, String::new()),
    };
    let stem = cut(stem, LONGEST_NAME - extension.chars().count()).trim_end();
    let first = stem.split('.').next().unwrap_or_default().trim().to_lowercase();
    let is_port = |it: &str| {
        let number = first.strip_prefix(it);
        number.is_some_and(|it| {
            it.chars().count() == 1 && it != "0" && !it.starts_with(char::is_alphabetic)
        })
    };
    let mark =
        if DEVICES.contains(&&*first) || is_port("com") || is_port("lpt") { "_" } else { "" };
    format!("{mark}{stem}{extension}")
}

/// The kinds of files that letters have most, with their extensions.
const KINDS: [(&str, &str); 32] = [
    (".pdf", "application/pdf"),
    (".ics", "text/calendar"),
    (".eml", "message/rfc822"),
    (".txt", "text/plain"),
    (".html", "text/html"),
    (".htm", "text/html"),
    (".csv", "text/csv"),
    (".md", "text/markdown"),
    (".vcf", "text/vcard"),
    (".xml", "application/xml"),
    (".json", "application/json"),
    (".zip", "application/zip"),
    (".gz", "application/gzip"),
    (".jpg", "image/jpeg"),
    (".jpeg", "image/jpeg"),
    (".png", "image/png"),
    (".gif", "image/gif"),
    (".webp", "image/webp"),
    (".svg", "image/svg+xml"),
    (".heic", "image/heic"),
    (".mp3", "audio/mpeg"),
    (".m4a", "audio/mp4"),
    (".wav", "audio/wav"),
    (".mp4", "video/mp4"),
    (".mov", "video/quicktime"),
    (".doc", "application/msword"),
    (".docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
    (".xls", "application/vnd.ms-excel"),
    (".xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
    (".pptx", "application/vnd.openxmlformats-officedocument.presentationml.presentation"),
    (".odt", "application/vnd.oasis.opendocument.text"),
    (".ods", "application/vnd.oasis.opendocument.spreadsheet"),
];

fn extension_of(kind: &str) -> &'static str {
    KINDS.iter().find(|(_, it)| *it == kind).map_or("", |(extension, _)| extension)
}

/// The kind for the name of a file. A letter inside of a letter goes as plain bytes, because it must
/// not be encoded when the receiver is told what it is (RFC 2046).
pub fn kind_of(name: &str) -> &'static str {
    let name = name.to_lowercase();
    let known = KINDS.iter().find(|(extension, _)| name.ends_with(extension));
    known.map_or("application/octet-stream", |(_, kind)| kind)
}
