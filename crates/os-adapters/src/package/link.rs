//! A package behind the link to one file, which people put on the web themselves.

use os_core::{OsError, Package, PackageSource, tr, tr_with};
use url::Url;

use super::{MAX_BYTES, ask, content, site_of, unpack};
use crate::http::is_this_computer;

/// How every archive begins. Only skills are shared in one.
const ARCHIVE: &[u8] = b"PK\x03\x04";

pub fn read(link: &str) -> Result<(Package, PackageSource), OsError> {
    let address = file_address(link)?;
    let answer = ask(address.as_str())?;
    let site = site_of(&answer);
    let bytes = content(answer, MAX_BYTES)?;
    let source = PackageSource::Link { address: link.trim().into(), site };
    if bytes.starts_with(ARCHIVE) {
        let name = address.path().rsplit('/').next().unwrap_or_default();
        return Ok((unpack(name, &bytes)?, source));
    }
    let text = String::from_utf8(bytes);
    let text = text.map_err(|_| OsError::Web(tr("that file is no text").into()))?;
    if text.trim_start().starts_with('<') {
        let problem = tr("there is a web page behind that link. Use the link of the file itself");
        return Err(OsError::Web(problem.into()));
    }
    let package = Package::of_file(address.path(), &text)?;
    Ok((package, source))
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
    use super::super::website::{page, website};
    use super::*;

    /// A link to a file on this computer, with this answer.
    fn link_to(answer: Vec<u8>) -> String {
        website(vec![("/water.lua".into(), answer)]) + "/water.lua"
    }

    fn problem(status: &str, body: &[u8]) -> String {
        read(&link_to(page(status, body))).unwrap_err().to_string()
    }

    #[test]
    fn a_file_on_a_website_is_read_as_it_is() {
        let link = link_to(page("200 OK", b"app = {}\n"));
        let (package, source) = read(&link).unwrap();
        assert_eq!((package.name.as_str(), package.code()), ("water", Some("app = {}\n")));
        assert_eq!(source, PackageSource::Link { address: link, site: "127.0.0.1".into() });
        assert!(problem("404 Not Found", b"").contains("error 404"));
        assert!(problem("200 OK", b"\n<!doctype html>").contains("web page behind"));
        let large = vec![b'x'; MAX_BYTES as usize + 1];
        assert!(problem("200 OK", &large).contains("too large"));
    }

    #[test]
    fn a_link_that_leads_on_says_where_it_ends() {
        let end = link_to(page("200 OK", b"app = {}")).replace("127.0.0.1", "localhost");
        let start = format!("HTTP/1.1 302 Found\r\nLocation: {end}\r\nContent-Length: 0\r\n\r\n");
        let source = read(&link_to(start.into_bytes())).unwrap().1;
        assert_eq!(source.to_string(), "localhost");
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
