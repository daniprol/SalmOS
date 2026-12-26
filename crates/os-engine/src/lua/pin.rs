//! The line at the top of a shared app that says what it may do:
//!
//! ```lua
//! -- may: fs_read, github.list_issues
//! ```
//!
//! For Lua it is a comment. For SalmOS it is a limit: whatever the code says later, the app never gets
//! more than this. So what the person saw before they kept the app stays true, and everybody who opens
//! the file in an editor can read it.

use os_core::Capability;
use serde_json::json;

const MAY: &str = "-- may:";
/// For an app that needs nothing. No capability and no service has this name.
const NOTHING: &str = "nothing";

/// The code with this line at the top, in the place of one that is there already.
pub fn pin(code: &str, capabilities: &[Capability], services: &[String]) -> String {
    let names = capabilities.iter().map(|it| name(*it)).chain(services.iter().cloned());
    let names: Vec<String> = names.collect();
    let names = if names.is_empty() { NOTHING.into() } else { names.join(", ") };
    format!("{MAY} {names}\n{}", unpin(code))
}

/// The code without the line.
pub fn unpin(mut code: &str) -> &str {
    while let (Some(_), rest) = split(code) {
        code = rest;
    }
    code
}

pub fn is_pinned(code: &str) -> bool {
    code.starts_with(MAY)
}

/// Leaves out what the line doesn't allow. Without the line, everything stays.
pub fn limit(code: &str, capabilities: &mut Vec<Capability>, services: &mut Vec<String>) {
    let (Some(names), _) = split(code) else { return };
    let names: Vec<&str> = names.split(',').map(str::trim).collect();
    capabilities.retain(|it| names.contains(&name(*it).as_str()));
    services.retain(|it| names.contains(&it.as_str()));
}

/// The names in the line, and the rest of the code.
fn split(code: &str) -> (Option<&str>, &str) {
    match code.strip_prefix(MAY).map(|rest| rest.split_once('\n').unwrap_or((rest, ""))) {
        Some((names, rest)) => (Some(names), rest),
        None => (None, code),
    }
}

/// The name used in Lua, such as `fs_read`.
fn name(capability: Capability) -> String {
    json!(capability).as_str().unwrap_or_default().into()
}

#[cfg(test)]
mod tests {
    use os_core::App;

    use super::*;
    use crate::lua::load;

    #[test]
    fn the_line_is_a_limit_and_never_a_gift() {
        let app = "app = { capabilities = { 'fs_read', 'shell' }, services = { 'github.get_me' } }
            function update(m) end
            function view(m) return Window('x', {}) end";
        let may = |line: &str| {
            let app = load("x", &format!("{line}{app}")).unwrap();
            (app.capabilities(), app.services().len())
        };
        assert_eq!(may(""), (vec![Capability::FsRead, Capability::Shell], 1));
        assert_eq!(may("-- may: fs_read, fs_delete, github.get_me\r\n"), {
            (vec![Capability::FsRead], 1)
        });
        assert_eq!(may("-- may: nothing\n"), (vec![], 0));
        assert_eq!(may("-- may: shell\n-- may: fs_read\n"), (vec![Capability::Shell], 0));
    }

    #[test]
    fn there_is_one_line_and_it_can_be_taken_away() {
        let services = ["github.get_me".to_string()];
        let code = pin("-- may: shell\n-- may: web\nx = 1", &[Capability::FsRead], &services);
        assert_eq!(code, "-- may: fs_read, github.get_me\nx = 1");
        assert!(is_pinned(&code) && !is_pinned(unpin(&code)));
        assert_eq!(pin(&code, &[], &[]), "-- may: nothing\nx = 1");
        assert_eq!(unpin("-- may: shell"), "");
    }
}
