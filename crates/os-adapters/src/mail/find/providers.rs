//! The servers of well-known providers. Most are from the list of Mozilla
//! (<https://github.com/thunderbird/autoconfig>), the others from the help pages of the provider.

use os_core::mail::{MailSecurity, MailServer, MailSignIn};

use MailSecurity::{StartTls, Tls};

pub struct Provider {
    pub name: &'static str,
    /// The part of an address after the `@`. One that ends with a dot is the start of many.
    pub domains: &'static [&'static str],
    pub incoming: (&'static str, u16, MailSecurity),
    pub outgoing: (&'static str, u16, MailSecurity),
    /// Where the person makes a password for this app. Empty when the usual one works.
    pub key_page: &'static str,
    pub login: Login,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Login {
    Address,
    /// Only the part before the `@`.
    Name,
    Microsoft,
}

use Login::{Address, Microsoft, Name};

const fn at(
    name: &'static str,
    domains: &'static [&'static str],
    incoming: &'static str,
    outgoing: &'static str,
    login: Login,
) -> Provider {
    let (incoming, outgoing) = ((incoming, 993, Tls), (outgoing, 465, Tls));
    Provider { name, domains, incoming, outgoing, key_page: "", login }
}

const YAHOO_KEYS: &str = "https://login.yahoo.com/account/security";
const MICROSOFT_IN: (&str, u16, MailSecurity) = ("outlook.office365.com", 993, Tls);
const BRIDGE: &str = "https://proton.me/mail/bridge";

pub const PROVIDERS: &[Provider] = &[
    Provider {
        key_page: "https://myaccount.google.com/apppasswords",
        ..at("Gmail", &["gmail.com", "googlemail.com"], "imap.gmail.com", "smtp.gmail.com", Address)
    },
    Provider {
        key_page: "https://account.apple.com",
        outgoing: ("smtp.mail.me.com", 587, StartTls),
        ..at("iCloud", &["icloud.com", "me.com", "mac.com"], "imap.mail.me.com", "", Address)
    },
    Provider {
        key_page: "https://app.fastmail.com/settings/security",
        ..at(
            "Fastmail",
            &["fastmail.com", "fastmail.fm", "messagingengine.com", "sent.com"],
            "imap.fastmail.com",
            "smtp.fastmail.com",
            Address,
        )
    },
    Provider {
        key_page: YAHOO_KEYS,
        ..at(
            "Yahoo",
            &["yahoo.", "ymail.com", "rocketmail.com", "myyahoo.com"],
            "imap.mail.yahoo.com",
            "smtp.mail.yahoo.com",
            Address,
        )
    },
    Provider {
        key_page: "https://login.aol.com/account/security",
        ..at("AOL", &["aol.", "aim.com", "netscape.net"], "imap.aol.com", "smtp.aol.com", Address)
    },
    Provider {
        name: "Outlook",
        domains: &["outlook.", "hotmail.", "live.", "msn.com", "windowslive.com", "passport.com"],
        incoming: MICROSOFT_IN,
        outgoing: ("smtp-mail.outlook.com", 587, StartTls),
        key_page: "",
        login: Microsoft,
    },
    Provider {
        name: "Microsoft 365",
        domains: &["onmicrosoft.com", "office365.com", "microsoft.com"],
        incoming: MICROSOFT_IN,
        outgoing: ("smtp.office365.com", 587, StartTls),
        key_page: "",
        login: Microsoft,
    },
    Provider {
        name: "Proton Mail Bridge",
        domains: &["proton.me", "protonmail.com", "protonmail.ch", "pm.me"],
        incoming: ("127.0.0.1", 1143, StartTls),
        outgoing: ("127.0.0.1", 1025, StartTls),
        key_page: BRIDGE,
        login: Address,
    },
    // Germany
    at(
        "GMX",
        &["gmx.net", "gmx.de", "gmx.at", "gmx.ch", "gmx.eu", "gmx.biz", "gmx.org", "gmx.info"],
        "imap.gmx.net",
        "mail.gmx.net",
        Address,
    ),
    at("GMX", &["gmx."], "imap.gmx.com", "mail.gmx.com", Address),
    at("WEB.DE", &["web.de"], "imap.web.de", "smtp.web.de", Name),
    at(
        "Telekom",
        &["t-online.de", "magenta.de"],
        "secureimap.t-online.de",
        "securesmtp.t-online.de",
        Address,
    ),
    at(
        "Vodafone",
        &["vodafonemail.de", "vodafone.de", "arcor.de", "kabelmail.de"],
        "imap.vodafonemail.de",
        "smtp.vodafonemail.de",
        Address,
    ),
    at("Posteo", &["posteo."], "posteo.de", "posteo.de", Address),
    at("Mailbox.org", &["mailbox.org"], "imap.mailbox.org", "smtp.mailbox.org", Address),
    at("IONOS", &["online.de", "onlinehome.de"], "imap.1und1.de", "smtp.1und1.de", Address),
    // Spain
    Provider {
        outgoing: ("smtp.movistar.es", 25, StartTls),
        ..at("Movistar", &["movistar.es"], "imap.movistar.es", "", Address)
    },
    Provider {
        outgoing: ("smtp.telefonica.net", 25, StartTls),
        ..at("Telefónica", &["telefonica.net"], "imap.telefonica.net", "", Address)
    },
    // France
    at("Orange", &["orange.fr", "wanadoo.fr"], "imap.orange.fr", "smtp.orange.fr", Address),
    at("Free", &["free.fr"], "imap.free.fr", "smtp.free.fr", Name),
    at("La Poste", &["laposte.net"], "imap.laposte.net", "smtp.laposte.net", Name),
    at("SFR", &["sfr.fr", "neuf.fr", "club-internet.fr"], "imap.sfr.fr", "smtp.sfr.fr", Address),
    // Italy
    at(
        "Libero",
        &["libero.it", "iol.it", "blu.it", "inwind.it", "giallo.it"],
        "imapmail.libero.it",
        "smtp.libero.it",
        Address,
    ),
    at("Virgilio", &["virgilio.it"], "in.virgilio.it", "out.virgilio.it", Address),
    at("Tiscali", &["tiscali.it"], "imap.tiscali.it", "smtp.tiscali.it", Address),
    Provider {
        incoming: ("imap.tim.it", 143, StartTls),
        outgoing: ("smtp.tim.it", 587, StartTls),
        ..at("TIM", &["tim.it"], "", "", Address)
    },
    Provider {
        incoming: ("in.alice.it", 143, StartTls),
        outgoing: ("out.alice.it", 587, StartTls),
        ..at("Alice", &["alice.it"], "", "", Address)
    },
    at(
        "Aruba PEC",
        &["pec.it", "arubapec.it", "mypec.eu"],
        "imaps.pec.aruba.it",
        "smtps.pec.aruba.it",
        Address,
    ),
    // Portugal and Switzerland
    at("SAPO", &["sapo.", "meo.pt"], "imap.sapo.pt", "smtp.sapo.pt", Address),
    at(
        "Bluewin",
        &["bluewin.ch", "bluemail.ch"],
        "imaps.bluewin.ch",
        "smtpauths.bluewin.ch",
        Address,
    ),
    // Everywhere
    at("Zoho", &["zoho.com", "zohomail.com"], "imap.zoho.com", "smtp.zoho.com", Address),
    at("Zoho", &["zoho.eu", "zohomail.eu"], "imap.zoho.eu", "smtp.zoho.eu", Address),
    at("mail.com", &["mail.com", "email.com"], "imap.mail.com", "smtp.mail.com", Address),
    Provider {
        key_page: "https://id.yandex.com/security/app-passwords",
        ..at("Yandex", &["yandex.", "ya.ru"], "imap.yandex.com", "smtp.yandex.com", Address)
    },
    Provider {
        key_page: "https://account.mail.ru/user/2-step-auth/passwords",
        ..at(
            "Mail.ru",
            &["mail.ru", "inbox.ru", "list.ru", "bk.ru"],
            "imap.mail.ru",
            "smtp.mail.ru",
            Address,
        )
    },
];

impl Provider {
    pub fn incoming(&self) -> MailServer {
        server(self.incoming)
    }

    pub fn outgoing(&self) -> MailServer {
        server(self.outgoing)
    }

    pub fn sign_in(&self) -> MailSignIn {
        if self.login == Microsoft { MailSignIn::Microsoft } else { MailSignIn::Password }
    }
}

fn server((host, port, security): (&str, u16, MailSecurity)) -> MailServer {
    MailServer { host: host.into(), port, security }
}

pub fn for_domain(domain: &str) -> Option<&'static Provider> {
    let is_for = |known: &&str| match known.strip_suffix('.') {
        // `yahoo.` is for `yahoo.es` and `yahoo.co.uk`, but not for `yahoo.shop.example`.
        Some(start) => domain.strip_prefix(start).is_some_and(|rest| {
            rest.starts_with('.') && rest[1..].split('.').all(|part| matches!(part.len(), 2..=3))
        }),
        None => domain == *known,
    };
    PROVIDERS.iter().find(|provider| provider.domains.iter().any(|known| is_for(&known)))
}

