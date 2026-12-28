//! How a connection is now: whether it works, and what it needs from the person if it doesn't.

use os_core::{
    Added, Connection, IconName, ServiceInfo, SignIn, SystemInfo, Tone, tr, tr_with, translation,
};

use crate::apps::widgets::{count, shorten};
use crate::question::visible;
use crate::services::is_on;
use crate::services::well_known;

/// How long a name or an address of a server can be here.
const MAX_NAME: usize = 40;
pub const MAX_PLACE: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage<'a> {
    /// The person enters a key or another value first.
    NeedsValue,
    /// Google lets nobody in without a client of their own.
    NeedsClient,
    /// The person signs in with their web browser.
    SignIn,
    /// A program that waits for a yes.
    NotStarted,
    /// Nobody has tried yet to reach it.
    Untried,
    Trying,
    Failed(&'a str),
    Works,
}

pub fn stage<'a>(info: &'a ServiceInfo, system: &SystemInfo) -> Stage<'a> {
    match (&info.connection, &info.service.sign_in) {
        (Connection::Trying, _) => Stage::Trying,
        (_, SignIn::Added(added)) if added.lacks_value() => Stage::NeedsValue,
        (_, SignIn::Browser(oauth)) if !system.secrets.contains(&oauth.client) => {
            Stage::NeedsClient
        }
        (Connection::Failed(why), _) => Stage::Failed(why),
        (_, SignIn::Added(added)) if is_new_program(added) => Stage::NotStarted,
        (_, SignIn::Added(added)) if added.wants_sign_in => Stage::SignIn,
        (_, SignIn::Added(added)) if !added.was_reached => Stage::Untried,
        (_, SignIn::Browser(_)) if !info.is_connected => Stage::SignIn,
        (_, SignIn::Key { .. }) if !info.is_connected => Stage::NeedsValue,
        _ => Stage::Works,
    }
}

/// Nobody has said yes to it, or it has not worked since.
pub fn is_new_program(added: &Added) -> bool {
    added.is_program && !(added.may_start && added.was_reached)
}

/// Whether it is among the person's connections, and not only one that they could have.
pub fn is_mine(info: &ServiceInfo) -> bool {
    info.service.added().is_some() || info.is_connected || info.connection != Connection::Untried
}

/// The same in two or three words, for the end of a row.
pub fn in_words(info: &ServiceInfo, system: &SystemInfo) -> (String, Tone) {
    let was_there = info.service.added().is_some_and(|added| added.was_reached);
    match stage(info, system) {
        Stage::NeedsValue => (tr("needs a value").into(), Tone::Warning),
        Stage::NeedsClient => (tr("needs a client").into(), Tone::Warning),
        Stage::SignIn if was_there => (tr("sign in again").into(), Tone::Warning),
        Stage::SignIn => (tr("sign in").into(), Tone::Warning),
        Stage::NotStarted => (tr("not started").into(), Tone::Warning),
        Stage::Untried => (tr("not connected yet").into(), Tone::Warning),
        Stage::Trying => (tr("connecting…").into(), Tone::Neutral),
        Stage::Failed(_) => (tr("doesn't work").into(), Tone::Bad),
        Stage::Works => (tools_on(info, system), Tone::Neutral),
    }
}

pub fn needs_person(info: &ServiceInfo, system: &SystemInfo) -> bool {
    !matches!(stage(info, system), Stage::Works | Stage::Trying)
}

fn tools_on(info: &ServiceInfo, system: &SystemInfo) -> String {
    let on = info.service.tools.iter().filter(|tool| is_on(&system.settings, tool)).count();
    count(on, tr("1 tool on"), tr("{count} tools on"))
}

/// Its name in one line. Whoever made the server chose it.
pub fn name(info: &ServiceInfo) -> String {
    shorten(&visible(&info.service.name).replace('\n', " "), MAX_NAME)
}

pub fn icon(info: &ServiceInfo) -> IconName {
    if let Some(added) = info.service.added() {
        let usual = if added.is_program { IconName::Terminal } else { IconName::Globe };
        return well_known::at(&added.place).map_or(usual, |it| it.icon);
    }
    match info.service.id.as_str() {
        "google_calendar" => IconName::Calendar,
        "gmail" => IconName::Mail,
        "cloudflare" => IconName::Chart,
        _ => IconName::Globe,
    }
}

/// What it is good for, in SalmOS's own words. Empty when SalmOS doesn't know it.
pub fn about(info: &ServiceInfo) -> &str {
    let about = match info.service.added() {
        Some(added) => well_known::at(&added.place).map_or("", |it| it.about),
        None => &info.service.about,
    };
    translation(about).unwrap_or(about)
}

/// The same for a card, where there is room for a few words.
pub fn in_short(info: &ServiceInfo) -> &str {
    match info.service.id.as_str() {
        "github" => tr("Issues and pull requests"),
        "google_calendar" => tr("Your days and invitations"),
        "cloudflare" => tr("Workers and their errors"),
        _ => about(info),
    }
}

/// Where it is, such as `On the internet · mcp.linear.app`.
pub fn whereabouts(place: &str, is_program: bool) -> String {
    if is_program {
        return tr("A program that runs on this computer").into();
    }
    tr_with("On the internet · {place}", &[("place", &host(place))])
}

/// `mcp.linear.app` for `https://mcp.linear.app/mcp`.
pub fn host(place: &str) -> String {
    let rest = place.split_once("://").map_or(place, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    shorten(&visible(host.rsplit('@').next().unwrap_or_default()), MAX_PLACE)
}
