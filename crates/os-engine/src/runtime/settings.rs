//! Changes the settings, and passes keys on to where they are kept.

use os_core::language::speak;
use os_core::{Actor, Message, OsError, Settings, tr, tr_with};
use serde_json::{Value, json};

use super::shortcuts::KeyChange;
use super::sizes::check_sizes;
use super::{Cause, Runtime};
use crate::desktop::{Window, text};
use crate::jobs::JobResult;
use crate::permissions::may_send;

/// The name of the settings among the store's values.
const SETTINGS: &str = "settings";
/// The message with a key for another service.
pub(super) const SECRET: &str = "os.secret";

impl Runtime {
    /// Settings that this version can't read are the defaults again.
    pub(super) fn load_settings(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(SETTINGS)?;
        self.settings =
            saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();
        self.speak();
        self.windows.set_sizes(self.settings.sizes);
        self.read_servers();
        Ok(())
    }

    /// From now on, everything is in the language of the settings.
    pub(super) fn speak(&self) {
        speak(self.settings.language.unwrap_or(self.computer_language));
    }

    /// `os.setting`: the value is in `value`, or in `checked` when it comes from a checkbox.
    pub(crate) fn change_setting(&mut self, message: &Message) -> Result<(), OsError> {
        let key = text(message, "key")?;
        let value = message.payload.get("value").or_else(|| message.payload.get("checked"));
        let value = value.ok_or_else(|| OsError::Invalid("the message needs `value`".into()))?;
        match KeyChange::read(&message.msg_type, &message.payload) {
            Some(change) => self.change_shortcuts(change)?,
            None => self.settings = with_setting(&self.settings, key, value)?,
        }
        self.speak();
        self.windows.set_sizes(self.settings.sizes);
        if !self.settings.clipboard {
            self.copied = None;
        }
        self.save_settings()?;
        // Also when nothing is different, because the person wants to try again.
        if key.starts_with("agent") {
            self.try_agent();
        }
        if key.starts_with("outside") {
            self.follow_door();
        }
        if key.starts_with("online") {
            self.go_online();
        }
        Ok(())
    }

    /// Takes the way to the server that the settings name.
    pub(super) fn go_online(&mut self) {
        self.online = self.go_online.as_ref().and_then(|connect| connect(&self.settings.online));
    }

    pub(crate) fn save_settings(&mut self) -> Result<(), OsError> {
        self.judge_tools();
        self.store.set_value(SETTINGS, &json!(self.settings))
    }

    /// `os.secret`: keeps the key in `value` under a name, or forgets it when the text is empty.
    /// Only the name goes on the event bus. The work is done on a background thread.
    pub(super) fn keep_secret(&mut self, mut message: Message) -> Result<(), OsError> {
        let key = message.payload.get_mut("value").map(Value::take);
        self.log(message.clone())?;
        if !may_send(&message.actor, SECRET) {
            return Err(OsError::Denied("only the person at this computer can enter a key".into()));
        }
        let name = text(&message, "name")?.to_string();
        let key = key.as_ref().and_then(Value::as_str).map(|key| key.trim().to_string());
        let key = key.ok_or_else(|| OsError::Invalid("the message needs `value`".into()))?;
        if Self::is_new_server(&name) {
            return self.add_server(key, false);
        }
        let secrets = self.secrets.as_ref();
        let secrets = secrets
            .ok_or_else(|| OsError::Denied(tr("this SalmOS has no place for keys").into()))?;
        let (keep, is_there, same_name) = (secrets.keep.clone(), !key.is_empty(), name.clone());
        self.jobs.spawn(
            move || keep(&same_name, &key),
            move |result| {
                let result = result.unwrap_or_else(|crash| Err(OsError::Store(crash)));
                JobResult::Secret { name, is_there, result }
            },
        );
        Ok(())
    }

    /// The names say only what really is there.
    pub(crate) fn secret_kept(
        &mut self,
        name: String,
        is_there: bool,
        result: Result<(), OsError>,
    ) {
        self.version += 1;
        if let Err(error) = result {
            return self.show_error(
                "",
                tr_with(
                    "The key for {name} was not kept. {error}",
                    &[("name", &name), ("error", &error)],
                ),
            );
        }
        if let Some(secrets) = &mut self.secrets {
            secrets.names.retain(|known| *known != name);
            secrets.names.extend(is_there.then(|| name.clone()));
        }
        self.service_key_kept(&name, is_there);
        self.look_at_other_agents();
        if self.is_key_of_agent(&name) {
            self.try_agent();
        }
        self.tell_secret_kept(&name, is_there);
    }

    /// Goes to the private apps that understand `secret_kept`, so that one that waits for a password can go on. They hear
    /// its name, never what it is.
    fn tell_secret_kept(&mut self, name: &str, is_there: bool) {
        let is_told = |window: &&Window| window.app.is_private() && window.wants("secret_kept");
        let windows = self.windows.iter().filter(is_told);
        let ids: Vec<String> = windows.map(|window| window.id.clone()).collect();
        if !ids.is_empty() {
            // They look at the names of all keys then.
            self.observe();
        }
        for id in ids {
            let payload = json!({ "name": name, "is_there": is_there });
            self.enqueue(
                Message::new(Actor::System, &id, "secret_kept", payload),
                Cause::PartOf(None),
            );
        }
    }
}

/// The settings with one of them changed. The key must exist, and the value must fit.
pub(super) fn with_setting(
    settings: &Settings,
    key: &str,
    value: &Value,
) -> Result<Settings, OsError> {
    let mut all = json!(settings);
    let place = all.pointer_mut(&format!("/{}", key.replace('.', "/")));
    let place = place.ok_or_else(|| OsError::Invalid(format!("there is no setting `{key}`")))?;
    *place = value.clone();
    let new: Settings = serde_json::from_value(all)
        .map_err(|error| OsError::Invalid(format!("`{key}`: {error}")))?;
    check_sizes(&new)?;
    if Settings::is_too_much_about_you(&new.about_you) {
        let most = Settings::MAX_ABOUT_YOU;
        return Err(OsError::Invalid(format!("`{key}` can have {most} letters")));
    }
    Ok(new)
}
