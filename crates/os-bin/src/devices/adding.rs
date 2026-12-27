//! A new device. One computer shows three words, the person types them on the other one, and says on the first
//! that it is theirs. See [`os_adapters::net::pairing`] for what goes over the network.

use std::sync::mpsc::{Receiver, channel};
use std::thread;

use os_adapters::net::{Introduction, KnownDevice, Paired, pairing};
use os_core::{Baggage, OsError, Pairing, tr};
use os_engine::runtime::Runtime;

use super::Devices;
use crate::sharing::Sharing;

/// The answer comes from a thread of its own. Dropping it ends the search.
pub(super) struct Joining {
    result: Receiver<Result<Paired, OsError>>,
    _cancel: pairing::Cancel,
}

impl Devices {
    pub(super) fn show_words(
        &mut self,
        runtime: &mut Runtime,
        sharing: &mut Sharing,
    ) -> Result<(), OsError> {
        self.stop_adding(sharing);
        let words = pairing::new_words()?;
        let address = sharing.offer(&words)?;
        runtime.set_pairing(Pairing::Shows { words, address });
        Ok(())
    }

    pub(super) fn join(
        &mut self,
        typed: &str,
        runtime: &Runtime,
        sharing: &mut Sharing,
    ) -> Result<(), OsError> {
        self.stop_adding(sharing);
        let me = self.introduce(runtime, sharing.port()?);
        let (cancel, cancelled) = pairing::cancel();
        let (sender, result) = channel();
        let (typed, wake) = (typed.to_string(), self.wake.clone());
        let search = move || {
            // It fails when the person doesn't wait any more.
            let _ = sender.send(pairing::join(&typed, &me, cancelled));
            wake();
        };
        thread::Builder::new()
            .name("salmos-join".into())
            .spawn(search)
            .map_err(|error| OsError::Network(error.to_string()))?;
        self.joining = Some(Joining { result, _cancel: cancel });
        Ok(())
    }

    /// The other computer is let in before it hears the yes, because it comes at once.
    pub(super) fn accept(
        &mut self,
        brings: Baggage,
        runtime: &mut Runtime,
        sharing: &mut Sharing,
    ) -> Result<(), OsError> {
        let gone = || OsError::Network(tr("The other computer is gone").into());
        let asking = self.asking.take().filter(|asking| !asking.is_over()).ok_or_else(gone)?;
        let name = self.keep(asking.paired(), runtime, sharing)?;
        let me = self.introduce(runtime, sharing.port()?);
        asking.accept(me, brings);
        self.stop_adding(sharing);
        runtime.set_pairing(Pairing::Done { name });
        Ok(())
    }

    pub(super) fn stop_adding(&mut self, sharing: &mut Sharing) {
        (self.asking, self.joining) = (None, None);
        sharing.end_offer();
    }

    /// Looks whether something came of the words.
    pub(super) fn go_on_adding(
        &mut self,
        runtime: &mut Runtime,
        sharing: &mut Sharing,
    ) -> Result<(), OsError> {
        if let Some(asking) = sharing.asking() {
            let (name, system) = (asking.who.name.clone(), asking.who.system.clone());
            let address = asking.address.clone();
            runtime.set_pairing(Pairing::Asks { name, system, address });
            self.asking = Some(asking);
        }
        let failed = |reason: &str| Pairing::Failed { reason: reason.into() };
        match runtime.pairing() {
            Pairing::Asks { .. } if self.asking.as_ref().is_none_or(|it| it.is_over()) => {
                self.stop_adding(sharing);
                runtime.set_pairing(failed(tr("The other computer is gone")));
            }
            Pairing::Shows { .. } if !sharing.is_offering() => {
                self.stop_adding(sharing);
                runtime.set_pairing(failed(tr("The words are over. Show new ones")));
            }
            _ => {}
        }
        let result = self.joining.as_ref().and_then(|joining| joining.result.try_recv().ok());
        let Some(result) = result else { return Ok(()) };
        self.stop_adding(sharing);
        match result {
            Ok(paired) => {
                let (id, brings) = (paired.who.id.clone(), paired.brings);
                let name = self.keep(paired, runtime, sharing)?;
                if !brings.is_empty() {
                    self.wanted.insert(id, brings);
                }
                runtime.set_pairing(Pairing::Done { name });
            }
            Err(OsError::Network(reason)) => runtime.set_pairing(failed(&reason)),
            Err(error) => runtime.set_pairing(failed(&error.to_string())),
        }
        Ok(())
    }

    /// The device may come in from now on. Returns its name here.
    fn keep(
        &mut self,
        paired: Paired,
        runtime: &mut Runtime,
        sharing: &mut Sharing,
    ) -> Result<String, OsError> {
        let Paired { who, address, token, .. } = paired;
        // An older connection to it has another secret.
        self.links.remove(&who.id);
        self.keys.keep(&who.id, KnownDevice { address, token })?;
        let device = runtime.add_device(&who.id, &who.name)?;
        sharing.follow(runtime, self);
        Ok(device.name)
    }

    fn introduce(&self, runtime: &Runtime, port: u16) -> Introduction {
        let system = match std::env::consts::OS {
            "linux" => "Linux",
            "macos" => "macOS",
            "windows" => "Windows",
            other => other,
        };
        let (id, name) = (self.id.clone(), runtime.device_name().into());
        Introduction { id, name, system: system.into(), port }
    }
}
