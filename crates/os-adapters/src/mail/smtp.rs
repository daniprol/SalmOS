//! Sends letters (SMTP, RFC 5321). A letter leaves once: right before the last word to the server the
//! caller notes it, and when no answer comes after that, nobody tries again.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use os_core::mail::{MailAccount, MailSecurity};
use os_core::{OsError, tr, tr_with};

use super::imap::shorten;
use super::letters::write::Outgoing;
use super::line::{Line, Stopper};
use super::secret::Secret;
use super::trouble::Trouble;

/// Some servers look for viruses before they answer.
const LAST_PATIENCE: Duration = Duration::from_secs(5 * 60);

/// Why a letter was not sent.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// It is worth another try.
    Later(String),
    Never(String),
    /// The server doesn't take the password.
    Refused(String),
    /// Everything was said, but the answer never came. It may have been sent.
    Unknown,
    /// The person took it back.
    TakenBack,
}

struct Smtp {
    line: Line,
    /// What the server can do, such as `SIZE 35882577`, in capital letters.
    abilities: Vec<String>,
}

/// Tries whether the server takes the password.
pub fn check(
    account: &MailAccount,
    secret: &Secret,
    stopper: &Arc<Stopper>,
) -> Result<(), Trouble> {
    let mut smtp = Smtp::connect(account, secret, stopper)?;
    smtp.quit();
    Ok(())
}

/// Sends a letter. `before_last` is called before the last step, and says whether to go on.
pub fn send(
    account: &MailAccount,
    secret: &Secret,
    letter: &Outgoing,
    stopper: &Arc<Stopper>,
    before_last: &mut dyn FnMut() -> Result<bool, OsError>,
) -> Result<(), Failure> {
    let mut smtp = Smtp::connect(account, secret, stopper).map_err(|trouble| match trouble {
        Trouble::Refused(why) => Failure::Refused(why),
        Trouble::No(why) => Failure::Never(why),
        trouble => Failure::Later(trouble.in_words()),
    })?;
    smtp.announce(letter)?;
    if !before_last().map_err(|error| Failure::Later(error.to_string()))? {
        return Err(Failure::TakenBack);
    }
    smtp.line.write(&with_dots(&letter.raw)).map_err(|_| Failure::Unknown)?;
    let answer = smtp.line.read_line_within(LAST_PATIENCE).ok().flatten();
    let answer = answer.ok_or(Failure::Unknown)?;
    let (code, text) = smtp.rest_of_answer(&answer).map_err(|_| Failure::Unknown)?;
    match code {
        200..300 => {
            smtp.quit();
            Ok(())
        }
        _ => Err(smtp.failure(code, &text)),
    }
}

impl Smtp {
    fn connect(
        account: &MailAccount,
        secret: &Secret,
        stopper: &Arc<Stopper>,
    ) -> Result<Smtp, Trouble> {
        let server = &account.outgoing;
        let mut smtp = Smtp { line: Line::open(server, stopper)?, abilities: Vec::new() };
        let (code, text) = smtp.answer()?;
        if code != 220 {
            return Err(Trouble::Offline(smtp.said(&text)));
        }
        smtp.greet()?;
        if server.security == MailSecurity::StartTls {
            let (code, text) = smtp.ask("STARTTLS")?;
            if code != 220 {
                return Err(Trouble::No(smtp.said(&text)));
            }
            smtp.line = smtp.line.with_tls()?;
            // What it could do before that is not worth anything, because it came without encryption.
            smtp.greet()?;
        }
        smtp.log_in(account, secret)?;
        Ok(smtp)
    }

    /// The name of this computer is nobody's business, so it goes without one.
    fn greet(&mut self) -> Result<(), Trouble> {
        let (code, text) = self.ask("EHLO [127.0.0.1]")?;
        if code != 250 {
            return Err(Trouble::No(self.said(&text)));
        }
        self.abilities = text.lines().skip(1).map(|line| line.trim().to_uppercase()).collect();
        Ok(())
    }

    /// What follows the name of an ability.
    fn ability(&self, name: &str) -> Option<&str> {
        self.abilities.iter().find_map(|line| {
            let rest = line.strip_prefix(name)?;
            (rest.is_empty() || rest.starts_with([' ', '=']))
                .then(|| rest.trim_start_matches([' ', '=']))
        })
    }

    fn log_in(&mut self, account: &MailAccount, secret: &Secret) -> Result<(), Trouble> {
        // A server on this computer may trust everybody here.
        let Some(ways) = self.ability("AUTH").map(str::to_string) else {
            if self.line.has_tls() && !super::line::is_this_computer(self.line.host()) {
                let text = tr("it lets nobody sign in there");
                return Err(Trouble::No(self.said(text)));
            }
            return Ok(());
        };
        let can = |way: &str| ways.split(' ').any(|known| known == way);
        let encode = |text: &str| BASE64_STANDARD.encode(text);
        let (mut code, mut text) = match secret {
            Secret::Token(_) => {
                self.ask(&format!("AUTH XOAUTH2 {}", encode(&secret.proof(&account.login))))?
            }
            Secret::Password(password) if !can("PLAIN") && can("LOGIN") => {
                let mut answer = self.ask("AUTH LOGIN")?;
                for word in [&account.login, password] {
                    if answer.0 == 334 {
                        answer = self.ask(&encode(word))?;
                    }
                }
                answer
            }
            Secret::Password(_) => {
                self.ask(&format!("AUTH PLAIN {}", encode(&secret.proof(&account.login))))?
            }
        };
        if code == 334 {
            // It explains what is wrong, and wants an empty line before it says no.
            (code, text) = self.ask("")?;
        }
        let why = secret.hidden_in(&self.said(&text));
        match code {
            235 => Ok(()),
            400..500 => Err(Trouble::Offline(why)),
            _ => Err(Trouble::Refused(why)),
        }
    }

