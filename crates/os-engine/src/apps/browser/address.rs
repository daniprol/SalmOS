//! What a person types into the address line, as an address.

use os_core::tr;

/// Finds what has no address. It answers with a page that works without scripts.
const SEARCH: &str = "https://html.duckduckgo.com/html/?q=";

/// The address for a text: `a.org` gets its `https://`, and words become a search. Everything but
/// the web, such as `file:`, is an error.
pub fn from_text(text: &str) -> Result<String, String> {
    let text = text.trim();
    let start = text.split(['/', '?', '#']).next().unwrap_or_default();
    if let Some((scheme, _)) = text.split_once("://") {
        return match scheme.to_ascii_lowercase().as_str() {
            scheme @ ("http" | "https") => Ok(format!("{scheme}{}", &text[scheme.len()..])),
            _ => Err(tr("Only http and https addresses can be opened").into()),
        };
    }
    let (host, port) = start.split_once(':').unwrap_or((start, ""));
    let is_port = port.chars().all(|ch| ch.is_ascii_digit());
    let is_word = host.chars().all(|ch| ch.is_ascii_alphabetic());
    if !is_port && is_word && !text.contains(char::is_whitespace) {
        return Err(tr("Only http and https addresses can be opened").into());
    }
    let is_local = host == "localhost" || host.parse::<std::net::Ipv4Addr>().is_ok();
    let is_name = host.contains('.') && !host.starts_with('.') && !host.ends_with('.');
    if text.contains(char::is_whitespace) || !is_port || !(is_local || is_name) {
        return Ok(format!("{SEARCH}{}", escaped(text)));
    }
    Ok(format!("{}://{text}", if is_local { "http" } else { "https" }))
}

/// The website of an address, such as `a.org`. A user name before it would only mislead.
pub fn site_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    host.rsplit('@').next().unwrap_or_default()
}

fn escaped(text: &str) -> String {
    let escape = |byte: u8| match byte {
        b' ' => "+".to_string(),
        byte if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) => {
            char::from(byte).to_string()
        }
        byte => format!("%{byte:02X}"),
    };
    text.bytes().map(escape).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_becomes_an_address_or_a_search() {
        for (text, expected) in [
            ("a.org", "https://a.org"),
            (" a.org/x?y=1#z ", "https://a.org/x?y=1#z"),
            ("a.org:8080/x", "https://a.org:8080/x"),
            ("HTTP://A.org", "http://A.org"),
            ("localhost:3000", "http://localhost:3000"),
            ("127.0.0.1/x", "http://127.0.0.1/x"),
            ("salmon", "https://html.duckduckgo.com/html/?q=salmon"),
            ("what is rust?", "https://html.duckduckgo.com/html/?q=what+is+rust%3F"),
            ("río & co.", "https://html.duckduckgo.com/html/?q=r%C3%ADo+%26+co."),
            ("note: a.org", "https://html.duckduckgo.com/html/?q=note%3A+a.org"),
        ] {
            assert_eq!(from_text(text).as_deref(), Ok(expected), "{text}");
        }
        for text in ["file:///etc/passwd", "javascript:alert(1)", "data:text/html,a", "about:blank"]
        {
            assert!(from_text(text).is_err(), "{text}");
        }
    }

    #[test]
    fn the_site_is_where_the_page_really_comes_from() {
        assert_eq!(site_of("https://a.org:80/b.org"), "a.org:80");
        assert_eq!(site_of("https://bank.com@evil.org/x@y"), "evil.org");
        assert_eq!(site_of("https://evil.org\\@bank.com"), "evil.org");
        assert_eq!(site_of(""), "");
    }
}
