//! Who gets the answer to a letter, and what it is about.

use os_core::MailFile;
use os_core::mail::{Draft, DraftFile, Letter, MailAccount, Person};

use super::headers::person_text;
use super::subjects;

pub fn start(account: &MailAccount, own: &[String], letter: &Letter, all: bool) -> Draft {
    let is_own = |it: &Person| {
        let same = |own: &str| own.trim().eq_ignore_ascii_case(&it.address);
        same(&account.address) || own.iter().any(|it| same(it))
    };
    let others = |people: &[Person]| -> Vec<Person> {
        people.iter().filter(|it| !is_own(it) && !it.address.is_empty()).cloned().collect()
    };
    let from = std::slice::from_ref(&letter.from);
    let mut to = others(&letter.reply_to);
    if is_own(&letter.from) {
        // More to say to the same people.
        to = others(&letter.to);
        if to.is_empty() {
            to = others(&letter.cc);
        }
    } else if to.is_empty() {
        to = others(from);
    }
    if to.is_empty() {
        // A letter to oneself.
        to = from.iter().filter(|it| !it.address.is_empty()).cloned().collect();
    }
    for person in &mut to {
        if person.name.is_empty() && person.address.eq_ignore_ascii_case(&letter.from.address) {
            person.name.clone_from(&letter.from.name);
        }
    }
    let mut cc = Vec::new();
    if all {
        for person in others(&letter.to).into_iter().chain(others(&letter.cc)) {
            let is_same = |it: &&Person| it.address.eq_ignore_ascii_case(&person.address);
            if to.iter().chain(&cc).find(is_same).is_none() {
                cc.push(person);
            }
        }
    }
    Draft {
        account: account.id.clone(),
        to: line(&to),
        cc: line(&cc),
        subject: subjects::answer(&letter.subject),
        with_original: true,
        ..Draft::default()
    }
}

pub fn forward(account: &MailAccount, letter: &Letter, files: &[MailFile]) -> Draft {
    let file = |it: &MailFile| DraftFile { name: it.name.clone(), size: it.bytes.len() as u64 };
    Draft {
        account: account.id.clone(),
        subject: subjects::forward(&letter.subject),
        with_original: true,
        files: files.iter().map(file).collect(),
        ..Draft::default()
    }
}

fn line(people: &[Person]) -> String {
    people.iter().map(person_text).collect::<Vec<String>>().join(", ")
}
