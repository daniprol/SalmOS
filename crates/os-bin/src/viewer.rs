//! `--connect`: somebody else's desktop in a window. Everything is drawn here, so it can have
//! another theme and another scale than on their screen.

use os_adapters::net::{Link, NetworkTransport, RemoteDesktop};
use os_adapters::window::{News, UiEvent};
use os_core::OsError;

use crate::options::Options;
use crate::people::show_people;
use crate::{local, start};

pub fn run(options: &Options, link: &str) -> Result<(), OsError> {
    let themes = start::load_themes(options)?;
    let link: Link = link.parse()?;
    let window = local::new_window(options, format!("SalmOS at {}", link.address))?;
    let transport = NetworkTransport::connect(&link, &options.name)?;
    transport.on_wake(window.waker());
    let mut remote = RemoteDesktop::new(Box::new(transport))?;
    let theme = options.theme.clone();
    let mut looking_at = None;

    window.run(themes, move |event| {
        if let UiEvent::Message(message) = event {
            remote.send(message)?;
        }
        if !remote.poll()? {
            return Ok(News::default());
        }
        let mut desktop = remote.desktop().clone();
        if desktop.focused != looking_at {
            looking_at = desktop.focused.clone();
            remote.look_at(looking_at.clone())?;
        }
        show_people(&mut desktop, remote.people());
        if let Some(theme) = &theme {
            desktop.theme = theme.clone();
        }
        Ok(News { desktop: Some(desktop), found: None })
    })
}