/// The provider that has this server, also for an address with a domain of its own.
pub fn for_server(server: &MailServer) -> Option<&'static Provider> {
    let is_it = |(host, port, _): (&str, u16, MailSecurity)| {
        host.eq_ignore_ascii_case(&server.host) && port == server.port
    };
    PROVIDERS.iter().find(|provider| is_it(provider.incoming))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_are_found_by_the_end_of_an_address() {
        let name = |domain: &str| for_domain(domain).map(|provider| provider.name);
        assert_eq!(name("gmail.com"), Some("Gmail"));
        assert_eq!(name("yahoo.co.uk"), Some("Yahoo"));
        assert_eq!(name("hotmail.es"), Some("Outlook"));
        assert_eq!(name("gmx.es"), Some("GMX"));
        assert_eq!(name("telefonica.net"), Some("Telefónica"));
        for other in ["yahoo.shop.example", "notgmail.com", "outlook.example", ""] {
            assert_eq!(name(other), None, "{other}");
        }
    }

    #[test]
    fn no_known_server_is_without_encryption() {
        for provider in PROVIDERS {
            for (host, port, security) in [provider.incoming, provider.outgoing] {
                assert!(!host.is_empty() && port > 0, "{}", provider.name);
                assert_ne!(security, MailSecurity::None, "{}", provider.name);
            }
        }
    }
}
