//! The person's other computers: which ones there are, and how they are now.
//!
//! The engine knows only their names and how they are. The connections and secrets are up to the program around it,
//! as with the invitations. It asks for [`Runtime::take_device_wish`] again and again, and tells what came of it.

use std::collections::{BTreeMap, VecDeque};

use os_core::{Baggage, Device, DeviceInfo, DeviceNow, Message, OsError, Pairing, Scope, tr};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::Runtime;
use crate::desktop::text;

/// The name of the list among the store's values.
const DEVICES: &str = "devices";
const MAX_NAME: usize = 32;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Devices {
    /// The name of this computer.
    pub(super) own_name: String,
    pub(super) list: Vec<Device>,
    #[serde(skip)]
    now: BTreeMap<String, DeviceNow>,
    #[serde(skip)]
    pairing: Pairing,
    #[serde(skip)]
    wishes: VecDeque<DeviceWish>,
    /// What came from a device last, for people.
    #[serde(skip)]
    pub(super) note: String,
}

/// What the person wants from the network.
#[derive(Debug, Clone, PartialEq)]
pub enum DeviceWish {
    /// Show words for a new device.
    Show,
    /// The person typed the words of another computer, perhaps with its address.
    Join(String),
    /// The computer that asks is theirs, and this goes along to it.
    Accept(Baggage),
    /// It is not theirs, or the person left the page.
    Stop,
    /// Open the desktop of the device with this id.
    Visit(String),
    /// Bring this from the device to this computer.
    Take(String, Baggage),
}

/// Whether only the person at this computer may send it.
pub(crate) fn changes_devices(msg_type: &str) -> bool {
    matches!(
        msg_type,
        "os.add_device"
            | "os.join_device"
            | "os.answer_device"
            | "os.stop_pairing"
            | "os.change_device"
            | "os.remove_device"
            | "os.visit"
            | "os.take_from"
            | "os.save_settings"
            | "os.use_settings"
    )
}

impl Runtime {
    pub(super) fn load_devices(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(DEVICES)?;
        self.devices =
            saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();
        Ok(())
    }

    fn save_devices(&mut self) -> Result<(), OsError> {
        self.version += 1;
        self.store.set_value(DEVICES, &json!(self.devices))
    }

    /// The name of this computer for the others.
    pub fn device_name(&self) -> &str {
        &self.devices.own_name
    }

    /// Gives this computer a name, unless the person chose one.
    pub fn suggest_device_name(&mut self, name: &str) -> Result<(), OsError> {
        if self.devices.own_name.is_empty() {
            self.devices.own_name = clean_name(name).unwrap_or_else(|| "SalmOS".into());
            self.save_devices()?;
        }
        Ok(())
    }

    /// The person's other computers.
    pub fn devices(&self) -> &[Device] {
        &self.devices.list
    }

    pub(crate) fn device_info(&self) -> DeviceInfo {
        let others = self.devices.list.iter().map(|device| {
            let now = self.devices.now.get(&device.id).copied().unwrap_or_default();
            (device.clone(), DeviceNow { is_screen: self.is_screen(&device.id), ..now })
        });
        let (own_name, pairing) = (self.devices.own_name.clone(), self.devices.pairing.clone());
        let note = self.devices.note.clone();
        DeviceInfo { own_name, others: others.collect(), pairing, note }
    }

    pub fn take_device_wish(&mut self) -> Option<DeviceWish> {
        self.devices.wishes.pop_front()
    }

    pub fn pairing(&self) -> &Pairing {
        &self.devices.pairing
    }

    pub fn set_pairing(&mut self, pairing: Pairing) {
        if self.devices.pairing != pairing {
            self.devices.pairing = pairing;
            self.version += 1;
        }
    }

    /// Two computers know each other now. Returns the device with its name here, which nobody else has. One that
    /// was removed on the other side and comes back keeps its place.
    pub fn add_device(&mut self, id: &str, name: &str) -> Result<Device, OsError> {
        let now = (self.clock)();
        let name = self.free_name(name, id);
        let list = &mut self.devices.list;
        let index = list.iter().position(|it| it.id == id).unwrap_or(list.len());
        if index == list.len() {
            list.push(Device { id: id.into(), added_ms: now, ..Device::default() });
        }
        list[index].name = name;
        let device = list[index].clone();
        self.save_devices()?;
        Ok(device)
    }

