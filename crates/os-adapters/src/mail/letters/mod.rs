//! Letters as they go over the network (MIME), and as SalmOS shows them.
//!
//! - [`read`]: takes a letter apart. Whoever wrote it may have wanted to break this.
//!   - `body`: which parts are the text and which are files. `sender`: people and warnings.
//!   - `dom`, `dom_builder`, `style`, `html`, `table`, `flow`: the text of a web page. `plain`: the same for plain text.
//!   - `quotes`, `quote_words`: where older letters start. `links`, `clean`, `subjects`: small things in a text.
//!   - `ical`, `zones`, `invite`: invitations. `hints`, `codes`: the next step for the person.
//! - [`write`]: makes a letter from a draft.
//!   - `addresses`, `answer`, `invite_reply`: what goes into it. `show`: the text of the older letter.
//!   - `headers`, `mime`: how it is written down.
//! - [`original`]: a letter as its sender designed it. `page`, `page_words` and `css` write it
//!   without its tricks.

mod addresses;
mod answer;
mod body;
mod clean;
mod code_words;
mod codes;
mod css;
mod dom;
mod dom_builder;
mod escape;
mod flow;
mod headers;
mod hints;
mod html;
mod ical;
mod invite;
mod invite_reply;
mod links;
mod mime;
pub mod original;
mod page;
mod page_words;
mod plain;
mod quote_words;
mod quotes;
pub mod read;
mod sender;
mod show;
mod style;
mod subjects;
mod table;
#[cfg(test)]
mod tests;
mod windows_zones;
pub mod write;
mod zones;
