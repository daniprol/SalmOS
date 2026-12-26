//! A second connection that only waits until something changes in the inbox (IDLE), so that new letters
//! are here at once.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use os_core::mail::FolderRole;

use crate::mail::engine::Engine;
use crate::mail::imap::Imap;
use crate::mail::office::Office;
use crate::mail::store::accounts;
use crate::mail::trouble::Trouble;

/// A server may end the connection after 29 minutes, and home routers forget it much sooner.
const LONGEST: Duration = Duration::from_secs(9 * 60);
const TICK: Duration = Duration::from_secs(30);
/// When the clock goes on this much more than it should, the computer slept.
const SLEPT_MS: u64 = 45 * 1000;
const WAITS: [u64; 4] = [1, 10, 60, 300];

pub fn start(engine: &Arc<Engine>, office: &Arc<Office>) {
    let (engine, office) = (engine.clone(), office.clone());
    thread::spawn(move || {
        let mut tries = 0;
        loop {
            match watch(&engine, &office, &mut tries) {
                Err(Trouble::Offline(_)) if !office.is_stopped() => {}
                // Whoever connects next starts a new one.
                _ => break,
            }
            // The other connection may be broken too, and finds out when it looks.
            office.wish(|wishes| wishes.inbox = true);
            office.pause(Duration::from_secs(WAITS[tries]));
            tries = (tries + 1).min(WAITS.len() - 1);
        }
        office.set_watched(false);
    });
}

fn watch(engine: &Engine, office: &Office, tries: &mut usize) -> Result<(), Trouble> {
    let (account, inbox) = engine.store.read(|db| {
        let inbox = accounts::with_role(db, &office.account, FolderRole::Inbox)?;
        Ok((accounts::get(db, &office.account)?, inbox))
    })?;
    let Some(inbox) = inbox else { return Ok(()) };
    let mut imap = Imap::connect(&account, &engine.secret(&account)?, &office.stopper)?;
    imap.select(&inbox.path)?;
    // Something can have come before it began to watch.
    office.wish(|wishes| wishes.inbox = true);
    *tries = 0;
    loop {
        let began = Instant::now();
        let (mut before, mut before_ms) = (Instant::now(), engine.now_ms());
        let mut slept = false;
        let has_news = imap.wait(TICK, &mut || {
            let ticked = before.elapsed().as_millis() as u64;
            slept |= engine.now_ms().saturating_sub(before_ms) > ticked + SLEPT_MS;
            (before, before_ms) = (Instant::now(), engine.now_ms());
            !slept && began.elapsed() < LONGEST && !office.is_stopped()
        })?;
        if office.is_stopped() {
            return Err(Trouble::Stopped);
        }
        if slept {
            office.stopper.hang_up();
        }
        if has_news || slept {
            office.wish(|wishes| wishes.inbox = true);
        }
    }
}
