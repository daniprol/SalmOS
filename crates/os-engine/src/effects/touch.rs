//! What the person does on the picture of a web page: clicks, turns of the wheel and keys.
//!
//! It comes as `os.touch` and goes straight to the page. No app hears it and nothing remembers it,
//! because it can be a password. While the page is busy with a few of them, the next ones wait, so
//! that they arrive in order. Afterwards the picture follows the page until that stays the same.

use std::collections::HashMap;

use os_core::page::Touch;
use os_core::{Actor, Command, Message, OsError, PageAction};
use serde::Deserialize;

use super::Request;
use crate::apps::BROWSER_ID;
use crate::permissions::may_send;
use crate::runtime::Runtime;

/// How many new pictures a page gets after it opened or after a click when it never stops moving, like
/// a video. At full speed they last for ten minutes.
const MOST_PICTURES: u32 = 36_000;

/// For each window whose page was touched.
pub(crate) type Hands = HashMap<String, Hand>;

#[derive(Default)]
pub(crate) struct Hand {
    /// What the person did while the page was busy.
    waiting: Vec<Touch>,
    is_busy: bool,
    is_looking: bool,
    /// The person did something after the last look began, so that look can't know what follows.
    is_new: bool,
    pictures_left: u32,
    /// The window shows the picture of its page, and not the widgets.
    shows_picture: bool,
}

impl Hand {
    fn does(&mut self, touch: Touch) {
        self.expects_news();
        add(&mut self.waiting, touch);
    }

    fn expects_news(&mut self) {
        (self.pictures_left, self.is_new) = (MOST_PICTURES, true);
    }

    /// The window goes to another page, and the words that wait are not for that one.
    pub(super) fn forget(&mut self) {
        self.waiting.clear();
    }

    /// A look has ended. When it saw no change, the page has stopped, but not after something new.
    fn looked(&mut self, has_news: bool) {
        self.is_looking = false;
        if !has_news && !self.is_new {
            self.pictures_left = 0;
        }
    }
}

impl Runtime {
    pub(crate) fn touch_page(&mut self, message: &Message) -> Result<(), OsError> {
        let window_id = &message.window_id;
        if !may_send(&message.actor, &message.msg_type) {
            let text = "only the person at this computer can use the picture of a page";
            return Err(OsError::Denied(text.into()));
        }
        // The window may have closed just before the last key.
        if self.app(window_id).is_none_or(|app| app.id() != BROWSER_ID) {
            return Ok(());
        }
        // It could show the picture of another page, or hide a part of it.
        if self.runs_agent_code(window_id) {
            let text = "an agent changed this window, so its picture can't be used";
            return Err(OsError::Denied(text.into()));
        }
        let touch = Touch::deserialize(&message.payload["touch"])
            .map_err(|_| OsError::Invalid("the message needs `touch`".into()))?;
        let hand = self.hands.entry(window_id.clone()).or_default();
        hand.does(touch);
        self.move_hand(window_id);
        Ok(())
    }

    /// Sends what waits, unless the page is busy. Otherwise it looks at the page, unless nobody would
    /// see the picture.
    pub(crate) fn move_hand(&mut self, window_id: &str) {
        let window = self.windows.get(window_id);
        let is_visible =
            window.is_some_and(|window| !window.place.minimized && !window.runs_agent_code());
        let Some(hand) = self.hands.get_mut(window_id).filter(|hand| !hand.is_busy) else {
            return;
        };
        if !hand.waiting.is_empty() {
            hand.is_busy = true;
            let touches = std::mem::take(&mut hand.waiting);
            self.by_itself(window_id, PageAction::Touch { touches });
        } else if !hand.is_looking && hand.pictures_left > 0 && is_visible {
            (hand.is_looking, hand.is_new) = (true, false);
            hand.pictures_left -= 1;
            self.by_itself(window_id, PageAction::Look { wait: true });
        }
    }

