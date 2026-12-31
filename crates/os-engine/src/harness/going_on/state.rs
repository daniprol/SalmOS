//! What the model gets for "Go on with the rest": what the person did, what is in the window, and what is open beside it.

use os_core::language::spoken;
use os_core::{Capability, OsError};
use serde_json::{Value, json};

use super::GoOn;
use crate::apps::{
    ACTIVITY_ID, AGENTS_ID, DRAWER_ID, HISTORY_ID, PEOPLE_ID, SCHEDULE_ID, SETTINGS_ID, SHARE_ID,
    TALK_ID, USAGE_ID,
};
use crate::harness::cut;
use crate::harness::inspect::shorten_state;
use crate::history::is_typing;
use crate::permissions::paths::is_private;
use crate::runtime::Runtime;

/// What the question can be, in bytes. A longer file is a job for an agent that reads it in parts.
pub(super) const MOST_BYTES: usize = 80_000;
/// How much of each window beside it, in letters.
const MOST_BESIDE: usize = 20_000;
const MOST_WINDOWS: usize = 4;
/// How many messages of the person show the model how to use the app.
const MOST_SENT: usize = 12;
/// These are about SalmOS, and not about what the person works on.
const NOT_BESIDE: [&str; 10] = [
    ACTIVITY_ID,
    AGENTS_ID,
    DRAWER_ID,
    HISTORY_ID,
    PEOPLE_ID,
    SCHEDULE_ID,
    SETTINGS_ID,
    SHARE_ID,
    TALK_ID,
    USAGE_ID,
];

impl Runtime {
    /// Whether nothing of a window goes to a model that the person didn't ask about just this.
    pub(super) fn is_closed_to_models(&self, window_id: &str) -> bool {
        let talks = |app: &dyn os_core::App| app.capabilities().contains(&Capability::Chat);
        self.app(window_id).is_none_or(talks)
            || self.is_private_window(window_id)
            || self.private_in(window_id).is_some()
            || self.is_trial(window_id)
    }

    /// What the model gets, and the windows that it is from.
    pub(super) fn state_to_go_on(
        &mut self,
        window_id: &str,
        how: &GoOn,
    ) -> Result<Option<(Value, Vec<String>)>, OsError> {
        let did = self.just_did(window_id);
        let path = match how {
            GoOn::Rest if did.is_empty() => return Ok(None),
            GoOn::Rest => self.file_changed_in(window_id),
            GoOn::Selected => self.file_selected_in(window_id),
            GoOn::Cells(_) => return Ok(None),
        };
        let mut state = json!({ "window": self.title_of(window_id), "did": did });
        if let Some(path) = &path {
            let Some(lines) = self.lines_to_edit(path) else { return Ok(None) };
            let words: Vec<String> = lines.iter().map(os_core::Line::in_words).collect();
            let used = words.iter().rposition(|line| !line.is_empty()).map_or(0, |last| last + 1);
            let lines: Vec<Value> =
                (1..).zip(&words[..used]).map(|(number, line)| json!([number, line])).collect();
            state["file"] = json!({ "path": path, "lines": lines });
            if let Some(area) = self.area_of(window_id, path, how) {
                let (from, to) = (area.lines.start() + 1, area.lines.end() + 1);
                state["area"] = json!({ "from_line": from, "to_line": to });
                if let Some(columns) = area.columns {
                    let (from, to) = (columns.start() + 1, columns.end() + 1);
                    state["area"]["columns"] = json!({ "from": from, "to": to });
                }
            }
        } else if *how == GoOn::Selected {
            return Ok(None);
        } else {
            let look = self.look_at(window_id)?;
            (state["model"], state["widgets"]) = (look.state, look.widgets);
            state["messages"] = json!(look.messages);
            if !look.fields.is_empty() {
                state["fields"] = json!(look.fields);
            }
            state["sent"] = self.sent_in(window_id);
        }
        if !spoken().is_default() {
            state["language"] = json!(format!("{:?}", spoken()));
        }
        let room = MOST_BYTES.saturating_sub(state.to_string().len());
        if room == 0 {
            return Ok(None);
        }
        let (beside, mut shown) = self.beside(window_id, room);
        state["beside"] = beside;
        shown.push(window_id.into());
        Ok(Some((state, shown)))
    }

    /// The windows next to this one as far as there is `room`, and their ids.
    pub(super) fn beside(&self, window_id: &str, mut room: usize) -> (Value, Vec<String>) {
        let (mut shown, mut beside) = (Vec::new(), Vec::new());
        for (window, seen) in self.windows_beside(window_id) {
            let size = seen.to_string().len();
            if size <= room {
                room -= size;
                shown.push(window);
                beside.push(seen);
            }
        }
        (beside.into(), shown)
    }

    /// What the person sees next to a window, the front one first.
    fn windows_beside(&self, window_id: &str) -> Vec<(String, Value)> {
        let main = self.main_of(window_id).unwrap_or_else(|| window_id.into());
        let is_beside = |window: &&crate::desktop::Window| {
            window.is_visible()
                && window.view_of.is_none()
                && window.id != main
                && !NOT_BESIDE.contains(&window.app_id.as_str())
                && !self.is_closed_to_models(&window.id)
        };
        let windows: Vec<_> = self.windows.iter().filter(is_beside).collect();
        let describe = |window: &&crate::desktop::Window| {
            let title = window.app.title();
            let files: Vec<Value> = self
                .documents
                .opened_in(&window.id)
                .filter(|path| !is_private(path))
                .filter_map(|path| {
                    let words =
                        self.documents.open_lines(path)?.iter().map(os_core::Line::in_words);
                    let text = cut(&words.collect::<Vec<_>>().join("\n"), MOST_BESIDE);
                    Some(json!({ "path": path, "text": text }))
                })
                .collect();
            let seen = if files.is_empty() {
                json!({ "window": title, "model": shorten_state(&window.app.state_json()) })
            } else {
                json!({ "window": title, "files": files })
            };
            (window.id.clone(), seen)
        };
        windows.iter().rev().take(MOST_WINDOWS).map(describe).collect()
    }

    /// The messages that the person's hands sent for what they did, oldest first. Of a text that they typed, only
    /// the last one.
    fn sent_in(&self, window_id: &str) -> Value {
        let Some(from) = self.began_in(window_id) else { return json!([]) };
        let main = self.main_of(window_id).unwrap_or_else(|| window_id.into());
        let mut sent: Vec<&os_core::Message> = Vec::new();
        for event in self.events.iter().filter(|event| event.seq >= from) {
            let message = &event.message;
            let is_here = message.window_id == main || message.window_id == window_id;
            if !is_here || !message.actor.is_owner() || message.msg_type.starts_with("os.") {
                continue;
            }
            let goes_on = |last: &&mut &os_core::Message| {
                last.msg_type == message.msg_type
                    && last.payload["arg"] == message.payload["arg"]
                    && is_typing(last)
            };
            match sent.last_mut().filter(goes_on) {
                Some(last) => *last = message,
                None => sent.push(message),
            }
        }
        let latest = &sent[sent.len().saturating_sub(MOST_SENT)..];
        let brief =
            |it: &&os_core::Message| json!({ "msg_type": it.msg_type, "payload": it.payload });
        latest.iter().map(brief).collect()
    }
}
