//! What a right click offers: actions for one widget, for example for the rows of a list.
//!
//! An app only says what there is, and hears of a choice like of the click on a button with the same id.
//! Which menu is open is up to the renderer. It adds what every text, window and widget has, such as Copy.

use serde::{Deserialize, Serialize};

use super::IconName;

/// The [`WidgetMenu::of`] of the menu that the OS adds to every window, for its title. An app can't have one.
pub const TITLE_MENU: &str = "os.title";

/// The item in [`TITLE_MENU`] that opens another view and then the agent box, to say what it should be like.
pub const ASK_VIEW: &str = "os.ask_view";

/// The actions for one widget. The keys of its items work too while the widget has the keyboard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WidgetMenu {
    /// The `id` of the widget. For a list or table with a selection the items are about the selected rows: a
    /// right click selects the row under the mouse first, unless it is selected already.
    ///
    /// Empty for the place where no widget is, and [`TITLE`] for the title of the window.
    #[serde(default)]
    pub of: String,
    pub items: Vec<MenuItem>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MenuItem {
    /// The message that it sends, like the id of a button. The app can have a button with the same id.
    #[serde(default)]
    pub id: String,
    /// `"-"` is a dividing line.
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconName>,
    /// Keys that do the same, written like those of a [`crate::Shortcut`]: `f2`, `delete` or `ctrl+c`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub keys: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
}

impl WidgetMenu {
    pub fn new(of: impl Into<String>, items: Vec<MenuItem>) -> Self {
        WidgetMenu { of: of.into(), items }
    }
}

impl MenuItem {
    pub fn new(id: impl Into<String>, label: &str, icon: IconName) -> Self {
        MenuItem { id: id.into(), label: label.into(), icon: Some(icon), ..MenuItem::default() }
    }

    pub fn line() -> Self {
        MenuItem { label: "-".into(), ..MenuItem::default() }
    }

    pub fn keys(self, keys: &str) -> Self {
        MenuItem { keys: keys.into(), ..self }
    }

    pub fn enabled(self, enabled: bool) -> Self {
        MenuItem { disabled: !enabled, ..self }
    }

    pub fn is_line(&self) -> bool {
        self.label == "-"
    }
}
