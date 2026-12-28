//! Who is here: the guests, each with a name of their own and where they are looking, and the person's own
//! computers. The host sees it, and the guests see each other.

use super::hub::{Hub, Update};

/// Adds a person. When the name is taken they get a number, so nobody can act as another.
pub(super) fn add_guest(hub: &Hub, wanted_name: &str) -> String {
    let mut people = hub.people();
    let mut name = wanted_name.to_string();
    let mut number = 2;
    while people.contains_key(&name) {
        name = format!("{wanted_name} {number}");
        number += 1;
    }
    people.insert(name.clone(), None);
    drop(people);
    hub.wake.call();
    name
}

/// A guest has gone.
pub(super) fn remove_guest(hub: &Hub, name: &str) {
    hub.people().remove(name);
    announce(hub, name, None);
}

/// Another computer of the person is here. It keeps its name, also while an older connection of it has not
/// ended yet.
pub(super) fn add_device(hub: &Hub, name: String) -> String {
    hub.devices().push(name.clone());
    hub.wake.call();
    name
}

/// A computer of the person has gone, or one of its connections.
pub(super) fn remove_device(hub: &Hub, name: &str) {
    let mut devices = hub.devices();
    if let Some(index) = devices.iter().position(|it| it == name) {
        devices.remove(index);
    }
    drop(devices);
    hub.wake.call();
}

/// Tells the host and the other clients where somebody is looking now.
pub(super) fn announce(hub: &Hub, name: &str, window_id: Option<String>) {
    hub.broadcast(Update::Presence { name: name.into(), window_id });
    hub.wake.call();
}
