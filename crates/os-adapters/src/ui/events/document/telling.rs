//! What the OS has to know about the documents on this screen: which lines it should have ready, and what
//! is selected. Then an app can say where the caret is, and an agent knows what the person points at.

use std::ops::Range;

use os_core::Message;
use serde_json::json;

use crate::ui::events::{Controller, Scene, find, os_message};
use crate::ui::layout::{DocumentPart, DocumentPlace, Parts};

impl Controller {
    /// The same lines are asked for only once.
    pub(in crate::ui::events) fn tell_about_documents(&mut self, scene: Scene) -> Vec<Message> {
        let mut messages = Vec::new();
        for placed in scene.layout.windows.iter().flatten() {
            let Parts::Document(part) = &placed.parts else { continue };
            let id = find::placed_key(placed);
            let view = self.view.document(&id.window, &id.widget);
            let Some(known) = self.known_documents.get_mut(&id) else { continue };
            if part.total == 0 {
                continue;
            }
            let count = (part.view.h / part.row_h.max(1)).max(1) as usize + 1;
            let mut shown = place_of(view.place, part);
            if view.shows_caret && !(shown..shown + count).contains(&view.selection.to.line) {
                shown = view.selection.to.line.saturating_sub(count / 2);
            }
            let with = |before: usize, after: usize| {
                shown.saturating_sub(before)..(shown + count + after).min(part.total)
            };
            // It asks before the last line that is here is on the screen.
            let soon = with(count / 2, count / 2);
            let asked = known.asked.take().filter(|asked| is_in(&soon, asked));
            let needs_lines = !is_in(&soon, &part.known) && asked.is_none();
            // While the mouse selects, only the end counts.
            let is_told = known.told == Some(view.selection) || self.press.is_some();
            if !needs_lines && is_told {
                known.asked = asked;
                continue;
            }
            let wanted = asked.unwrap_or_else(|| with(count * 2, count * 2));
            known.asked = Some(wanted.clone());
            known.told = Some(view.selection);
            let payload = json!({
                "id": id.widget, "first": wanted.start, "count": wanted.len(),
                "selection": view.selection,
            });
            messages.push(os_message(&id.window, "os.look", payload));
        }
        messages
    }

    /// Where the documents are scrolled to is what the person sees now, also after the caret was brought into
    /// view.
    pub(in crate::ui::events) fn remember_documents(&mut self, scene: Scene) {
        for placed in scene.layout.windows.iter().flatten() {
            let Parts::Document(part) = &placed.parts else { continue };
            if let Some(view) = self.view.documents.get_mut(&find::placed_key(placed)) {
                (view.place, view.is_jump) = (part.place, false);
            }
        }
    }
}

/// The first line that shows after the wheel. The layout will know it exactly.
fn place_of(place: DocumentPlace, part: &DocumentPart) -> usize {
    let rows = place.above.div_euclid(part.row_h.max(1)) as isize;
    place.line.saturating_add_signed(rows).min(part.total.saturating_sub(1))
}

fn is_in(part: &Range<usize>, whole: &Range<usize>) -> bool {
    whole.start <= part.start && part.end <= whole.end
}
