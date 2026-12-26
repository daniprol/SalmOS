//! What a right click on a conversation offers. It does the same as the buttons and the keys, and it is
//! about what is chosen: the click has chosen the row before, see `use_list`.

use os_core::mail::{MailChange, MailPlace};
use os_core::{Command, IconName, MenuItem, Message, UiNode, WidgetMenu, tr};

use super::model::{Model, Next};
use super::times::TOMORROW;
use crate::apps::widgets::with_menus;

impl Model {
    /// The window, with a menu for the rows of the list. The letters that wait to leave have none.
    pub fn with_row_menu(&self, window: UiNode) -> UiNode {
        let items = match self.query.place {
            MailPlace::Outbox => return window,
            MailPlace::Drafts => {
                vec![MenuItem::new("trash", tr("Throw away"), IconName::Trash).keys("delete #")]
            }
            _ => self.items_for_letters(),
        };
        let has_any = !self.targets().is_empty();
        let items = items.into_iter().map(|item| {
            let can = has_any && !item.disabled;
            item.enabled(can)
        });
        with_menus(window, vec![WidgetMenu::new(self.list_id(), items.collect())])
    }

    fn items_for_letters(&self) -> Vec<MenuItem> {
        let item = MenuItem::new;
        let place = self.query.place;
        let is_one = self.targets().len() == 1;
        let star = if self.is_starred() { tr("Take the star away") } else { tr("Add a star") };
        let read = if self.is_unread() { tr("Mark as read") } else { tr("Mark as unread") };
        let mut items = vec![
            item("row:reply", tr("Reply"), IconName::Reply).keys("r").enabled(is_one),
            item("row:reply_all", tr("Reply to all"), IconName::ReplyAll).keys("a").enabled(is_one),
            item("row:forward", tr("letter|Forward"), IconName::Forward).keys("f").enabled(is_one),
            MenuItem::line(),
        ];
        if place != MailPlace::Archive {
            items.push(item("archive", tr("act|Archive"), IconName::Archive).keys("e"));
        }
        if place != MailPlace::Trash {
            items.push(item("trash", tr("Move to the trash"), IconName::Trash).keys("delete #"));
        }
        let later = tr("Snooze until tomorrow morning");
        items.extend([
            item("row:tomorrow", later, IconName::Snooze).keys("h"),
            item("star", star, IconName::Star).keys("s"),
            item("row:read", read, IconName::Mail).keys("u"),
            MenuItem::line(),
        ]);
        if place != MailPlace::Inbox {
            items.push(item("row:inbox", tr("Move to the inbox"), IconName::Inbox));
        }
        if place != MailPlace::Spam {
            items.push(item("row:spam", tr("This is spam"), IconName::Warning).keys("!"));
        }
        if matches!(place, MailPlace::Trash | MailPlace::Spam) {
            items.push(item("row:delete", tr("Delete for ever"), IconName::Trash));
        }
        items
    }

    /// The items that no button has.
    pub fn use_row_menu(&mut self, msg: &Message) -> Vec<Command> {
        match msg.text("arg").unwrap_or_default() {
            "reply" => self.begin_chosen(Next::Reply),
            "reply_all" => self.begin_chosen(Next::ReplyAll),
            "forward" => self.begin_chosen(Next::Forward),
            "tomorrow" => self.snooze(TOMORROW),
            "read" => self.press("u"),
            "spam" => self.press("!"),
            "inbox" => self.change(MailChange::Inbox),
            "delete" => self.ask_to_delete(),
            _ => Vec::new(),
        }
    }

    fn begin_chosen(&mut self, next: Next) -> Vec<Command> {
        match self.targets()[..] {
            [thread] => self.begin_row(thread, next),
            _ => Vec::new(),
        }
    }
}
