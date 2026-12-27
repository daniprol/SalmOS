//! What a saved app may do can change: the person takes something away or gives it back, and an update can
//! want something else. Its open windows go on with the same data and the new limits.

use os_core::{App, AppState, May, Message, OsError, tr, tr_with};
use serde_json::Value;

use super::read;
use crate::builds::trial::is_error;
use crate::lua::pin::{pin, unpin};
use crate::runtime::Runtime;
use crate::wasm::programs::MakeApp;

impl Runtime {
    /// `os.limit_app`: lets an app do only what is in the list `may`, and never more than it asks for. With
    /// `ask_again`, a yes for always to reading at this service is over.
    pub(crate) fn limit_app(&mut self, message: &Message) -> Result<(), OsError> {
        let (id, title) = self.saved_app(message)?;
        let words = message.payload["may"].as_array();
        let words = words.ok_or_else(|| OsError::Invalid("the message needs `may`".into()))?;
        let app = self.drawer.apps().find(|app| app.info.id == id);
        let (asks, now) = app.map(|app| (app.asks.clone(), app.may.clone())).unwrap_or_default();
        let wanted = May::from_words(words.iter().filter_map(Value::as_str));
        let mut may = wanted.limited_to(&asks);
        // Those that the person added stay until they take them away. A new one needs its own question.
        let added = now.sites_beyond(&asks).into_iter();
        may.sites.extend(added.filter(|site| wanted.sites.contains(site)));
        let text = self.drawer.text(&id).unwrap_or_default();
        let (mut head, code) = read(text);
        let ask_again = message.text("ask_again").map(|service| format!("{service}."));
        head.agreed.retain(|tool| {
            may.services.contains(tool) && ask_again.as_ref().is_none_or(|it| !tool.starts_with(it))
        });
        let (old, new) = (code.to_string(), pin(code, &may));
        if head.above(&new) == text {
            return Ok(());
        }
        self.check_app(&id, &new).map_err(|_| {
            let problem = tr("{title} doesn't work without that. You can remove it instead");
            OsError::Invalid(os_core::fill(problem, &[("title", &title)]))
        })?;
        let label = tr_with("Changed what {title} may do", &[("title", &title)]);
        self.put_in_drawer(message, &id, Some(head.above(&new)), label)?;
        self.renew_windows(&old, &new);
        Ok(())
    }

    /// Gives the open windows of a saved app its new code. Their data stay, unless the new code can't show
    /// them. What an agent changed in a window stays too, but only while the app itself is the same.
    pub(crate) fn renew_windows(&mut self, old: &str, new: &str) {
        let is_same_app = unpin(old) == unpin(new);
        for window in self.windows.iter_mut() {
            let is_it = window.source.as_deref() == Some(old) && window.trial.is_none();
            let state = window.app.snapshot();
            if !is_it || !is_same_app && !state.patches.is_empty() {
                continue;
            }
            // When it doesn't start, the window goes on as it is. The person sees that in the drawer.
            let Ok(app) = started(&self.from_source, &window.app_id, new, &state) else { continue };
            (window.app, window.source, window.error) = (app, Some(new.into()), None);
        }
        self.version += 1;
    }
}

fn started(
    from_source: &MakeApp,
    id: &str,
    code: &str,
    state: &AppState,
) -> Result<Box<dyn App>, OsError> {
    let mut app = from_source(id, code)?;
    if app.restore(state).is_err() || is_error(&app.view()) {
        app = from_source(id, code)?;
    }
    Ok(app)
}
