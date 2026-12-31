//! The agents of others, such as Codex, on the page of the settings about the agent: how to get them, and how to sign
//! in. SalmOS only writes the command into the terminal, and the person starts it.

use os_core::{
    ButtonKind, Command, Message, OtherAgent, OtherState, SystemInfo, TextStyle, UiNode, tr,
    tr_with,
};
use serde_json::json;

use crate::apps::TERMINAL_ID;
use crate::apps::widgets::{dim, input, open_app, row, section, spaced, text};

/// Puts the command into the terminal that gets one of them, or signs the person in.
pub(super) fn update(system: &SystemInfo, msg: &Message) -> Vec<Command> {
    let id = msg.text("arg").unwrap_or_default();
    let Some(it) = system.other_agents.iter().find(|it| it.id == id) else { return Vec::new() };
    let command = if msg.msg_type == "get_other" { &it.get } else { &it.sign_in };
    if command.is_empty() {
        return Vec::new();
    }
    vec![open_app(TERMINAL_ID, "line", json!({ "value": command }), true)]
}

/// `None` where there are none, such as in the demo on the web.
pub(super) fn view(system: &SystemInfo) -> Option<UiNode> {
    let others = &system.other_agents;
    if others.is_empty() {
        return None;
    }
    let about = tr("They can do a request instead, on a copy of your files. \
         What they read goes to the company that makes them.");
    let mut parts = vec![dim(about)];
    if others.iter().all(|it| it.state == OtherState::NotHere) {
        parts.push(dim(tr("They need Linux, version 5.19 or newer. \
             Only there can SalmOS make sure that they change nothing but the copy.")));
    } else {
        parts.extend(others.iter().map(|it| one(it, system)));
    }
    Some(section(tr("Other agents"), parts))
}

fn one(it: &OtherAgent, system: &SystemInfo) -> UiNode {
    let press = |message: &str, label: &str, kind| {
        UiNode::button(&format!("{message}:{}", it.id), label, kind)
    };
    let company = [("company", &it.key_from as &dyn std::fmt::Display)];
    let mut line = vec![text(it.name.clone(), TextStyle::Strong)];
    let mut below = Vec::new();
    match it.state {
        OtherState::NotHere => {}
        OtherState::Missing => {
            line.push(press("get_other", tr("Get it…"), ButtonKind::Primary));
            below.push(dim(tr("It needs Node.js 22 or newer, and about 400 MB. \
                 The command comes into the terminal, and you start it.")));
        }
        OtherState::SignedOut => {
            if !it.sign_in.is_empty() {
                line.push(press("sign_in_other", tr("Sign in…"), ButtonKind::Primary));
            }
            below.extend(key(it, system));
        }
        OtherState::Ready => {
            line.push(dim(tr("Ready. Choose it in the agent box, below the modes.")));
            if !it.sign_in.is_empty() {
                let words = tr_with(
                    "It uses your key from {company}. You can sign in to use your plan instead.",
                    &company,
                );
                below.push(row(vec![
                    dim(words),
                    press("sign_in_other", tr("Sign in…"), ButtonKind::Normal),
                ]));
            } else if system.secrets.contains(&it.key) {
                below.push(dim(tr_with("It uses your key from {company}.", &company)));
            }
        }
    }
    spaced(6, [row(line)].into_iter().chain(below).collect())
}

/// The field for the key, unless the page has it above.
fn key(it: &OtherAgent, system: &SystemInfo) -> Vec<UiNode> {
    let company = [("company", &it.key_from as &dyn std::fmt::Display)];
    if system.settings.agent.provider == it.key {
        return vec![dim(tr("It uses the same key as the agent above, once you enter it."))];
    }
    let example = tr_with("Paste a key from {company} and press Enter", &company);
    let mut field = input(&format!("os.secret:{}", it.key), "", &example);
    if let UiNode::Input { secret, .. } = &mut field {
        *secret = true;
    }
    let words = tr("The commands that it runs can read this key.");
    vec![field, dim(words)]
}
