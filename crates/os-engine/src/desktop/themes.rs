//! Themes that the person adds from a file or a link. The engine knows only their ids and names. What
//! they look like, and whether they are safe, is up to [`os_core::ThemeShelf`].

use os_core::{Message, OsError, ThemeShelf};
use serde_json::{Value, json};

use super::{DEFAULT_THEME, text};
use crate::runtime::Runtime;

impl Runtime {
    fn shelf(&self) -> Result<&ThemeShelf, OsError> {
        let missing = || OsError::Invalid("this SalmOS can't add themes".into());
        self.theme_shelf.as_ref().ok_or_else(missing)
    }

    pub(super) fn added_themes(&self) -> Vec<String> {
        self.theme_shelf.as_ref().map(|shelf| shelf.added.clone()).unwrap_or_default()
    }

    /// The payload of `theme_read`, see [`os_core::Command::ReadTheme`].
    pub(crate) fn read_theme(&self, source: &str) -> Value {
        match self.shelf().and_then(|shelf| (shelf.read)(source)) {
            Ok((id, name)) => json!({ "source": source, "id": id, "name": name }),
            Err(error) => json!({ "source": source, "problem": error.to_string() }),
        }
    }

    /// `os.theme`: uses one of the themes that SalmOS knows.
    pub(super) fn use_theme(&mut self, theme: &str) -> Result<(), OsError> {
        if !self.themes.iter().any(|(id, _)| id == theme) {
            let known: Vec<_> = self.themes.iter().map(|(id, _)| id.as_str()).collect();
            let known = known.join(", ");
            return Err(OsError::Invalid(format!("no theme called `{theme}`, only {known}")));
        }
        self.theme = theme.into();
        Ok(())
    }

    /// `os.import_theme`: adds a theme and uses it at once, like a click on one in the settings.
    pub(super) fn import_theme(&mut self, message: &Message) -> Result<(), OsError> {
        let (id, name) = (self.shelf()?.keep)(text(message, "source")?)?;
        if let Some(shelf) = &mut self.theme_shelf {
            shelf.added.push(id.clone());
        }
        self.themes.push((id.clone(), name));
        self.theme = id;
        // The events have its text from now on.
        self.mark_reports();
        Ok(())
    }

    /// `os.remove_theme`: the built-in ones stay, and those that the person wrote into the folder.
    pub(super) fn remove_theme(&mut self, id: &str) -> Result<(), OsError> {
        let shelf = self.shelf()?;
        if !shelf.added.iter().any(|added| added == id) {
            return Err(OsError::Invalid(format!("`{id}` is not a theme that was added")));
        }
        (shelf.remove)(id)?;
        if let Some(shelf) = &mut self.theme_shelf {
            shelf.added.retain(|added| added != id);
        }
        self.themes.retain(|(known, _)| known != id);
        if self.theme == id {
            self.theme = DEFAULT_THEME.into();
        }
        Ok(())
    }
}
