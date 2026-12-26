//! Letters that the person writes: drafts, answers, and into the outbox. The outbox itself is in
//! [`super::outbox`].

use os_core::mail::{Draft, MailAccount, MailAnswer, Reply};
use os_core::{MailFile, OsError, tr};

use super::engine::Engine;
use super::store::{accounts, changes, drafts, letters};
use super::tools::{
    answer_invite, read_letter, read_people, start_answer, start_forward, write_letter,
};
use super::unsubscribe::{Way, unsubscribe};

impl Engine {
    pub fn answer(&self, letter: i64, all: bool) -> Result<MailAnswer, OsError> {
        let (account, own) = self.about(letter)?;
        let draft = start_answer(&account, &own, &self.raw(letter)?, all);
        let draft = Draft { id: 0, account: account.id, answers: Some(letter), ..draft };
        let now_ms = self.now_ms();
        let draft = self.store.write(|db| drafts::keep(db, &draft, now_ms))?;
        Ok(MailAnswer::Draft { draft })
    }

    pub fn forward(&self, letter: i64) -> Result<MailAnswer, OsError> {
        let (account, _) = self.about(letter)?;
        let (draft, files) = start_forward(&account, &self.raw(letter)?);
        let draft = Draft { id: 0, account: account.id, forwards: Some(letter), ..draft };
        let now_ms = self.now_ms();
        let draft = self.store.write(|db| {
            let id = drafts::keep(db, &draft, now_ms)?.id;
            files.iter().try_for_each(|file| drafts::attach(db, id, file))?;
            drafts::open(db, id)
        })?;
        Ok(MailAnswer::Draft { draft })
    }

    pub fn open_draft(&self, draft: i64) -> Result<MailAnswer, OsError> {
        let draft = self.store.read(|db| drafts::open(db, draft))?;
        Ok(MailAnswer::Draft { draft })
    }

    pub fn keep_draft(&self, draft: &Draft) -> Result<MailAnswer, OsError> {
        let now_ms = self.now_ms();
        let draft = self.store.write(|db| {
            accounts::get(db, &draft.account)?;
            drafts::keep(db, draft, now_ms)
        })?;
        Ok(MailAnswer::Draft { draft })
    }

    pub fn attach(&self, draft: i64, file: &MailFile) -> Result<MailAnswer, OsError> {
        let draft = self.store.write(|db| {
            drafts::attach(db, draft, file)?;
            drafts::open(db, draft)
        })?;
        Ok(MailAnswer::Draft { draft })
    }

    pub fn detach(&self, draft: i64, file: usize) -> Result<MailAnswer, OsError> {
        let draft = self.store.write(|db| {
            drafts::detach(db, draft, file)?;
            drafts::open(db, draft)
        })?;
        Ok(MailAnswer::Draft { draft })
    }

    /// Makes the letter now, so that every mistake shows at once and not when nobody looks anymore.
    pub fn send(&self, draft: &Draft, at_ms: u64) -> Result<MailAnswer, OsError> {
        let account = self.store.read(|db| accounts::get(db, &draft.account))?;
        let draft = Draft { problem: String::new(), ..draft.clone() };
        let now_ms = self.now_ms();
        let draft = self.store.write(|db| drafts::keep(db, &draft, now_ms))?;
        let mut receivers = Vec::new();
        for line in [&draft.to, &draft.cc, &draft.bcc] {
            receivers.extend(read_people(line)?);
        }
        if receivers.is_empty() {
            return Err(OsError::Invalid(
                tr("nobody gets this letter yet. Enter an address").into(),
            ));
        }
        let original = match draft.answers.or(draft.forwards) {
            // The text of the other letter may be nowhere anymore. Then the answer goes without it.
            Some(letter) if draft.with_original => Some(self.raw(letter)?),
            Some(letter) => self.raw(letter).ok(),
            None => None,
        };
        let files = self.store.read(|db| drafts::files(db, draft.id))?;
        let at_ms = at_ms.max(now_ms);
        let id = message_id(&account)?;
        let letter = write_letter(&account, &draft, &files, original.as_deref(), at_ms, &id)?;
        let kind = drafts::LETTER;
        self.store.write(|db| drafts::queue(db, draft.id, kind, &letter, at_ms))?;
        self.ring_outbox();
        Ok(MailAnswer::Sending { draft: draft.id, at_ms })
    }

