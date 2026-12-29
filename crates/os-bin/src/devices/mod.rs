//! The person's other computers: a connection to each of them that comes back by itself, and what the person
//! wants from them. The engine keeps their names, see [`Runtime::devices`], and nothing else about the network.
//!
//! Every device connects to every other one. So each shows the questions of all agents, and any of them can be
//! turned off.
//!
//! - `adding`: a new device, with three words.
//! - `screen`: what is on the screen here, which can be the desktop of another device.

mod adding;
mod screen;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use os_adapters::net::{Access, Asking, DeviceKeys, Identity, KnownDevice, Link, Stay};
use os_core::{Baggage, Desktop, Device, DeviceAgent, DeviceNow, OsError, Pairing, Role, Scope};
use os_engine::runtime::{DeviceWish, Runtime};

use crate::sharing::Sharing;
use adding::Joining;

pub struct Devices {
    keys: DeviceKeys,
    /// The id of this computer.
    id: String,
    wake: Arc<dyn Fn() + Send + Sync>,
    links: BTreeMap<String, Stay>,
    /// The names of those that were connected to this computer the last time.
    here: BTreeSet<String>,
    /// What the person wants to bring here, by the device that has it.
    wanted: BTreeMap<String, Baggage>,
    /// A computer that knows the words waits for a yes.
    asking: Option<Asking>,
    /// The person typed the words of another computer.
    joining: Option<Joining>,
    /// The device whose desktop is on this screen, and its last picture.
    visited: Option<(String, Desktop)>,
    /// Goes up when the screen may look different.
    version: u64,
}

impl Devices {
    pub fn new(keys: DeviceKeys, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, OsError> {
        Ok(Devices {
            id: keys.identity().id()?,
            keys,
            wake,
            links: BTreeMap::new(),
            here: BTreeSet::new(),
            wanted: BTreeMap::new(),
            asking: None,
            joining: None,
            visited: None,
            version: 0,
        })
    }

    pub fn identity(&self) -> Identity {
        self.keys.identity().clone()
    }

    /// The devices may come in, and are like the person here.
    pub fn accesses(&self, runtime: &Runtime) -> Vec<Access> {
        let access = |device: &Device| {
            Some(Access {
                token: self.keys.get(&device.id)?.token.clone(),
                role: Role::Owner,
                scope: Scope::Desktop,
                title: String::new(),
                name: Some(device.name.clone()),
                screen: Some(device.id.clone()).filter(|id| runtime.is_screen(id)),
            })
        };
        runtime.devices().iter().filter_map(access).collect()
    }

    #[cfg(feature = "gui")]
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Does what the person wants, and tells the desktop how the devices are. Call it before
    /// [`Sharing::publish`]. Returns whether something is different now.
    pub fn step(&mut self, runtime: &mut Runtime, sharing: &mut Sharing) -> Result<bool, OsError> {
        let before = (self.version, runtime.version());
        while let Some(wish) = runtime.take_device_wish() {
            if let Err(error) = self.fulfil(wish, runtime, sharing) {
                self.stop_adding(sharing);
                runtime.set_pairing(Pairing::Failed { reason: error.to_string() });
            }
        }
        self.go_on_adding(runtime, sharing)?;
        self.follow_list(runtime);
        self.listen(runtime)?;
        while let Some(fetch) = sharing.fetch() {
            // It fails when the device is gone again.
            let _ = fetch.answer.send(runtime.pack(fetch.what));
        }
        let here = sharing.devices();
        let known: Vec<_> =
            runtime.devices().iter().map(|it| (it.id.clone(), it.name.clone())).collect();
        for (id, name) in known {
            if !here.contains(&name) {
                runtime.end_screen(&id);
            } else if !self.here.contains(&name)
                && let Some(link) = self.links.get(&id)
            {
                // It has just come, so it is on.
                link.try_now();
            }
        }
        self.here = here;
        Ok(before != (self.version, runtime.version()))
    }

    fn fulfil(
        &mut self,
        wish: DeviceWish,
        runtime: &mut Runtime,
        sharing: &mut Sharing,
    ) -> Result<(), OsError> {
        match wish {
            DeviceWish::Show => self.show_words(runtime, sharing),
            DeviceWish::Join(typed) => self.join(&typed, runtime, sharing),
            DeviceWish::Accept(brings) => self.accept(brings, runtime, sharing),
            DeviceWish::Stop => {
                self.stop_adding(sharing);
                Ok(())
            }
            DeviceWish::Visit(id) => {
                // Without a picture there is nothing to look at.
                if let Some(desktop) = self.links.get(&id).and_then(Stay::desktop) {
                    self.visited = Some((id, desktop.clone()));
                    self.version += 1;
                }
                Ok(())
            }
            DeviceWish::Take(id, what) => {
                self.wanted.insert(id, what);
                Ok(())
            }
        }
    }

    /// Connects to every device on the list, and forgets the others.
    fn follow_list(&mut self, runtime: &Runtime) {
        let is_known = |id: &str| runtime.devices().iter().any(|device| device.id == id);
        // A secret that can't be deleted lets nobody in, because only the list decides.
        let _ = self.keys.keep_only(is_known);
        self.links.retain(|id, _| is_known(id));
        if self.visited.as_ref().is_some_and(|(id, _)| !is_known(id)) {
            self.leave();
        }
        for device in runtime.devices() {
            if !self.links.contains_key(&device.id)
                && let Some(link) = self.keys.link(&device.id)
            {
                let stay = Stay::new(link, runtime.device_name(), self.wake.clone());
                self.links.insert(device.id.clone(), stay);
            }
        }
    }

    /// Handles what arrived from the devices.
    fn listen(&mut self, runtime: &mut Runtime) -> Result<(), OsError> {
        for (id, stay) in &mut self.links {
            if stay.poll() {
                self.version += 1;
                let Link { address, token, .. } = stay.link().clone();
                // Without the new address, the next start looks for it again.
                let _ = self.keys.keep(id, KnownDevice { address, token });
                if let (Some((visited, picture)), Some(new)) = (&mut self.visited, stay.desktop())
                    && visited == id
                {
                    *picture = new.clone();
                }
            }
            let now = stay.desktop().map(how_it_is).unwrap_or_default();
            let now = DeviceNow { is_other_version: stay.is_other_version(), ..now };
            runtime.set_device_now(id, now)?;
            let Some(remote) = stay.remote() else { continue };
            if let Some(what) = self.wanted.remove(id) {
                // It fails when the connection breaks now, and then the person sees that nothing came.
                let _ = remote.fetch(what);
            }
            if let Some(package) = remote.take_package() {
                let device = runtime.devices().iter().find(|device| device.id == *id);
                let name = device.map(|device| device.name.clone()).unwrap_or_default();
                runtime.unpack(&package, &name);
            }
        }
        let shown = self.shown_device().map(String::from);
        for (id, stay) in &mut self.links {
            stay.watch(shown.as_ref() == Some(id));
        }
        Ok(())
    }

    /// The person comes back to their own desktop.
    fn leave(&mut self) {
        self.visited = None;
        self.version += 1;
    }
}

fn how_it_is(desktop: &Desktop) -> DeviceNow {
    let agent = match (desktop.questions.is_empty(), desktop.agent.working()) {
        (false, _) => DeviceAgent::Asks,
        (true, Some(_)) => DeviceAgent::Works,
        (true, None) => DeviceAgent::Rests,
    };
    DeviceNow { is_on: true, windows: desktop.windows.len(), agent, ..DeviceNow::default() }
}
