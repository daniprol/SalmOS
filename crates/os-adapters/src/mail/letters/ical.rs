//! Calendar files (iCalendar, RFC 5545) as lines: names, parameters and values. Knows nothing about what
//! they mean.

const MOST_LINES: usize = 50_000;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    /// In capital letters, such as `DTSTART`.
    pub name: String,
    /// The names in capital letters.
    pub parameters: Vec<(String, String)>,
    /// As it was written.
    pub value: String,
    /// All of it, in one line.
    pub raw: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Block {
    /// Such as `VEVENT`.
    pub name: String,
    pub lines: Vec<Line>,
    pub blocks: Vec<Block>,
}

impl Block {
    /// The first line with this name.
    pub fn line(&self, name: &str) -> Option<&Line> {
        self.lines.iter().find(|it| it.name == name)
    }

    /// The value of a line for people. Empty when there is none.
    pub fn text(&self, name: &str) -> String {
        self.line(name).map_or(String::new(), |it| unescaped(&it.value))
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Line> {
        self.lines.iter().filter(move |it| it.name == name)
    }

    pub fn inner<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Block> {
        self.blocks.iter().filter(move |it| it.name == name)
    }

    /// The lines as they were, for another file.
    pub fn write(&self, lines: &mut Vec<String>) {
        lines.push(format!("BEGIN:{}", self.name));
        lines.extend(self.lines.iter().map(|it| it.raw.clone()));
        self.blocks.iter().for_each(|it| it.write(lines));
        lines.push(format!("END:{}", self.name));
    }
}

impl Line {
    pub fn parameter(&self, name: &str) -> &str {
        self.parameters.iter().find(|(it, _)| it == name).map_or("", |(_, value)| value)
    }
}

/// The calendar in a file. What is broken is left out, and what doesn't end ends with the file.
pub fn read(text: &str) -> Block {
    let mut open: Vec<Block> = vec![Block::default()];
    for raw in unfolded(text) {
        let Some(line) = read_line(&raw) else { continue };
        match line.name.as_str() {
            "BEGIN" if open.len() < 10 => {
                open.push(Block { name: line.value.trim().to_uppercase(), ..Default::default() });
            }
            "END" if open.len() > 1 => close(&mut open),
            _ => {
                if let Some(block) = open.last_mut() {
                    block.lines.push(line);
                }
            }
        }
    }
    while open.len() > 1 {
        close(&mut open);
    }
    let mut file = open.pop().unwrap_or_default();
    let calendar = file.blocks.iter().position(|it| it.name == "VCALENDAR");
    calendar.map(|it| file.blocks.swap_remove(it)).unwrap_or_default()
}

fn close(open: &mut Vec<Block>) {
    if let Some(block) = open.pop()
        && let Some(around) = open.last_mut()
    {
        around.blocks.push(block);
    }
}

/// A line that starts with a space goes on from the last one.
fn unfolded(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.trim_start_matches('\u{feff}').split('\n').take(MOST_LINES) {
        let line = line.strip_suffix('\r').unwrap_or(line);
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(more), Some(last)) => *last += more,
            _ if line.trim().is_empty() => {}
            _ => lines.push(line.into()),
        }
    }
    lines
}

/// `NAME;PARAMETER="value":value`
fn read_line(raw: &str) -> Option<Line> {
    let mut is_quoted = false;
    let mut ends = Vec::new();
    let mut colon = None;
    for (place, letter) in raw.char_indices() {
        match letter {
            '"' => is_quoted = !is_quoted,
            ';' if !is_quoted => ends.push(place),
            ':' if !is_quoted => {
                colon = Some(place);
                break;
            }
            _ => {}
        }
    }
    // A quote that never ends.
    let colon = colon.or_else(|| raw.find(':'))?;
    ends.retain(|it| *it < colon);
    ends.push(colon);
    let name = raw[..ends[0]].trim().to_uppercase();
    let is_name = |it: char| it.is_ascii_alphanumeric() || it == '-';
    if name.is_empty() || !name.chars().all(is_name) {
        return None;
    }
    let parameters = ends.windows(2).filter_map(|it| {
        let (name, value) = raw[it[0] + 1..it[1]].split_once('=')?;
        // How quotes and line breaks are written in there (RFC 6868).
        let value =
            value.replace('"', "").replace("^n", " ").replace("^'", "\"").replace("^^", "^");
        Some((name.trim().to_uppercase(), value))
    });
    let parameters = parameters.collect();
    Some(Line { name, parameters, value: raw[colon + 1..].trim().into(), raw: raw.into() })
}

fn unescaped(value: &str) -> String {
    let mut text = String::new();
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => match letters.next() {
                Some('n' | 'N') => text.push('\n'),
                Some(other) => text.push(other),
                None => {}
            },
            letter => text.push(letter),
        }
    }
    text
}

/// The file with lines of at most 75 bytes, as the format wants it.
pub fn folded(lines: &[String]) -> String {
    let mut file = String::new();
    for line in lines {
        let mut width = 0;
        for letter in line.chars().filter(|it| !it.is_control()) {
            if width + letter.len_utf8() > 73 {
                file += "\r\n ";
                width = 1;
            }
            file.push(letter);
            width += letter.len_utf8();
        }
        file += "\r\n";
    }
    file
}
