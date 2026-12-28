//! When the outlines around what an agent changed come and go. The desktop says which parts they are, and this screen
//! shows each change once: the outlines come in at once, stay long enough to be read, and go away by themselves or
//! as soon as the person uses the window.

use std::collections::BTreeMap;

use os_core::Desktop;

use super::{Controller, Input, Scene, find};

const COMES_MS: u64 = 180;
const STAYS_MS: u64 = 2200;
const GOES_MS: u64 = 450;
/// Between two pictures while they come or go.
const FRAME_MS: u64 = 33;

#[derive(Default)]
pub struct Outlining {
    /// The latest turn that this screen knows. `None` before it saw a desktop: what was changed earlier is no news.
    turn: Option<u64>,
    /// When the outlines in a window began.
    since_ms: BTreeMap<String, u64>,
    due_ms: Option<u64>,
}

impl Controller {
    /// Sets how strong the outlines of each window are now.
    pub(super) fn follow_outlined(&mut self, desktop: &Desktop, now_ms: u64) {
        let Outlining { turn, since_ms, due_ms } = &mut self.outlining;
        let known = *turn.get_or_insert_with(|| latest(desktop));
        let is_new = |id: &String| desktop.outlined[id].turn > known;
        since_ms
            .extend(desktop.outlined.keys().filter(|id| is_new(id)).map(|id| (id.clone(), now_ms)));
        *turn = Some(known.max(latest(desktop)));
        since_ms.retain(|id, since| {
            let is_open = desktop.outlined.contains_key(id) && find::window(desktop, id).is_some();
            is_open && now_ms < *since + COMES_MS + STAYS_MS + GOES_MS
        });
        self.view.outlined =
            since_ms.iter().map(|(id, since)| (id.clone(), strength(now_ms - since))).collect();
        *due_ms = since_ms.values().map(|since| since + next_change(now_ms - since)).min();
    }

    /// Whoever uses a window has seen what is new there, or wants to see what is below the outlines.
    pub(super) fn end_outlines(&mut self, input: &Input, scene: Scene) {
        let window = match input {
            Input::MouseDown { x, y, .. } => {
                let frames = scene.layout.windows.iter().rev().filter_map(|boxes| boxes.first());
                frames.filter(|frame| frame.rect.contains(*x, *y)).map(|it| it.window).next()
            }
            Input::Key { .. } | Input::Text(_) => {
                self.view.focus.as_ref().map(|focus| focus.window.as_str())
            }
            _ => None,
        };
        if let Some(since) = window.and_then(|id| self.outlining.since_ms.get_mut(id)) {
            *since = scene.now_ms.saturating_sub(COMES_MS + STAYS_MS).min(*since);
        }
    }

    /// When the screen has to be drawn again to go on with the outlines.
    pub fn outline_due_ms(&self) -> Option<u64> {
        self.outlining.due_ms
    }
}

fn latest(desktop: &Desktop) -> u64 {
    desktop.outlined.values().map(|it| it.turn).max().unwrap_or_default()
}

/// From nothing to 1 and back to nothing. It is fast at first, so that it feels like an answer.
fn strength(age_ms: u64) -> f32 {
    let left = (COMES_MS + STAYS_MS + GOES_MS).saturating_sub(age_ms);
    let share = (age_ms as f32 / COMES_MS as f32).min(left as f32 / GOES_MS as f32).min(1.0);
    1.0 - (1.0 - share).powi(2)
}

fn next_change(age_ms: u64) -> u64 {
    let is_still = (COMES_MS..COMES_MS + STAYS_MS).contains(&age_ms);
    if is_still { COMES_MS + STAYS_MS } else { age_ms + FRAME_MS }
}
