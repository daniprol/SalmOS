//! The agents outside of SalmOS, such as a Claude Code in a terminal, on the page of the settings about the agent: whether they may
//! ask for windows, how they learn about SalmOS, and who is in now.

use os_core::{
    ButtonKind, Caller, Command, Message, Outside, Scope, SystemInfo, TextStyle, UiNode, tr,
    tr_with,
};
use serde_json::json;

use crate::apps::TERMINAL_ID;
use crate::apps::widgets::{checkbox, dim, open_app, row, section, spaced, text};

/// Puts the command into the terminal that tells a program about SalmOS. The person starts it.
pub(super) fn update(system: &SystemInfo, msg: &Message) -> Vec<Command> {
    let name = msg.text("arg").unwrap_or_default();
    let mut ways = system.outside.iter().flat_map(|outside| &outside.ways);
    let Some(way) = ways.find(|way| way.name == name) else { return Vec::new() };
    vec![open_app(TERMINAL_ID, "line", json!({ "value": way.command }), true)]
}

/// `None` where nobody can come in, such as in the demo on the web.
pub(super) fn view(system: &SystemInfo) -> Option<UiNode> {
    let outside = system.outside.as_ref()?;
    let is_open = system.settings.outside;
    let switch = checkbox(
        "os.setting:outside",
        tr("Agents outside of SalmOS may ask for my windows"),
        is_open,
    );
    let about =
        tr("Such as a Claude Code or Codex that you start in a terminal of this computer. \
         Each one asks you first, and you choose what it gets.");
    let mut parts = vec![switch, dim(about)];
    if !outside.problem.is_empty() {
        parts.push(text(outside.problem.clone(), TextStyle::Error));
    }
    if is_open {
        parts.extend(ways(outside));
        parts.extend(outside.callers.iter().map(one));
    }
    Some(section(tr("Agents outside of SalmOS"), parts))
}

fn ways(outside: &Outside) -> Vec<UiNode> {
    if outside.ways.is_empty() {
        return Vec::new();
    }
    let button = |way: &os_core::WayIn| {
        UiNode::button(&format!("add_outside:{}", way.name), &way.name, ButtonKind::Normal)
    };
    let mut line = vec![text(tr("Tell it about SalmOS, once:"), TextStyle::Normal)];
    line.extend(outside.ways.iter().map(button));
    vec![row(line), dim(tr("The command comes into the terminal, and you start it."))]
}

/// Who is connected, and what it has.
fn one(caller: &Caller) -> UiNode {
    let state = match &caller.scope {
        _ if caller.is_over => tr("It has no windows").into(),
        None => tr("It waits for your answer").into(),
        Some(Scope::Desktop) => tr("It can use all windows").into(),
        Some(_) => tr_with("It can use {place}", &[("place", &caller.place)]),
    };
    let mut line = vec![text(caller.name.clone(), TextStyle::Strong), dim(state)];
    if !caller.is_over {
        let id = format!("os.end_caller:{}", caller.id);
        line.push(UiNode::button(&id, tr("End it"), ButtonKind::Normal));
    }
    spaced(6, vec![row(line)])
}
