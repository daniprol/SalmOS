//! Leaves a mailing list: with one request (RFC 8058), with a letter, or on a web page.

use std::time::Duration;

use os_core::mail::{MailAnswer, Unsubscribe};
use os_core::{OsError, tr, tr_with};
use ureq::http::header::LOCATION;
use url::{Host, Url};

use super::letters::read::ReadLetter;
use crate::http::{client, no_answer};

const PATIENCE: Duration = Duration::from_secs(30);
const MOST_REDIRECTS: usize = 3;

/// How to leave the list.
#[derive(Debug, Clone, PartialEq)]
pub enum Way {
    /// It is done already, or only a page is left.
    Done(MailAnswer),
    Letter {
        address: String,
        subject: String,
        body: String,
    },
}

/// `raw` is the whole letter.
pub fn unsubscribe(read: &ReadLetter, raw: &[u8]) -> Result<Way, OsError> {
    if let Some(url) = &read.unsubscribe_now {
        return ask(url).map(|()| Way::Done(MailAnswer::Done));
    }
    match &read.letter.unsubscribe {
        Some(Unsubscribe::Letter { address }) => Ok(letter_to(address, raw)),
        Some(Unsubscribe::Page { url }) => Ok(Way::Done(MailAnswer::Page { url: url.clone() })),
        Some(Unsubscribe::Now { .. }) | None => {
            Err(OsError::Invalid(tr("this letter doesn't say how to leave the list").into()))
        }
    }
}

/// One request that says only what the standard wants. No cookies, no name, no address.
fn ask(url: &str) -> Result<(), OsError> {
    let mut url = allowed(url)?;
    let mut is_post = true;
    for _ in 0..=MOST_REDIRECTS {
        let agent = client(url.as_str());
        let answer = if is_post {
            let form = [("List-Unsubscribe", "One-Click")];
            let request = agent.post(url.as_str());
            request.config().timeout_global(Some(PATIENCE)).build().send_form(form)
        } else {
            let request = agent.get(url.as_str());
            request.config().timeout_global(Some(PATIENCE)).build().call()
        };
        let answer = answer.map_err(|error| OsError::Web(no_answer(url.as_str(), &error)))?;
        let status = answer.status();
        if status.is_success() {
            return Ok(());
        }
        let next = answer.headers().get(LOCATION).and_then(|next| next.to_str().ok());
        let Some(next) = next.filter(|_| status.is_redirection()) else {
            return Err(OsError::Web(tr_with(
                "{server} did not take you off the list: {status}",
                &[("server", &url.host_str().unwrap_or_default()), ("status", &status)],
            )));
        };
        let next = url.join(next).map_err(|_| not_safe(url.as_str()))?;
        url = allowed(next.as_str())?;
        is_post = matches!(status.as_u16(), 307 | 308);
    }
    Err(not_safe(url.as_str()))
}

/// A letter comes from anybody, so its address must not lead into the network of the person.
fn allowed(url: &str) -> Result<Url, OsError> {
    let url = Url::parse(url).map_err(|_| not_safe(url))?;
    let is_site = matches!(url.host(), Some(Host::Domain(host)) if host.contains('.')
        && !host.ends_with(".local") && !host.ends_with(".localhost"));
    let has_name = !url.username().is_empty() || url.password().is_some();
    if url.scheme() != "https" || !is_site || has_name {
        return Err(not_safe(url.as_str()));
    }
    Ok(url)
}

fn not_safe(url: &str) -> OsError {
    OsError::Web(tr_with("{url} is no safe address for this", &[("url", &url)]))
}

/// The letter that the list wants. Its subject is often a code, and only the head of the letter has it.
fn letter_to(address: &str, raw: &[u8]) -> Way {
    let mut way =
        Way::Letter { address: address.into(), subject: "unsubscribe".into(), body: String::new() };
    let head = head_line(raw, "list-unsubscribe").unwrap_or_default();
    let links = head.split('<').filter_map(|part| part.split_once('>')).map(|(link, _)| link);
    let mut links =
        links.filter_map(|link| Url::parse(&link.replace(char::is_whitespace, "")).ok());
    if let Some(link) = links.find(|link| link.scheme() == "mailto")
        && let Way::Letter { subject, body, .. } = &mut way
    {
        for (name, value) in link.query_pairs() {
            let clean: String = value.chars().filter(|it| !it.is_control()).take(500).collect();
            match name.to_lowercase().as_str() {
                "subject" => *subject = clean,
                "body" => *body = clean,
                _ => {}
            }
        }
    }
    way
}

/// A line of the head of a letter, together with the lines that go on with it.
fn head_line(raw: &[u8], name: &str) -> Option<String> {
    let end = raw.windows(4).position(|end| end == b"\r\n\r\n").unwrap_or(raw.len());
    let head = String::from_utf8_lossy(&raw[..end]);
    let mut lines = head.lines().skip_while(|line| {
        !line.split_once(':').is_some_and(|(known, _)| known.trim().eq_ignore_ascii_case(name))
    });
    let mut found = lines.next()?.split_once(':')?.1.to_string();
    for line in lines.take_while(|line| line.starts_with([' ', '\t'])) {
        found += line;
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sites_outside_are_asked() {
        assert!(allowed("https://list.example/u?a=1").is_ok());
        for bad in [
            "http://list.example/u",
            "https://127.0.0.1/u",
            "https://[::1]/u",
            "https://2130706433/u",
            "https://localhost/u",
            "https://printer.local/u",
            "https://a:b@list.example/u",
            "file:///etc/passwd",
            "x",
        ] {
            assert!(allowed(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_code_for_the_list_is_in_the_subject() {
        let raw = b"Subject: x\r\nList-Unsubscribe: <https://a.example/u>,\r\n \
            <mailto:leave@a.example?subject=leave%20123>\r\n\r\nList-Unsubscribe: no";
        let expected = Way::Letter {
            address: "leave@a.example".into(),
            subject: "leave 123".into(),
            body: String::new(),
        };
        assert_eq!(letter_to("leave@a.example", raw), expected);
        assert!(
            matches!(letter_to("b@c", b""), Way::Letter { subject, .. } if subject == "unsubscribe")
        );
    }
}
