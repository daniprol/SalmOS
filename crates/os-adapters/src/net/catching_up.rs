//! What one viewer has already, and what it gets next.
//!
//! There is no queue of changes. When something is new and the viewer can take it, it gets the difference between what it
//! has and what is there now. So a slow one skips what happened in between, and never sees something old.
//!
//! - A viewer says what it has got ([`NetPacket::Got`]). While too much is on the way, it gets nothing new. With an
//!   older viewer, only the connection itself slows the host down.
//! - Large pictures go before the change that needs them, each once. After one, there is a short rest.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use os_core::remote::PictureName;
use os_core::{Desktop, NetPacket, People, UiNode};
use tokio::time::Instant;

use super::connection::Goodbye;
use super::diff::{diff, simple_diff};
use super::packing::{Packet, pack};
use super::published::{Published, State};

/// How many bytes can be on the way before the next change waits. A letter that somebody types never waits behind more
/// than that and one picture.
const MOST_ON_THE_WAY: usize = 64 * 1024;
/// A moving web page brings up to 34 pictures a second. So many look the same, and need half of the bytes.
const REST: Duration = Duration::from_millis(50);
/// A viewer that doesn't say for so long that something arrived is gone.
const PATIENCE: Duration = Duration::from_secs(30);

pub(super) struct Viewer {
    /// See [`os_core::remote::WIRE`].
    wire: u32,
    is_subscribed: bool,
    wants_pictures: bool,
    /// `None` when it has nothing yet, and then it gets everything.
    has: Option<(Arc<Desktop>, State)>,
    /// The version of that.
    version: u64,
    pictures: HashSet<PictureName>,
    people: People,
    on_the_way: VecDeque<Sent>,
    /// The last picture was a moment ago.
    rests_until: Option<Instant>,
    /// Something new waits for the end of that rest.
    is_behind: bool,
}

struct Sent {
    version: u64,
    bytes: usize,
    at: Instant,
}

impl Viewer {
    pub fn new(wire: u32) -> Self {
        Viewer {
            wire,
            is_subscribed: false,
            wants_pictures: false,
            has: None,
            version: 0,
            pictures: HashSet::new(),
            people: People::new(),
            on_the_way: VecDeque::new(),
            rests_until: None,
            is_behind: false,
        }
    }

    /// It wants everything, from the beginning.
    pub fn subscribe(&mut self, pictures: bool) {
        let (wire, version) = (self.wire, self.version);
        *self =
            Viewer { is_subscribed: true, wants_pictures: pictures, version, ..Viewer::new(wire) };
    }

    pub fn got(&mut self, version: u64) {
        while self.on_the_way.front().is_some_and(|sent| sent.version <= version) {
            self.on_the_way.pop_front();
        }
    }

    /// When to call [`Viewer::next`] again although nothing is new.
    pub fn wants_a_look_at(&self) -> Option<Instant> {
        let rested = self.rests_until.filter(|_| self.is_behind);
        let gone = self.on_the_way.front().map(|sent| sent.at + PATIENCE);
        rested.into_iter().chain(gone).min()
    }

    /// The packets that bring it to what is there now. None when it has that, or can't take more yet.
    /// `people` are the others, by what they look at.
    pub async fn next(
        &mut self,
        published: &Published,
        people: People,
    ) -> Result<Vec<Packet>, Goodbye> {
        let now = Instant::now();
        if self.on_the_way.front().is_some_and(|sent| now >= sent.at + PATIENCE) {
            return Err("the connection is too slow");
        }
        let bytes: usize = self.on_the_way.iter().map(|sent| sent.bytes).sum();
        self.is_behind = self.rests_until.is_some_and(|end| now < end);
        if !self.is_subscribed || self.is_behind || bytes > MOST_ON_THE_WAY {
            return Ok(Vec::new());
        }
        let mut packets = Vec::new();
        if !self.has.as_ref().is_some_and(|(has, _)| Arc::ptr_eq(has, &published.desktop)) {
            self.desktop(published, now, &mut packets).await?;
        }
        self.others(people, &mut packets)?;
        Ok(packets)
    }

    async fn desktop(
        &mut self,
        published: &Published,
        now: Instant,
        packets: &mut Vec<Packet>,
    ) -> Result<(), Goodbye> {
        let state = published.state(self.wire).await.ok_or(NOT_WRITTEN)?;
        let version = self.version + 1;
        let packet = match &self.has {
            None => {
                let desktop = state.json.as_ref().clone();
                Some(NetPacket::Snapshot { version, desktop })
            }
            Some((_, has)) => {
                let find = if self.wire == 0 { simple_diff } else { diff };
                let ops = find(&has.json, &state.json);
                (!ops.is_empty()).then_some(NetPacket::Patch { version, ops })
            }
        };
        if let Some(packet) = packet {
            if self.wants_pictures {
                self.pictures(&state, now, packets).await?;
            }
            packets.push(self.write(&packet)?);
            self.version = version;
            if self.wire > 0 {
                let bytes = packets.iter().map(Packet::len).sum();
                self.on_the_way.push_back(Sent { version, bytes, at: now });
            }
        }
        self.has = Some((published.desktop.clone(), state));
        Ok(())
    }

    /// The pictures that it doesn't have. It keeps only those of its desktop, so the others are forgotten here too.
    async fn pictures(
        &mut self,
        state: &State,
        now: Instant,
        packets: &mut Vec<Packet>,
    ) -> Result<(), Goodbye> {
        let had = std::mem::take(&mut self.pictures);
        for shot in &state.pictures {
            if !self.pictures.insert(shot.name) || had.contains(&shot.name) {
                continue;
            }
            let shot = shot.clone();
            let packet = tokio::task::spawn_blocking(move || shot.packet()).await;
            if let Some(packet) = packet.map_err(|_| NOT_WRITTEN)? {
                packets.push(Packet::Binary(packet));
                self.rests_until = Some(now + REST);
            }
        }
        Ok(())
    }

    fn others(&mut self, people: People, packets: &mut Vec<Packet>) -> Result<(), Goodbye> {
        let before = std::mem::replace(&mut self.people, people.clone());
        let gone = before.keys().filter(|name| !people.contains_key(*name));
        let gone: People = gone.map(|name| (name.clone(), None)).collect();
        let moved = people.into_iter().filter(|(name, window)| before.get(name) != Some(window));
        for (name, window_id) in gone.into_iter().chain(moved) {
            packets.push(self.write(&NetPacket::Presence { name, window_id })?);
        }
        Ok(())
    }

    fn write(&self, packet: &NetPacket) -> Result<Packet, Goodbye> {
        let text = serde_json::to_string(packet).map_err(|_| NOT_WRITTEN)?;
        Ok(if self.wire == 0 { Packet::Text(text.into()) } else { pack(text) })
    }
}

pub(super) const NOT_WRITTEN: Goodbye = "the host could not write a packet";

/// What the others look at. A window that this viewer doesn't have is none of its business.
pub(super) fn who_looks(people: &People, own_name: &str, desktop: &Desktop) -> People {
    let is_shown = |window: &String| has_window(desktop, window);
    let others = people.iter().filter(|(name, _)| *name != own_name);
    let others = others.filter(|(_, window)| window.as_ref().is_some_and(is_shown));
    others.map(|(name, window)| (name.clone(), window.clone())).collect()
}

pub(super) fn has_window(desktop: &Desktop, id: &str) -> bool {
    desktop.windows.iter().filter_map(UiNode::id).any(|it| it == id)
}

#[cfg(test)]
mod tests;
