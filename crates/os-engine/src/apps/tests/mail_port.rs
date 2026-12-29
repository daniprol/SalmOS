//! The way from Mail to the engine of its tests. A test can keep an answer back or let it fail.

use std::sync::MutexGuard;
use std::sync::mpsc::channel;

use os_core::mail::{DraftFile, MailAnswer};
use os_core::{Mail, MailAction, MailFile};

use super::mail_office::{Office, Shared};
use super::*;

fn name_of(action: &MailAction) -> String {
    json!(action)["do"].as_str().unwrap().into()
}

pub fn lock(office: &Shared) -> MutexGuard<'_, Office> {
    office.0.lock().unwrap()
}

pub fn ring(office: &Shared) {
    lock(office).rings += 1;
    office.1.notify_all();
}

/// Writes down what somebody wants, and does it. The answer may have to wait.
fn work<T>(
    office: &Shared,
    action: MailAction,
    work: impl FnOnce(&mut Office) -> Result<T, OsError>,
) -> Result<T, OsError> {
    let name = name_of(&action);
    let mut state = lock(office);
    state.asked.push(action);
    let result = match state.fails.iter().position(|it| *it == name) {
        Some(at) => {
            state.fails.remove(at);
            Err(OsError::Invalid("the disk is full".into()))
        }
        None => work(&mut state),
    };
    if state.held.contains(&name.as_str()) {
        let (go_on, waits) = channel();
        state.waiting.push((name, go_on));
        drop(state);
        ring(office);
        let _ = waits.recv();
    }
    result
}

pub fn port(office: &Shared) -> Mail {
    let [act, attach, file, start, asked] = [0; 5].map(|_| office.clone());
    Mail {
        act: Arc::new(move |action| work(&act, action.clone(), |it| it.answer(action))),
        attach: Arc::new(move |draft, file| {
            let action = MailAction::AttachFile { draft, path: file.name.clone() };
            work(&attach, action, |office| {
                let kept = office.drafts.iter_mut().find(|it| it.id == draft).unwrap();
                kept.files.push(DraftFile { name: file.name, size: file.bytes.len() as u64 });
                Ok(MailAnswer::Draft { draft: kept.clone() })
            })
        }),
        file: Arc::new(move |letter, number| {
            work(&file, MailAction::KeepFile { letter, file: number }, |office| {
                let name = office.letter(letter).files[number].name.clone();
                Ok(MailFile { name, bytes: b"bytes".to_vec() })
            })
        }),
        start: Arc::new(move |tell| lock(&start).tell = Some(tell)),
        is_connected: Arc::new(move || !lock(&asked).accounts.is_empty()),
    }
}
