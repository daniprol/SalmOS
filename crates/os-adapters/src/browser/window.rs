//! The tabs of one window, and which one it shows. Every tab has a lock of its own, so that nobody
//! waits for a slow page to go to another one.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

use os_core::{Browsed, OsError, Page, PageAction, tr};

use super::Engine;
use super::chromium::Space;
use super::tab::Tab;
use super::visit::host;
use crate::lock::lock;

/// More tabs have no space on the screen, and each needs memory.
const MOST_TABS: usize = 8;

#[derive(Default)]
pub struct Window {
    tabs: Mutex<Tabs>,
    /// All tabs have the same cookies.
    space: Mutex<Weak<Space>>,
}

#[derive(Default)]
struct Tabs {
    list: Vec<Arc<Place>>,
    shown: usize,
}

/// Where a tab is. It is empty until the first page and after a crash.
#[derive(Default)]
struct Place {
    tab: Mutex<Option<Tab>>,
    others: Arc<Others>,
    /// For the person, who chooses a tab by it.
    name: Mutex<String>,
}

/// What a tab knows about the rest, so that it doesn't wait for its page to change while there is
/// something better to do.
#[derive(Default)]
pub struct Others {
    /// How many actions wait for the tab.
    waiting: AtomicUsize,
    /// The window shows another tab, or is closed.
    is_hidden: AtomicBool,
}

impl Others {
    pub fn are_in_a_hurry(&self) -> bool {
        self.waiting.load(Ordering::Relaxed) > 0 || self.is_hidden.load(Ordering::Relaxed)
    }
}

impl Window {
    pub fn act(
        &self,
        engine: &Engine,
        action: &PageAction,
        scale: u16,
    ) -> Result<Browsed, OsError> {
        let Some(mut place) = lock(&self.tabs).choose(action)? else {
            return Ok(Browsed::Page(Page::default()));
        };
        let (mut result, next) = self.act_in(&place, engine, action, scale);
        // The page wanted a window for this address.
        if let Some(url) = next {
            let new = lock(&self.tabs).beside(&place);
            result = self.act_in(&new, engine, &PageAction::Open { url }, scale).0;
            if matches!(result, Ok(Browsed::Page(_))) {
                lock(&self.tabs).show(&new);
                place = new;
            }
        }
        if let Ok(Browsed::Page(page)) = &result {
            let name = if page.title.trim().is_empty() { host(&page.url) } else { &page.title };
            *lock(&place.name) = name.into();
        }
        // Whoever went to another tab meanwhile sees nothing of this one, also no error.
        let tabs = lock(&self.tabs);
        if !tabs.shows(&place) {
            return Ok(Browsed::Nothing);
        }
        let mut browsed = result?;
        if let Browsed::Page(page) = &mut browsed {
            page.tabs = tabs.list.iter().map(|place| lock(&place.name).clone()).collect();
            page.tab = tabs.shown;
        }
        Ok(browsed)
    }

    /// Also returns the address for which the page wanted a new window.
    fn act_in(
        &self,
        place: &Place,
        engine: &Engine,
        action: &PageAction,
        scale: u16,
    ) -> (Result<Browsed, OsError>, Option<String>) {
        place.others.waiting.fetch_add(1, Ordering::Relaxed);
        let mut inside = lock(&place.tab);
        place.others.waiting.fetch_sub(1, Ordering::Relaxed);
        let mut tab = match (inside.take(), action) {
            (Some(tab), _) => tab,
            (None, PageAction::Open { .. }) => {
                let mut space = lock(&self.space);
                match engine.new_tab(space.upgrade(), scale) {
                    Ok(mut tab) => {
                        *space = Arc::downgrade(&tab.space);
                        tab.others = place.others.clone();
                        tab
                    }
                    Err(problem) => return (engine.no_browser(problem), None),
                }
            }
            (None, action) if action.is_about_tabs() => {
                return (Ok(Browsed::Page(Page::default())), None);
            }
            // A picture was on its way when the person went to a new tab.
            (None, PageAction::Look { .. }) if lock(&place.name).is_empty() => {
                return (Ok(Browsed::Nothing), None);
            }
            (None, _) => {
                let closed = tr("This page is closed. Open it again").into();
                return (Err(OsError::Web(closed)), None);
            }
        };
        let result = tab.set_scale(scale).and_then(|()| tab.act(action));
        let next = tab.next_window.take();
        if tab.is_alive() {
            *inside = Some(tab);
        }
        (result, next)
    }
}

