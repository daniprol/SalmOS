//! What stays of the app for the next start. No conversation is in it, and no name of anybody but of
//! those whom the person ignores.

use os_core::Network;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::model::{Model, Page, Place, Spot};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    networks: Vec<KeptPlace>,
    ignored: Vec<String>,
    hides_comings: bool,
    hides_people: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct KeptPlace {
    network: Network,
    starts: bool,
    channels: Vec<KeptChannel>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct KeptChannel {
    name: String,
    has_agent: bool,
}

/// The names of the fields of [`Kept`].
pub const REMEMBERED: [&str; 4] = ["networks", "ignored", "hides_comings", "hides_people"];

impl Model {
    pub fn keeps(&self) -> Value {
        let networks = self.places.iter().map(|place| {
            let channels = place
                .rooms
                .iter()
                .filter(|room| room.is_wanted)
                .map(|room| KeptChannel { name: room.name.clone(), has_agent: room.has_agent });
            KeptPlace {
                network: place.network.clone(),
                starts: place.starts,
                channels: channels.collect(),
            }
        });
        json!(Kept {
            networks: networks.collect(),
            ignored: self.ignored.clone(),
            hides_comings: self.hides_comings,
            hides_people: self.hides_people,
        })
    }

    pub fn restore(&mut self, kept: &Value) {
        // Undo gives an empty model, and then everything stays.
        if kept.get("networks").is_none() {
            return;
        }
        let Ok(kept) = serde_json::from_value::<Kept>(kept.clone()) else { return };
        self.places = Vec::new();
        for KeptPlace { network, starts, channels } in kept.networks {
            let mut place = Place::new(network, starts);
            for channel in channels {
                let room = place.open(&channel.name);
                place.rooms[room].is_wanted = true;
                place.rooms[room].has_agent = channel.has_agent;
            }
            self.places.push(place);
        }
        self.page = Page::Talk;
        (self.ignored, self.hides_comings) = (kept.ignored, kept.hides_comings);
        self.hides_people = kept.hides_people;
        self.at = Spot::default();
        // Rather the first channel than what its server says.
        if self.places.first().is_some_and(|place| place.rooms.len() > 1) {
            self.at.room = 1;
        }
    }
}
