//! The fields for keys and other values of a connection. A key is only ever in a field that shows stars and belongs to
//! the OS, so no app and no agent can read it.

use os_core::{
    OAuth, ServiceInfo, SignIn, SystemInfo, TextStyle, UiNode, tr, tr_with, translation,
};

use super::KEY_PAGE;
use super::shelf::link;
use super::stage::name;
use crate::apps::drawer::mine::titled;
use crate::apps::widgets::{dim, input, shorten, spaced, text};
use crate::question::visible;

const MAX_LABEL: usize = 60;

/// What the person has to enter, or everything again when they want to change it. `None` when there is nothing.
pub fn fields(info: &ServiceInfo, system: &SystemInfo, changes: bool) -> Option<UiNode> {
    // Without an agent of its own, SalmOS doesn't say where the keys are.
    let place = system.agent_setup.as_ref().map(|setup| setup.keys_go_to.as_str());
    let place = place.filter(|place| !place.is_empty()).unwrap_or(tr("a safe place"));
    match &info.service.sign_in {
        SignIn::Added(added) => {
            let open: Vec<_> = added.values.iter().filter(|it| changes || !it.is_there).collect();
            let kept = tr_with(
                "Kept in {place}. Only {name} gets it, no app and no agent.",
                &[("place", &place), ("name", &name(info))],
            );
            let field = |value: &os_core::ServerValue| {
                let example = if value.is_there {
                    tr("Paste another one to replace it")
                } else {
                    tr("Paste it here and press Enter")
                };
                let label = shorten(&visible(&value.label).replace('\n', " "), MAX_LABEL);
                spaced(6, vec![text(label, TextStyle::Normal), secret(&value.key, example)])
            };
            let title =
                if open.len() == 1 { tr("It needs a value") } else { tr("It needs these values") };
            let mut parts: Vec<UiNode> = open.iter().map(|value| field(value)).collect();
            parts.push(dim(kept));
            (!open.is_empty()).then(|| titled(title, parts))
        }
        SignIn::Key { page, advice, .. } if changes || !info.is_connected => {
            let make = tr_with("Make a key at {page}", &[("page", page)]);
            Some(titled(
                tr("It needs a key"),
                vec![
                    secret(&info.service.key_name(), tr("Paste the key here and press Enter")),
                    link(KEY_PAGE, make, TextStyle::Normal),
                    dim(translation(advice).unwrap_or(advice)),
                    dim(tr_with(
                        "It is kept in {place}. No app and no agent can read it.",
                        &[("place", &place)],
                    )),
                ],
            ))
        }
        SignIn::Browser(oauth) if !system.secrets.contains(&oauth.client) => {
            Some(client(oauth, place))
        }
        SignIn::Key { .. } | SignIn::Browser(_) => None,
    }
}

/// Google lets nobody in without a client, and SalmOS has none that all people could share.
fn client(oauth: &OAuth, place: &str) -> UiNode {
    titled(
        tr("First, make a client of your own. You need it only once."),
        vec![
            secret(&oauth.client, tr("Paste its JSON file here and press Enter")),
            link(
                KEY_PAGE,
                tr_with("Make a client at {page}", &[("page", &oauth.client_page)]),
                TextStyle::Normal,
            ),
            dim(tr("Choose the kind Desktop app.")),
            dim(tr_with(
                "It is kept in {place}. No app and no agent can read it.",
                &[("place", &place)],
            )),
        ],
    )
}

/// Where the person makes the key or the client that the service needs.
pub fn key_page(info: &ServiceInfo) -> Option<&str> {
    match &info.service.sign_in {
        SignIn::Key { page, .. } => Some(page),
        SignIn::Browser(oauth) => Some(&oauth.client_page),
        SignIn::Added(_) => None,
    }
}

/// The name of the person's own client, for a service that needs one.
pub fn client_of(info: &ServiceInfo) -> Option<&str> {
    match &info.service.sign_in {
        SignIn::Browser(oauth) => Some(&oauth.client),
        _ => None,
    }
}

/// Whether there is a key or another value that the person could change.
pub fn has_values(info: &ServiceInfo) -> bool {
    match &info.service.sign_in {
        SignIn::Added(added) => !added.values.is_empty(),
        SignIn::Key { .. } => info.is_connected,
        SignIn::Browser(_) => false,
    }
}

pub fn secret(name: &str, example: &str) -> UiNode {
    let mut field = input(&format!("os.secret:{name}"), "", example);
    if let UiNode::Input { secret, .. } = &mut field {
        *secret = true;
    }
    field
}
