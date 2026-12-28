//! The key for the agent on its page of the settings. Each server has a key of its own, see [`Provider::key_name`].

use os_core::{AgentSetup, Provider, SystemInfo, TextStyle, UiNode, tr, tr_with};

use super::agent::{Drafts, address, is_own};
use crate::apps::widgets::{button, dim, input, row, text};

/// The key is only ever in an input that shows stars and belongs to the OS. It is for the address on the page, also
/// before that is saved: otherwise a key that is entered first would go to the old server.
pub(super) fn key(
    drafts: &Drafts,
    system: &SystemInfo,
    setup: &AgentSetup,
    provider: &Provider,
) -> Vec<UiNode> {
    let name = provider.key_name(address(drafts, system, provider));
    let is_saved = system.secrets.contains(&name);
    let is_needed = !is_own(provider);
    let example = match (is_saved, is_needed) {
        (true, _) => tr("Paste another key to replace it"),
        (_, true) => tr("Paste the key here and press Enter"),
        _ => tr("If the server wants one"),
    };
    let mut field = input(&format!("os.secret:{name}"), "", example);
    if let UiNode::Input { secret, .. } = &mut field {
        *secret = true;
    }
    if is_saved {
        let words =
            text(tr_with("Saved in {place}", &[("place", &setup.keys_go_to)]), TextStyle::Normal);
        return vec![row(vec![words, button("forget_key", tr("Remove"), true)]), field];
    }
    let mut words = Vec::new();
    if has_other(system, provider) {
        words.push(
            tr("Your saved key is for another address, so it is not sent to this one.").into(),
        );
    }
    if name != provider.id {
        // Neither the variable nor the page of the provider is for that server.
    } else if !provider.key_variable.is_empty() {
        words
            .push(tr_with("The key in {place} is used now.", &[("place", &provider.key_variable)]));
    } else if is_needed {
        words.push(tr_with("Get one at {page}.", &[("page", &provider.key_page)]));
    }
    let place = &setup.keys_go_to;
    words.push(tr_with(
        "It is kept in {place}. No app and no agent can read it.",
        &[("place", &place)],
    ));
    vec![field, dim(words.join(" "))]
}

/// Whether there is a key for another server of this provider.
fn has_other(system: &SystemInfo, provider: &Provider) -> bool {
    let mut names = system.secrets.iter().filter_map(|name| name.strip_prefix(&provider.id));
    names.any(|rest| rest.is_empty() || rest.starts_with('@'))
}
