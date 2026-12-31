//! The apps that come with the OS and are written in Rust.
//!
//! They all have the same shape: a small model, an `update` that returns commands, a view
//! made of [`widgets`], and [`LuaHooks`] so that an agent can change them while they run.
//! Read `file_manager/` first: once you know Files, you know how the others are made.
//!
//! ```text
//! pub struct FileManager { model: Model, hooks: LuaHooks }
//!
//! impl App for FileManager {
//!     fn update(&mut self, msg: Message) -> Vec<Command> {
//!         // Code that an agent added for this message goes first.
//!         if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
//!             return commands;
//!         }
//!         self.model.update(&msg)
//!     }
//!     fn view(&self) -> UiNode {
//!         self.hooks.view(&self.state_json(), self.model.view())
//!     }
//! }
//! ```
//!
//! An app without a `Model` of its own has a method `handle` instead of `self.model.update`. The
//! commands for the desktop, such as [`widgets::open_app`] or [`widgets::change_setting`], come
//! from [`widgets`] too.
//!
//! Their models only say what a person is looking at: a folder, a tab, a few lines of output.
//! So they are not in the undo history. Undo after a delete brings the file back, instead of
//! moving the selection, and a click on a file or a tab never ends the undone future.

mod activity;
mod agents;
pub(crate) mod app_words;
mod bin;
pub(crate) mod browser;
mod chat;
pub(crate) mod drawer;
mod file_kinds;
mod file_manager;
mod history;
mod mail;
mod os_bar;
mod output;
pub(crate) mod people;
mod plain_text;
mod private_app;
mod schedule;
mod settings;
mod share;
mod talk;
mod terminal;
#[cfg(test)]
mod tests;
mod usage;
mod viewer;
pub(crate) mod widgets;

use os_core::{App, AppInfo, AppState, IconName, to_translate};
use serde_json::json;

use crate::desktop::BAR_ID;
use crate::lua::LuaHooks;
use crate::registry::Registry;

use activity::Activity;
use agents::Agents;
use bin::Bin;
use browser::Browser;
use chat::Chat;
use drawer::Drawer;
pub(crate) use file_kinds::{file_icon, is_viewable, opens_path};
use file_manager::FileManager;
pub(crate) use file_manager::size_text;
use history::History;
pub(crate) use mail::LETTER;
use mail::Mail;
use os_bar::OsBar;
use output::Output;
use people::People;
use schedule::Scheduled;
#[cfg(test)]
pub(crate) use settings::ABOUT_YOU;
use settings::Settings;
use share::Share;
pub(crate) use talk::OPEN_CARD;
use talk::Talk;
use terminal::Terminal;
use usage::Usage;
use viewer::Viewer;

pub(crate) const FILES_ID: &str = "files";
pub(crate) const BROWSER_ID: &str = "browser";
pub(crate) const MAIL_ID: &str = "mail";
pub(crate) const CHAT_ID: &str = "chat";
pub const DRAWER_ID: &str = "drawer";
pub(crate) const TERMINAL_ID: &str = "terminal";
pub(crate) const VIEWER_ID: &str = "viewer";
pub(crate) const SCHEDULE_ID: &str = "schedule";
pub(crate) const ACTIVITY_ID: &str = "activity";
pub(crate) const AGENTS_ID: &str = "agents";
pub(crate) const HISTORY_ID: &str = "history";
pub(crate) const USAGE_ID: &str = "usage";
const BIN_ID: &str = "bin";
pub(crate) const PEOPLE_ID: &str = "people";
pub(crate) const OUTPUT_ID: &str = "output";
pub(crate) const SHARE_ID: &str = "share";
pub(crate) const TALK_ID: &str = "talk";
pub(crate) const SETTINGS_ID: &str = "settings";

