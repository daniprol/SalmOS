//! Gets into an account on an IMAP server.

use std::sync::Arc;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use os_core::mail::{MailAccount, MailSecurity};
use os_core::tr_with;

use super::parse::{Kind, Response, Value};
use super::{Imap, Part};
use crate::mail::line::{Line, Stopper};
use crate::mail::secret::Secret;
use crate::mail::trouble::Trouble;

impl Imap {
    pub fn connect(
        account: &MailAccount,
        secret: &Secret,
        stopper: &Arc<Stopper>,
    ) -> Result<Imap, Trouble> {
        let server = &account.incoming;
        let line = Line::open(server, stopper)?;
        let mut imap = Imap { line, count: 0, abilities: Vec::new(), open: None };
        match imap.read()? {
            Response::Status { kind: Kind::Ok, code, .. } => imap.note(&code),
            Response::Status { text, .. } => imap.stop_at_bye(Kind::Bye, &text)?,
            _ => {
                let text = tr_with("{server} doesn't speak IMAP", &[("server", &server.host)]);
                return Err(Trouble::Offline(text));
            }
        }
        if server.security == MailSecurity::StartTls {
            imap.tell(&[Part::Word("STARTTLS")])?;
            // What it could do before that is not worth anything, because it came without encryption.
            imap.abilities.clear();
            imap.line = imap.line.with_tls()?;
        }
        if imap.abilities.is_empty() {
            imap.learn_abilities()?;
        }
        imap.log_in(account, secret)?;
        imap.abilities.clear();
        imap.learn_abilities()?;
        Ok(imap)
    }

    fn learn_abilities(&mut self) -> Result<(), Trouble> {
        let mut found: Vec<Value> = Vec::new();
        self.ask(&[Part::Word("CAPABILITY")], &mut |values| {
            if values.first().is_some_and(|name| name.is("CAPABILITY")) {
                found = values;
            }
        })?;
        self.note(&found);
        Ok(())
    }

    fn log_in(&mut self, account: &MailAccount, secret: &Secret) -> Result<(), Trouble> {
        let login = &account.login;
        let tag = match secret {
            Secret::Password(_) if self.can("AUTH=PLAIN") => "AUTHENTICATE PLAIN",
            Secret::Password(password) => {
                let parts = [Part::Word("LOGIN"), Part::Text(login), Part::Text(password)];
                return self.tell(&parts).map(|_| ()).map_err(|why| self.refused(why, secret));
            }
            Secret::Token(_) => "AUTHENTICATE XOAUTH2",
        };
        let proof = BASE64_STANDARD.encode(secret.proof(login));
        let tag = self.send(&[Part::Word(tag)], &mut |_| {})?;
        self.wait_for_more(&tag, &mut |_| {}).map_err(|why| self.refused(why, secret))?;
        self.line.write(format!("{proof}\r\n").as_bytes())?;
        loop {
            match self.read()? {
                // It explains what is wrong, and wants an empty line before it says no.
                Response::More(_) => self.line.write(b"\r\n")?,
                Response::Data(_) => {}
                Response::Status { tag: ended, kind, code, text } => {
                    self.note(&code);
                    if ended == tag {
                        if kind == Kind::Ok {
                            return Ok(());
                        }
                        let code = code.first().map(Value::text).unwrap_or_default();
                        let why = self.no(&format!("{code} {text}"));
                        return Err(self.refused(why, secret));
                    }
                    self.stop_at_bye(kind, &text)?;
                }
            }
        }
    }

    /// Whether the person must help, or the server only has a bad moment.
    fn refused(&self, trouble: Trouble, secret: &Secret) -> Trouble {
        let Trouble::No(text) = trouble else { return trouble };
        let text = secret.hidden_in(&text);
        let said = text.to_lowercase();
        let passes =
            ["unavailable", "temporar", "too many", "try again", "inuse", "serverbug", "limit"];
        if passes.iter().any(|word| said.contains(word)) {
            Trouble::Offline(text)
        } else {
            Trouble::Refused(text)
        }
    }
}
