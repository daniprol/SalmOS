//! Who a letter is from, what looks like a trick, and how to get no more of them.

use mail_parser::{AddressList, HeaderForm, Headers, Message};
use os_core::mail::{LetterWarning, Person, Unsubscribe};

use super::clean::{clean_address, clean_line};
use super::links;

/// Longer lists are only for programs.
const MOST_PEOPLE: usize = 1000;

pub fn people(list: Option<AddressList>) -> Vec<Person> {
    let person = |it: mail_parser::Mailbox| person(it.name(), it.address());
    let people = list.into_iter().flat_map(|it| it.mailboxes().map(person).collect::<Vec<_>>());
    people.filter(|it| *it != Person::default()).take(MOST_PEOPLE).collect()
}

pub fn person(name: Option<&str>, address: Option<&str>) -> Person {
    let address = clean_address(address.unwrap_or_default());
    let name = clean_line(name.unwrap_or_default());
    let name = name.trim_matches(['"', '\'', ' ']);
    let name = if name.eq_ignore_ascii_case(&address) { "" } else { name };
    Person { name: name.into(), address }
}

/// The domain of an address in small letters.
pub fn domain(address: &str) -> String {
    address.rsplit_once('@').map_or(String::new(), |(_, it)| it.to_lowercase())
}

/// All values of a header as text, the topmost first. Broken lines are joined.
pub fn values(headers: &Headers, name: &str) -> Vec<String> {
    let value = |header: mail_parser::Header| {
        let raw = String::from_utf8_lossy(header.raw_value());
        clean_line(&raw)
    };
    headers.all(name.to_string()).take(20).map(value).collect()
}

fn value(headers: &Headers, name: &str) -> String {
    values(headers, name).into_iter().next().unwrap_or_default()
}

pub fn warnings(message: &Message, from: &Person, reply_to: &[Person]) -> Vec<LetterWarning> {
    let headers = message.headers();
    let mut warnings = Vec::new();
    if let Some(shown) = other_address(&from.name, &from.address) {
        warnings.push(LetterWarning::OtherSender { shown, real: from.address.clone() });
    }
    // Only the first one is from the server that got the letter. The sender can write the others.
    if let Some(domain) = failed_domain(&value(&headers, "Authentication-Results"), &from.address) {
        warnings.push(LetterWarning::NotFromDomain { domain });
    }
    let is_list = headers.contains("List-Id") || headers.contains("List-Post");
    let home = domain(&from.address);
    let other = reply_to.iter().find(|it| {
        !it.address.is_empty() && !home.is_empty() && !is_same_owner(&domain(&it.address), &home)
    });
    if let Some(other) = other.filter(|_| !is_list) {
        warnings.push(LetterWarning::OtherReply { address: other.address.clone() });
    }
    warnings
}

/// An address in the name of the sender that isn't the real one.
fn other_address(name: &str, real: &str) -> Option<String> {
    // Letters that only look like an `@` or a point.
    let name = name.replace(['＠', '﹫'], "@").replace(['．', '。', '․'], ".");
    let is_end = |it: char| it.is_whitespace() || "<>()[]\"',;:".contains(it);
    let word = |it: &&str| links::is_address(it) && !it.eq_ignore_ascii_case(real);
    name.split(is_end).find(word).map(String::from)
}

/// The domain that a letter is not from, says the server that received it.
fn failed_domain(results: &str, from: &str) -> Option<String> {
    let mut plain = String::new();
    let mut depth = 0;
    for letter in results.chars() {
        match letter {
            '(' => depth += 1,
            ')' => depth = i32::max(depth - 1, 0),
            _ if depth == 0 => plain.push(letter.to_ascii_lowercase()),
            _ => {}
        }
    }
    let result = plain.split(';').find(|it| it.trim_start().starts_with("dmarc="))?;
    let mut words = result.split_whitespace();
    if words.next()? != "dmarc=fail" {
        return None;
    }
    let named = words.find_map(|it| it.strip_prefix("header.from="));
    let named = named.map(|it| it.trim_matches('"').to_string()).filter(|it| !it.is_empty());
    named.or_else(|| Some(domain(from)).filter(|it| !it.is_empty()))
}

