//! Gets data for an app, from the websites that the app lists and from no other. The answer may not lead
//! to another website either, because the person never agreed to that one. Then the app only hears where it is.

use os_core::{Fetched, OsError, tr, tr_with};
use ureq::http::header::LOCATION;
use url::Url;

use super::{MAX_REDIRECTS, ask_through, content};

/// Enough for a list of things, and small enough to keep in the model of an app.
const MAX_BYTES: u64 = 1024 * 1024;

/// A [`os_core::Fetcher`].
pub fn fetch(address: &str, sites: &[String]) -> Result<Fetched, OsError> {
    follow(address, sites, |address| {
        address.scheme() == "https" && address.port().is_none() && address.username().is_empty()
    })
}

fn follow(address: &str, sites: &[String], is_safe: fn(&Url) -> bool) -> Result<Fetched, OsError> {
    let invalid = |_| OsError::Web(tr_with("“{link}” is no link", &[("link", &address)]));
    let mut address = Url::parse(address).map_err(invalid)?;
    for _ in 0..=MAX_REDIRECTS {
        let site = address.host_str().unwrap_or_default();
        if !is_safe(&address) || !sites.iter().any(|known| known == site) {
            return Ok(Fetched::Moved { site: site.into(), address: address.into() });
        }
        let answer = ask_through(address.as_str(), 0)?;
        let next = answer.headers().get(LOCATION).filter(|_| answer.status().is_redirection());
        let next = next.and_then(|it| address.join(it.to_str().ok()?).ok());
        let Some(next) = next else {
            let text = String::from_utf8(content(answer, MAX_BYTES)?);
            return text
                .map(Fetched::Text)
                .map_err(|_| OsError::Web(tr("that file is no text").into()));
        };
        address = next;
    }
    Err(OsError::Web(tr("the website sends the app from one address to the next").into()))
}

#[cfg(test)]
mod tests {
    use super::super::website::{page, website};
    use super::*;

    fn sends_to(address: &str) -> Vec<u8> {
        let head = "HTTP/1.1 302 Found\r\nContent-Length: 0\r\nConnection: close\r\n";
        format!("{head}Location: {address}\r\n\r\n").into_bytes()
    }

    #[test]
    fn data_comes_only_from_the_websites_of_the_app() {
        let site = website(vec![
            ("/today".into(), page("200 OK", b"{ \"degrees\": 21 }")),
            ("/moved".into(), sends_to("/today")),
            ("/away".into(), sends_to("http://localhost:1/today")),
            ("/round".into(), sends_to("/round")),
            ("/large".into(), page("200 OK", &vec![b'x'; MAX_BYTES as usize + 1])),
        ]);
        let get = |path: &str, known: &str| {
            let answer = follow(&format!("{site}{path}"), &[known.into()], |_| true);
            match answer.map_err(|it| it.to_string())? {
                Fetched::Text(text) => Ok(text),
                Fetched::Moved { site, address } => Err(format!("{address} at {site}")),
            }
        };
        assert_eq!(get("/today", "127.0.0.1").unwrap(), "{ \"degrees\": 21 }");
        assert_eq!(get("/moved", "127.0.0.1").unwrap(), "{ \"degrees\": 21 }");
        for (path, known, problem) in [
            ("/today", "a.example", "at 127.0.0.1"),
            ("/away", "127.0.0.1", "at localhost"),
            ("/round", "127.0.0.1", "from one address to the next"),
            ("/large", "127.0.0.1", "too large"),
            ("/nothing", "127.0.0.1", "error 404"),
        ] {
            let error = get(path, known).unwrap_err();
            assert!(error.contains(problem), "{path}: {error}");
        }
    }

    #[test]
    fn only_a_plain_https_address_is_safe() {
        for address in ["http://a.example/x", "https://a.example:81/", "https://me@a.example/"] {
            let answer = fetch(address, &["a.example".into()]).unwrap();
            assert!(matches!(answer, Fetched::Moved { .. }), "{address}");
        }
    }
}
