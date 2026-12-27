//! The last view of an app. The OS asks every window for its view after each message, also when the message was for
//! another one. Making it again costs a call into Lua or WebAssembly, and a large table takes many milliseconds.

use std::cell::RefCell;

use os_core::language::spoken;
use os_core::{Language, UiNode};

/// Whoever changes the app in any way calls [`KeptView::forget`].
#[derive(Default)]
pub struct KeptView(RefCell<Option<(Language, UiNode)>>);

impl KeptView {
    /// The view that is kept, if it is in the language of this moment.
    pub fn get(&self) -> Option<UiNode> {
        let kept = self.0.borrow();
        kept.as_ref().filter(|(language, _)| *language == spoken()).map(|(_, view)| view.clone())
    }

    pub fn keep(&self, view: &UiNode) {
        self.0.replace(Some((spoken(), view.clone())));
    }

    pub fn forget(&mut self) {
        self.0.take();
    }
}