/// Whether two domains probably have the same owner, such as `news.shop.example` and `shop.example`.
fn is_same_owner(one: &str, other: &str) -> bool {
    let owner = |domain: &str| {
        let labels: Vec<String> = domain.split('.').map(String::from).collect();
        // Such as `shop.co.uk`.
        let is_double = labels.len() > 2
            && labels[labels.len() - 1].len() == 2
            && labels[labels.len() - 2].len() <= 3;
        labels[labels.len().saturating_sub(if is_double { 3 } else { 2 })..].join(".")
    };
    owner(one) == owner(other)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Leaving {
    pub how: Option<Unsubscribe>,
    /// The address for one request.
    pub now: Option<String>,
    /// What the letter for it has to be about.
    pub subject: String,
}

/// How to leave a mailing list, the easiest way first.
pub fn unsubscribe(headers: &Headers) -> Leaving {
    let list = value(headers, "List-Unsubscribe");
    let mut addresses: Vec<&str> =
        list.split('<').skip(1).filter_map(|it| Some(it.split_once('>')?.0.trim())).collect();
    if addresses.is_empty() {
        addresses = list.split(',').map(str::trim).collect();
    }
    // A program can break a long address, and the line break is no part of it.
    let addresses: Vec<String> = addresses
        .iter()
        .filter_map(|it| links::allowed(&it.split_whitespace().collect::<String>()))
        .collect();
    let page = addresses.iter().find(|it| it.starts_with("http"));
    let post = value(headers, "List-Unsubscribe-Post").to_lowercase();
    let secure = page.into_iter().chain(&addresses).find(|it| it.starts_with("https:"));
    if post.contains("list-unsubscribe=one-click")
        && let Some(url) = secure
        && let Some(site) = links::site(url)
    {
        let how = Some(Unsubscribe::Now { site });
        return Leaving { how, now: Some(url.clone()), subject: String::new() };
    }
    if let Some(letter) = addresses.iter().find_map(|it| url::Url::parse(it).ok().filter(is_letter))
    {
        let subject = letter.query_pairs().find(|(name, _)| name.eq_ignore_ascii_case("subject"));
        let subject = subject.map_or(String::new(), |(_, it)| clean_line(&it));
        let how = Some(Unsubscribe::Letter { address: mail_address(&letter) });
        return Leaving { how, now: None, subject };
    }
    let how = page.map(|url| Unsubscribe::Page { url: url.clone() });
    Leaving { how, ..Default::default() }
}

fn is_letter(url: &url::Url) -> bool {
    url.scheme() == "mailto" && links::is_address(&mail_address(url))
}

fn mail_address(url: &url::Url) -> String {
    let path = url.path().replace("%40", "@").replace("%2B", "+").replace("%3D", "=");
    clean_address(path.split(',').next().unwrap_or_default())
}

/// Whether a machine wrote it because it got a letter: out of office, or that nobody has this address (RFC 3834).
pub fn is_automatic(headers: &Headers, from: &Person) -> bool {
    let has = |name: &str| headers.contains(name.to_string());
    let is_automatic = value(headers, "Auto-Submitted").to_lowercase();
    let precedence = value(headers, "Precedence").to_lowercase();
    let name = from.address.split('@').next().unwrap_or_default().to_lowercase();
    !matches!(is_automatic.as_str(), "" | "no")
        || precedence == "auto_reply"
        || ["X-Autoreply", "X-Autorespond"].into_iter().any(has)
        || matches!(name.as_str(), "mailer-daemon" | "postmaster")
}

/// Whether it went to many people, or a machine wrote it.
pub fn is_bulk(headers: &Headers, from: &Person) -> bool {
    let has = |name: &str| headers.contains(name.to_string());
    let precedence = value(headers, "Precedence").to_lowercase();
    let name = from.address.split('@').next().unwrap_or_default().to_lowercase();
    let name: String = name.chars().filter(|it| it.is_alphanumeric()).collect();
    let machines = ["noreply", "donotreply", "notification", "newsletter", "mailerdaemon"];
    ["List-Id", "List-Unsubscribe", "Feedback-ID"].into_iter().any(has)
        || is_automatic(headers, from)
        || matches!(precedence.as_str(), "bulk" | "list" | "junk")
        || machines.iter().any(|it| name.contains(it))
}

/// The letters that a letter follows, the oldest first.
pub fn references(headers: &Headers) -> Vec<String> {
    const MOST: usize = 100;
    let mut ids: Vec<String> = Vec::new();
    for name in ["References", "In-Reply-To"] {
        for header in headers.all(name) {
            let parsed = header.parse_as(HeaderForm::MessageIds);
            let known = parsed.value().as_text_list().into_iter();
            for id in known.flat_map(|it| it.iter().map(clean_address).collect::<Vec<_>>()) {
                if !id.is_empty() && !ids.contains(&id) && ids.len() < 1000 {
                    ids.push(id);
                }
            }
        }
    }
    // The first one is what a conversation is found by, and the last ones are the nearest.
    if ids.len() > MOST {
        ids.drain(1..ids.len() - MOST + 1);
    }
    ids
}
