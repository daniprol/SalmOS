//! The page of the settings about the agent.

use os_core::{SystemInfo, TextStyle, UiNode};

use crate::apps::widgets::text;

/// What to type in a terminal to start SalmOS with an agent.
const WAYS_TO_CONNECT: [(&str, &str); 3] = [
    ("To try it, without a key:", "salmos --brain demo"),
    (
        "Claude, with a key for the Anthropic API:",
        "export ANTHROPIC_API_KEY=...\nsalmos --brain http",
    ),
    (
        "A model on your own computer, for example with Ollama:",
        "export SALMOS_BRAIN_URL=http://localhost:11434/v1\nexport SALMOS_MODEL=qwen3\n\
         salmos --brain http",
    ),
];

/// Whether there is an agent, and how to get one.
pub fn view(system: &SystemInfo) -> Vec<UiNode> {
    let (title, words, other) = match &system.agent {
        Some(name) => (
            "The agent is ready",
            format!("It is {name}. Press Ctrl+K and tell it what to do."),
            "To use another one, close SalmOS and start it like this in a terminal:",
        ),
        None => (
            "No agent is connected",
            "The agent is a language model. It can change your apps, make new ones, and work with \
             your files. All the rest works without it."
                .into(),
            "To connect one, close SalmOS and start it like this in a terminal:",
        ),
    };
    let mut children = vec![
        UiNode::Group { label: title.into(), children: vec![text(words, TextStyle::Normal)] },
        UiNode::Checkbox {
            id: "os.setting:suggestions".into(),
            label: "Look at what I do and offer suggestions".into(),
            checked: system.settings.suggestions,
            done_style: false,
        },
        text(other, TextStyle::Normal),
    ];
    for (when, commands) in WAYS_TO_CONNECT {
        children.push(UiNode::Separator);
        children.push(text(when, TextStyle::Normal));
        children.push(text(commands, TextStyle::Mono));
    }
    children
}
