//! What a person or an agent does with a web page.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{PageLink, PageOption};
use crate::shortcut::Keys;

/// What the person does with their own hands on the picture of a page. Places are pixels of the
/// picture. The words can be a password, so nothing may remember them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Touch {
    /// The mouse button goes down. `clicks` is 2 for the second one of a double click.
    Press {
        x: i32,
        y: i32,
        clicks: u8,
    },
    /// The mouse moves while its button is down.
    Drag {
        x: i32,
        y: i32,
    },
    Release {
        x: i32,
        y: i32,
    },
    /// Positive is down.
    Wheel {
        x: i32,
        y: i32,
        dy: i32,
    },
    Text(String),
    Key(Keys),
    /// The picture has this much space now.
    Size {
        w: u32,
        h: u32,
    },
}

/// What a person or an agent does with a page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum PageAction {
    /// Goes to an `http` or `https` address.
    Open {
        url: String,
    },
    Back,
    Forward,
    Reload,
    /// Shows another section of the same page.
    Turn {
        section: usize,
    },
    /// Takes a picture of the page. With `wait` it first waits until the page is still, and gives up
    /// when there is something else to do. When another page has come, it returns that one.
    Look {
        #[serde(default)]
        wait: bool,
    },
    /// Goes where a link of the page leads.
    Follow {
        visit: String,
        link: PageLink,
        /// With a click, which also runs what the page wants to do then. Only the OS sets this, for
        /// the person's own hands. For everybody else it only opens the address of the link.
        #[serde(default)]
        click: bool,
    },
    /// Fills in the fields. Then presses the button, or Enter in the field `enter`.
    Fill {
        visit: String,
        /// The website, for the question to the person.
        site: String,
        fields: Vec<Filled>,
        #[serde(default)]
        button: Option<PageOption>,
        #[serde(default)]
        enter: Option<u64>,
    },
    /// Calls a tool of the site.
    UseTool {
        visit: String,
        site: String,
        name: String,
        input: Value,
    },
    /// Adds an empty tab to the window and shows it.
    NewTab,
    /// Shows another tab. The one before goes on.
    SelectTab {
        index: usize,
    },
    CloseTab {
        index: usize,
    },
    /// Opens the address of the page in the browser that the person uses outside of SalmOS. Their logins
    /// are there, so nobody else may do this.
    OpenOutside,
    /// Does what the person did on the picture, in this order, and takes a new one. Only the OS
    /// sends this.
    Touch {
        touches: Vec<Touch>,
    },
    /// The window was closed, so its page can go. Only the OS sends this.
    Close,
}

impl PageAction {
    /// True when it only changes which tabs there are, or which one the window shows.
    pub fn is_about_tabs(&self) -> bool {
        matches!(
            self,
            PageAction::NewTab | PageAction::SelectTab { .. } | PageAction::CloseTab { .. }
        )
    }

    /// True when it only goes where the page itself leads. Everything else sends something that
    /// whoever does it has chosen: a text in an address, a form, a click on `Buy`.
    pub fn only_looks(&self) -> bool {
        match self {
            PageAction::Back
            | PageAction::Forward
            | PageAction::Reload
            | PageAction::Turn { .. }
            | PageAction::Look { .. }
            | PageAction::Follow { .. }
            | PageAction::NewTab
            | PageAction::SelectTab { .. }
            | PageAction::Close => true,
            PageAction::Open { .. }
            | PageAction::Fill { .. }
            | PageAction::UseTool { .. }
            | PageAction::CloseTab { .. }
            | PageAction::OpenOutside
            | PageAction::Touch { .. } => false,
        }
    }
}

/// A field of a form and what goes in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Filled {
    pub node: u64,
    /// The name of the field, for people.
    pub label: String,
    pub value: FieldValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldValue {
    Text(String),
    Checked(bool),
    /// The field is an option, and this is its label.
    Chosen(String),
}