    /// The pictures of the pages have too many pixels now, or too few.
    pub(crate) fn look_at_pages_again(&mut self) {
        let windows: Vec<String> = self.hands.keys().cloned().collect();
        for window_id in windows {
            if let Some(hand) = self.hands.get_mut(&window_id).filter(|hand| hand.shows_picture) {
                hand.expects_news();
                self.move_hand(&window_id);
            }
        }
    }

    fn by_itself(&mut self, window_id: &str, action: PageAction) {
        // The request is what others can see, so it has no words in it.
        let shown = match &action {
            PageAction::Touch { .. } => PageAction::Touch { touches: Vec::new() },
            other => other.clone(),
        };
        let request = Request {
            actor: Actor::System,
            window_id: window_id.into(),
            command: Command::Browse { action: shown, ask_first: false },
            code_was_patched: false,
            step: None,
            ticket: None,
        };
        self.browse(request, action);
    }

    /// The page has done something that [`Runtime::move_hand`] sent. `has_news` is false when it
    /// stopped changing.
    pub(super) fn hand_is_free(&mut self, request: &Request, has_news: bool) {
        let Command::Browse { action, .. } = &request.command else { return };
        // The first picture of a page. Much of it can still be missing.
        if *action == (PageAction::Look { wait: false }) {
            if self.app(&request.window_id).is_some() {
                let hand = self.hands.entry(request.window_id.clone()).or_default();
                hand.shows_picture = true;
                hand.expects_news();
                self.move_hand(&request.window_id);
            }
            return;
        }
        let Some(hand) = self.hands.get_mut(&request.window_id) else { return };
        match action {
            PageAction::Touch { .. } => hand.is_busy = false,
            PageAction::Look { wait: true } => hand.looked(has_news),
            // The window has a new page. It asks for a picture if it shows one.
            _ if has_news => (hand.pictures_left, hand.shows_picture) = (0, false),
            _ => return,
        }
        self.move_hand(&request.window_id);
    }

    /// How many jobs only wait for a page to change. A page can go on for ever, so nobody should wait
    /// for them.
    pub(crate) fn looks(&self) -> usize {
        self.hands.values().filter(|hand| hand.is_looking).count()
    }
}

/// Only the last place of a mouse that is held down counts, and two turns of the wheel are one.
fn add(waiting: &mut Vec<Touch>, touch: Touch) {
    match (waiting.last_mut(), touch) {
        (Some(Touch::Wheel { dy, .. }), Touch::Wheel { dy: more, .. }) => *dy += more,
        (Some(last @ Touch::Drag { .. }), touch @ Touch::Drag { .. })
        | (Some(last @ Touch::Size { .. }), touch @ Touch::Size { .. }) => *last = touch,
        (_, touch) => waiting.push(touch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_that_was_interrupted_by_a_key_is_not_the_last_one() {
        let mut hand = Hand { is_looking: true, ..Hand::default() };
        hand.does(Touch::Text("a".into()));
        hand.waiting.clear();
        hand.looked(false);
        assert_eq!(hand.pictures_left, MOST_PICTURES);
        hand.is_new = false;
        hand.looked(false);
        assert_eq!(hand.pictures_left, 0);
    }

    #[test]
    fn what_waits_becomes_as_little_as_possible() {
        let mut waiting = Vec::new();
        for touch in [
            Touch::Size { w: 1, h: 1 },
            Touch::Size { w: 2, h: 2 },
            Touch::Wheel { x: 1, y: 1, dy: 60 },
            Touch::Wheel { x: 1, y: 1, dy: -20 },
            Touch::Text("a".into()),
            Touch::Text("b".into()),
            Touch::Drag { x: 1, y: 1 },
            Touch::Drag { x: 9, y: 9 },
        ] {
            add(&mut waiting, touch);
        }
        assert_eq!(
            waiting,
            [
                Touch::Size { w: 2, h: 2 },
                Touch::Wheel { x: 1, y: 1, dy: 40 },
                Touch::Text("a".into()),
                Touch::Text("b".into()),
                Touch::Drag { x: 9, y: 9 },
            ]
        );
    }
}
