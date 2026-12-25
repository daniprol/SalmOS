//! `--connect`: somebody else's desktop in a window. Everything is drawn here, so it can have
//! another theme and another scale than on their screen.

use os_adapters::net::{RemoteDesktop, WebSocketTransport};
use os_adapters::window::{DesktopWindow, UiEvent, WindowOptions};
use os_core::OsError;

use crate::options::Options;
use crate::start;

pub fn run(options: &Options, link: &str) -> Result<(), OsError> {
    let themes = start::load_themes(options)?;
    let (address, token) = read_link(link)?;
    let window = DesktopWindow::new(WindowOptions {
        title: format!("SalmOS at {}", address.trim_start_matches("ws://").trim_end_matches('/')),
        width: start::DESKTOP_SIZE.0 as u32,
        height: start::DESKTOP_SIZE.1 as u32,
        scale: options.scale,
    })?;
    let transport = WebSocketTransport::connect(address, &options.name, token)?;
    transport.on_wake(window.waker());
    let mut remote = RemoteDesktop::new(Box::new(transport))?;
    let theme = options.theme.clone();
    let mut looking_at = None;

    window.run(themes, move |event| {
        if let UiEvent::Message(message) = event {
            remote.send(message)?;
        }
        if !remote.poll()? {
            return Ok(None);
        }
        let mut desktop = remote.desktop().clone();
        if desktop.focused != looking_at {
            looking_at = desktop.focused.clone();
            remote.look_at(looking_at.clone())?;
        }
        if let Some(theme) = &theme {
            desktop.theme = theme.clone();
        }
        Ok(Some(desktop))
    })
}

/// Splits `ws://host:port/?token=...` into the address and the secret, so that the secret is
/// only in the first packet and in no error text.
fn read_link(link: &str) -> Result<(&str, &str), OsError> {
    let parts = link.split_once("?token=");
    parts
        .filter(|(address, token)| address.starts_with("ws://") && !token.is_empty())
        .ok_or_else(|| OsError::Invalid("the link must look like ws://host:7070/?token=...".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_has_an_address_and_a_secret() {
        assert_eq!(read_link("ws://pc:7070/?token=ab"), Ok(("ws://pc:7070/", "ab")));
        for link in ["ws://pc:7070", "ws://pc:7070/?token=", "http://pc/?token=ab"] {
            assert!(read_link(link).is_err(), "{link}");
        }
    }
}
