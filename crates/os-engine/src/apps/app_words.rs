//! How the person learns what an agent's app may do and what is in its code, before they keep it.

use os_core::Capability;

/// What an app may do, in words that go on after "It can".
pub fn abilities(capabilities: &[Capability], services: &[String]) -> String {
    let words = capabilities.iter().map(|capability| match capability {
        Capability::FsRead => "read files",
        Capability::FsWrite => "write files",
        Capability::FsDelete => "delete files",
        Capability::Shell => "run commands",
        Capability::AskAgent => "ask the agent",
        Capability::Web => "use the web",
        Capability::Desktop => "control windows",
    });
    let mut words: Vec<String> = words.map(String::from).collect();
    if !services.is_empty() {
        words.push(format!("use {}", services.join(", ")));
    }
    if words.is_empty() { "only show things".into() } else { words.join(", ") }
}
