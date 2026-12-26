//! Links: which ones may be clicked, and where they are in a plain text.

use url::Url;

use super::clean::is_turn;

/// Longer addresses are no use for anybody.
const LONGEST: usize = 16_000;
/// The time for a word in a text grows with the square of its length.
const LONGEST_WORD: usize = 4000;

/// The address of a link that can be clicked: only `http`, `https` and `mailto`. The name of a site with
/// foreign letters is in the form that shows them (`xn--`).
pub fn allowed(address: &str) -> Option<String> {
    let address = address.trim();
    if address.is_empty() || address.len() > LONGEST {
        return None;
    }
    let whole = if address.starts_with("//") {
        format!("https:{address}")
    } else if starts_with(address, "www.") {
        format!("https://{address}")
    } else {
        address.into()
    };
    let url = Url::parse(&whole).ok()?;
    let is_known = match url.scheme() {
        "http" | "https" => url.has_host(),
        "mailto" => url.path().contains('@'),
        _ => false,
    };
    is_known.then(|| url.into())
}

/// The site of an address, such as `shop.example`.
pub fn site(address: &str) -> Option<String> {
    Url::parse(address).ok()?.host_str().map(String::from)
}

pub fn starts_with(text: &str, start: &str) -> bool {
    text.get(..start.len()).is_some_and(|it| it.eq_ignore_ascii_case(start))
}

/// Cuts a text at its links: every piece with the address that it leads to.
pub fn find(text: &str) -> Vec<(&str, Option<String>)> {
    let mut pieces = Vec::new();
    let mut done = 0;
    let ends_word = |it: char| {
        it.is_whitespace()
            || is_turn(it)
            || matches!(it, '<' | '>' | '"' | '“' | '”' | '«' | '»' | '`' | '|')
    };
    let mut start = 0;
    while start < text.len() {
        let end = text[start..].find(ends_word).map_or(text.len(), |it| start + it);
        let mut place = start;
        while let Some((from, to, address)) = in_word(&text[place..end]) {
            let (from, to) = (place + from, place + to);
            if from > done {
                pieces.push((&text[done..from], None));
            }
            pieces.push((&text[from..to], Some(address)));
            (done, place) = (to, to);
        }
        start = end + text[end..].chars().next().map_or(1, char::len_utf8);
    }
    if done < text.len() {
        pieces.push((&text[done..], None));
    }
    pieces
}

/// The first link in a word: where it starts and ends, and its address.
fn in_word(word: &str) -> Option<(usize, usize, String)> {
    if word.len() > LONGEST_WORD
        || !(word.contains("://") || word.contains('@') || word.contains('.'))
    {
        return None;
    }
    for (from, _) in word.char_indices() {
        let is_start = word[..from].chars().next_back().is_none_or(|it| !it.is_alphanumeric());
        let rest = &word[from..];
        let has_start = ["http://", "https://", "www.", "mailto:"];
        if is_start && has_start.iter().any(|it| starts_with(rest, it) && rest.len() > it.len()) {
            let to = without_end(rest);
            if let Some(address) = allowed(&rest[..to]) {
                return Some((from, from + to, address));
            }
        }
    }
    let at = word.find('@')?;
    let from = word[..at]
        .rfind(|it| !is_local(it))
        .map_or(0, |it| it + word[it..].chars().next().map_or(1, char::len_utf8));
    let is_domain = |it: char| it.is_alphanumeric() || matches!(it, '.' | '-');
    let after = &word[at + 1..];
    let domain = &after[..after.find(|it| !is_domain(it)).unwrap_or(after.len())];
    let domain = domain.trim_end_matches(['.', '-']);
    let to = at + 1 + domain.len();
    let address = &word[from..to];
    is_address(address)
        .then(|| allowed(&format!("mailto:{address}")))
        .flatten()
        .map(|it| (from, to, it))
}

fn is_local(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '.' | '_' | '%' | '+' | '-')
}

/// Whether a word looks like an address for mail.
pub fn is_address(word: &str) -> bool {
    let Some((local, domain)) = word.split_once('@') else { return false };
    let is_label = |it: &str| {
        !it.is_empty()
            && !it.starts_with('-')
            && !it.ends_with('-')
            && it.chars().all(|it| it.is_alphanumeric() || it == '-')
    };
    let last = domain.rsplit('.').next().unwrap_or_default();
    !local.is_empty()
        && !local.starts_with('.')
        && !local.ends_with('.')
        && local.chars().all(is_local)
        && domain.contains('.')
        && domain.split('.').all(is_label)
        && last.chars().count() > 1
        && !last.chars().all(|it| it.is_ascii_digit())
}

/// Where a link ends. A point or a bracket after it belongs to the sentence, unless the link opened the
/// bracket.
fn without_end(link: &str) -> usize {
    let count = |it: char| link.chars().filter(|other| *other == it).count();
    let mut brackets = [('(', ')'), ('[', ']'), ('{', '}')]
        .map(|(open, close)| (close, count(close).saturating_sub(count(open))));
    let mut link = link;
    while let Some(last) = link.chars().next_back() {
        if let Some((_, too_many)) = brackets.iter_mut().find(|(close, _)| *close == last) {
            if *too_many == 0 {
                break;
            }
            *too_many -= 1;
        } else if !".,;:!?'’*…([{".contains(last) {
            break;
        }
        link = &link[..link.len() - last.len_utf8()];
    }
    link.len()
}