impl Tabs {
    /// Does what `action` does with the tabs, and returns the one that the window shows then.
    fn choose(&mut self, action: &PageAction) -> Result<Option<Arc<Place>>, OsError> {
        let last = self.list.len().saturating_sub(1);
        match action {
            PageAction::NewTab if self.list.len() >= MOST_TABS => {
                return Err(OsError::Web(tr("There is no space for more tabs").into()));
            }
            PageAction::NewTab => self.show(&Arc::default()),
            PageAction::SelectTab { index } => self.shown = (*index).min(last),
            PageAction::CloseTab { index } if *index < self.list.len() => {
                // Its page ends when nobody does anything with it anymore.
                self.list.remove(*index).others.is_hidden.store(true, Ordering::Relaxed);
                if *index < self.shown || self.shown == last {
                    self.shown = self.shown.saturating_sub(1);
                }
            }
            action if self.list.is_empty() && !action.is_about_tabs() => {
                self.list.push(Arc::default());
            }
            _ => {}
        }
        self.tell_who_is_shown();
        Ok(self.list.get(self.shown).cloned())
    }

    fn tell_who_is_shown(&self) {
        for (index, place) in self.list.iter().enumerate() {
            place.others.is_hidden.store(index != self.shown, Ordering::Relaxed);
        }
    }

    /// The place for what a page opens: a new tab, or the same one when there are too many.
    fn beside(&self, place: &Arc<Place>) -> Arc<Place> {
        if self.list.len() < MOST_TABS { Arc::default() } else { place.clone() }
    }

    /// Adds the tab if it is new.
    fn show(&mut self, place: &Arc<Place>) {
        let known = self.list.iter().position(|it| Arc::ptr_eq(it, place));
        self.shown = known.unwrap_or(self.list.len());
        if known.is_none() {
            self.list.push(place.clone());
        }
        self.tell_who_is_shown();
    }

    fn shows(&self, place: &Arc<Place>) -> bool {
        self.list.get(self.shown).is_some_and(|shown| Arc::ptr_eq(shown, place))
    }
}

impl Drop for Window {
    /// Nobody may wait for a page to change when its window is gone.
    fn drop(&mut self) {
        for place in &lock(&self.tabs).list {
            place.others.is_hidden.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_shows_a_tab_that_is_there() {
        use PageAction::{CloseTab, NewTab, SelectTab};
        let mut tabs = Tabs::default();
        assert!(tabs.choose(&CloseTab { index: 0 }).unwrap().is_none());
        let first = tabs.choose(&PageAction::Reload).unwrap().unwrap();
        for (action, count, shown) in [
            (NewTab, 2, 1),
            (NewTab, 3, 2),
            (SelectTab { index: 0 }, 3, 0),
            (SelectTab { index: 9 }, 3, 2),
            (CloseTab { index: 2 }, 2, 1),
            (CloseTab { index: 0 }, 1, 0),
        ] {
            tabs.choose(&action).unwrap();
            assert_eq!((tabs.list.len(), tabs.shown), (count, shown), "{action:?}");
            let hidden = tabs.list.iter().filter(|it| it.others.are_in_a_hurry()).count();
            assert_eq!(hidden, count - 1);
        }
        assert!(!tabs.shows(&first) && first.others.are_in_a_hurry());
        assert!(tabs.choose(&CloseTab { index: 0 }).unwrap().is_none());
        for _ in 0..MOST_TABS {
            tabs.choose(&NewTab).unwrap();
        }
        assert!(tabs.choose(&NewTab).is_err());
    }
}
