//! The orders that the person can write, such as `/join #salmos`. What they do is in `orders`.

use os_core::to_translate;

pub struct Order {
    pub name: &'static str,
    pub values: &'static str,
    pub about: &'static str,
}

const fn order(name: &'static str, values: &'static str, about: &'static str) -> Order {
    Order { name, values, about }
}

/// All orders, the most useful first. The values are as people know them from other programs.
pub const ORDERS: [Order; 33] = [
    order("join", "#channel [password]", to_translate("Go to a channel")),
    order("part", "[#channel]", to_translate("Leave a channel")),
    order("msg", "nick words", to_translate("Write to one person")),
    order("query", "nick [words]", to_translate("Open a private chat")),
    order("me", "words", to_translate("Say what you are doing")),
    order("nick", "nick", to_translate("Change your nick")),
    order("away", "[reason]", to_translate("Say that you are away")),
    order("back", "", to_translate("Say that you are back")),
    order("whois", "nick", to_translate("Ask who somebody is")),
    order("list", "", to_translate("See all channels")),
    order("topic", "[words]", to_translate("Set the topic of the channel")),
    order("invite", "nick", to_translate("Invite somebody to this channel")),
    order("ignore", "nick", to_translate("Don't hear somebody any more")),
    order("unignore", "nick", to_translate("Hear them again")),
    order("notice", "nick words", to_translate("Send words that no program answers")),
    order("names", "", to_translate("Ask again who is in the channel")),
    order("clear", "", to_translate("Clear this conversation")),
    order("ns", "words", to_translate("Write to NickServ, which looks after nicks")),
    order("cs", "words", to_translate("Write to ChanServ, which looks after channels")),
    order("op", "nick", to_translate("Make somebody an operator")),
    order("deop", "nick", to_translate("Take that right away")),
    order("voice", "nick", to_translate("Give somebody a voice")),
    order("devoice", "nick", to_translate("Take that right away")),
    order("kick", "nick [reason]", to_translate("Throw somebody out")),
    order("ban", "nick", to_translate("Don't let somebody in any more")),
    order("unban", "nick", to_translate("Let them in again")),
    order("mode", "[modes]", to_translate("Change how the channel works")),
    order("connect", "", to_translate("Connect to this network")),
    order("disconnect", "[words]", to_translate("Leave this network")),
    order("quit", "[words]", to_translate("Leave this network")),
    order("raw", "line", to_translate("Send a line as it is")),
    order("quote", "line", to_translate("Send a line as it is")),
    order("help", "", to_translate("Show all orders")),
];
