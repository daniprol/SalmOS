//! Reads an app that somebody shares as a link. There is no server of SalmOS in between: the link is the
//! address of a plain file that people put on the web themselves.
//!
//! It is only text here. Nothing in it runs, and the person sees it before they keep it.

use std::time::Duration;

use os_core::{LinkText, OsError, tr, tr_with};
use ureq::{Agent, ResponseExt};
use url::Url;

use crate::http::{certificates, is_this_computer, no_answer};

/// Far more than any app has.
const MAX_BYTES: u64 = 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(20);

pub fn read(link: &str) -> Result<LinkText, OsError> {
    let address = file_address(link)?;
    let mut answer = client(&address).get(address.as_str()).call().map_err(|error| {
        OsError::Web(match error {
            ureq::Error::RequireHttpsOnly(_) => tr("the link leads to a page without https").into(),
            error => no_answer(address.as_str(), &error),
        })
    })?;
    let site = answer.get_uri().host().unwrap_or_default().to_string();
    if !answer.status().is_success() {
        let code = answer.status().as_u16();
        return Err(OsError::Web(tr_with(
            "{site} doesn't give that file (error {code})",
            &[("site", &site), ("code", &code)],
        )));
    }
    let body = answer.body_mut().with_config().limit(MAX_BYTES).read_to_vec();
    let body = body.map_err(|error| match error {
        ureq::Error::BodyExceedsLimit(_) => {
            OsError::Web(tr("that file is too large for an app").into())
        }
        error => OsError::Web(no_answer(address.as_str(), &error)),
    })?;
    let text =
        String::from_utf8(body).map_err(|_| OsError::Web(tr("that file is no text").into()))?;
    if text.trim_start().starts_with('<') {
        let problem = tr("there is a web page behind that link. Use the link of the file itself");
        return Err(OsError::Web(problem.into()));
    }
    Ok(LinkText { site, text })
}

/// Follows the link wherever it leads, but only over a safe connection. It has no key with it.
fn client(address: &Url) -> Agent {
    let is_local = is_this_computer(address.as_str());
    let mut settings = Agent::config_builder()
        .tls_config(certificates())
        .http_status_as_error(false)
        .https_only(!is_local)
        .timeout_global(Some(PATIENCE));
    if is_local {
        settings = settings.proxy(None);
    }
    settings.build().new_agent()
}

/// The address of the file itself. GitHub shows a page around each file, and that is the link that
/// people copy.
fn file_address(link: &str) -> Result<Url, OsError> {
    let link = link.trim();
    let whole = if link.contains("://") { link.into() } else { format!("https://{link}") };
    let mut address = Url::parse(&whole)
        .map_err(|_| OsError::Web(tr_with("“{link}” is no link", &[("link", &link)])))?;
    if address.scheme() != "https" && !is_this_computer(address.as_str()) {
        return Err(OsError::Web(tr("only links with https are safe enough").into()));
    }
    let path = address.path().trim_end_matches('/').to_string();
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (address.host_str(), parts.as_slice()) {
        (Some("github.com"), [owner, name, "blob", rest @ ..]) => {
            address.set_path(&format!("/{owner}/{name}/raw/{}", rest.join("/")));
        }
        (Some("gist.github.com"), [_, _]) => address.set_path(&format!("{path}/raw")),
        _ => {}
    }
    Ok(address)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    /// A website on this computer that gives this answer to one question. Returns a link to it.
    fn website(answer: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let link = format!("http://{}/water.lua", listener.local_addr().unwrap());
        thread::spawn(move || {
            let (mut visitor, _) = listener.accept().unwrap();
            let mut question = Vec::new();
            while !question.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                visitor.read_exact(&mut byte).unwrap();
                question.push(byte[0]);
            }
            // The other end hangs up when the file is too large.
            let _ = visitor.write_all(answer.as_bytes());
        });
        link
    }

    fn page(status: &str, body: &str) -> String {
        let length = body.len();
        format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}")
    }

    fn problem(answer: String) -> String {
        read(&website(answer)).unwrap_err().to_string()
    }

    #[test]
    fn a_file_on_a_website_is_read_as_it_is() {
        let link = read(&website(page("200 OK", "app = {}\n"))).unwrap();
        assert_eq!(link, LinkText { site: "127.0.0.1".into(), text: "app = {}\n".into() });
        assert!(problem(page("404 Not Found", "")).contains("error 404"));
        assert!(problem(page("200 OK", "\n<!doctype html>")).contains("web page behind"));
        let large = "x".repeat(MAX_BYTES as usize + 1);
        assert!(problem(page("200 OK", &large)).contains("too large"));
    }

    #[test]
    fn a_link_that_leads_on_says_where_it_ends() {
        let end = website(page("200 OK", "app = {}")).replace("127.0.0.1", "localhost");
        let start = format!("HTTP/1.1 302 Found\r\nLocation: {end}\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(read(&website(start)).unwrap().site, "localhost");
    }

    #[test]
    fn links_to_the_page_of_a_file_lead_to_the_file() {
        for (link, expected) in [
            ("a.example/water.lua", "https://a.example/water.lua"),
            ("https://github.com/a/b/blob/main/x/y.lua", "https://github.com/a/b/raw/main/x/y.lua"),
            ("https://gist.github.com/a/12ab", "https://gist.github.com/a/12ab/raw"),
            ("https://gist.github.com/a/12ab/raw", "https://gist.github.com/a/12ab/raw"),
        ] {
            assert_eq!(file_address(link).unwrap().as_str(), expected);
        }
        for link in ["http://a.example/x.lua", "file:///etc/passwd", "salmos://x", "https://", ""] {
            assert!(file_address(link).is_err(), "{link}");
        }
    }
}