    pub fn unsend(&self, draft: i64) -> Result<MailAnswer, OsError> {
        let draft = self.store.write(|db| drafts::take_back(db, draft))?;
        Ok(MailAnswer::Draft { draft })
    }

    pub fn answer_invite(&self, letter: i64, reply: Reply) -> Result<MailAnswer, OsError> {
        let (account, _) = self.about(letter)?;
        let raw = self.raw(letter)?;
        let now_ms = self.now_ms();
        let answer = answer_invite(&account, &raw, reply, now_ms, &message_id(&account)?)?;
        let title = read_letter(&raw).letter.subject;
        let draft = Draft {
            account: account.id,
            to: answer.to.join(", "),
            subject: title,
            answers: Some(letter),
            ..Draft::default()
        };
        self.store.write(|db| {
            let id = drafts::keep(db, &draft, now_ms)?.id;
            letters::set_reply(db, letter, Some(reply))?;
            drafts::queue(db, id, drafts::INVITE, &answer, now_ms)
        })?;
        self.ring_outbox();
        Ok(MailAnswer::Done)
    }

    pub fn leave_list(&self, letter: i64) -> Result<MailAnswer, OsError> {
        let (account, _) = self.about(letter)?;
        let raw = self.raw(letter)?;
        let (address, subject, body) = match unsubscribe(&read_letter(&raw), &raw)? {
            Way::Done(answer) => return Ok(answer),
            Way::Letter { address, subject, body } => (address, subject, body),
        };
        // It says nothing about the person but their address, which the list has anyway.
        let account = MailAccount { signature: String::new(), ..account };
        let (id, now_ms) = (message_id(&account)?, self.now_ms());
        let draft =
            Draft { account: account.id.clone(), to: address, subject, body, ..Draft::default() };
        let letter = write_letter(&account, &draft, &[], None, now_ms, &id)?;
        self.store.write(|db| {
            let id = drafts::keep(db, &draft, now_ms)?.id;
            drafts::queue(db, id, drafts::UNSUBSCRIBE, &letter, now_ms)
        })?;
        self.ring_outbox();
        Ok(MailAnswer::Done)
    }

    /// The account of a letter, and all addresses of the person.
    fn about(&self, letter: i64) -> Result<(MailAccount, Vec<String>), OsError> {
        self.store.read(|db| {
            let missing = || OsError::Invalid(tr("this letter is not here anymore").into());
            let account = letters::account_of(db, letter)?.ok_or_else(missing)?;
            Ok((accounts::get(db, &account)?, accounts::own_addresses(db)?))
        })
    }

    /// The letter that was answered or passed on gets a mark, here and on the server.
    pub fn mark_original(&self, draft: &Draft) -> Result<(), OsError> {
        self.store.write(|db| {
            if let Some(letter) = draft.answers {
                changes::mark_answered(db, letter, "\\Answered")?;
            }
            if let Some(letter) = draft.forwards {
                changes::mark_answered(db, letter, "$Forwarded")?;
            }
            Ok(())
        })
    }
}

/// An id that no other letter has, and that says nothing but the domain of the address.
fn message_id(account: &MailAccount) -> Result<String, OsError> {
    let mut bytes = [0; 16];
    aws_lc_rs::rand::fill(&mut bytes)
        .map_err(|_| OsError::Web(tr("this computer has no random numbers").into()))?;
    let random: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let domain = account.address.rsplit_once('@').map_or("localhost", |(_, domain)| domain);
    Ok(format!("{random}@{domain}"))
}
