//! What the host published last of one part, in the forms that go to the viewers. The main thread only leaves the
//! desktop here. The rest is made on a background thread, and once for all viewers.

use std::sync::Arc;

use os_core::Desktop;
use os_core::remote::{WIRE, replace_pictures};
use serde_json::Value;
use tokio::sync::OnceCell;

use super::pictures::Shot;

#[derive(Clone, Default)]
pub(super) struct Published {
    pub desktop: Arc<Desktop>,
    now: Arc<OnceCell<State>>,
    /// For viewers that know no pictures on their own.
    old: Arc<OnceCell<State>>,
    /// The pictures of the desktop before. Most are the same again.
    before: Vec<Arc<Shot>>,
}

#[derive(Clone, Default)]
pub(super) struct State {
    pub json: Arc<Value>,
    /// The large pictures, which are only names in the JSON.
    pub pictures: Vec<Arc<Shot>>,
}

impl Published {
    pub fn next(&self, desktop: Desktop) -> Self {
        let before = self.now.get().map_or(&self.before, |state| &state.pictures).clone();
        Published { desktop: desktop.into(), before, ..Published::default() }
    }

    /// The state for a viewer with this [`WIRE`]. `None` when it can't be written.
    pub async fn state(&self, wire: u32) -> Option<State> {
        let (desktop, before) = (self.desktop.clone(), self.before.clone());
        let is_old = wire < WIRE;
        let cell = if is_old { &self.old } else { &self.now };
        let write = || async {
            let work = move || if is_old { whole(&desktop) } else { named(&desktop, &before) };
            tokio::task::spawn_blocking(work).await.ok().flatten().ok_or(())
        };
        cell.get_or_try_init(write).await.ok().cloned()
    }
}

/// With every picture in the JSON.
fn whole(desktop: &Desktop) -> Option<State> {
    let json = Arc::new(serde_json::to_value(desktop).ok()?);
    Some(State { json, pictures: Vec::new() })
}

fn named(desktop: &Desktop, before: &[Arc<Shot>]) -> Option<State> {
    let mut desktop = desktop.clone();
    let mut pictures: Vec<Arc<Shot>> = Vec::new();
    replace_pictures(&mut desktop, |picture| {
        let known = pictures.iter().chain(before).find(|shot| shot.shows(&picture)).cloned();
        let shot = known.unwrap_or_else(|| Arc::new(Shot::new(picture.clone())));
        let place = shot.name.in_place_of(&picture);
        pictures.push(shot);
        place
    });
    Some(State { pictures, ..whole(&desktop)? })
}
