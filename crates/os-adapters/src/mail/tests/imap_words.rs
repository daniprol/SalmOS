//! What the IMAP server of the tests does with each command.

use super::imap_server::{Folder, Letter, State, uids};
use crate::mail::dates::write_imap_time;
use crate::mail::imap::parse::Value;

type Answer = (Vec<u8>, String, Option<String>);

/// Returns the answer, the code at its end, and the folder that is open then.
pub fn run(state: &mut State, name: &str, words: &[Value], open: Option<String>) -> Answer {
    let mut answer = Vec::new();
    let mut code = String::new();
    let has_changes = state.abilities.contains("CONDSTORE");
    let text = |at: usize| words.get(at).map(Value::text).unwrap_or_default();
    match name {
        "LIST" => {
            for folder in &state.folders {
                let line = format!("* LIST ({}) \"/\" \"{}\"\r\n", folder.flags, folder.path);
                answer.extend(line.bytes());
            }
        }
        "SELECT" => {
            let folder = state.folder(&text(0));
            let mut lines = format!(
                "* {} EXISTS\r\n* OK [UIDVALIDITY {}] x\r\n* OK [UIDNEXT {}] x\r\n",
                folder.letters.len(),
                folder.validity,
                folder.next
            );
            if has_changes {
                lines += &format!("* OK [HIGHESTMODSEQ {}] x\r\n", folder.changes);
            }
            return (lines.into_bytes(), code, Some(text(0)));
        }
        "STATUS" => {
            let folder = state.folder(&text(0));
            let unseen = folder.letters.iter().filter(|letter| !has(letter, "\\Seen")).count();
            let (count, next, validity) = (folder.letters.len(), folder.next, folder.validity);
            let changes = if has_changes { folder.changes } else { 0 };
            let line = format!(
                "* STATUS \"{}\" (MESSAGES {count} UIDNEXT {next} UIDVALIDITY {validity} UNSEEN {unseen} \
                 HIGHESTMODSEQ {changes})\r\n",
                text(0)
            );
            answer.extend(line.bytes());
        }
        "CREATE" => {
            let (path, validity, next) = (text(0), 7, 1);
            state.folders.push(Folder { path, validity, next, ..Folder::default() });
        }
        "APPEND" => {
            let flags = words[1].list().iter().map(Value::text).collect();
            let Some(Value::Bytes(raw)) = words.last() else { panic!("{words:?}") };
            let folder = state.folder(&text(0));
            folder.letters.push(Letter { uid: folder.next, flags, raw: raw.clone() });
            code = format!("[APPENDUID {} {}] ", folder.validity, folder.next);
            folder.next += 1;
            folder.changes += 1;
        }
        "UID SEARCH" => {
            let folder = state.folder(&open.clone().unwrap());
            let id = words.last().filter(|_| words.len() > 1).map(Value::text);
            let wants_deleted = text(0) == "DELETED";
            let is_wanted = |letter: &&Letter| {
                if has(letter, "\\Deleted") != wants_deleted {
                    return false;
                }
                let raw = String::from_utf8_lossy(&letter.raw);
                // Like real servers, any part of the line is enough.
                let line = raw.lines().find_map(|line| line.strip_prefix("Message-ID: "));
                id.as_ref().is_none_or(|id| line.is_some_and(|line| line.contains(id.as_str())))
            };
            let found = folder.letters.iter().filter(is_wanted).map(|it| format!(" {}", it.uid));
            answer.extend(format!("* SEARCH{}\r\n", found.collect::<String>()).bytes());
        }
        "UID FETCH" => {
            let is_wanted = uids(&words[0]);
            let what = format!("{words:?}");
            let folder = state.folder(&open.clone().unwrap());
            for (at, letter) in folder.letters.iter().enumerate().filter(|it| is_wanted(it.1.uid)) {
                fetch(&mut answer, at + 1, letter, &what);
            }
        }
        "UID STORE" => {
            let is_wanted = uids(&words[0]);
            let set = text(1).starts_with('+');
            let folder = state.folder(&open.clone().unwrap());
            for letter in folder.letters.iter_mut().filter(|letter| is_wanted(letter.uid)) {
                for flag in words[2].list().iter().map(Value::text) {
                    letter.flags.retain(|known| *known != flag);
                    if set {
                        letter.flags.push(flag);
                    }
                }
                folder.changes += 1;
            }
        }
        "UID MOVE" | "UID COPY" => {
            let is_wanted = uids(&words[0]);
            let from = state.folder(&open.clone().unwrap());
            let moved: Vec<Letter> =
                from.letters.iter().filter(|it| is_wanted(it.uid)).cloned().collect();
            if name == "UID MOVE" {
                from.letters.retain(|letter| !is_wanted(letter.uid));
                from.changes += 1;
            }
            let to = state.folder(&text(1));
            for letter in moved {
                let pair = format!("[COPYUID {} {} {}]", to.validity, letter.uid, to.next);
                answer.extend(format!("* OK {pair} moved\r\n").bytes());
                to.letters.push(Letter { uid: to.next, ..letter });
                to.next += 1;
                to.changes += 1;
            }
        }
        "UID EXPUNGE" | "EXPUNGE" => {
            let is_wanted = |uid| words.first().is_none_or(|wanted| uids(wanted)(uid));
            let folder = state.folder(&open.clone().unwrap());
            folder.letters.retain(|it| !(has(it, "\\Deleted") && is_wanted(it.uid)));
            folder.changes += 1;
        }
        "NOOP" | "SUBSCRIBE" | "LOGIN" => {}
        other => panic!("{other} is unknown"),
    }
    if !state.abilities.contains("UIDPLUS") {
        code.clear();
        if name.ends_with("MOVE") || name.ends_with("COPY") {
            answer.clear();
        }
    }
    (answer, code, open)
}

fn has(letter: &Letter, flag: &str) -> bool {
    letter.flags.iter().any(|known| known == flag)
}

fn fetch(answer: &mut Vec<u8>, at: usize, letter: &Letter, what: &str) {
    let (uid, flags, size) = (letter.uid, letter.flags.join(" "), letter.raw.len());
    let head = String::from_utf8_lossy(&letter.raw).into_owned();
    let date = head.lines().find_map(|line| line.strip_prefix("X-Came: ")?.parse().ok());
    let date = date.map_or("17-Jul-2026 10:00:00 +0000".into(), write_imap_time);
    let start = format!(
        "* {at} FETCH (UID {uid} FLAGS ({flags}) INTERNALDATE \"{date}\" RFC822.SIZE {size}"
    );
    answer.extend(start.bytes());
    let head = letter.raw.windows(4).position(|end| end == b"\r\n\r\n").unwrap() + 4;
    let part = if what.contains("BODY.PEEK[HEADER]") {
        Some(("BODY[HEADER]", &letter.raw[..head]))
    } else if what.contains("BODY.PEEK[]") {
        Some(("BODY[]", letter.raw.as_slice()))
    } else {
        None
    };
    if let Some((name, bytes)) = part {
        answer.extend(format!(" {name} {{{}}}\r\n", bytes.len()).bytes());
        answer.extend(bytes);
    }
    answer.extend(b")\r\n");
}
