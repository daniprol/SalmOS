//! The mouse and the keys on a feed, such as the letters in a mailbox, and the question for rows that it
//! doesn't have.
//!
//! In a window with a feed, letters are commands. They never jump to an input, like in other windows.

use std::ops::Range;

use os_core::ui::FeedRow;
use os_core::{Interaction, Message, UiNode};

use super::mouse::Grab;
use super::{Controller, Key, Mods, Scene, find, message};
use crate::ui::context_menu::menu_of;
use crate::ui::layout::{FeedPart, FeedSpot, Parts};
use crate::ui::rect::Rect;
use crate::ui::view_state::WidgetKey;

/// What the desktop has of a feed.
struct Feed<'s> {
    key: WidgetKey,
    first: usize,
    rows: &'s [FeedRow],
    selected: Option<usize>,
}

impl Feed<'_> {
    fn row(&self, index: usize) -> Option<&FeedRow> {
        self.rows.get(index.checked_sub(self.first)?)
    }

    /// The chosen row, when there is a suggestion in it.
    fn suggested(&self) -> Option<usize> {
        self.selected.filter(|index| self.row(*index).is_some_and(|row| !row.hint.is_empty()))
    }
}

impl Controller {
    pub(super) fn press_on_feed(
        &mut self,
        key: WidgetKey,
        (index, spot): (usize, FeedSpot),
        is_double: bool,
        mods: Mods,
        scene: Scene,
    ) -> Vec<Message> {
        self.view.focus = Some(key.clone());
        let Some(feed) = feed_of(key, scene) else { return Vec::new() };
        let send = |interaction| message(scene.desktop, &feed.key, interaction);
        let one = match spot {
            // After the first click, the suggestion of another row can be there.
            FeedSpot::Hint if is_double => return Vec::new(),
            FeedSpot::Hint => Interaction::Accept(index),
            _ if mods.shift => {
                return marks_up_to(&feed, index).map(|it| send(Interaction::Mark(it))).collect();
            }
            FeedSpot::Sign => Interaction::Mark(index),
            _ if mods.ctrl => Interaction::Mark(index),
            FeedSpot::Row if is_double => Interaction::Open(index),
            FeedSpot::Row => {
                let pick = send(Interaction::Pick(index));
                self.hold(Grab::Row { key: feed.key, index, collapses: false });
                return vec![pick];
            }
        };
        vec![send(one)]
    }

    /// A right click chooses its row alone, unless the row is marked: then its menu is about all marked ones.
    pub(super) fn choose_in_feed_for_menu(
        &self,
        key: &WidgetKey,
        index: usize,
        scene: Scene,
    ) -> Option<Message> {
        menu_of(scene.desktop, &key.window, &key.widget)?;
        let feed = feed_of(key.clone(), scene)?;
        feed.row(index).filter(|row| !row.marked)?;
        let choose = Interaction::Choose { index: Some(index), selected: vec![index] };
        Some(message(scene.desktop, key, choose))
    }

    /// The keys that a feed uses. `None` for all others, and when the window in front has no feed.
    pub(super) fn feed_key(&mut self, key: Key, mods: Mods, scene: Scene) -> Option<Vec<Message>> {
        if mods.ctrl || mods.alt || mods.meta {
            return None;
        }
        let feed = self.feed_for_keys(scene)?;
        let is_its_own = self.is_for_feed(&feed.key);
        let interaction = match key {
            Key::Tab if is_its_own && !mods.shift => Interaction::Accept(feed.suggested()?),
            Key::Enter if is_its_own => Interaction::Open(feed.selected?),
            Key::Delete => Interaction::Letter("delete".into()),
            _ if is_its_own || self.is_on_button(scene) => {
                let index = next_row(key, &feed, part_of(&feed.key, scene)?)?;
                self.view.feeds.entry(feed.key.clone()).or_default().show = Some(index);
                Interaction::Pick(index)
            }
            _ => return None,
        };
        let messages = vec![message(scene.desktop, &feed.key, interaction)];
        self.focus_on(feed.key);
        Some(messages)
    }

    /// Letters, digits and signs are commands. The space bar marks the chosen row.
    pub(super) fn text_for_feed(&mut self, text: &str, scene: Scene) -> Option<Vec<Message>> {
        let feed = self.feed_for_keys(scene)?;
        let interactions: Vec<_> = if text == " " {
            if !self.is_for_feed(&feed.key) {
                return None;
            }
            feed.selected.map(Interaction::Mark).into_iter().collect()
        } else {
            let letters = text.chars().filter(|letter| !letter.is_control() && *letter != ' ');
            letters.map(|letter| Interaction::Letter(letter.into())).collect()
        };
        let send = |interaction| message(scene.desktop, &feed.key, interaction);
        let messages = interactions.into_iter().map(send).collect();
        self.focus_on(feed.key);
        Some(messages)
    }