    /// What the network knows about a device.
    pub fn set_device_now(&mut self, id: &str, now: DeviceNow) -> Result<(), OsError> {
        let time = (self.clock)();
        let old = self.devices.now.insert(id.into(), now).unwrap_or_default();
        if old == now {
            return Ok(());
        }
        self.version += 1;
        if old.is_on != now.is_on
            && let Some(device) = self.devices.list.iter_mut().find(|it| it.id == id)
        {
            device.seen_ms = Some(time);
            self.save_devices()?;
        }
        Ok(())
    }

    /// The messages of [`changes_devices`].
    pub(crate) fn change_devices(&mut self, message: &Message) -> Result<(), OsError> {
        let wish = match message.msg_type.as_str() {
            "os.add_device" => {
                // Guests would see the words too.
                if self.invites.iter().any(|invite| invite.scope == Scope::Desktop) {
                    let error = tr("Others can see this desktop now. Stop sharing it first");
                    self.set_pairing(Pairing::Failed { reason: error.into() });
                    return Ok(());
                }
                DeviceWish::Show
            }
            "os.join_device" => {
                let words = text(message, "words")?.trim();
                if words.is_empty() {
                    return Err(OsError::Invalid("the message needs `words`".into()));
                }
                self.set_pairing(Pairing::Joins);
                DeviceWish::Join(words.into())
            }
            "os.answer_device" => match message.payload["yes"] == true {
                true => DeviceWish::Accept(baggage(message)),
                false => DeviceWish::Stop,
            },
            "os.stop_pairing" => DeviceWish::Stop,
            "os.change_device" => return self.change_device(message),
            "os.remove_device" => {
                let id = self.device(text(message, "id")?)?.id.clone();
                self.end_screen(&id);
                self.devices.list.retain(|device| device.id != id);
                self.devices.now.remove(&id);
                return self.save_devices();
            }
            "os.visit" => DeviceWish::Visit(self.device(text(message, "id")?)?.id.clone()),
            _ => {
                let id = self.device(text(message, "id")?)?.id.clone();
                DeviceWish::Take(id, baggage(message))
            }
        };
        if wish == DeviceWish::Stop {
            self.set_pairing(Pairing::Nothing);
        }
        self.devices.wishes.push_back(wish);
        Ok(())
    }

    /// `os.change_device`: another name, or whether its agent asks here too. Without an `id` it is this computer.
    fn change_device(&mut self, message: &Message) -> Result<(), OsError> {
        let id = message.text("id").unwrap_or_default().to_string();
        let name = message.text("name").map(|name| {
            let no_name = || OsError::Invalid("a device needs a name with letters".into());
            clean_name(name).ok_or_else(no_name)
        });
        let name = name.transpose()?.map(|name| self.free_name(&name, &id));
        if id.is_empty() {
            self.devices.own_name = name.unwrap_or_else(|| self.devices.own_name.clone());
            return self.save_devices();
        }
        self.device(&id)?;
        let is_quiet = message.payload["quiet"].as_bool();
        for device in self.devices.list.iter_mut().filter(|device| device.id == id) {
            device.name = name.clone().unwrap_or_else(|| device.name.clone());
            device.is_quiet = is_quiet.unwrap_or(device.is_quiet);
        }
        self.save_devices()
    }

    pub(super) fn device(&self, id: &str) -> Result<&Device, OsError> {
        let device = self.devices.list.iter().find(|device| device.id == id);
        device.ok_or_else(|| OsError::Invalid(format!("there is no device `{id}`")))
    }

    /// The name, with a number when another device has it. [`Actor::Device`] needs that.
    fn free_name(&self, name: &str, id: &str) -> String {
        let is_free = |name: &String| {
            !self.devices.list.iter().any(|device| device.name == *name && device.id != id)
        };
        let numbered = (2..).map(|number| format!("{name} {number}"));
        std::iter::once(name.to_string()).chain(numbered).find(is_free).unwrap_or(name.into())
    }
}

fn baggage(message: &Message) -> Baggage {
    let has = |key: &str| message.payload[key] == true;
    Baggage { look: has("look"), apps: has("apps"), files: has("files") }
}

/// Letters, digits and a few signs, as the network allows them. `None` when nothing is left.
fn clean_name(name: &str) -> Option<String> {
    let kept = name.chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c));
    let kept: String = kept.take(MAX_NAME).collect();
    Some(kept.trim().to_string()).filter(|name| !name.is_empty())
}
