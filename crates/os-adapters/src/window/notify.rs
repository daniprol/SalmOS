//! Notifications of the computer around SalmOS, for what an app says while the person uses another
//! program.

use std::sync::mpsc::{Sender, channel};
use std::thread;

use notify_rust::Notification;
use os_core::Notice;

/// Shows them one after the other on a thread, because the computer can take its time.
pub struct Notifier {
    queue: Sender<Notice>,
}

impl Notifier {
    pub fn start() -> Self {
        let (queue, waiting) = channel::<Notice>();
        thread::spawn(move || {
            for notice in waiting {
                // Some computers have no notifications. The desktop shows this one anyway.
                let _ = notification(&notice).show();
            }
        });
        Notifier { queue }
    }

    pub fn show(&self, notice: Notice) {
        // The thread only ends with the program.
        let _ = self.queue.send(notice);
    }
}

fn notification(notice: &Notice) -> Notification {
    let mut notification = Notification::new();
    notification.appname("SalmOS").icon("salmos").summary(&summary(notice)).body(&notice.text);
    notification
}

/// With the name of the app, so that no app can speak for another program.
fn summary(notice: &Notice) -> String {
    format!("{}: {}", notice.app, notice.title)
}

/// Those that the computer was not told yet.
pub fn news<'a>(old: &[Notice], new: &'a [Notice]) -> Vec<&'a Notice> {
    let is_old = |notice: &Notice| {
        old.iter().any(|it| it.window == notice.window && it.at_ms == notice.at_ms)
    };
    new.iter().filter(|notice| !is_old(notice)).collect()
}

#[cfg(test)]
mod tests {
    use os_core::IconName;

    use super::*;

    fn notice(window: &str, at_ms: u64) -> Notice {
        let (app, title) = ("Pulse".into(), "Time for a break".into());
        Notice { window: window.into(), app, icon: IconName::Pulse, title, text: "".into(), at_ms }
    }

    #[test]
    fn each_notice_is_told_once() {
        let old = [notice("a", 1), notice("b", 1)];
        let new = [notice("a", 1), notice("b", 2), notice("c", 1)];
        let windows: Vec<_> = news(&old, &new).iter().map(|it| &*it.window).collect();
        assert_eq!(windows, ["b", "c"]);
        assert_eq!(summary(&new[0]), "Pulse: Time for a break");
    }
}
