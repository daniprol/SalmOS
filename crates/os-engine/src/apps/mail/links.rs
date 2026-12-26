//! Where the links of a letter lead. Whoever wrote it can write any text over any address, so a link that
//! names another site than its own does not open at once.

use os_core::mail::Unsubscribe;
use os_core::{Command, MailAction, tr, tr_with};

use super::changes::browse;
use super::letter::links_of;
use super::model::{Model, Notice, Offer, mail};
use crate::apps::widgets::shorten;

impl Model {
    pub fn follow(&mut self, letter: i64, number: usize) -> Vec<Command> {
        let letters = self.open.iter().flat_map(|open| &open.letters);
        let parts = letters.filter(|it| it.id == letter).map(|it| links_of(&it.parts)).next();
        let link = parts.and_then(|links| links.get(number).copied());
        let Some((text, url)) = link.map(|(text, url)| (text.to_string(), url.to_string())) else {
            return Vec::new();
        };
        match other_site(&text, &url) {
            Some((said, real)) => {
                let text = tr_with(
                    "The link says {said}, but it leads to {real}.",
                    &[("said", &shorten(&said, 60)), ("real", &shorten(&real, 60))],
                );
                self.notice = Some(Notice::error(text).with(Offer::Go(url)));
                Vec::new()
            }
            None => self.go_to(&url),
        }
    }

    /// A web page opens in the Browser, and an address for mail begins a letter.
    pub fn go_to(&mut self, url: &str) -> Vec<Command> {
        match url.get(..7).filter(|start| start.eq_ignore_ascii_case("mailto:")) {
            Some(_) => {
                let address = url[7..].split('?').next().unwrap_or_default();
                self.write_new(&address.replace("%40", "@"))
            }
            None => vec![browse(url)],
        }
    }

    /// Leaves the mailing list of the open letter.
    pub fn unsubscribe(&mut self) -> Vec<Command> {
        let Some(letter) = self.last_letter() else { return Vec::new() };
        match &letter.unsubscribe {
            Some(Unsubscribe::Page { url }) => vec![browse(url)],
            Some(_) => {
                let letter = letter.id;
                self.notice = Some(Notice::of(tr("Unsubscribing…")));
                vec![mail(MailAction::Unsubscribe { letter })]
            }
            None => Vec::new(),
        }
    }
}

/// The site that the text of a link names and the one that it leads to, when they are not the same.
fn other_site(text: &str, url: &str) -> Option<(String, String)> {
    let text = text.trim().to_lowercase();
    // Words with a dot at the end are no address, and neither is a whole sentence.
    let is_address =
        !text.contains(char::is_whitespace) && text.contains('.') && !text.contains('@');
    let said = Some(site_of(&text)).filter(|said| {
        let end = said.rsplit('.').next().unwrap_or_default();
        is_address && end.len() >= 2 && end.chars().all(char::is_alphabetic)
    })?;
    let real = site_of(&url.to_lowercase()).to_string();
    let is_part = |one: &str, whole: &str| one == whole || one.ends_with(&format!(".{whole}"));
    let plain = |site: &str| site.trim_start_matches("www.").to_string();
    let (said, real_plain) = (plain(said), plain(&real));
    let is_same = is_part(&real_plain, &said) || is_part(&said, &real_plain);
    (!is_same).then_some((said, real))
}

/// The name of the computer in an address.
fn site_of(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    // What stands before an @ is a name to sign in, and looks like a site in some tricks.
    let host = host.rsplit('@').next().unwrap_or_default();
    host.split(':').next().unwrap_or_default().trim_end_matches('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_that_names_another_site_is_found() {
        let tricks = [
            ("https://bank.example/login", "https://evil.test/x"),
            ("www.bank.example", "https://bank.example.evil.test"),
            ("bank.example", "https://bank.example@evil.test/"),
        ];
        for (text, url) in tricks {
            assert!(other_site(text, url).is_some(), "{text} {url}");
        }
        let fine = [
            ("Read more", "https://a.example"),
            ("a.example/page", "https://www.a.example/page?from=mail"),
            ("https://a.example", "https://news.a.example/click"),
            ("Thanks.", "https://a.example"),
            ("v1.2", "https://a.example/v1.2"),
            ("ana@a.example", "mailto:ana@a.example"),
        ];
        for (text, url) in fine {
            assert_eq!(other_site(text, url), None, "{text} {url}");
        }
    }
}