    /// The feed with the keyboard, or the one in the front window when no text has it.
    fn feed_for_keys<'s>(&self, scene: Scene<'s>) -> Option<Feed<'s>> {
        if self.is_in_box() || self.focused_field(scene.desktop).is_some() {
            return None;
        }
        let focused = self.view.focus.clone().and_then(|key| feed_of(key, scene));
        focused.or_else(|| {
            let front = find::front_window(scene.desktop)?;
            feed_of(WidgetKey::new(front.id()?, find::feed(front)?), scene)
        })
    }

    /// Nothing else has the keyboard, so keys such as Enter are for the feed.
    fn is_for_feed(&self, feed: &WidgetKey) -> bool {
        self.view.focus.as_ref().is_none_or(|focus| focus == feed)
    }

    /// The keyboard is on something that doesn't need the arrow keys, such as a button that was clicked.
    fn is_on_button(&self, scene: Scene) -> bool {
        let node = self.view.focus.as_ref().and_then(|focus| find::node(scene.desktop, focus));
        let is_button = matches!(
            node,
            Some(UiNode::Button { .. } | UiNode::Link { .. } | UiNode::Checkbox { .. })
        );
        is_button && self.view.focus.as_ref().map(|focus| &*focus.window) == scene.front()
    }

    /// Asks for the rows that show and that a feed doesn't have, with some more before and after them.
    /// The same ones only once, until the feed has other rows.
    pub(super) fn ask_for_rows(&mut self, scene: Scene) -> Vec<Message> {
        let mut messages = Vec::new();
        for placed in scene.layout.windows.iter().flatten() {
            let Parts::Feed(part) = &placed.parts else { continue };
            let Some(feed) = feed_of(find::placed_key(placed), scene) else { continue };
            let place = self.view.feed_place(&feed.key.window, &feed.key.widget);
            let shown = part.rows_at(part.offset_at(place));
            if shown.is_empty() {
                continue;
            }
            let page = shown.len();
            let with = |before: usize, after: usize| {
                shown.start.saturating_sub(before)..(shown.end + after).min(part.total)
            };
            // It asks before the last known row is on the screen.
            let soon = with(page / 2, page / 2);
            let known = feed.first..feed.first.saturating_add(feed.rows.len());
            let asked = self.seen_feeds.get(&feed.key).and_then(|seen| seen.asked.clone());
            if is_in(&soon, &known) || asked.is_some_and(|asked| is_in(&soon, &asked)) {
                continue;
            }
            let wanted = with(page, page * 2);
            let need = Interaction::Need(wanted.start, wanted.len());
            messages.push(message(scene.desktop, &feed.key, need));
            self.seen_feeds.entry(feed.key).or_default().asked = Some(wanted);
        }
        messages
    }

    /// Where the feeds are scrolled to is what the person sees now, also after a row was brought into view.
    pub(super) fn remember_feeds(&mut self, scene: Scene) {
        for placed in scene.layout.windows.iter().flatten() {
            let Parts::Feed(part) = &placed.parts else { continue };
            let place = self.view.feeds.get_mut(&find::placed_key(placed));
            if let Some(place) = place.filter(|place| place.show.is_some()) {
                *place = part.place_at(part.offset_at(*place));
            }
        }
    }
}

fn is_in(part: &Range<usize>, whole: &Range<usize>) -> bool {
    whole.start <= part.start && part.end <= whole.end
}

fn feed_of(key: WidgetKey, scene: Scene) -> Option<Feed> {
    match find::node(scene.desktop, &key)? {
        UiNode::Feed { first, rows, selected_index, .. } => {
            Some(Feed { key, first: *first, rows, selected: *selected_index })
        }
        _ => None,
    }
}

/// Whether the desktop has this row, and not only its place.
pub fn is_in_feed(key: &WidgetKey, index: usize, scene: Scene) -> bool {
    feed_of(key.clone(), scene).is_some_and(|feed| feed.row(index).is_some())
}

/// Where the chosen row shows.
pub fn place_of_chosen(key: &WidgetKey, part: &FeedPart, scene: Scene) -> Option<Rect> {
    let chosen = feed_of(key.clone(), scene)?.selected?;
    let line = part.lines.iter().find(|line| line.index == chosen)?;
    (line.rect.y >= part.view.y && line.rect.bottom() <= part.view.bottom()).then_some(line.rect)
}

fn part_of<'s>(key: &WidgetKey, scene: Scene<'s>) -> Option<&'s FeedPart> {
    match &find::placed(scene.layout, key)?.parts {
        Parts::Feed(part) => Some(part),
        _ => None,
    }
}

/// The row that a key goes to. Without a chosen one that is the first row that shows.
fn next_row(key: Key, feed: &Feed, part: &FeedPart) -> Option<usize> {
    let last = part.total.checked_sub(1)?;
    let page = part.page();
    let Some(at) = feed.selected.filter(|_| !matches!(key, Key::Home | Key::End)) else {
        let whole = part.lines.iter().find(|line| line.rect.y >= part.view.y);
        return match key {
            Key::Home => Some(0),
            Key::End => Some(last),
            Key::Up | Key::Down | Key::PageUp | Key::PageDown => {
                whole.or(part.lines.first()).map(|line| line.index)
            }
            _ => None,
        };
    };
    let next = match key {
        Key::Up => at.saturating_sub(1),
        Key::Down => at.saturating_add(1),
        Key::PageUp => at.saturating_sub(page),
        Key::PageDown => at.saturating_add(page),
        _ => return None,
    };
    Some(next.min(last))
}

/// The rows from the chosen one to this one that are not marked. When the feed doesn't have all of them,
/// nobody can know that, and it is only this one.
fn marks_up_to<'f>(feed: &'f Feed, index: usize) -> impl Iterator<Item = usize> + 'f {
    let from = feed.selected.unwrap_or(index);
    let mut range = from.min(index)..=from.max(index);
    let has_all = feed.row(*range.start()).is_some() && feed.row(*range.end()).is_some();
    if !has_all {
        range = index..=index;
    }
    range.filter(move |it| !has_all || feed.row(*it).is_some_and(|row| !row.marked))
}
