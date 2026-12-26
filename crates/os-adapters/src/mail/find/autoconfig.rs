//! Reads a file with the servers of a provider, as Mozilla has them for its mail program. See
//! <https://www.bucksch.org/1/projects/thunderbird/autoconfiguration/config-file-format.html>.

use os_core::mail::{MailSecurity, MailServer};

/// What such a file says.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub name: String,
    pub incoming: MailServer,
    pub outgoing: MailServer,
    pub login: String,
}

/// Only what this file needs of XML: no entities, no surprises. The first server of each kind that has
/// encryption counts.
pub fn read(text: &str, address: &str) -> Option<Config> {
    let provider = inside(text, "emailProvider")?.1;
    let incoming = server(provider, "incomingServer", "imap", address)?;
    let outgoing = server(provider, "outgoingServer", "smtp", address)?;
    let name = inside(provider, "displayName").map(|(_, name)| name.trim().to_string());
    let login = inside(incoming.1, "username").map(|(_, login)| fill(login, address));
    Some(Config {
        name: name.unwrap_or_default().chars().take(60).collect(),
        incoming: incoming.0,
        outgoing: outgoing.0,
        login: login.unwrap_or_else(|| address.into()),
    })
}

fn server<'a>(
    text: &'a str,
    tag: &str,
    kind: &str,
    address: &str,
) -> Option<(MailServer, &'a str)> {
    let mut rest = text;
    while let Some((attributes, server, after)) = next(rest, tag) {
        rest = after;
        let is_kind = attributes.contains(&format!("\"{kind}\""))
            || attributes.contains(&format!("'{kind}'"));
        let part = |name: &str| inside(server, name).map(|(_, text)| fill(text, address));
        let security = match part("socketType").unwrap_or_default().as_str() {
            "SSL" => MailSecurity::Tls,
            "STARTTLS" => MailSecurity::StartTls,
            _ => continue,
        };
        let host = part("hostname").filter(|host| is_host(host));
        let port = part("port").and_then(|port| port.parse().ok());
        if let (true, Some(host), Some(port)) = (is_kind, host, port) {
            return Some((MailServer { host, port, security }, server));
        }
    }
    None
}

fn is_host(host: &str) -> bool {
    let is_fine = |it: char| it.is_ascii_alphanumeric() || it == '.' || it == '-';
    host.contains('.') && host.len() < 254 && host.chars().all(is_fine)
}

/// Puts the parts of the address into their places.
fn fill(text: &str, address: &str) -> String {
    let (name, domain) = address.split_once('@').unwrap_or((address, ""));
    text.trim()
        .replace("%EMAILADDRESS%", address)
        .replace("%EMAILLOCALPART%", name)
        .replace("%EMAILDOMAIN%", domain)
}

/// The attributes and the inside of the first element with this name.
fn inside<'a>(text: &'a str, tag: &str) -> Option<(&'a str, &'a str)> {
    next(text, tag).map(|(attributes, inside, _)| (attributes, inside))
}

/// The attributes, the inside, and what follows the element.
fn next<'a>(text: &'a str, tag: &str) -> Option<(&'a str, &'a str, &'a str)> {
    let start = format!("<{tag}");
    let mut rest = text;
    loop {
        let (_, after) = rest.split_once(&start)?;
        rest = after;
        // `<username` is not the start of `<user>`.
        if after.starts_with(|letter: char| letter == '>' || letter.is_whitespace()) {
            break;
        }
    }
    let (attributes, after) = rest.split_once('>')?;
    let (inside, after) = after.split_once(&format!("</{tag}>"))?;
    Some((attributes, inside, after))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"<?xml version="1.0"?>
<clientConfig version="1.1"><emailProvider id="a.example">
  <domain>a.example</domain><displayName>A Mail</displayName>
  <incomingServer type="pop3"><hostname>pop.a.example</hostname><port>995</port>
    <socketType>SSL</socketType></incomingServer>
  <incomingServer type="imap"><hostname>imap.%EMAILDOMAIN%</hostname><port>143</port>
    <socketType>plain</socketType></incomingServer>
  <incomingServer type="imap"><hostname>imap.%EMAILDOMAIN%</hostname><port>143</port>
    <socketType>STARTTLS</socketType><username>%EMAILLOCALPART%</username>
    <authentication>password-cleartext</authentication></incomingServer>
  <outgoingServer type="smtp"><hostname>smtp.a.example</hostname><port>465</port>
    <socketType>SSL</socketType></outgoingServer>
</emailProvider></clientConfig>"#;

    #[test]
    fn the_first_server_with_encryption_counts() {
        let config = read(FILE, "ana@a.example").unwrap();
        assert_eq!((config.name.as_str(), config.login.as_str()), ("A Mail", "ana"));
        assert_eq!((config.incoming.host.as_str(), config.incoming.port), ("imap.a.example", 143));
        assert_eq!(config.incoming.security, MailSecurity::StartTls);
        assert_eq!(config.outgoing.host, "smtp.a.example");
    }

    #[test]
    fn a_strange_file_is_no_config() {
        for text in
            ["", "<html>", "<emailProvider></emailProvider>", "<emailProvider", &FILE[..500]]
        {
            assert_eq!(read(text, "ana@a.example"), None);
        }
        let evil = FILE.replace("smtp.a.example", "smtp a\r\nx");
        assert_eq!(read(&evil, "ana@a.example"), None);
    }
}