    /// Says from whom and to whom the letter is. Nobody gets it when one of them is refused.
    fn announce(&mut self, letter: &Outgoing) -> Result<(), Failure> {
        let later = |trouble: Trouble| Failure::Later(trouble.in_words());
        let limit = self.ability("SIZE").and_then(|size| size.parse::<usize>().ok());
        if let Some(limit) = limit.filter(|limit| *limit > 0 && *limit < letter.raw.len()) {
            let limit = limit / 1024 / 1024;
            return Err(Failure::Never(tr_with(
                "the letter is too large. {server} takes at most {limit} MB",
                &[("server", &self.line.host()), ("limit", &limit)],
            )));
        }
        let mut more = String::new();
        if !letter.raw.is_ascii() && self.ability("8BITMIME").is_some() {
            more += " BODY=8BITMIME";
        }
        let addresses = letter.to.iter().chain([&letter.from]);
        if addresses.clone().any(|address| !address.is_ascii()) {
            if self.ability("SMTPUTF8").is_none() {
                let text = tr("it only takes addresses with English letters");
                return Err(Failure::Never(self.said(text)));
            }
            more += " SMTPUTF8";
        }
        // An address can't bring a command of its own.
        if addresses.clone().any(|it| it.contains(['\r', '\n', '<', '>', ' ']) || it.is_empty()) {
            return Err(Failure::Never(tr("one of the addresses can't be right").into()));
        }
        let (code, text) =
            self.ask(&format!("MAIL FROM:<{}>{more}", letter.from)).map_err(later)?;
        if code != 250 {
            return Err(self.failure(code, &text));
        }
        for address in &letter.to {
            let (code, text) = self.ask(&format!("RCPT TO:<{address}>")).map_err(later)?;
            if !matches!(code, 250..=252) {
                let why = tr_with(
                    "{address} was refused: {why}",
                    &[("address", address), ("why", &shorten(&text))],
                );
                self.quit();
                return Err(if code < 500 { Failure::Later(why) } else { Failure::Never(why) });
            }
        }
        let (code, text) = self.ask("DATA").map_err(later)?;
        if code == 354 { Ok(()) } else { Err(self.failure(code, &text)) }
    }

    fn failure(&self, code: u32, text: &str) -> Failure {
        let why = self.said(text);
        if (500..600).contains(&code) { Failure::Never(why) } else { Failure::Later(why) }
    }

    fn said(&self, text: &str) -> String {
        let why = shorten(&text.replace('\n', " "));
        tr_with("{server} said no: {why}", &[("server", &self.line.host()), ("why", &why)])
    }

    fn ask(&mut self, command: &str) -> Result<(u32, String), Trouble> {
        self.line.write(format!("{command}\r\n").as_bytes())?;
        self.answer()
    }

    fn answer(&mut self) -> Result<(u32, String), Trouble> {
        let first = self.line.read_line()?;
        self.rest_of_answer(&first)
    }

    /// An answer has several lines, and all but the last have a `-` after the number.
    fn rest_of_answer(&mut self, first: &[u8]) -> Result<(u32, String), Trouble> {
        let mut line = String::from_utf8_lossy(first).into_owned();
        let mut text = String::new();
        loop {
            text += line.get(4..).unwrap_or_default();
            if line.as_bytes().get(3) != Some(&b'-') {
                break;
            }
            text.push('\n');
            line = String::from_utf8_lossy(&self.line.read_line()?).into_owned();
        }
        Ok((line.get(..3).and_then(|code| code.parse().ok()).unwrap_or(0), text))
    }

    fn quit(&mut self) {
        // All is done, so it doesn't matter whether the server hears it.
        let _ = self.line.write(b"QUIT\r\n");
    }
}

/// The letter as it goes over the line: a line with a dot alone is its end, so its own dots are doubled.
fn with_dots(raw: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(raw.len() + 100);
    for line in raw.strip_suffix(b"\n").unwrap_or(raw).split(|byte| *byte == b'\n') {
        if line.first() == Some(&b'.') {
            bytes.push(b'.');
        }
        bytes.extend_from_slice(line.strip_suffix(b"\r").unwrap_or(line));
        bytes.extend_from_slice(b"\r\n");
    }
    bytes.extend_from_slice(b".\r\n");
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dot_in_a_letter_does_not_end_it() {
        assert_eq!(with_dots(b"a\r\n.\r\n..b\nc"), b"a\r\n..\r\n...b\r\nc\r\n.\r\n");
        assert_eq!(with_dots(b"a\r\n"), b"a\r\n.\r\n");
    }
}