/// Whether a second window of an original app would only show the same again, because the app is about
/// the whole OS. Then the first one comes to the front.
pub(crate) fn needs_one_window(app_id: &str) -> bool {
    [
        MAIL_ID,
        CHAT_ID,
        DRAWER_ID,
        AGENTS_ID,
        SCHEDULE_ID,
        ACTIVITY_ID,
        HISTORY_ID,
        USAGE_ID,
        SETTINGS_ID,
        BIN_ID,
        PEOPLE_ID,
        SHARE_ID,
    ]
    .contains(&app_id)
}

/// Installs the built-in apps, in the order of their desktop icons.
pub fn add_built_in(registry: &mut Registry) {
    add(registry, FILES_ID, to_translate("Files"), IconName::Folder, || {
        Box::new(FileManager::default())
    });
    add(registry, VIEWER_ID, to_translate("Viewer"), IconName::Picture, || {
        Box::new(Viewer::default())
    });
    add(registry, BROWSER_ID, to_translate("Browser"), IconName::Globe, || {
        Box::new(Browser::default())
    });
    add(registry, MAIL_ID, to_translate("Mail"), IconName::Mail, || Box::new(Mail::default()));
    add(registry, CHAT_ID, "SalmIRC", IconName::Chat, || Box::new(Chat::default()));
    add(registry, TERMINAL_ID, to_translate("Terminal"), IconName::Terminal, || {
        Box::new(Terminal::default())
    });
    add(registry, DRAWER_ID, to_translate("App drawer"), IconName::Apps, || {
        Box::new(Drawer::default())
    });
    add(registry, AGENTS_ID, to_translate("Agents"), IconName::Agent, || {
        Box::new(Agents::default())
    });
    add(registry, SCHEDULE_ID, to_translate("Scheduled"), IconName::Calendar, || {
        Box::new(Scheduled::default())
    });
    add(registry, ACTIVITY_ID, to_translate("Activity"), IconName::Pulse, || {
        Box::new(Activity::default())
    });
    add(registry, HISTORY_ID, to_translate("History"), IconName::Clock, || {
        Box::new(History::default())
    });
    add(registry, USAGE_ID, to_translate("Usage"), IconName::Chart, || Box::new(Usage::default()));
    add(registry, SETTINGS_ID, to_translate("Settings"), IconName::Gear, || {
        Box::new(Settings::default())
    });
    add(registry, BIN_ID, to_translate("Bin"), IconName::Trash, || Box::new(Bin::default()));
    add(registry, PEOPLE_ID, to_translate("People"), IconName::Users, || {
        Box::new(People::default())
    });
    add(registry, TALK_ID, to_translate("Talk"), IconName::Chat, || Box::new(Talk::default()));
    add(registry, SHARE_ID, to_translate("Share a window"), IconName::Share, || {
        Box::new(Share::default())
    });
    add(registry, OUTPUT_ID, to_translate("Output"), IconName::Terminal, || {
        Box::new(Output::default())
    });
    add(registry, BAR_ID, to_translate("Taskbar"), IconName::Computer, || {
        Box::new(OsBar::default())
    });
}

/// The taskbar has no icon, because it is always there. The output has none, because the terminal
/// opens it. The dialog to share is about a window.
fn add(
    registry: &mut Registry,
    id: &str,
    title: &'static str,
    icon: IconName,
    make: fn() -> Box<dyn App>,
) {
    let (parts, tells) = (make().parts(), make().tells());
    let info = AppInfo { id: id.into(), title: title.into(), icon, has_card: false, parts, tells };
    registry.add(
        info,
        Box::new(move || Ok(make())),
        [BAR_ID, OUTPUT_ID, SHARE_ID, TALK_ID].contains(&id),
    );
}

/// What undo brings back of a built-in app: the patches, but not the model. The model that
/// `restore` gets after a new start is the one from `state_json`, and an app may use it.
fn patches_only(hooks: &LuaHooks) -> AppState {
    AppState { model: json!({}), patches: hooks.patches().to_vec() }
}
