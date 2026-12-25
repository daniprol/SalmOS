//! How the person learns what an agent's app may do and what is in its code, before they keep it.

use os_core::Capability;

/// What an app may do, in words that go on after "It can".
pub fn abilities(capabilities: &[Capability]) -> String {
    let words = capabilities.iter().map(|capability| match capability {
        Capability::FsRead => "read files",
        Capability::FsWrite => "write files",
        Capability::FsDelete => "delete files",
        Capability::Shell => "run commands",
        Capability::AskAgent => "ask the agent",
        Capability::Web => "use the web",
        Capability::Desktop => "control windows",
    });
    let words: Vec<&str> = words.collect();
    if words.is_empty() { "only show things".into() } else { words.join(", ") }
}

/// The code with a mark for each character that nobody could see.
pub fn shown_code(code: &str) -> String {
    let is_hidden = |it: char| {
        matches!(it, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}')
            || matches!(it, '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    code.chars().map(|it| if is_hidden(it) { char::REPLACEMENT_CHARACTER } else { it }).collect()
}
