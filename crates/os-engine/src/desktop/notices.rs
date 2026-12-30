//! What apps tell the person while they look at something else, see [`Notice`]. A window has one at most: a
//! new one takes the place of the old one, so no app can fill the screen.

use std::collections::BTreeMap;

use os_core::{Notice, OsError};

use super::Window;
use crate::runtime::Runtime;

/// Whoever has the window in front for this long has seen what it wanted to say.
const SEEN_MS: u64 = 8_000;
/// What an app says again so soon only changes the words. The computer around SalmOS doesn't tell it twice.
const PAUSE_MS: u64 = 10_000;

impl Runtime {
    /// `Command::Notify`.
    pub(crate) fn notify(&mut self, id: &str, title: &str, text: &str) -> Result<(), OsError> {
        let (title, text) = Notice::words(title, text);
        if title.is_empty() {
            return Err(OsError::Invalid("a notification needs a title".into()));
        }
        let window = self.windows.get(id).ok_or_else(|| OsError::UnknownWindow(id.into()))?;
        let (app, icon) = (window.app.title().to_string(), self.icon_of(window));
        // The person goes to the window that has the part.
        let id = self.window_around(id).unwrap_or(id).to_string();
        let id = id.as_str();
        let now = (self.clock)();
        let earlier = self.notices.iter().find(|it| it.window == id).map(|it| it.at_ms);
        let at_ms = earlier.filter(|at| now.saturating_sub(*at) < PAUSE_MS).unwrap_or(now);
        self.forget_notice(id);
        self.notices.push(Notice { window: id.into(), app, icon, title, text, at_ms });
        self.version += 1;
        Ok(())
    }

    /// The person went to the window, or doesn't want to see it any more.
    pub(crate) fn forget_notice(&mut self, id: &str) {
        let count = self.notices.len();
        self.notices.retain(|it| it.window != id);
        self.version += u64::from(self.notices.len() != count);
    }

    /// Those that the person has seen, because their window is in front.
    pub(crate) fn end_seen_notices(&mut self) {
        let now = (self.clock)();
        let front = self.windows.front().map(|window| window.id.clone());
        let is_seen = |it: &Notice| now.saturating_sub(it.at_ms) >= SEEN_MS;
        let seen = self.notices.iter().find(|it| Some(&it.window) == front.as_ref() && is_seen(it));
        if let Some(id) = seen.map(|it| it.window.clone()) {
            self.forget_notice(&id);
        }
    }

    /// Only the windows where something waits.
    pub(super) fn all_news(&self) -> BTreeMap<String, usize> {
        let counts = self.windows.iter().map(|window| (window.id.clone(), self.news_in(window)));
        counts.filter(|(_, count)| *count > 0).collect()
    }

    /// How many new things wait in a window: what its app counts, and a notice that the person has not seen.
    pub(super) fn news_in(&self, window: &Window) -> usize {
        let is_front = self.windows.front().is_some_and(|front| front.id == window.id);
        let has_notice = !is_front && self.notices.iter().any(|it| it.window == window.id);
        window.app.news().max(usize::from(has_notice))
    }
}

#[cfg(test)]
mod tests {
    use os_core::{Actor, Command};
    use serde_json::json;

    use super::*;
    use crate::runtime::test_app::TestDesk;

    /// Two windows, with `two` in front.
    fn desk() -> TestDesk {
        let mut desk = TestDesk::new();
        desk.open("one");
        desk.open("two");
        desk
    }

    fn say(desk: &mut TestDesk, window: &str, title: &str) {
        desk.run(window, Command::Notify { title: title.into(), text: "It is ready".into() });
    }

    fn wait(desk: &mut TestDesk, ms: u64) {
        desk.now.set(desk.now.get() + ms);
        desk.os.tick();
    }

    fn titles(desk: &mut TestDesk) -> Vec<String> {
        desk.os.desktop().notices.into_iter().map(|it| it.title).collect()
    }

    #[test]
    fn a_window_has_one_notice_until_the_person_goes_there() {
        let mut desk = desk();
        say(&mut desk, "one", "Tea");
        wait(&mut desk, 60_000);
        say(&mut desk, "one", "Coffee");
        let desktop = desk.os.desktop();
        let [notice] = &desktop.notices[..] else { panic!("{:?}", desktop.notices) };
        assert_eq!((&*notice.window, &*notice.app, &*notice.title), ("one", "Test", "Coffee"));
        assert_eq!(notice.at_ms, desk.now.get());
        assert_eq!(desktop.news.get("one"), Some(&1), "the taskbar has a sign");
        desk.person("one", "os.focus", json!({}));
        let desktop = desk.os.desktop();
        assert!(desktop.notices.is_empty() && desktop.news.is_empty());
    }

    #[test]
    fn saying_it_again_at_once_is_no_news() {
        let mut desk = desk();
        say(&mut desk, "one", "3");
        let at_ms = desk.now.get();
        wait(&mut desk, 1_000);
        say(&mut desk, "one", "2");
        let notice = desk.os.desktop().notices.remove(0);
        assert_eq!((&*notice.title, notice.at_ms), ("2", at_ms));
    }

    #[test]
    fn what_the_front_window_says_ends_by_itself() {
        let mut desk = desk();
        say(&mut desk, "two", "Tea");
        assert_eq!(titles(&mut desk), ["Tea"], "the computer may still have to show it");
        assert!(desk.os.desktop().news.is_empty());
        wait(&mut desk, SEEN_MS);
        assert!(titles(&mut desk).is_empty());
    }

    #[test]
    fn only_the_person_sends_it_away_and_it_goes_with_its_window() {
        let mut desk = desk();
        say(&mut desk, "one", "Tea");
        for actor in [Actor::Agent("claude".into()), Actor::Remote("ana".into())] {
            assert!(desk.send(actor, "one", "os.dismiss_notice", json!({})).is_err());
        }
        desk.person("one", "os.dismiss_notice", json!({}));
        assert!(titles(&mut desk).is_empty());
        say(&mut desk, "one", "Tea");
        desk.person("one", "os.close", json!({}));
        assert!(titles(&mut desk).is_empty());
    }

    #[test]
    fn an_app_without_capabilities_can_do_it_but_not_without_words() {
        let mut desk = desk();
        desk.open("weak");
        desk.person("two", "os.focus", json!({}));
        say(&mut desk, "weak", "Tea");
        assert_eq!(titles(&mut desk), ["Tea"]);
        say(&mut desk, "weak", " \n");
        assert_eq!(titles(&mut desk), ["Tea"]);
        assert!(desk.window("weak").find("os.dismiss_error").is_some());
    }
}
